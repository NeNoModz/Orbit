use super::tests::{buffer, device, list};
use super::{Handle, Recorder, background_dispatches};
use crate::host;
use windows::Win32::Graphics::{Direct3D12::*, Dxgi::Common::DXGI_SAMPLE_DESC};
use windows::core::{Interface, s};

fn run_compute(captured: bool) -> u32 {
    let device = device();
    let root = host::root_signature_from_params(&device, &[
        host::root_param_constants(0, 1),
        host::root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_UAV, 0),
    ]).unwrap();
    let code = host::compile(
        r#"
        cbuffer P : register(b0) { uint value; };
        RWByteAddressBuffer result : register(u0);
        [numthreads(1, 1, 1)]
        void main() { result.Store(0, value + 5u); }
        "#,
        s!("main"),
        s!("cs_5_1"),
    ).unwrap();
    // SAFETY: the descriptor borrows the live root signature without releasing
    // it. Both the root and the bytecode outlive pipeline creation.
    let pipeline: ID3D12PipelineState = unsafe {
        device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(&root),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
            ..Default::default()
        }).unwrap()
    };
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_DEFAULT, CreationNodeMask: 1, VisibleNodeMask: 1, ..Default::default()
    };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: 1024, Height: 1,
        DepthOrArraySize: 1, MipLevels: 1, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR, Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    };
    let mut output: Option<ID3D12Resource> = None;
    // SAFETY: a committed default-heap buffer allowing UAV writes.
    unsafe {
        device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS, None, &mut output).unwrap();
    }
    let output = output.unwrap();
    let readback = buffer(&device, D3D12_HEAP_TYPE_READBACK);
    let (_allocator, native) = list(&device);
    let recorder = captured.then(|| Recorder::for_test(&native));
    let handle = Handle::new(native, recorder);
    let before = background_dispatches();
    {
        let _scope = handle.capture_scope();
        // SAFETY: the open list has one recorder. The root arguments match
        // the signature and each constants call consumes one live dword.
        unsafe {
            handle.SetPipelineState(&pipeline);
            handle.SetComputeRootSignature(&root);
            handle.SetComputeRootUnorderedAccessView(1, output.GetGPUVirtualAddress());
            let mut words = [0u32, 1, 2, 3];
            for word in &mut words {
                handle.SetComputeRoot32BitConstants(0, 1, std::ptr::from_ref(&*word).cast(), 0);
                *word = 9999;
            }
            std::hint::black_box(&words);
            // The eighth command hands off the batch after all four mutations.
            handle.Dispatch(1, 1, 1);
        }
    }
    if captured {
        assert!(background_dispatches() > before, "no worker dispatch completed");
    }
    // SAFETY: the capture scope has joined the recording work. All resources,
    // the PSO, root signature and allocator remain live through fence completion.
    unsafe {
        handle.ResourceBarrier(&[host::transition(&output, D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        handle.CopyBufferRegion(&readback, 0, &output, 0, 4);
        handle.Close().unwrap();
        let queue: ID3D12CommandQueue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
            Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default()
        }).unwrap();
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        queue.ExecuteCommandLists(&[Some(handle.cast().unwrap())]);
        queue.Signal(&fence, 1).unwrap();
        let began = std::time::Instant::now();
        while fence.GetCompletedValue() == 0 {
            assert!(began.elapsed().as_secs() < 30, "WARP compute timed out");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(fence.GetCompletedValue(), 1, "WARP device removed");
        let mut mapped = std::ptr::null_mut();
        readback.Map(0, None, Some(&mut mapped)).unwrap();
        let result = mapped.cast::<u32>().read_unaligned();
        readback.Unmap(0, None);
        result
    }
}

#[test]
fn driver_stream_warp_compute_owned_constants_match_immediate() {
    let immediate = run_compute(false);
    assert_eq!(immediate, 8);
    assert_eq!(run_compute(true), immediate);
}
