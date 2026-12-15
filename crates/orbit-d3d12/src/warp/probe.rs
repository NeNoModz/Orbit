//! A test-only, single-show flip chain. No event loop or gameplay integration.

use super::*;
use windows::Win32::Foundation::{DXGI_STATUS_OCCLUDED, HWND, S_OK};
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, w};

struct Hidden(HWND);

impl Drop for Hidden {
    fn drop(&mut self) {
        // SAFETY: owned top-level window, destroyed on its creating thread.
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

struct Show {
    pair: Pair,
    fence: ID3D12Fence,
    chain: IDXGISwapChain3,
    _window: Hidden,
}

fn supports_tearing(factory: &IDXGIFactory4) -> bool {
    let Ok(factory) = factory.cast::<IDXGIFactory5>() else {
        return false;
    };
    let mut yes = BOOL::default();
    // SAFETY: DXGI expects a writable BOOL with its exact size.
    unsafe {
        factory
            .CheckFeatureSupport(
                DXGI_FEATURE_PRESENT_ALLOW_TEARING,
                std::ptr::from_mut(&mut yes).cast(),
                std::mem::size_of::<BOOL>() as u32,
            )
            .is_ok()
            && yes.as_bool()
    }
}

fn present(mut gpu: &mut Warp, reference: &[u32], allow: bool) -> Result<()> {
    let plan = orbit_renderer::presentation::WindowFlip::plan(
        [4, 1],
        supports_tearing(&gpu._factory),
        !allow,
    )
    .ok_or_else(|| Error::from(E_INVALIDARG))?;
    let tearing = plan.tearing;
    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: 4,
        Height: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: plan.buffers,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
        AlphaMode: DXGI_ALPHA_MODE_IGNORE,
        Flags: if tearing {
            DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING.0 as u32
        } else {
            0
        },
        ..Default::default()
    };
    // SAFETY: a system class with no user callback and no WS_VISIBLE. The
    // factory, direct queue and HWND stay live throughout this windowed show.
    let (window, chain, fence, back) = unsafe {
        let window = Hidden(CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("Orbit SDR probe"),
            WS_POPUP,
            0,
            0,
            64,
            64,
            None,
            None,
            None,
            None,
        )?);
        let chain: IDXGISwapChain3 = gpu
            ._factory
            .CreateSwapChainForHwnd(&gpu.graphics.queue, window.0, &desc, None, None)?
            .cast()?;
        gpu._factory
            .MakeWindowAssociation(window.0, DXGI_MWA_NO_ALT_ENTER)?;
        let fence: ID3D12Fence = gpu.device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?;
        let back: ID3D12Resource = chain.GetBuffer(chain.GetCurrentBackBufferIndex())?;
        (window, chain, fence, back)
    };
    // Prior offscreen lists and both queue fences are finished. Reuse only
    // this private RTV slot and restore its original resource before teardown.
    // A stale offscreen copy must never satisfy this second assertion.
    gpu.readback = resource(
        &gpu.device,
        D3D12_HEAP_TYPE_READBACK,
        D3D12_RESOURCE_STATE_COPY_DEST,
        None,
    )?;
    let pair = gpu.create(Lane::Graphics)?;
    let show = ManuallyDrop::new(Show {
        pair,
        fence,
        chain,
        _window: window,
    });
    let pair = &show.pair;
    let original = std::mem::replace(&mut gpu.output, back);
    // SAFETY: matching 4x1 target and idle descriptor, fresh graphics pair.
    unsafe {
        gpu.device.CreateRenderTargetView(
            &gpu.output,
            None,
            gpu.rtv.GetCPUDescriptorHandleForHeapStart(),
        );
        pair.allocator.Reset()?;
        pair.list.Reset(&pair.allocator, None)?;
    }
    let input = Span {
        id: INPUT,
        range: (0, 1),
    };
    let output = Span {
        id: OUTPUT,
        range: (0, 1),
    };
    gpu.transition(pair, input, Layout::Common, Layout::ShaderRead)?;
    gpu.transition(pair, output, Layout::Common, Layout::RenderTarget)?;
    gpu.draw(&pair.list);
    gpu.transition(pair, input, Layout::ShaderRead, Layout::Common)?;
    gpu.transition(pair, output, Layout::RenderTarget, Layout::CopySource)?;
    gpu.copy_out(&pair.list);
    // PRESENT and COMMON are both zero. No copy queue touches the back buffer.
    gpu.transition(pair, output, Layout::CopySource, Layout::Common)?;
    // SAFETY: close once before queue execution; list retains its allocator.
    unsafe {
        pair.list.Close()?;
    }
    let list: ID3D12CommandList = pair.list.cast()?;
    let queue = &gpu.graphics.queue;
    // SAFETY: both session and show owners are quarantined on uncertain
    // completion. The dedicated fence is signalled by this graphics queue only.
    unsafe {
        queue.ExecuteCommandLists(&[Some(list)]);
        queue.Signal(&show.fence, 1)?;
    }
    Warp::wait_value(&show.fence, 1)?;
    if gpu.pixels()? != reference {
        return Err(Error::new(E_FAIL, "back-buffer checkpoint mismatch"));
    }
    let flags = if tearing {
        DXGI_PRESENT_ALLOW_TEARING
    } else {
        DXGI_PRESENT::default()
    };
    // SAFETY: same chain and direct queue; only interval zero when tearing.
    // Signal after Present to drain the queue, not as a scanout observation.
    let status = unsafe {
        let result = show.chain.Present(0, flags);
        queue.Signal(&show.fence, 2)?;
        result
    };
    Warp::wait_value(&show.fence, 2)?;
    let Show {
        pair,
        fence,
        chain,
        _window,
    } = ManuallyDrop::into_inner(show);
    drop(pair);
    drop(fence);
    gpu.output = original;
    drop(chain);
    drop(_window);
    eprintln!("SDR back-buffer bytes matched; tearing={tearing}, Present={status:?}");
    match status {
        S_OK | DXGI_STATUS_OCCLUDED => Ok(()),
        _ => Err(Error::new(
            E_FAIL,
            format!("unexpected DXGI status {status:?}"),
        )),
    }
}

#[test]
fn hidden_flip_sdr() {
    let mut panels = Panels::default();
    panels.f10();
    panels.f9();
    let scene = panels.snapshot(
        1,
        [5, 20, 110, 255],
        [10, 100, 50, 64],
        [50, 20, 180, 100],
        [230, 200, 150, 50],
    );
    for allow in [false, true] {
        session(Variant::Sdr(scene), |gpu, expected| {
            present(gpu, expected, allow)
        })
        .unwrap();
    }
}
