//! A private, fixed-workload backend. No arbitrary user-provided handles,
//! shaders, resource ranges or command streams cross this FFI boundary.

mod pipeline;
#[cfg(all(test, feature = "present-probe"))]
mod probe;
use crate::fixture::{self, Call, INPUT, OUTPUT, WORD};
use orbit_renderer::executor::{Device, Executor};
use orbit_renderer::presentation::{Panels, Pixel, Snapshot};
use orbit_renderer::state::{Barrier, Compiled, Layout, Op, Span};
use orbit_renderer::timeline::{Lane, Point};
use std::mem::ManuallyDrop;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, RECT};
use windows::Win32::Graphics::Direct3D::{
    D3D_FEATURE_LEVEL_11_0, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::{Common::*, CreateDXGIFactory2, IDXGIAdapter, IDXGIFactory4};
use windows::core::{Error, Interface, Result};

#[derive(Clone, Copy)]
enum Variant {
    Direct,
    Indexed,
    Sdr(Snapshot<Pixel>),
}

impl Variant {
    fn width(self) -> u32 {
        if matches!(self, Self::Sdr(_)) { 4 } else { 1 }
    }

    fn format(self) -> DXGI_FORMAT {
        if matches!(self, Self::Sdr(_)) {
            DXGI_FORMAT_R8G8B8A8_UNORM
        } else {
            DXGI_FORMAT_R32_UINT
        }
    }

    fn words(self) -> [u32; 4] {
        match self {
            Self::Sdr(s) => [
                s.scene,
                s.interface,
                s.settings.unwrap_or_default(),
                s.performance.unwrap_or_default(),
            ]
            .map(u32::from_le_bytes),
            _ => [WORD, 0, 0, 0],
        }
    }
}

struct Queue {
    queue: ID3D12CommandQueue,
    fence: ID3D12Fence,
    kind: D3D12_COMMAND_LIST_TYPE,
}

impl Queue {
    fn new(device: &ID3D12Device, kind: D3D12_COMMAND_LIST_TYPE) -> Result<Self> {
        let desc = D3D12_COMMAND_QUEUE_DESC {
            Type: kind,
            ..Default::default()
        };
        // SAFETY: valid queue type; both objects are created on this device.
        unsafe {
            Ok(Self {
                queue: device.CreateCommandQueue(&desc)?,
                fence: device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?,
                kind,
            })
        }
    }
}

struct Pair {
    lane: Lane,
    list: ID3D12GraphicsCommandList,
    allocator: ID3D12CommandAllocator,
}

// Rust drops fields in declaration order. The recording pool is outside this
// struct and destroyed first. Drain queues before dropping these objects.
struct Warp {
    variant: Variant,
    graphics: Queue,
    copy: Queue,
    binding: pipeline::Draw,
    rtv: ID3D12DescriptorHeap,
    upload: ID3D12Resource,
    input: ID3D12Resource,
    output: ID3D12Resource,
    readback: ID3D12Resource,
    calls: Vec<Call>,
    device: ID3D12Device,
    _adapter: IDXGIAdapter,
    _factory: IDXGIFactory4,
}

fn resource(
    device: &ID3D12Device,
    heap: D3D12_HEAP_TYPE,
    state: D3D12_RESOURCE_STATES,
    texture: Option<Variant>,
) -> Result<ID3D12Resource> {
    let properties = D3D12_HEAP_PROPERTIES {
        Type: heap,
        CreationNodeMask: 1,
        VisibleNodeMask: 1,
        ..Default::default()
    };
    let mut desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: 256,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    };
    if let Some(variant) = texture {
        desc.Dimension = D3D12_RESOURCE_DIMENSION_TEXTURE2D;
        desc.Width = u64::from(variant.width());
        desc.Format = variant.format();
        desc.Layout = D3D12_TEXTURE_LAYOUT_UNKNOWN;
        desc.Flags = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET;
    }
    let mut object = None;
    // SAFETY: descriptors and out storage live through creation. Only the
    // default heap uses a texture. Upload/readback buffers never transition.
    unsafe {
        device.CreateCommittedResource(
            &properties,
            D3D12_HEAP_FLAG_NONE,
            &desc,
            state,
            None,
            &mut object,
        )?;
    }
    object.ok_or_else(|| E_FAIL.into())
}

fn native(layout: Layout) -> Result<D3D12_RESOURCE_STATES> {
    Ok(match layout {
        Layout::Common => D3D12_RESOURCE_STATE_COMMON,
        Layout::CopyDest => D3D12_RESOURCE_STATE_COPY_DEST,
        Layout::CopySource => D3D12_RESOURCE_STATE_COPY_SOURCE,
        Layout::ShaderRead => D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        Layout::RenderTarget => D3D12_RESOURCE_STATE_RENDER_TARGET,
        _ => return Err(E_INVALIDARG.into()),
    })
}

impl Warp {
    fn new(variant: Variant) -> Result<Self> {
        let mut device = None;
        // SAFETY: request the Microsoft software adapter with a typed COM
        // out parameter. No hardware or swap chain is required.
        let (factory, adapter) = unsafe {
            let factory: IDXGIFactory4 = CreateDXGIFactory2(Default::default())?;
            let adapter: IDXGIAdapter = factory.EnumWarpAdapter()?;
            D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device)?;
            (factory, adapter)
        };
        let device: ID3D12Device = device.ok_or_else(|| Error::from(E_FAIL))?;
        let upload = resource(
            &device,
            D3D12_HEAP_TYPE_UPLOAD,
            D3D12_RESOURCE_STATE_GENERIC_READ,
            None,
        )?;
        let input = resource(
            &device,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_STATE_COMMON,
            None,
        )?;
        let output = resource(
            &device,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_STATE_COMMON,
            Some(variant),
        )?;
        let readback = resource(
            &device,
            D3D12_HEAP_TYPE_READBACK,
            D3D12_RESOURCE_STATE_COPY_DEST,
            None,
        )?;
        let desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
            NumDescriptors: 1,
            ..Default::default()
        };
        // SAFETY: first 16 bytes of the 256-byte upload buffer before GPU use;
        // the heap has one RTV, retained alongside its matching one-row texture.
        let rtv = unsafe {
            let mut mapped = std::ptr::null_mut();
            upload.Map(0, Some(&D3D12_RANGE::default()), Some(&mut mapped))?;
            mapped.cast::<[u32; 4]>().write_unaligned(variant.words());
            upload.Unmap(0, Some(&D3D12_RANGE { Begin: 0, End: 16 }));
            let heap: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&desc)?;
            device.CreateRenderTargetView(&output, None, heap.GetCPUDescriptorHandleForHeapStart());
            heap
        };
        let binding = pipeline::make(&device, &input, variant)?;
        Ok(Self {
            variant,
            graphics: Queue::new(&device, D3D12_COMMAND_LIST_TYPE_DIRECT)?,
            copy: Queue::new(&device, D3D12_COMMAND_LIST_TYPE_COPY)?,
            device,
            _adapter: adapter,
            _factory: factory,
            upload,
            input,
            output,
            readback,
            rtv,
            binding,
            calls: vec![],
        })
    }

    fn queue(&self, lane: Lane) -> Result<&Queue> {
        match lane {
            Lane::Graphics => Ok(&self.graphics),
            Lane::Copy => Ok(&self.copy),
            Lane::Compute => Err(E_INVALIDARG.into()),
        }
    }

    fn transition(&mut self, pair: &Pair, span: Span, before: Layout, after: Layout) -> Result<()> {
        if span.range != (0, 1) {
            return Err(E_INVALIDARG.into());
        }
        let object = match span.id {
            INPUT => &self.input,
            OUTPUT => &self.output,
            _ => return Err(E_INVALIDARG.into()),
        };
        let from = native(before)?;
        let to = native(after)?;
        let mut barrier = D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                Transition: ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                    pResource: ManuallyDrop::new(Some(object.clone())),
                    Subresource: 0,
                    StateBefore: from,
                    StateAfter: to,
                }),
            },
            ..Default::default()
        };
        // SAFETY: active union arm is Transition. Record exactly one barrier
        // then release its cloned ref. The original resource stays on Warp.
        unsafe {
            pair.list.ResourceBarrier(std::slice::from_ref(&barrier));
            let transition = &mut barrier.Anonymous.Transition;
            ManuallyDrop::drop(&mut transition.pResource);
        }
        self.calls
            .push(Call::Transition(pair.lane, span.id, before, after));
        Ok(())
    }

    fn draw(&mut self, list: &ID3D12GraphicsCommandList) {
        let viewport = D3D12_VIEWPORT {
            Width: self.variant.width() as f32,
            Height: 1.,
            MaxDepth: 1.,
            ..Default::default()
        };
        let rect = RECT {
            left: 0,
            top: 0,
            right: self.variant.width() as i32,
            bottom: 1,
        };
        // SAFETY: matching PSO, pixel-visible t0 SRV and one-row RTV.
        // All referenced objects remain owned through both queue completions.
        unsafe {
            list.SetPipelineState(&self.binding.native.pso);
            list.SetGraphicsRootSignature(&self.binding.native.root);
            if let Some(heap) = &self.binding.heap {
                list.SetDescriptorHeaps(&[Some(heap.clone())]);
                list.SetGraphicsRootDescriptorTable(0, heap.GetGPUDescriptorHandleForHeapStart());
            } else {
                list.SetGraphicsRootShaderResourceView(0, self.input.GetGPUVirtualAddress());
            }
            list.RSSetViewports(&[viewport]);
            list.RSSetScissorRects(&[rect]);
            list.OMSetRenderTargets(
                1,
                Some(&self.rtv.GetCPUDescriptorHandleForHeapStart()),
                false,
                None,
            );
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.DrawInstanced(3, 1, 0, 0);
        }
        self.calls.push(Call::Draw);
    }

    fn copy_out(&mut self, list: &ID3D12GraphicsCommandList) {
        let mut src = D3D12_TEXTURE_COPY_LOCATION {
            pResource: ManuallyDrop::new(Some(self.output.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: 0,
            },
        };
        let mut dst = D3D12_TEXTURE_COPY_LOCATION {
            pResource: ManuallyDrop::new(Some(self.readback.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: self.variant.format(),
                        Width: self.variant.width(),
                        Height: 1,
                        Depth: 1,
                        RowPitch: 256,
                    },
                },
            },
        };
        // SAFETY: exact texture format, aligned offset and 256-byte row in
        // the readback buffer. Balance descriptor clones after recording.
        unsafe {
            list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
            ManuallyDrop::drop(&mut src.pResource);
            ManuallyDrop::drop(&mut dst.pResource);
        }
        self.calls.push(Call::Readback);
    }

    fn wait_for(&self, point: Point) -> Result<()> {
        let fence = &self.queue(point.lane())?.fence;
        Self::wait_value(fence, point.value())
    }

    fn wait_value(fence: &ID3D12Fence, target: u64) -> Result<()> {
        let start = Instant::now();
        loop {
            // SAFETY: immutable query of this lane's live fence.
            let value = unsafe { fence.GetCompletedValue() };
            if value == u64::MAX {
                return Err(Error::new(E_FAIL, "WARP device removed"));
            }
            if value >= target {
                return Ok(());
            }
            if start.elapsed() > Duration::from_secs(15) {
                return Err(Error::new(E_FAIL, "WARP completion timeout"));
            }
            std::thread::yield_now();
        }
    }

    fn pixels(&self) -> Result<Vec<u32>> {
        let width = self.variant.width() as usize;
        let mut words = Vec::with_capacity(width);
        let mut mapped = std::ptr::null_mut();
        // SAFETY: called only after observed copy completion. Read 1-4 words
        // from the first row and finish the mapping without writing.
        unsafe {
            self.readback.Map(
                0,
                Some(&D3D12_RANGE {
                    Begin: 0,
                    End: width * 4,
                }),
                Some(&mut mapped),
            )?;
            for i in 0..width {
                words.push(mapped.cast::<u32>().add(i).read_unaligned());
            }
            self.readback.Unmap(0, Some(&D3D12_RANGE::default()));
            Ok(words)
        }
    }
}

impl Device for &mut Warp {
    type Recording = Pair;
    type Error = Error;
    fn create(&mut self, lane: Lane) -> Result<Pair> {
        let kind = self.queue(lane)?.kind;
        // SAFETY: allocator and list share device and queue type. Close the
        // initially open, empty list before its first lease reset.
        unsafe {
            let allocator: ID3D12CommandAllocator = self.device.CreateCommandAllocator(kind)?;
            let list: ID3D12GraphicsCommandList =
                self.device.CreateCommandList(0, kind, &allocator, None)?;
            list.Close()?;
            Ok(Pair {
                lane,
                allocator,
                list,
            })
        }
    }
    fn submit(&mut self, pair: &mut Pair, pass: &Compiled) -> Result<()> {
        let lane = pair.lane;
        let list = &pair.list;
        // SAFETY: executor only leases new or completed recordings on this lane.
        unsafe {
            pair.allocator.Reset()?;
            list.Reset(&pair.allocator, None)?;
        }
        for wait in &pass.boundary.waits {
            let producer = self.queue(wait.lane())?;
            // SAFETY: executor checked this exact point was already signalled.
            unsafe {
                self.queue(lane)?
                    .queue
                    .Wait(&producer.fence, wait.value())?;
            }
            self.calls.push(Call::Wait(lane, wait.lane(), wait.value()));
        }
        for &op in &pass.operations {
            match op {
                Op::Barrier(Barrier::Transition {
                    span,
                    before,
                    after,
                }) => self.transition(pair, span, before, after)?,
                Op::Access {
                    usage,
                    layout: Layout::CopyDest,
                } if usage.resource == INPUT && lane == Lane::Copy => {
                    // SAFETY: copy the initialized word between distinct buffers.
                    unsafe {
                        list.CopyBufferRegion(
                            &self.input,
                            0,
                            &self.upload,
                            0,
                            u64::from(self.variant.width()) * 4,
                        );
                    }
                    self.calls.push(Call::Upload);
                }
                Op::Access {
                    usage,
                    layout: Layout::ShaderRead,
                } if usage.resource == INPUT && lane == Lane::Graphics => {}
                Op::Access {
                    usage,
                    layout: Layout::RenderTarget,
                } if usage.resource == OUTPUT && lane == Lane::Graphics => self.draw(list),
                Op::Access {
                    usage,
                    layout: Layout::CopySource,
                } if usage.resource == OUTPUT && lane == Lane::Copy => self.copy_out(list),
                _ => return Err(E_INVALIDARG.into()),
            }
        }
        let value = pass.boundary.signal.value();
        // SAFETY: close one matching list; the executor retains its recording
        // through observed completion, including uncertain failure paths.
        unsafe {
            list.Close()?;
            self.queue(lane)?
                .queue
                .ExecuteCommandLists(&[Some(list.cast()?)]);
            self.calls.push(Call::Execute(lane));
            let q = self.queue(lane)?;
            q.queue.Signal(&q.fence, value)?;
        }
        self.calls.push(Call::Signal(lane, value));
        Ok(())
    }
}

/// Run one isolated WARP submission trace and compare both API call order and
/// the shader result to the mock. Run in a short-lived smoke-test process:
/// on uncertain GPU failure the in-flight session is quarantined until exit.
pub fn warp_smoke() -> std::result::Result<(), String> {
    run(Variant::Direct)?;
    run(Variant::Indexed)?;
    sdr()
}

fn run(variant: Variant) -> std::result::Result<(), String> {
    session(variant, |_, _| Ok(()))
}

fn session(
    variant: Variant,
    finish: impl FnOnce(&mut Warp, &[u32]) -> Result<()>,
) -> std::result::Result<(), String> {
    // WARP fixtures share a process and adapter. Never overlap device setup,
    // recording or final COM releases, even when the test runner is parallel.
    // This guard belongs to the isolated smoke harness, not a render loop.
    static SESSION: Mutex<bool> = Mutex::new(true);
    let mut healthy = SESSION.lock().map_err(|_| "WARP fixture panicked")?;
    if !*healthy {
        return Err("previous WARP session quarantined".into());
    }
    let (expected, word) = fixture::reference();
    let (mut ledger, passes) = fixture::workload(variant.width());
    let device = Warp::new(variant).map_err(|e| format!("WARP setup: {e:?}"))?;
    // Keep both owners quarantined across any uncertain submit/wait error.
    // The executor borrows the device so even its idle lists and allocators
    // must be gone before the binding heaps, resources and device can drop.
    *healthy = false;
    let mut device = ManuallyDrop::new(device);
    let mut executor = ManuallyDrop::new(Executor::new(&mut *device, &ledger));
    let points =
        fixture::replay(&mut executor, &ledger, &passes).map_err(|e| format!("submit: {e:?}"))?;
    for point in points {
        executor
            .device()
            .wait_for(point)
            .map_err(|e| format!("poll {point:?}: {e:?}"))?;
        ledger
            .observe(point)
            .map_err(|e| format!("observe: {e:?}"))?;
        executor.collect(&ledger);
    }
    if executor.pending() != 0 {
        return Err("unfinished WARP leases".into());
    }
    drop(ManuallyDrop::into_inner(executor));
    let actual = &mut *device;
    if actual.calls != expected {
        return Err(format!(
            "trace mismatch: {:?} != {expected:?}",
            actual.calls
        ));
    }
    let pixels = actual.pixels().map_err(|e| format!("map: {e:?}"))?;
    let reference = match variant {
        Variant::Sdr(s) => s.checkpoints().map(u32::from_le_bytes).to_vec(),
        _ => vec![word],
    };
    if pixels != reference {
        return Err(format!("pixel mismatch: {pixels:#x?} != {reference:#x?}"));
    }
    finish(actual, &reference).map_err(|e| format!("finish: {e:?}"))?;
    drop(ManuallyDrop::into_inner(device));
    *healthy = true;
    Ok(())
}

#[test]
fn warp_matches_mock_trace_and_pixel() {
    run(Variant::Direct).unwrap();
}

#[test]
fn indexed_table_matches_mock_with_cached_pipeline() {
    run(Variant::Indexed).unwrap();
}

fn sdr() -> std::result::Result<(), String> {
    let mut panels = Panels::default();
    for frame in 0..4 {
        if frame == 1 || frame == 3 {
            panels.f10();
        }
        if frame == 2 {
            panels.f9();
        }
        let snapshot = panels.snapshot(
            frame,
            [23, 74, 191, 255],
            [229, 3, 92, 121],
            [87, 184, 227, 198],
            [255, 241, 70, 174],
        );
        run(Variant::Sdr(snapshot)).map_err(|e| format!("SDR frame {frame}: {e}"))?;
    }
    Ok(())
}

#[test]
fn sdr_scene_ui_settings_and_performance_match_each_checkpoint() {
    sdr().unwrap();
}
