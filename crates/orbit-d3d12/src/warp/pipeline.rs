//! Single pixel integer draw. The shader must read the uploaded GPU buffer;
//! clearing the target to the input word would not satisfy the readback.

use std::mem::ManuallyDrop;
use windows::Win32::Graphics::Direct3D::{Fxc::D3DCompile, ID3DBlob};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R32_UINT, DXGI_SAMPLE_DESC};
use windows::core::{PCSTR, Result, s};

const SOURCE: &str = r#"
ByteAddressBuffer source : register(t0);
float4 vs(uint id : SV_VertexID) : SV_Position {
    return float4(id == 2 ? 3.0 : -1.0, id == 1 ? 3.0 : -1.0, 0.0, 1.0);
}
uint ps() : SV_Target0 { return source.Load(0) ^ 0xffffu; }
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

pub(super) fn make(device: &ID3D12Device) -> Result<(ID3D12RootSignature, ID3D12PipelineState)> {
    let parameter = D3D12_ROOT_PARAMETER {
        ParameterType: D3D12_ROOT_PARAMETER_TYPE_SRV,
        Anonymous: D3D12_ROOT_PARAMETER_0 {
            Descriptor: D3D12_ROOT_DESCRIPTOR::default(),
        },
        ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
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
    let vs = shader(s!("vs"), s!("vs_5_0"))?;
    let ps = shader(s!("ps"), s!("ps_5_0"))?;
    let code = |blob: &ID3DBlob| D3D12_SHADER_BYTECODE {
        pShaderBytecode: bytes(blob).as_ptr().cast(),
        BytecodeLength: bytes(blob).len(),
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
        VS: code(&vs),
        PS: code(&ps),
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
    desc.RTVFormats[0] = DXGI_FORMAT_R32_UINT;
    // SAFETY: both shader blobs and the signature outlive synchronous PSO
    // creation. Release the descriptor's cloned COM ref once, even on failure.
    let pipeline = unsafe {
        let result = device.CreateGraphicsPipelineState(&desc);
        ManuallyDrop::drop(&mut desc.pRootSignature);
        result?
    };
    Ok((root, pipeline))
}
