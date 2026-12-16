use super::*;
use windows::Win32::Graphics::{Direct3D::D3D_FEATURE_LEVEL_12_0, Dxgi::*, Dxgi::Common::*};

pub(super) fn device() -> ID3D12Device {
    // SAFETY: an isolated software device for disposable tests.
    unsafe {
        let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).unwrap();
        let adapter: IDXGIAdapter = factory.EnumWarpAdapter().unwrap();
        let mut device = None;
        D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_12_0, &mut device).unwrap();
        device.unwrap()
    }
}
pub(super) fn buffer(device: &ID3D12Device, kind: D3D12_HEAP_TYPE) -> ID3D12Resource {
    let heap = D3D12_HEAP_PROPERTIES { Type: kind, CreationNodeMask: 1, VisibleNodeMask: 1, ..Default::default() };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: 1024, Height: 1,
        DepthOrArraySize: 1, MipLevels: 1, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR, ..Default::default()
    };
    let state = if kind == D3D12_HEAP_TYPE_UPLOAD { D3D12_RESOURCE_STATE_GENERIC_READ } else { D3D12_RESOURCE_STATE_COPY_DEST };
    let mut resource = None;
    // SAFETY: valid buffer and heap description.
    unsafe { device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut resource).unwrap(); }
    resource.unwrap()
}
pub(super) fn list(device: &ID3D12Device) -> (ID3D12CommandAllocator, ID3D12GraphicsCommandList) {
    // SAFETY: valid isolated direct allocator and open list.
    unsafe {
        let allocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
        let list = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).unwrap();
        (allocator, list)
    }
}
fn run_copy(captured: bool, escape: bool) -> Vec<u8> {
    let device = device();
    let upload = buffer(&device, D3D12_HEAP_TYPE_UPLOAD);
    let readback = buffer(&device, D3D12_HEAP_TYPE_READBACK);
    let source: Vec<u8> = (0..1024).map(|n| ((n * 37 + 19) % 251) as u8).collect();
    // SAFETY: upload map has 1024 writable bytes, then is unmapped before GPU execution.
    unsafe {
        let mut mapped = std::ptr::null_mut();
        upload.Map(0, None, Some(&mut mapped)).unwrap();
        std::ptr::copy_nonoverlapping(source.as_ptr(), mapped.cast(), source.len());
        upload.Unmap(0, None);
    }
    let (_allocator, native) = list(&device);
    let recorder = captured.then(|| Recorder::for_test(&native));
    let handle = Handle::new(native, recorder.clone());
    let before = background_batches();
    {
        let _scope = handle.capture_scope();
        for n in 0..16u64 {
            // SAFETY: all copies lie within the 1024-byte buffers.
            unsafe { handle.CopyBufferRegion(&readback, n * 32, &upload, n * 32, 32); }
        }
        if escape {
            // A typed native escape must join work and disable further capture.
            let nested = handle.capture_scope();
            let _: &ID3D12GraphicsCommandList = &handle;
            assert!(!recorder.as_ref().unwrap().inner.lock().unwrap().capturing);
            drop(nested);
            let nested_again = handle.capture_scope();
            assert!(!recorder.as_ref().unwrap().inner.lock().unwrap().capturing);
            drop(nested_again);
        }
        for n in 16..32u64 {
            unsafe { handle.CopyBufferRegion(&readback, n * 32, &upload, n * 32, 32); }
        }
    }
    if captured { assert!(background_batches() > before, "no actual background batch ran"); }
    // SAFETY: scoped work is done before native close/execution. Resource owners
    // and allocator remain live through the fence, matching HostList retention.
    unsafe {
        handle.Close().unwrap();
        let queue: ID3D12CommandQueue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
            Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default()
        }).unwrap();
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        queue.ExecuteCommandLists(&[Some(handle.cast().unwrap())]);
        queue.Signal(&fence, 1).unwrap();
        let began = std::time::Instant::now();
        while fence.GetCompletedValue() == 0 {
            assert!(began.elapsed().as_secs() < 30, "WARP copy timed out");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(fence.GetCompletedValue(), 1, "WARP device removed");
        let mut mapped = std::ptr::null_mut();
        readback.Map(0, None, Some(&mut mapped)).unwrap();
        let result = std::slice::from_raw_parts(mapped.cast::<u8>(), 1024).to_vec();
        readback.Unmap(0, None);
        assert_eq!(result, source);
        result
    }
}
#[test]
fn driver_stream_warp_background_copy_matches_immediate_bytes() {
    assert_eq!(run_copy(false, false), run_copy(true, false));
}
#[test]
fn driver_stream_warp_native_escape_preserves_order_and_output() {
    assert_eq!(run_copy(false, false), run_copy(true, true));
}
#[test]
fn driver_stream_warp_root_constants_snapshot_at_recording_call() {
    let device = device();
    let (_allocator, native) = list(&device);
    let recorder = Recorder::for_test(&native);
    let handle = Handle::new(native, Some(recorder.clone()));
    let _scope = handle.capture_scope();
    let mut constants = [11u32, 22, 33, 44];
    // The production capture must own these dwords immediately. Inspect and
    // discard the packet without executing a root bind lacking a root signature.
    unsafe { handle.SetComputeRoot32BitConstants(0, 4, constants.as_ptr().cast(), 0); }
    constants.fill(99);
    let mut inner = recorder.inner.lock().unwrap();
    match &inner.commands[0] {
        Command::Constants(true, 0, copied, 0) => assert_eq!(copied, &[11, 22, 33, 44]),
        _ => panic!("wrong packet"),
    }
    inner.commands.clear();
}

#[test]
fn driver_stream_warp_alias_escape_shares_scope_barrier() {
    let device = device();
    let upload = buffer(&device, D3D12_HEAP_TYPE_UPLOAD);
    let readback = buffer(&device, D3D12_HEAP_TYPE_READBACK);
    let (_allocator, native) = list(&device);
    let recorder = Recorder::for_test(&native);
    let base = Handle::new(native.clone(), Some(recorder.clone()));
    let alias = Handle::new(native, Some(recorder.clone()));
    // Inspect the shared recording state only. This list is never submitted.
    let check = |depth, capturing, queued| {
        let inner = recorder.inner.lock().unwrap();
        assert_eq!((inner.depth, inner.capturing, inner.commands.len()), (depth, capturing, queued));
        assert!(inner.flight.is_none());
    };
    {
        let _outer = base.capture_scope();
        // SAFETY: the two handles record serially on the same open list.
        // All four copies use live buffers and distinct in-bounds destinations.
        unsafe { base.CopyBufferRegion(&readback, 0, &upload, 0, 4); }
        check(1, true, 1);
        let _: &ID3D12GraphicsCommandList = &alias;
        check(1, false, 0);
        {
            let _nested = alias.capture_scope();
            check(2, false, 0);
            unsafe { base.CopyBufferRegion(&readback, 4, &upload, 4, 4); }
            check(2, false, 0);
        }
        unsafe { alias.CopyBufferRegion(&readback, 8, &upload, 8, 4); }
        check(1, false, 0);
    }
    check(0, false, 0);
    {
        let _fresh = alias.capture_scope();
        unsafe { base.CopyBufferRegion(&readback, 12, &upload, 12, 4); }
        check(1, true, 1);
    }
    check(0, false, 0);
    // SAFETY: the final scope has drained the list and all owners remain live.
    unsafe { base.Close().unwrap(); }
}
