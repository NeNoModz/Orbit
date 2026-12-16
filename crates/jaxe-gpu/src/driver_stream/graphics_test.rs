//! Real WARP pixel comparison for scoped driver draw replay.
use super::*;
use super::tests::{buffer, device, list};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::s;

const FORMAT: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UNORM;
const WIDTH: u32 = 4;
const HEIGHT: u32 = 4;
const PITCH: u32 = 256;
const COLOR: [u8; 4] = [255, 0, 0, 255];

fn pipeline(device: &ID3D12Device) -> (ID3D12RootSignature, ID3D12PipelineState) {
    let source = r#"
float4 vs(uint id : SV_VertexID) : SV_Position {
    float2 corner = float2((id << 1) & 2, id & 2);
    return float4(corner * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
}
float4 ps() : SV_Target0 {
    return float4(1.0, 0.0, 0.0, 1.0);
}
"#;
    let root = crate::host::root_signature_from_params(device, &[]).unwrap();
    let vs = crate::host::compile(source, s!("vs"), s!("vs_5_1")).unwrap();
    let ps = crate::host::compile(source, s!("ps"), s!("ps_5_1")).unwrap();
    let shader = |bytes: &[u8]| D3D12_SHADER_BYTECODE {
        pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len(),
    };
    let mut blend = D3D12_BLEND_DESC::default();
    blend.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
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
    let mut formats = [DXGI_FORMAT_UNKNOWN; 8];
    formats[0] = FORMAT;
    // SAFETY: the descriptor's root signature and shader byte pointers
    // borrow storage that stays live through CreateGraphicsPipelineState.
    // The borrowed root interface is in the Windows-generated
    // ManuallyDrop field, matching the renderer's existing PSO pattern.
    let pipeline = unsafe {
        device.CreateGraphicsPipelineState(&D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(&root),
            VS: shader(&vs),
            PS: shader(&ps),
            BlendState: blend,
            SampleMask: u32::MAX,
            RasterizerState: D3D12_RASTERIZER_DESC {
                FillMode: D3D12_FILL_MODE_SOLID,
                CullMode: D3D12_CULL_MODE_NONE,
                DepthClipEnable: true.into(),
                ..Default::default()
            },
            DepthStencilState: D3D12_DEPTH_STENCIL_DESC {
                DepthWriteMask: D3D12_DEPTH_WRITE_MASK_ZERO,
                DepthFunc: D3D12_COMPARISON_FUNC_ALWAYS,
                StencilReadMask: u8::MAX,
                StencilWriteMask: u8::MAX,
                FrontFace: D3D12_DEPTH_STENCILOP_DESC {
                    StencilFailOp: D3D12_STENCIL_OP_KEEP, StencilDepthFailOp: D3D12_STENCIL_OP_KEEP,
                    StencilPassOp: D3D12_STENCIL_OP_KEEP, StencilFunc: D3D12_COMPARISON_FUNC_ALWAYS,
                },
                BackFace: D3D12_DEPTH_STENCILOP_DESC {
                    StencilFailOp: D3D12_STENCIL_OP_KEEP, StencilDepthFailOp: D3D12_STENCIL_OP_KEEP,
                    StencilPassOp: D3D12_STENCIL_OP_KEEP, StencilFunc: D3D12_COMPARISON_FUNC_ALWAYS,
                },
                ..Default::default()
            },
            PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
            NumRenderTargets: 1,
            RTVFormats: formats,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        }).unwrap()
    };
    (root, pipeline)
}

fn target(device: &ID3D12Device) -> ID3D12Resource {
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_DEFAULT, CreationNodeMask: 1, VisibleNodeMask: 1,
        ..Default::default()
    };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: WIDTH.into(), Height: HEIGHT, DepthOrArraySize: 1, MipLevels: 1,
        Format: FORMAT, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, ..Default::default()
    };
    let mut texture = None;
    // SAFETY: valid 4x4 single-sample RGBA8 render target.
    unsafe {
        device.CreateCommittedResource(
            &heap, D3D12_HEAP_FLAG_NONE, &desc,
            D3D12_RESOURCE_STATE_RENDER_TARGET, None, &mut texture,
        ).unwrap();
    }
    texture.unwrap()
}

fn render(captured: bool, indexed: bool) -> Vec<u8> {
    let device = device();
    let (root, pso) = pipeline(&device);
    let texture = target(&device);
    let readback = buffer(&device, D3D12_HEAP_TYPE_READBACK);
    let index_buffer = indexed.then(|| {
        let upload = buffer(&device, D3D12_HEAP_TYPE_UPLOAD);
        let indices = [0u16, 1, 2];
        // SAFETY: the upload buffer owns 1024 mapped bytes and the
        // three indices are copied before it is used by the recording.
        unsafe {
            let mut mapped = std::ptr::null_mut();
            upload.Map(0, None, Some(&mut mapped)).unwrap();
            std::ptr::copy_nonoverlapping(indices.as_ptr(), mapped.cast::<u16>(), indices.len());
            upload.Unmap(0, None);
        }
        upload
    });
    let (_allocator, native) = list(&device);

    // SAFETY: the test owns the texture, view heap and open list. The
    // immediate clear is deliberately another color to detect a lost draw.
    let rtv_heap: ID3D12DescriptorHeap = unsafe {
        let heap: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV, NumDescriptors: 1, ..Default::default()
        }).unwrap();
        let rtv = heap.GetCPUDescriptorHandleForHeapStart();
        device.CreateRenderTargetView(&texture, None, rtv);
        native.OMSetRenderTargets(1, Some(&rtv), false, None);
        native.RSSetViewports(&[D3D12_VIEWPORT {
            TopLeftX: 0.0, TopLeftY: 0.0, Width: WIDTH as f32, Height: HEIGHT as f32,
            MinDepth: 0.0, MaxDepth: 1.0,
        }]);
        native.RSSetScissorRects(&[RECT { left: 0, top: 0, right: WIDTH as i32, bottom: HEIGHT as i32 }]);
        native.ClearRenderTargetView(rtv, &[0.0, 1.0, 0.0, 1.0], None);
        heap
    };

    let recorder = captured.then(|| Recorder::for_test(&native));
    let handle = Handle::new(native, recorder);
    let before = background_draws();
    {
        let _scope = handle.capture_scope();
        // Exactly eight recognized calls: the final draw completes a full
        // batch, and no earlier native interface borrow remains in use.
        unsafe {
            handle.SetPipelineState(&pso);
            handle.SetGraphicsRootSignature(&root);
            if let Some(index) = &index_buffer {
                handle.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                {
                    let view = D3D12_INDEX_BUFFER_VIEW {
                        BufferLocation: index.GetGPUVirtualAddress(),
                        SizeInBytes: 6,
                        Format: DXGI_FORMAT_R16_UINT,
                    };
                    // The stack view is copied at recording time. Its
                    // scope ends before the eighth command sends the batch.
                    handle.IASetIndexBuffer(Some(&view));
                }
                for _ in 0..3 {
                    handle.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                }
                handle.DrawIndexedInstanced(3, 1, 0, 0, 0);
            } else {
                for _ in 0..5 {
                    handle.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                }
                handle.DrawInstanced(3, 1, 0, 0);
            }
        }
    }
    if captured {
        assert!(background_draws() > before, "no actual background draw batch ran");
    }

    // SAFETY: the scope has joined all driver work. The readback footprint
    // uses one 256-byte-aligned row per texture row and fits the 1024-byte
    // buffer. COM owners and the allocator remain live until the fence.
    unsafe {
        handle.ResourceBarrier(&[crate::host::transition(
            &texture, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_SOURCE,
        )]);
        let from = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(&texture),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
        };
        let to = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(&readback),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: FORMAT, Width: WIDTH, Height: HEIGHT, Depth: 1, RowPitch: PITCH,
                    },
                },
            },
        };
        handle.CopyTextureRegion(&to, 0, 0, 0, &from, None);
        handle.Close().unwrap();
        let queue: ID3D12CommandQueue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
            Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default()
        }).unwrap();
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        queue.ExecuteCommandLists(&[Some(handle.cast().unwrap())]);
        queue.Signal(&fence, 1).unwrap();
        let began = std::time::Instant::now();
        while fence.GetCompletedValue() == 0 {
            assert!(began.elapsed().as_secs() < 30, "WARP draw timed out");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(fence.GetCompletedValue(), 1, "WARP device removed");

        let mut mapped = std::ptr::null_mut();
        readback.Map(0, None, Some(&mut mapped)).unwrap();
        let row_bytes = WIDTH as usize * COLOR.len();
        let mut actual = Vec::with_capacity(row_bytes * HEIGHT as usize);
        for y in 0..HEIGHT as usize {
            actual.extend_from_slice(std::slice::from_raw_parts(
                mapped.cast::<u8>().add(y * PITCH as usize), row_bytes,
            ));
        }
        readback.Unmap(0, None);
        drop(rtv_heap);
        drop(index_buffer);
        assert_eq!(actual, COLOR.repeat((WIDTH * HEIGHT) as usize));
        actual
    }
}

#[test]
fn driver_stream_warp_draw_matches_immediate_pixels() {
    assert_eq!(render(false, false), render(true, false));
}

#[test]
fn driver_stream_warp_indexed_draw_matches_immediate_pixels() {
    assert_eq!(render(false, true), render(true, true));
}
