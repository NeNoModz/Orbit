//! Integer draw control and SDR composition checkpoints.

use super::Variant;
use crate::fixture;
use orbit_renderer::binding::{Descriptor, Kind, Table};
use orbit_renderer::pipeline::{PipelineCache, PipelineKey, Program};
use std::mem::ManuallyDrop;
use std::sync::Arc;
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Graphics::Direct3D::{Fxc::D3DCompile, ID3DBlob};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R32_TYPELESS;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R32_UINT, DXGI_SAMPLE_DESC};
use windows::core::{PCSTR, Result, s};

const SOURCE: &str = r#"
ByteAddressBuffer source : register(t0);
float4 vs(uint id : SV_VertexID) : SV_Position {
    return float4(id == 2 ? 3.0 : -1.0, id == 1 ? 3.0 : -1.0, 0.0, 1.0);
}
uint ps() : SV_Target0 { return source.Load(0) ^ 0xffffu; }
uint3 rgb(uint packed) {
    return uint3(packed, packed >> 8, packed >> 16) & 255u;
}
uint3 over(uint3 base, uint layer) {
    uint alpha = layer >> 24;
    return (base * (255u - alpha) + rgb(layer) * alpha + 127u) / 255u;
}
float4 compose(float4 pos : SV_Position) : SV_Target0 {
    uint checkpoint = (uint)pos.x;
    uint3 color = rgb(source.Load(0));
    if (checkpoint >= 1) color = over(color, source.Load(4));
    if (checkpoint >= 2) color = over(color, source.Load(8));
    if (checkpoint >= 3) color = over(color, source.Load(12));
    return float4(float3(color) / 255.0, 1.0);
}
"#;

fn shader(entry: PCSTR, target: PCSTR) -> Result<ID3DBlob> {
    let mut blob = None;
    // SAFETY: fixed source and static nul-terminated entry/profile strings;
    // D3DCompile consumes them synchronously and initializes the out parameter.
    unsafe {
        D3DCompile(
            SOURCE.as_ptr().cast(),
            SOURCE.len(),
            PCSTR::null(),
            None,
            None,
            entry,
            target,
            0,
            0,
            &mut blob,
            None,
        )?;
    }
    Ok(blob.expect("compiled shader"))
}

fn bytes(blob: &ID3DBlob) -> &[u8] {
    // SAFETY: these are nonempty immutable compiler/serializer outputs; the
    // returned slice borrows the blob that owns exactly this many bytes.
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
}

pub(super) struct Native {
    pub pso: ID3D12PipelineState,
    pub root: ID3D12RootSignature,
}

pub(super) struct Draw {
    pub native: Arc<Native>,
    pub heap: Option<ID3D12DescriptorHeap>,
}

const DIRECT: &[u8] = b"v1/triangle/no-cull/no-depth/r32uint/x1/root-srv";
const TABLE: &[u8] = b"v1/triangle/no-cull/no-depth/r32uint/x1/table-srv";
const SDR: &[u8] = b"v1/triangle/no-cull/no-depth/rgba8unorm/x1/table-srv";

fn translate(table: &Table, variant: Variant) -> Result<PipelineKey> {
    let vs = shader(s!("vs"), s!("vs_5_0"))?;
    let (entry, state) = match variant {
        Variant::Direct => (s!("ps"), DIRECT),
        Variant::Indexed => (s!("ps"), TABLE),
        Variant::Sdr(_) => (s!("compose"), SDR),
    };
    let ps = shader(entry, s!("ps_5_0"))?;
    Ok(PipelineKey {
        layout: table.layout().clone(),
        program: Program::Graphics {
            vertex: bytes(&vs).into(),
            pixel: bytes(&ps).into(),
        },
        state: state.into(),
    })
}

pub(super) fn make(
    device: &ID3D12Device,
    input: &ID3D12Resource,
    variant: Variant,
) -> Result<Draw> {
    let table = fixture::table(variant.width());
    if !matches!(table.descriptors(),[Descriptor::View{kind:Kind::Read,resource,backing,view}]
        if *resource==fixture::INPUT && *backing==u64::from(resource.index) && view.as_ref()==format!("raw-u32/offset=0/count={}",variant.width()).as_bytes())
    {
        return Err(E_INVALIDARG.into());
    }
    let key = translate(&table, variant)?;
    let mut cache = PipelineCache::default();
    let cold = cache.get_or_create(&key, |key| create(device, key))?;
    // Exercise the actual ready path. A miss here must not silently recompile.
    let native = cache.get_or_create(&key, |_| Err(windows::core::Error::from(E_INVALIDARG)))?;
    if !Arc::ptr_eq(&cold, &native) {
        return Err(E_INVALIDARG.into());
    }
    let heap = if !matches!(variant, Variant::Direct) {
        let desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            NumDescriptors: 1,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            NodeMask: 0,
        };
        let view = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R32_TYPELESS,
            ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Buffer: D3D12_BUFFER_SRV {
                    NumElements: variant.width(),
                    Flags: D3D12_BUFFER_SRV_FLAG_RAW,
                    ..Default::default()
                },
            },
        };
        // SAFETY: a raw SRV covering one or four words in the sole visible slot.
        // Input and heap are both retained until the draw retires.
        unsafe {
            let heap: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&desc)?;
            device.CreateShaderResourceView(
                input,
                Some(&view),
                heap.GetCPUDescriptorHandleForHeapStart(),
            );
            Some(heap)
        }
    } else {
        None
    };
    Ok(Draw { native, heap })
}

fn create(device: &ID3D12Device, key: &PipelineKey) -> Result<Native> {
    let [slot] = key.layout.slots() else {
        return Err(E_INVALIDARG.into());
    };
    let Program::Graphics { vertex, pixel } = &key.program else {
        return Err(E_INVALIDARG.into());
    };
    let range = D3D12_DESCRIPTOR_RANGE {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
        NumDescriptors: 1,
        BaseShaderRegister: slot.register,
        RegisterSpace: slot.space,
        OffsetInDescriptorsFromTableStart: 0,
    };
    let parameter = if key.state.as_ref() == TABLE || key.state.as_ref() == SDR {
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                    NumDescriptorRanges: 1,
                    pDescriptorRanges: &range,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
        }
    } else if key.state.as_ref() == DIRECT {
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_SRV,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                Descriptor: D3D12_ROOT_DESCRIPTOR {
                    ShaderRegister: slot.register,
                    RegisterSpace: slot.space,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
        }
    } else {
        return Err(E_INVALIDARG.into());
    };
    let desc = D3D12_ROOT_SIGNATURE_DESC {
        NumParameters: 1,
        pParameters: &parameter,
        ..Default::default()
    };
    let mut blob = None;
    // SAFETY: the sole root parameter and the output storage live through serialization.
    let root: ID3D12RootSignature = unsafe {
        D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
        device.CreateRootSignature(0, bytes(&blob.expect("serialized signature")))?
    };
    let code = |blob: &[u8]| D3D12_SHADER_BYTECODE {
        pShaderBytecode: blob.as_ptr().cast(),
        BytecodeLength: blob.len(),
    };
    let blend = D3D12_RENDER_TARGET_BLEND_DESC {
        SrcBlend: D3D12_BLEND_ONE,
        DestBlend: D3D12_BLEND_ZERO,
        BlendOp: D3D12_BLEND_OP_ADD,
        SrcBlendAlpha: D3D12_BLEND_ONE,
        DestBlendAlpha: D3D12_BLEND_ZERO,
        BlendOpAlpha: D3D12_BLEND_OP_ADD,
        LogicOp: D3D12_LOGIC_OP_NOOP,
        RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
        ..Default::default()
    };
    let stencil = D3D12_DEPTH_STENCILOP_DESC {
        StencilFailOp: D3D12_STENCIL_OP_KEEP,
        StencilDepthFailOp: D3D12_STENCIL_OP_KEEP,
        StencilPassOp: D3D12_STENCIL_OP_KEEP,
        StencilFunc: D3D12_COMPARISON_FUNC_ALWAYS,
    };
    let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
        pRootSignature: ManuallyDrop::new(Some(root.clone())),
        VS: code(vertex),
        PS: code(pixel),
        BlendState: D3D12_BLEND_DESC {
            RenderTarget: [blend; 8],
            ..Default::default()
        },
        SampleMask: u32::MAX,
        RasterizerState: D3D12_RASTERIZER_DESC {
            FillMode: D3D12_FILL_MODE_SOLID,
            CullMode: D3D12_CULL_MODE_NONE,
            DepthClipEnable: true.into(),
            ..Default::default()
        },
        DepthStencilState: D3D12_DEPTH_STENCIL_DESC {
            DepthFunc: D3D12_COMPARISON_FUNC_ALWAYS,
            FrontFace: stencil,
            BackFace: stencil,
            ..Default::default()
        },
        PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
        NumRenderTargets: 1,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        ..Default::default()
    };
    desc.RTVFormats[0] = if key.state.as_ref() == SDR {
        windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM
    } else {
        DXGI_FORMAT_R32_UINT
    };
    // SAFETY: both shader blobs and the signature outlive synchronous PSO
    // creation. Release the descriptor's cloned COM ref once, even on failure.
    let pipeline = unsafe {
        let result = device.CreateGraphicsPipelineState(&desc);
        ManuallyDrop::drop(&mut desc.pRootSignature);
        result?
    };
    Ok(Native {
        root,
        pso: pipeline,
    })
}
