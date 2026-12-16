//! Opt-in native shader identity scopes for AMD RGP. No timestamps, waits,
//! submissions, or capture-library hooks. Unsupported drivers leave them out.
use std::ffi::{CString, c_char, c_void};
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Graphics::Direct3D12::ID3D12GraphicsCommandList;
use windows::core::Interface;

unsafe extern "C" {
    fn orbit_rgp_push(list: *mut c_void, text: *const c_char) -> i32;
    fn orbit_rgp_pop(list: *mut c_void);
}

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("AURORA_RGP_MARKERS").is_ok_and(|v| v == "1"))
}

/// Avoid native handle acquisition altogether when profiling is inactive.
pub(crate) fn begin_lazy<'a>(list: impl FnOnce() -> &'a ID3D12GraphicsCommandList, label: impl FnOnce() -> String) -> Scope<'a> {
    if !cfg!(feature = "bench") || !enabled() {
        return Scope { list: None, _thread: PhantomData };
    }
    begin(list(), label)
}

/// Keeps paired push/pop on the recording thread and inside the list lifetime.
pub(crate) struct Scope<'a> {
    list: Option<&'a ID3D12GraphicsCommandList>,
    _thread: PhantomData<Rc<()>>,
}

#[inline]
pub(crate) fn begin(list: &ID3D12GraphicsCommandList, label: impl FnOnce() -> String) -> Scope<'_> {
    let mut scope = Scope { list: None, _thread: PhantomData };
    // Normal Play compiles out the path, including the environment lookup and
    // label construction. Profiling uses the separate bench capture executable.
    if !cfg!(feature = "bench") || !enabled() { return scope; }
    // Orbit pipeline names are short ASCII stage/hash labels. Bound text even
    // if a future caller supplies a longer label; replace NUL rather than panic.
    let label = label();
    let bytes: Vec<u8> = label.bytes().take(1000).map(|b| if b == 0 { b'?' } else { b }).collect();
    let text = CString::new(bytes).expect("NUL bytes were removed");
    // SAFETY: live, open list; the driver copies the NUL-terminated text during
    // push. Scope holds the list borrow and cannot move to another thread.
    let pushed = unsafe { orbit_rgp_push(list.as_raw(), text.as_ptr()) } != 0;
    if pushed { scope.list = Some(list); }
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Ordering::Relaxed) {
        if pushed {
            tracing::info!("Orbit RGP shader markers active (AMD driver extension); capture overhead is enabled");
        } else {
            tracing::warn!("Orbit RGP shader markers unavailable on this device/driver; rendering continues without markers");
        }
    }
    scope
}

impl Drop for Scope<'_> {
    #[inline]
    fn drop(&mut self) {
        if let Some(list) = self.list {
            // SAFETY: paired successful push on this same recording thread;
            // scope drops before its borrowed command list can close/reset.
            unsafe { orbit_rgp_pop(list.as_raw()) };
        }
    }
}
