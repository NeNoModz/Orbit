//! Optional one-pass spatial sharpening for XeSS. The XeSS context owns
//! one reusable UAV. XeSS writes it directly, then the compute shader
//! reads it and writes the original game output (no full-frame copy).
//! The host list retains the runtime until GPU retirement.
use super::{FIRST, Pass, VIEWS, usable};
use crate::barriers::{self, ACCESS_SHADER_RESOURCE, LAYOUT_UNORDERED_ACCESS};
use crate::host::HostList;
use std::sync::atomic::{
    AtomicBool, AtomicU32,
    Ordering::{AcqRel, Relaxed, Release},
};
use std::sync::{Arc, OnceLock};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

const CODE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/xess_clarity.dxil"));
const DIRECTIONAL_CODE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/xess_directional.dxil"));
const SHARED_CODE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/xess_clarity_shared.dxil"));
const _: () = assert!(VIEWS == 64); // Two descriptors per bit.

fn isotropic_shared(directional: bool, flag: Option<&str>) -> bool {
    !directional && flag == Some("1")
}

fn preset(value: &str, directional: bool) -> Option<(&'static str, f32, bool)> {
    match value {
        "subtle" => Some(("Subtle", 0.35, false)),
        "natural" if directional => Some(("Edge detail", 0.65, true)),
        "natural" => Some(("Natural", 0.65, false)),
        "crisp" => Some(("Crisp", 1.0, false)),
        _ => None,
    }
}

fn requested() -> Option<(&'static str, f32, bool)> {
    static PICK: OnceLock<Option<(&str, f32, bool)>> = OnceLock::new();
    *PICK.get_or_init(|| {
        // The launcher passes the existing Natural preset through the JAXE_
        // environment and the experimental flag separately. Only the
        // legitimate Natural request can select this pipeline, so Off and
        // fallback launches cannot activate it through the flag alone.
        preset(
            &std::env::var("JAXE_XESS_CLARITY").unwrap_or_default(),
            std::env::var("AURORA_XESS_DIRECTIONAL").as_deref() == Ok("1"),
        )
    })
}

static ACTIVE: AtomicBool = AtomicBool::new(false);

pub(crate) fn status() -> String {
    match requested() {
        None => "XeSS clarity off (Aurora launcher)".to_owned(),
        Some((name, _, _)) if ACTIVE.load(Relaxed) => {
            format!("Aurora XeSS clarity • {name} (launcher)")
        }
        Some(_) => "Aurora XeSS clarity inactive".to_owned(),
    }
}

// A slot can be reused only when its list retires. If all 32 are busy,
// keep the original XeSS write for this frame without waiting.
pub(crate) struct Slot {
    mask: Arc<AtomicU32>,
    index: u32,
}

impl Slot {
    fn reserve(mask: &Arc<AtomicU32>) -> Option<Self> {
        let old = mask
            .fetch_update(AcqRel, Relaxed, |bits| {
                bits.checked_add(1).map(|next| bits | next)
            })
            .ok()?;
        Some(Self {
            mask: mask.clone(),
            index: old.trailing_ones(),
        })
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.mask.fetch_and(!(1 << self.index), Release);
    }
}

struct Surface {
    resource: ID3D12Resource,
    format: DXGI_FORMAT,
    size: [u32; 2],
    kind: usize,
    cpu: usize,
    gpu: u64,
    stride: u32,
}

pub(crate) struct Filter {
    device: ID3D12Device,
    root: ID3D12RootSignature,
    views: ID3D12DescriptorHeap,
    pipeline: ID3D12PipelineState,
    slots: Arc<AtomicU32>,
    surface: OnceLock<Option<Surface>>,
    strength: f32,
    hdr: bool,
    directional: bool,
    isotropic_shared: bool,
    logged: AtomicBool,
}

fn compatible(desc: &D3D12_RESOURCE_DESC, size: [u32; 2]) -> bool {
    desc.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && desc.Width == u64::from(size[0])
        && desc.Height == size[1]
        && !size.contains(&0)
        && desc.DepthOrArraySize == 1
        && desc.MipLevels == 1
        && desc.SampleDesc.Count == 1
        && desc
            .Flags
            .contains(D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS)
        && matches!(
            desc.Format,
            DXGI_FORMAT_R16G16B16A16_FLOAT
                | DXGI_FORMAT_R11G11B10_FLOAT
                | DXGI_FORMAT_R10G10B10A2_UNORM
                | DXGI_FORMAT_R8G8B8A8_UNORM
        )
}

fn maximum_value(format: DXGI_FORMAT) -> f32 {
    match format {
        DXGI_FORMAT_R16G16B16A16_FLOAT => 65504.0,
        // Blue has fewer mantissa bits than red/green. A single gain
        // bounded by the smallest channel limit preserves RGB ratios.
        DXGI_FORMAT_R11G11B10_FLOAT => 64512.0,
        DXGI_FORMAT_R10G10B10A2_UNORM | DXGI_FORMAT_R8G8B8A8_UNORM => 1.0,
        _ => unreachable!("clarity output passed compatible()"),
    }
}

impl Filter {
    pub(crate) fn new(device: &ID3D12Device, hdr: bool) -> Option<Self> {
        let (name, strength, directional) = requested()?;
        ACTIVE.store(false, Relaxed);
        let shared = isotropic_shared(
            directional,
            std::env::var("ORBIT_XESS_CLARITY_SHARED").ok().as_deref(),
        );
        let built = Self::build(device, strength, hdr, directional, shared).or_else(|error| {
            if shared {
                tracing::warn!(%error, "Aurora XeSS shared clarity PSO refused, retrying scalar clarity");
                Self::build(device, strength, hdr, directional, false)
            } else {
                Err(error)
            }
        });
        match built {
            Ok(filter) => {
                tracing::info!(preset = name, hdr, isotropic_shared = filter.isotropic_shared, "Aurora XeSS clarity pipeline ready");
                Some(filter)
            }
            Err(error) => {
                tracing::warn!(%error, "Aurora XeSS clarity unavailable, keeping XeSS output");
                None
            }
        }
    }

    fn build(device: &ID3D12Device, strength: f32, hdr: bool, directional: bool, isotropic_shared: bool) -> windows::core::Result<Self> {
        let code = match (directional, isotropic_shared) {
            (true, _) => DIRECTIONAL_CODE,
            (false, true) => SHARED_CODE,
            (false, false) => CODE,
        };
        let (root, views) = Pass::bindings(device, 8)?;
        // SAFETY: the embedded DXIL and borrowed root signature outlive creation.
        let pipeline = unsafe {
            device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                CS: D3D12_SHADER_BYTECODE {
                    pShaderBytecode: code.as_ptr().cast(),
                    BytecodeLength: code.len(),
                },
                ..Default::default()
            })?
        };
        Ok(Self {
            device: device.clone(),
            root,
            views,
            pipeline,
            strength,
            hdr,
            directional,
            isotropic_shared,
            slots: Arc::new(AtomicU32::new(0)),
            surface: OnceLock::new(),
            logged: AtomicBool::new(false),
        })
    }

    fn allocate(&self, desc: &D3D12_RESOURCE_DESC, size: [u32; 2], kind: usize) -> Option<Surface> {
        if !usable(&self.device, desc.Format) {
            tracing::warn!(
                format = desc.Format.0,
                "Aurora XeSS clarity skipped, unsupported texture views"
            );
            return None;
        }
        let image = D3D12_RESOURCE_DESC {
            Alignment: 0,
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..*desc
        };
        // SAFETY: plain description from a validated live texture.
        let bytes = unsafe {
            self.device
                .GetResourceAllocationInfo(0, &[image])
                .SizeInBytes
        };
        if bytes == u64::MAX || crate::cardmem::room().1.is_some_and(|room| room < bytes) {
            tracing::warn!(
                bytes,
                "Aurora XeSS clarity skipped, insufficient memory headroom"
            );
            return None;
        }
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            ..Default::default()
        };
        let mut texture: Option<ID3D12Resource> = None;
        // SAFETY: a plain UAV with the size and format XeSS expects.
        if let Err(error) = unsafe {
            self.device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &image,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                None,
                &mut texture,
            )
        } {
            tracing::warn!(%error, "Aurora XeSS clarity allocation failed, keeping XeSS output");
            return None;
        }
        let resource = texture?;
        crate::hostmem::committed(crate::hostmem::Pool::Sharpen, &heap, &resource);
        crate::residency::set_resource(
            &self.device,
            &resource,
            crate::residency::Priority::Critical,
        );
        tracing::info!(
            bytes,
            format = desc.Format.0,
            "Aurora XeSS clarity scratch allocated"
        );
        // The source and heap are immutable for the lifetime of this
        // runtime. Populate t0 once per pair before publishing the surface.
        // Neither the SDK nor a later frame writes to these descriptors.
        // SAFETY: every even index is in the private heap and the live
        // single-mip resource has a supported typed shader view.
        let (cpu, gpu, stride) = unsafe {
            let cpu = self.views.GetCPUDescriptorHandleForHeapStart().ptr;
            let gpu = self.views.GetGPUDescriptorHandleForHeapStart().ptr;
            let stride = self
                .device
                .GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
            for i in (0..VIEWS).step_by(2) {
                let view = D3D12_CPU_DESCRIPTOR_HANDLE {
                    ptr: cpu + (i * stride) as usize,
                };
                self.device.CreateShaderResourceView(&resource, None, view);
            }
            (cpu, gpu, stride)
        };
        Some(Surface {
            cpu,
            gpu,
            stride,
            resource,
            format: desc.Format,
            size,
            kind,
        })
    }

    pub(crate) fn prepare(
        &self,
        kind: usize,
        target: &ID3D12Resource,
        size: [u32; 2],
    ) -> Option<Prepared<'_>> {
        // SAFETY: the target is the live host copy of the game's output.
        let desc = unsafe { target.GetDesc() };
        if !compatible(&desc, size) {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::warn!(
                    ?desc,
                    ?size,
                    "Aurora XeSS clarity skipped, incompatible output"
                );
            }
            return None;
        }
        let surface = self
            .surface
            .get_or_init(|| self.allocate(&desc, size, kind))
            .as_ref()?;
        if surface.size != size || surface.format != desc.Format || surface.kind != kind {
            return None;
        }
        let slot = Slot::reserve(&self.slots)?;
        // Only u0 depends on the target handed to us for this frame.
        let first = slot.index * 2 * surface.stride;
        let output = D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: surface.cpu + (first + surface.stride) as usize,
        };
        let table = D3D12_GPU_DESCRIPTOR_HANDLE {
            ptr: surface.gpu + u64::from(first),
        };
        // SAFETY: the checked, typed 2D target has one mip. This pair's
        // output descriptor is exclusively leased through list retirement.
        unsafe {
            self.device
                .CreateUnorderedAccessView(target, None::<&ID3D12Resource>, None, output);
        }
        Some(Prepared {
            filter: self,
            surface,
            table,
            slot,
        })
    }
}

pub(crate) struct Prepared<'a> {
    filter: &'a Filter,
    surface: &'a Surface,
    table: D3D12_GPU_DESCRIPTOR_HANDLE,
    slot: Slot,
}

impl Prepared<'_> {
    pub(crate) fn input(&self) -> &ID3D12Resource {
        &self.surface.resource
    }

    /// Keep the returned descriptor lease with the runtime until the list retires.
    #[must_use]
    pub(crate) fn record(self, list: &HostList) -> Slot {
        let filter = self.filter;
        let [width, height] = self.surface.size;
        let args = [
            width,
            height,
            filter.strength.to_bits(),
            u32::from(filter.hdr),
            maximum_value(self.surface.format).to_bits(),
            0, 0, 0,
        ];
        let [read, restore] = barriers::around(
            self.input(),
            FIRST,
            LAYOUT_UNORDERED_ACCESS,
            ACCESS_SHADER_RESOURCE,
        );
        crate::cardzones::own(list, if filter.directional {
            "Aurora XeSS edge detail"
        } else if filter.isotropic_shared {
            "Aurora XeSS clarity (isotropic shared)"
        } else {
            "Aurora XeSS clarity"
        });
        let cmd = &list.list;
        barriers::record_textures(cmd, &[read]);
        // SAFETY: XeSS finished writing our texture. The other UAV is still
        // in its required layout. The enclosing list holds the runtime.
        unsafe {
            cmd.SetDescriptorHeaps(&[Some(filter.views.clone())]);
            cmd.SetComputeRootSignature(&filter.root);
            cmd.SetPipelineState(&filter.pipeline);
            cmd.SetComputeRoot32BitConstants(0, args.len() as u32, args.as_ptr().cast(), 0);
            cmd.SetComputeRootDescriptorTable(1, self.table);
            cmd.Dispatch(width.div_ceil(8), height.div_ceil(8), 1);
        }
        barriers::record_textures(cmd, &[restore]);
        if !filter.logged.load(Relaxed) && !filter.logged.swap(true, Relaxed) {
            ACTIVE.store(true, Relaxed);
            tracing::info!(
                width,
                height,
                strength = filter.strength,
                directional = filter.directional,
                isotropic_shared = filter.isotropic_shared,
                "Aurora XeSS clarity active"
            );
        }
        self.slot
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aurora_clarity_destination_limits_are_finite_and_cover_supported_formats() {
        assert_eq!(maximum_value(DXGI_FORMAT_R16G16B16A16_FLOAT), 65504.0);
        assert_eq!(maximum_value(DXGI_FORMAT_R11G11B10_FLOAT), 64512.0);
        for format in [DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM] {
            assert_eq!(maximum_value(format), 1.0);
        }
    }

    #[test]
    fn aurora_clarity_disabled_until_selected() {
        for name in ["", "off", "auto", "1", "NaN"] {
            assert!(preset(name, false).is_none());
            assert!(preset(name, true).is_none());
        }
        let powers = ["subtle", "natural", "crisp"].map(|name| preset(name, false).unwrap().1);
        assert_eq!(preset("natural", true), Some(("Edge detail", powers[1], true)));
        assert!(["subtle", "natural", "crisp"].iter().all(|name| !preset(name, false).unwrap().2));
        assert!(["subtle", "crisp"].iter().all(|name| !preset(name, true).unwrap().2));
        assert!(
            powers[0] > 0.0 && powers[0] < powers[1] && powers[1] < powers[2] && powers[2] <= 1.0
        );
    }

    #[test]
    fn aurora_shared_clarity_requires_exact_opt_in_and_cannot_override_directional() {
        for flag in [None, Some(""), Some("0"), Some("on")] {
            assert!(!isotropic_shared(false, flag));
        }
        assert!(isotropic_shared(false, Some("1")));
        assert!(!isotropic_shared(true, Some("1")));
    }

    #[test]
    fn aurora_clarity_never_overwrites_an_inflight_view() {
        let mask = Arc::new(AtomicU32::new(0));
        let mut slots: Vec<_> = (0..32).map(|_| Slot::reserve(&mask).unwrap()).collect();
        assert!(Slot::reserve(&mask).is_none());
        drop(slots.swap_remove(7));
        let freed = Slot::reserve(&mask).unwrap();
        assert_eq!(freed.index, 7);
        assert!(Slot::reserve(&mask).is_none());
        drop(slots);
        drop(freed);
        assert_eq!(mask.load(Relaxed), 0);
    }

    #[test]
    fn aurora_clarity_warp_pipeline_and_views() {
        use windows::Win32::Graphics::{Direct3D::D3D_FEATURE_LEVEL_12_0, Dxgi::*};
        // SAFETY: create a software device and disposable texture, without a game.
        let device = unsafe {
            let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).unwrap();
            let adapter: IDXGIAdapter = factory.EnumWarpAdapter().unwrap();
            let mut device: Option<ID3D12Device> = None;
            D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_12_0, &mut device).unwrap();
            device.unwrap()
        };
        let filter = Filter::build(&device, 0.65, true, false, false).unwrap();
        // All three PSOs use the same root signature and texture views.
        let directional = Filter::build(&device, 0.65, true, true, false).unwrap();
        let shared = Filter::build(&device, 0.65, true, false, true).unwrap();
        assert!(directional.directional);
        assert!(!filter.directional);
        assert!(shared.isotropic_shared);
        assert_ne!(CODE, SHARED_CODE);
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: 67,
            Height: 31,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            ..Default::default()
        };
        assert!(!compatible(
            &D3D12_RESOURCE_DESC {
                MipLevels: 2,
                ..desc
            },
            [67, 31]
        ));
        assert!(!compatible(
            &D3D12_RESOURCE_DESC {
                Flags: D3D12_RESOURCE_FLAG_NONE,
                ..desc
            },
            [67, 31]
        ));
        let mut resource: Option<ID3D12Resource> = None;
        // SAFETY: valid default heap and output storage.
        unsafe {
            device
                .CreateCommittedResource(
                    &heap,
                    D3D12_HEAP_FLAG_NONE,
                    &desc,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    None,
                    &mut resource,
                )
                .unwrap();
        }
        let output = resource.unwrap();
        assert!(filter.prepare(0, &output, [66, 31]).is_none());
        let a = filter.prepare(0, &output, [67, 31]).unwrap();
        let b = filter.prepare(0, &output, [67, 31]).unwrap();
        assert_eq!(a.input(), b.input());
        assert_ne!(a.input(), &output);
        assert_eq!(b.table.ptr - a.table.ptr, 2 * u64::from(a.surface.stride));
        let first = a.table.ptr;
        let others: Vec<_> = (2..32)
            .map(|_| filter.prepare(0, &output, [67, 31]).unwrap())
            .collect();
        assert_eq!(
            others.last().unwrap().table.ptr,
            first + 62 * u64::from(a.surface.stride)
        );
        assert!(filter.prepare(0, &output, [67, 31]).is_none());
        drop(a);
        assert_eq!(
            filter.prepare(0, &output, [67, 31]).unwrap().table.ptr,
            first
        );
        assert!(filter.prepare(2, &output, [67, 31]).is_none());
    }
}
