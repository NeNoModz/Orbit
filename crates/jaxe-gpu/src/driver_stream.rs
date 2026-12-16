//! Experimental scoped replay of already-bound D3D12 recording commands.
//! All title resource observation and lifetime tracking stays synchronous.
//! A native-interface borrow is a conservative escape: drain completed work
//! and stop capturing for the remainder of this outer scope.
#![allow(non_snake_case)]

use std::marker::PhantomData;
use std::ops::Deref;
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::sync::atomic::{AtomicU64, Ordering};

use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY;
use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

const BATCH: usize = 8;
const QUEUE: usize = 64;
static BACKGROUND_BATCHES: AtomicU64 = AtomicU64::new(0);
static BACKGROUND_DRAWS: AtomicU64 = AtomicU64::new(0);
static BACKGROUND_DISPATCHES: AtomicU64 = AtomicU64::new(0);
static ENABLED: OnceLock<bool> = OnceLock::new();

/// Completed, successfully replayed worker batches (not inline fallback).
pub(crate) fn background_batches() -> u64 {
    BACKGROUND_BATCHES.load(Ordering::Acquire)
}

pub(crate) fn background_draws() -> u64 { BACKGROUND_DRAWS.load(Ordering::Acquire) }
pub(crate) fn background_dispatches() -> u64 { BACKGROUND_DISPATCHES.load(Ordering::Acquire) }

enum Command {
    Dispatch(u32, u32, u32),
    Draw(u32, u32, u32, u32),
    DrawIndexed(u32, u32, u32, i32, u32),
    CopyBuffer(ID3D12Resource, u64, ID3D12Resource, u64, u64),
    Pipeline(ID3D12PipelineState),
    Root(bool, ID3D12RootSignature),
    Heaps(Vec<Option<ID3D12DescriptorHeap>>),
    Constant(bool, u32, u32, u32),
    Constants(bool, u32, Vec<u32>, u32),
    Cbv(bool, u32, u64),
    Srv(bool, u32, u64),
    Uav(bool, u32, u64),
    Table(bool, u32, D3D12_GPU_DESCRIPTOR_HANDLE),
    Topology(D3D_PRIMITIVE_TOPOLOGY),
    Vertices(u32, Option<Vec<D3D12_VERTEX_BUFFER_VIEW>>),
    Index(Option<D3D12_INDEX_BUFFER_VIEW>),
    Mesh(ID3D12GraphicsCommandList7, u32, u32, u32),
    DepthBounds(ID3D12GraphicsCommandList7, f32, f32),
    DepthBias(ID3D12GraphicsCommandList9, f32, f32, f32),
}

impl Command {
    // SAFETY: the caller owns an open recording exclusively. Values and
    // COM references are owned; shader-visible resources retain their
    // ordinary HostList lifetime on the title recording path.
    unsafe fn run(self, list: &ID3D12GraphicsCommandList) {
        unsafe {
            match self {
                Self::Dispatch(x, y, z) => list.Dispatch(x, y, z),
                Self::Draw(a, b, c, d) => list.DrawInstanced(a, b, c, d),
                Self::DrawIndexed(a, b, c, d, e) => list.DrawIndexedInstanced(a, b, c, d, e),
                Self::CopyBuffer(to, at, from, offset, bytes) => list.CopyBufferRegion(&to, at, &from, offset, bytes),
                Self::Pipeline(p) => list.SetPipelineState(&p),
                Self::Root(true, r) => list.SetComputeRootSignature(&r),
                Self::Root(false, r) => list.SetGraphicsRootSignature(&r),
                Self::Heaps(h) => list.SetDescriptorHeaps(&h),
                Self::Constant(true, p, v, o) => list.SetComputeRoot32BitConstant(p, v, o),
                Self::Constant(false, p, v, o) => list.SetGraphicsRoot32BitConstant(p, v, o),
                Self::Constants(true, p, v, o) =>
                    list.SetComputeRoot32BitConstants(p, v.len() as u32, v.as_ptr().cast(), o),
                Self::Constants(false, p, v, o) =>
                    list.SetGraphicsRoot32BitConstants(p, v.len() as u32, v.as_ptr().cast(), o),
                Self::Cbv(true, p, a) => list.SetComputeRootConstantBufferView(p, a),
                Self::Cbv(false, p, a) => list.SetGraphicsRootConstantBufferView(p, a),
                Self::Srv(true, p, a) => list.SetComputeRootShaderResourceView(p, a),
                Self::Srv(false, p, a) => list.SetGraphicsRootShaderResourceView(p, a),
                Self::Uav(true, p, a) => list.SetComputeRootUnorderedAccessView(p, a),
                Self::Uav(false, p, a) => list.SetGraphicsRootUnorderedAccessView(p, a),
                Self::Table(true, p, a) => list.SetComputeRootDescriptorTable(p, a),
                Self::Table(false, p, a) => list.SetGraphicsRootDescriptorTable(p, a),
                Self::Topology(t) => list.IASetPrimitiveTopology(t),
                Self::Vertices(start, views) => list.IASetVertexBuffers(start, views.as_deref()),
                Self::Index(view) => list.IASetIndexBuffer(view.as_ref().map(std::ptr::from_ref)),
                Self::Mesh(l, x, y, z) => l.DispatchMesh(x, y, z),
                Self::DepthBounds(l, a, b) => l.OMSetDepthBounds(a, b),
                Self::DepthBias(l, a, b, c) => l.RSSetDepthBias(a, b, c),
            }
        }
    }
}

struct Job {
    native: ID3D12GraphicsCommandList,
    commands: Vec<Command>,
    done: mpsc::Sender<bool>,
}

impl Job {
    fn run(self, background: bool) {
        let Self { native, commands, done } = self;
        let draws = commands.iter().filter(|c| matches!(c, Command::Draw(..) | Command::DrawIndexed(..) | Command::Mesh(..))).count() as u64;
        let dispatches = commands.iter().filter(|c| matches!(c, Command::Dispatch(..))).count() as u64;
        // The worker owns all command references until replay ends. Drop
        // them and the native clone before notifying the recorder.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            for command in commands {
                // SAFETY: serialized by Recorder; no title API can borrow
                // the native recording until this batch has completed.
                unsafe { command.run(&native) };
            }
        }));
        let ok = result.is_ok();
        if ok && background {
            BACKGROUND_BATCHES.fetch_add(1, Ordering::Release);
            BACKGROUND_DRAWS.fetch_add(draws, Ordering::Release);
            BACKGROUND_DISPATCHES.fetch_add(dispatches, Ordering::Release);
        }
        let _ = done.send(ok);
    }
}

fn worker() -> Option<&'static mpsc::SyncSender<Job>> {
    static WORKER: OnceLock<Option<mpsc::SyncSender<Job>>> = OnceLock::new();
    WORKER.get_or_init(|| {
        let (send, receive) = mpsc::sync_channel::<Job>(QUEUE);
        match std::thread::Builder::new().name("orbit-driver".to_owned()).spawn(move || {
            while let Ok(job) = receive.recv() {
                job.run(true);
            }
        }) {
            Ok(_) => Some(send),
            Err(error) => {
                tracing::warn!(%error, "deferred driver recording worker unavailable; replaying inline");
                None
            }
        }
    }).as_ref()
}

struct Inner {
    depth: usize,
    capturing: bool,
    commands: Vec<Command>,
    flight: Option<mpsc::Receiver<bool>>,
}

impl Inner {
    fn wait(&mut self) {
        if let Some(done) = self.flight.take() {
            assert!(matches!(done.recv(), Ok(true)), "deferred driver recording failed");
        }
    }

    fn send(&mut self, native: &ID3D12GraphicsCommandList) {
        self.wait();
        let (done, receive) = mpsc::channel();
        let job = Job { native: native.clone(), commands: std::mem::take(&mut self.commands), done };
        if let Some(worker) = worker() {
            match worker.try_send(job) {
                Ok(()) => {},
                Err(mpsc::TrySendError::Full(job) | mpsc::TrySendError::Disconnected(job)) => job.run(false),
            }
        } else {
            job.run(false);
        }
        self.flight = Some(receive);
    }

    fn drain(&mut self, native: &ID3D12GraphicsCommandList) {
        self.wait();
        for command in self.commands.drain(..) {
            // SAFETY: no pending worker and the caller owns the recording.
            unsafe { command.run(native) }
        }
    }
}

pub(crate) struct Recorder {
    native: ID3D12GraphicsCommandList,
    inner: Mutex<Inner>,
}

impl Recorder {
    pub(crate) fn for_list(native: &ID3D12GraphicsCommandList) -> Option<Arc<Self>> {
        if !*ENABLED.get_or_init(|| {
            let on = std::env::var_os("JAXE_DEFER_DRIVER").is_some_and(|v| v == "1");
            if on {
                tracing::info!("deferred driver recording enabled: scoped D3D12 calls, bounded worker; native escapes drain");
            }
            on
        }) {
            return None;
        }
        Some(Self::make(native))
    }

    #[cfg(test)]
    pub(crate) fn for_test(native: &ID3D12GraphicsCommandList) -> Arc<Self> {
        Self::make(native)
    }

    fn make(native: &ID3D12GraphicsCommandList) -> Arc<Self> {
        Arc::new(Self {
            native: native.clone(),
            inner: Mutex::new(Inner {
                depth: 0, capturing: false, commands: Vec::with_capacity(BATCH), flight: None,
            }),
        })
    }

    /// Flush and stop capturing until the next *outer* scope.
    pub(crate) fn synchronize(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.capturing = false;
        inner.drain(&self.native);
    }

    fn enter(self: &Arc<Self>) -> CaptureScope<'_> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if inner.depth == 0 {
            inner.capturing = true;
        }
        inner.depth += 1;
        CaptureScope { recorder: Some(self.clone()), _thread: PhantomData, _borrow: PhantomData }
    }

    fn record(&self, command: impl FnOnce() -> Command) -> bool {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !inner.capturing {
            return false;
        }
        inner.commands.push(command());
        if inner.commands.len() >= BATCH {
            inner.send(&self.native);
        }
        true
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let inner = self.inner.get_mut().unwrap_or_else(|e| e.into_inner());
        inner.drain(&self.native);
    }
}

#[must_use]
pub(crate) struct CaptureScope<'a> {
    recorder: Option<Arc<Recorder>>,
    // Scope entry, use and exit stay on the recorder's title thread.
    _thread: PhantomData<Rc<()>>,
    // The scope cannot outlive the Handle (or Recorder) that created it.
    _borrow: PhantomData<&'a ()>,
}

impl Drop for CaptureScope<'_> {
    fn drop(&mut self) {
        if let Some(recorder) = &self.recorder {
            let mut inner = recorder.inner.lock().unwrap_or_else(|e| e.into_inner());
            assert!(inner.depth > 0);
            inner.depth -= 1;
            if inner.depth == 0 {
                inner.capturing = false;
                inner.drain(&recorder.native);
            }
        }
    }
}

/// No Interface or Clone implementation: obtaining a native interface,
/// including native .clone(), .cast() or .as_raw(), is a synchronized escape.
pub(crate) struct Handle<T: Interface> {
    native: T,
    recorder: Option<Arc<Recorder>>,
}

impl<T: Interface> Handle<T> {
    pub(crate) fn new(native: T, recorder: Option<Arc<Recorder>>) -> Self {
        Self { native, recorder }
    }

    /// No native borrow or clone obtained before this scope may be used to
    /// record concurrently with it. Integrate only at an exclusively owned
    /// title recording boundary, and drop the scope before other APIs.
    pub(crate) fn capture_scope(&self) -> CaptureScope<'_> {
        self.recorder.as_ref().map_or(
            CaptureScope { recorder: None, _thread: PhantomData, _borrow: PhantomData },
            |r| r.enter(),
        )
    }

    pub(crate) fn synchronize(&self) {
        if let Some(r) = &self.recorder {
            r.synchronize();
        }
    }

    fn record(&self, command: impl FnOnce() -> Command) -> bool {
        self.recorder.as_ref().is_some_and(|r| r.record(command))
    }
}

impl<T: Interface> Deref for Handle<T> {
    type Target = T;

    fn deref(&self) -> &T {
        self.synchronize();
        &self.native
    }
}

// A direct call is unchanged when capture is disabled. Construct owned
// command arguments only if the current capture accepts the command.
macro_rules! method {
    ($name:ident($($arg:ident: $ty:ty),*) => $cmd:expr) => {
        pub(crate) unsafe fn $name(&self, $($arg: $ty),*) {
            if !self.record(|| $cmd) {
                unsafe { self.native.$name($($arg),*) };
            }
        }
    };
}

impl Handle<ID3D12GraphicsCommandList> {
    method!(Dispatch(x: u32, y: u32, z: u32) => Command::Dispatch(x, y, z));
    method!(DrawInstanced(a: u32, b: u32, c: u32, d: u32) => Command::Draw(a, b, c, d));
    method!(DrawIndexedInstanced(a: u32, b: u32, c: u32, d: i32, e: u32) => Command::DrawIndexed(a, b, c, d, e));
    method!(CopyBufferRegion(to: &ID3D12Resource, at: u64, from: &ID3D12Resource, offset: u64, bytes: u64) =>
        Command::CopyBuffer(to.clone(), at, from.clone(), offset, bytes));
    method!(SetPipelineState(p: &ID3D12PipelineState) => Command::Pipeline(p.clone()));
    method!(SetGraphicsRootSignature(r: &ID3D12RootSignature) => Command::Root(false, r.clone()));
    method!(SetComputeRootSignature(r: &ID3D12RootSignature) => Command::Root(true, r.clone()));
    method!(SetDescriptorHeaps(h: &[Option<ID3D12DescriptorHeap>]) => Command::Heaps(h.to_vec()));
    method!(SetGraphicsRoot32BitConstant(p: u32, v: u32, o: u32) => Command::Constant(false, p, v, o));
    method!(SetComputeRoot32BitConstant(p: u32, v: u32, o: u32) => Command::Constant(true, p, v, o));
    method!(SetGraphicsRootConstantBufferView(p: u32, a: u64) => Command::Cbv(false, p, a));
    method!(SetComputeRootConstantBufferView(p: u32, a: u64) => Command::Cbv(true, p, a));
    method!(SetGraphicsRootShaderResourceView(p: u32, a: u64) => Command::Srv(false, p, a));
    method!(SetComputeRootShaderResourceView(p: u32, a: u64) => Command::Srv(true, p, a));
    method!(SetGraphicsRootUnorderedAccessView(p: u32, a: u64) => Command::Uav(false, p, a));
    method!(SetComputeRootUnorderedAccessView(p: u32, a: u64) => Command::Uav(true, p, a));
    method!(SetGraphicsRootDescriptorTable(p: u32, h: D3D12_GPU_DESCRIPTOR_HANDLE) => Command::Table(false, p, h));
    method!(SetComputeRootDescriptorTable(p: u32, h: D3D12_GPU_DESCRIPTOR_HANDLE) => Command::Table(true, p, h));
    method!(IASetPrimitiveTopology(t: D3D_PRIMITIVE_TOPOLOGY) => Command::Topology(t));
    method!(IASetVertexBuffers(start: u32, views: Option<&[D3D12_VERTEX_BUFFER_VIEW]>) =>
        Command::Vertices(start, views.map(<[D3D12_VERTEX_BUFFER_VIEW]>::to_vec)));

    pub(crate) unsafe fn IASetIndexBuffer(&self, view: Option<*const D3D12_INDEX_BUFFER_VIEW>) {
        // Forward null pointers exactly to the native method.
        if view.is_some_and(|p| p.is_null() || !p.is_aligned()) {
            self.synchronize();
            unsafe { self.native.IASetIndexBuffer(view) };
        } else if !self.record(|| Command::Index(view.map(|p| unsafe { p.read() }))) {
            unsafe { self.native.IASetIndexBuffer(view) };
        }
    }

    /// Root constants are consumed by the native API at recording time. A
    /// captured call snapshots the same dwords immediately, not on the worker.
    unsafe fn constants(&self, compute: bool, p: u32, n: u32, v: *const core::ffi::c_void, o: u32) {
        if n == 0 || n > 64 || v.is_null() || !v.cast::<u32>().is_aligned() {
            // Do not validate or speculate on malformed input; preserve the
            // original call and disable capture for this scope.
            self.synchronize();
        } else if self.record(|| Command::Constants(
            compute, p, unsafe { std::slice::from_raw_parts(v.cast::<u32>(), n as usize) }.to_vec(), o,
        )) {
            return;
        }
        unsafe {
            if compute {
                self.native.SetComputeRoot32BitConstants(p, n, v, o);
            } else {
                self.native.SetGraphicsRoot32BitConstants(p, n, v, o);
            }
        }
    }

    pub(crate) unsafe fn SetComputeRoot32BitConstants(&self, p: u32, n: u32, v: *const core::ffi::c_void, o: u32) {
        unsafe { self.constants(true, p, n, v, o) }
    }

    pub(crate) unsafe fn SetGraphicsRoot32BitConstants(&self, p: u32, n: u32, v: *const core::ffi::c_void, o: u32) {
        unsafe { self.constants(false, p, n, v, o) }
    }
}

impl Handle<ID3D12GraphicsCommandList7> {
    pub(crate) unsafe fn DispatchMesh(&self, x: u32, y: u32, z: u32) {
        if !self.record(|| Command::Mesh(self.native.clone(), x, y, z)) {
            unsafe { self.native.DispatchMesh(x, y, z) };
        }
    }
    pub(crate) unsafe fn OMSetDepthBounds(&self, a: f32, b: f32) {
        if !self.record(|| Command::DepthBounds(self.native.clone(), a, b)) {
            unsafe { self.native.OMSetDepthBounds(a, b) };
        }
    }
}

impl Handle<ID3D12GraphicsCommandList9> {
    pub(crate) unsafe fn RSSetDepthBias(&self, a: f32, b: f32, c: f32) {
        if !self.record(|| Command::DepthBias(self.native.clone(), a, b, c)) {
            unsafe { self.native.RSSetDepthBias(a, b, c) };
        }
    }
}

#[cfg(test)]
mod tests;

/// Actual worker completions, reported at the existing host cadence.
pub(crate) fn report() {
    if ENABLED.get().copied() != Some(true) { return; }
    static LAST: AtomicU64 = AtomicU64::new(0);
    let total = background_batches();
    let previous = LAST.swap(total, Ordering::Relaxed);
    tracing::info!(total, completed = total.saturating_sub(previous), draws = background_draws(), dispatches = background_dispatches(), "deferred driver: actual background recording; inline fallback excluded");
}

#[cfg(test)]
mod compute_test;
#[cfg(test)]
mod graphics_test;
