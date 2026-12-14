//! Count allocator requests for order construction alone, including buffer growth.
//! This single-threaded probe never runs in the renderer.
#[allow(dead_code)]
#[path = "../../../../crates/jaxe-gpu/src/list/submission.rs"]
mod submission;
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
static N: AtomicUsize = AtomicUsize::new(0);
struct Count;
#[global_allocator]
static C: Count = Count;
// SAFETY: forward the original pointers and layouts unchanged to System.
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        N.fetch_add(1, Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}
// R4 stored a vector of indices for each distinct input list.
fn old(keys: &[usize], width: usize) -> Vec<usize> {
    let mut seen: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut order = Vec::new();
    let mut n = 0;
    for &k in keys {
        if let Some((_, slots)) = seen.iter().find(|(t, _)| *t == k) {
            order.extend_from_slice(slots);
            continue;
        }
        let mut slots = Vec::with_capacity(width);
        for _ in 0..width {
            slots.push(n);
            n += 1;
        }
        order.extend_from_slice(&slots);
        seen.push((k, slots));
    }
    order
}
fn new(keys: &[usize], width: usize) -> Vec<usize> {
    let mut order = submission::Order::default();
    let mut n = 0;
    for &k in keys {
        if !order.repeat(k) {
            order.record(k, n..n + width);
            n += width;
        }
    }
    order.indices
}
fn main() {
    for size in [1, 4, 8, 9, 32, 256] {
        let keys: Vec<_> = (0..size).collect();
        for width in [1, 3] {
            N.store(0, Relaxed);
            let a = old(black_box(&keys), width);
            let x = N.swap(0, Relaxed);
            let b = new(black_box(&keys), width);
            let y = N.load(Relaxed);
            assert_eq!(a, b);
            println!("{size} lists x {width} parts: {x} -> {y}");
        }
    }
}
