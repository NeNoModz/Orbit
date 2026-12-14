//! Exercise the real SDR pipelines on a software D3D12 device. Compare the
//! original back-buffer copy with the two-target pass, including a later HUD.
use super::*;
use crate::host::transition;
use crate::xefg::HUDLESS_REST;
use windows::Win32::Graphics::{Direct3D::D3D_FEATURE_LEVEL_12_0, Dxgi::*};
use windows::core::Interface;

#[test]
fn aurora_pair_only_on_requested_proxy_and_rgba8() {
    for requested in [false, true] {
        for proxy in [false, true] {
            assert_eq!(eligible(requested, proxy, PAIR_FORMAT), requested && proxy);
            for f in [
                DXGI_FORMAT_R10G10B10A2_UNORM,
                DXGI_FORMAT_R16G16B16A16_FLOAT,
                DXGI_FORMAT_B8G8R8A8_UNORM,
                DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
            ] {
                assert!(!eligible(requested, proxy, f));
            }
        }
    }
}

fn target(device: &ID3D12Device, [w, h]: [u32; 2], state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_DEFAULT,
        ..Default::default()
    };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: w.into(),
        Height: h,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: PAIR_FORMAT,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
        ..Default::default()
    };
    let mut result: Option<ID3D12Resource> = None;
    // SAFETY: a single-mip, single-sample RGBA8 texture and default heap.
    unsafe {
        device
            .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut result)
            .unwrap()
    };
    result.unwrap()
}

fn pixels((buffer, footprint): &(ID3D12Resource, D3D12_PLACED_SUBRESOURCE_FOOTPRINT)) -> Vec<u8> {
    let f = footprint.Footprint;
    let mut data = std::ptr::null_mut();
    let width = f.Width as usize * 4;
    let mut result = Vec::with_capacity(width * f.Height as usize);
    // SAFETY: called only after the queue fence has retired. Copy just the
    // defined RGBA bytes, excluding row padding and any trailing alignment.
    unsafe {
        buffer.Map(0, None, Some(&mut data)).unwrap();
        for y in 0..f.Height as usize {
            let offset = footprint.Offset as usize + y * f.RowPitch as usize;
            result.extend_from_slice(std::slice::from_raw_parts(
                data.cast::<u8>().add(offset),
                width,
            ));
        }
        buffer.Unmap(0, None);
    }
    result
}

fn compare(
    device: &ID3D12Device,
    pass: &Pass,
    pair: &ID3D12PipelineState,
    size: [u32; 2],
    window: [u32; 2],
    ev: f32,
) {
    let plain = pass.pipeline(device, PAIR_FORMAT, false).unwrap();
    let blend = pass.pipeline(device, PAIR_FORMAT, true).unwrap();
    let rt = D3D12_RESOURCE_STATE_RENDER_TARGET;
    let src = D3D12_RESOURCE_STATE_COPY_SOURCE;
    let dst = D3D12_RESOURCE_STATE_COPY_DEST;
    let image = target(device, [19, 13], rt);
    let old = target(device, size, rt);
    let new = target(device, size, rt);
    let copied = target(device, size, dst);
    let paired = target(device, size, HUDLESS_REST);
    let fitted = aspect_viewport_for(size, window);
    let mut constants = [0u32; 8];
    constants[0] = ev.exp2().to_bits();
    let base = (&image, PAIR_FORMAT);
    // SAFETY: these test-owned resources and their views stay alive through
    // execution. Each copy source is transitioned before readback. The
    // software device is isolated from the runtime and any live swap chain.
    unsafe {
        let queue: ID3D12CommandQueue = device
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                ..Default::default()
            })
            .unwrap();
        let allocator: ID3D12CommandAllocator = device
            .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
            .unwrap();
        let list: ID3D12GraphicsCommandList = device
            .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
            .unwrap();
        let heap: ID3D12DescriptorHeap = device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                NumDescriptors: 4,
                ..Default::default()
            })
            .unwrap();
        let start = heap.GetCPUDescriptorHandleForHeapStart().ptr;
        let stride =
            device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV) as usize;
        let rtv = |i: usize, texture: &ID3D12Resource| {
            let at = D3D12_CPU_DESCRIPTOR_HANDLE {
                ptr: start + i * stride,
            };
            device.CreateRenderTargetView(texture, None, at);
            at
        };
        let (input, a, b, c) = (rtv(0, &image), rtv(1, &old), rtv(2, &new), rtv(3, &paired));
        // Non-uniform color and alpha force interpolation and expose any
        // missing channel or accidental additive blending on the second RTV.
        list.ClearRenderTargetView(input, &[0.12, 0.03, 0.02, 0.25], None);
        list.ClearRenderTargetView(
            input,
            &[0.88, 0.43, 0.11, 0.94],
            Some(&[RECT {
                left: 2,
                top: 1,
                right: 11,
                bottom: 7,
            }]),
        );
        list.ClearRenderTargetView(
            input,
            &[0.04, 0.21, 0.46, 0.54],
            Some(&[RECT {
                left: 5,
                top: 5,
                right: 18,
                bottom: 12,
            }]),
        );
        list.ResourceBarrier(&[transition(
            &image,
            rt,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        )]);
        issue(
            device,
            &list,
            pass,
            &plain,
            &[a],
            size,
            base,
            None,
            fitted,
            true,
            constants,
        );
        list.ResourceBarrier(&[transition(&old, rt, src)]);
        list.CopyResource(&copied, &old);
        list.ResourceBarrier(&[transition(&old, src, rt), transition(&copied, dst, src)]);
        issue_pair(
            device,
            &list,
            pass,
            pair,
            &[b, c],
            &paired,
            size,
            base,
            fitted,
            constants,
        );
        // Reuse the pattern as a semi-transparent HUD. Neither HUD-less
        // image may receive these writes.
        constants[0] = 1f32.to_bits();
        for view in [a, b] {
            issue(
                device,
                &list,
                pass,
                &blend,
                &[view],
                size,
                base,
                None,
                fitted,
                false,
                constants,
            );
        }
        list.OMSetRenderTargets(0, None, false, None);
        list.ResourceBarrier(&[
            transition(&old, rt, src),
            transition(&new, rt, src),
            transition(&paired, HUDLESS_REST, src),
        ]);
        let captures = [&old, &new, &copied, &paired]
            .map(|t| crate::capture::read_back(device, &list, t).unwrap());
        list.Close().unwrap();
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        queue.ExecuteCommandLists(&[Some(list.cast().unwrap())]);
        queue.Signal(&fence, 1).unwrap();
        let start = std::time::Instant::now();
        while fence.GetCompletedValue() == 0 {
            assert!(start.elapsed().as_secs() < 30, "WARP queue timed out");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(fence.GetCompletedValue(), 1, "WARP device removed");
        let before = pixels(&captures[2]);
        assert!(
            before == pixels(&captures[3]),
            "HUD-less RGBA mismatch at {size:?}, {window:?}, EV {ev}"
        );
        if fitted.is_some() {
            assert_eq!(&before[..4], &[0, 0, 0, 255]);
        }
        let shown = pixels(&captures[0]);
        assert!(shown != before, "HUD fixture did not change the display");
        assert!(
            shown == pixels(&captures[1]),
            "display RGBA mismatch at {size:?}, {window:?}, EV {ev}"
        );
    }
}

#[test]
fn aurora_pair_warp_matches_original_copy_and_separate_hud() {
    // SAFETY: create an isolated software adapter and device for this test.
    let device = unsafe {
        let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).unwrap();
        let adapter: IDXGIAdapter = factory.EnumWarpAdapter().unwrap();
        let mut device: Option<ID3D12Device> = None;
        D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_12_0, &mut device).unwrap();
        device.unwrap()
    };
    let pass = Pass::new(&device).unwrap();
    let pair = pass.make(&device, PAIR_FORMAT, false, true).unwrap();
    for (size, window, ev) in [
        ([19, 13], [19, 13], 0.0),
        ([67, 31], [67, 31], -0.75),
        ([256, 144], [1920, 1200], 0.25),
        ([256, 144], [3440, 1440], 0.0),
        ([3840, 2160], [3840, 2160], 0.25),
    ] {
        compare(&device, &pass, &pair, size, window, ev);
    }
}
