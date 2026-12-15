//! Direct-feed write serialization. Does not change ownership or queue order.
use std::sync::Mutex;

/// Striped locks over 64 KiB heap segments, acquired in ascending order so
/// concurrent overlapping announcements never interleave.
const STRIPE_COUNT: usize = 256;
const STRIPE_SHIFT: u32 = 16;
static STRIPES: [Mutex<()>; STRIPE_COUNT] = [const { Mutex::new(()) }; STRIPE_COUNT];

fn stripes(a: usize, b: usize) -> [u64; STRIPE_COUNT / 64] {
    let (first, last) = (a >> STRIPE_SHIFT, (b - 1) >> STRIPE_SHIFT);
    if last - first + 1 >= STRIPE_COUNT {
        return [!0; STRIPE_COUNT / 64];
    }
    let mut set = [0u64; STRIPE_COUNT / 64];
    for g in first..=last {
        let i = g % STRIPE_COUNT;
        set[i / 64] |= 1 << (i % 64);
    }
    set
}

fn stripe_order(set: [u64; STRIPE_COUNT / 64]) -> impl Iterator<Item = usize> {
    set.into_iter().enumerate().flat_map(|(w, mut bits)| {
        std::iter::from_fn(move || {
            (bits != 0).then(|| {
                let i = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                w * 64 + i
            })
        })
    })
}

/// Flushes write-combined CPU stores before releasing stripe locks so later
/// writers and subsequent GPU submissions see complete bytes in order.
#[inline]
pub(crate) fn store_fence() {
    #[cfg(target_arch = "x86_64")]
    // SAFETY: SSE2 is guaranteed on x86-64.
    unsafe {
        std::arch::x86_64::_mm_sfence();
    }
    #[cfg(not(target_arch = "x86_64"))]
    std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
}

pub(crate) fn write(base: usize, a: usize, b: usize, write: impl FnOnce(*mut u8)) {
    debug_assert!(a < b);
    // Compare physical stripe numbers before hashing: equal lock indices
    // alone can alias spans that cross the entire stripe table.
    if a >> STRIPE_SHIFT == (b - 1) >> STRIPE_SHIFT {
        let guard = STRIPES[(a >> STRIPE_SHIFT) % STRIPE_COUNT]
            .lock().unwrap_or_else(|e| e.into_inner());
        write((base + a) as *mut u8);
        store_fence();
        drop(guard);
        return;
    }
    let set = stripes(a, b);
    let mut guards = Vec::with_capacity(set.iter().map(|w| w.count_ones() as usize).sum());
    for i in stripe_order(set) {
        guards.push(STRIPES[i].lock().unwrap_or_else(|e| e.into_inner()));
    }
    write((base + a) as *mut u8);
    store_fence();
    drop(guards);
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier, TryLockError, atomic::{AtomicUsize, Ordering as AtomicOrdering}};

    static TEST_SERIAL: Mutex<()> = Mutex::new(());

    #[test]
    fn ranges_lock_the_same_set_and_write_exact_bytes() {
        let _serial = TEST_SERIAL.lock().unwrap();
        let s = 1usize << STRIPE_SHIFT;
        // Endpoints alias modulo 256 in the last case, but all locks are required.
        for (a, b) in [(s-1,s),(s,s+1),(s-1,s+1),(256*s-1,256*s+1),(0,256*s+1)] {
            let mut data = vec![0xA5u8; b + 1];
            let base = data.as_mut_ptr() as usize;
            let expected: Vec<_> = stripe_order(stripes(a,b)).collect();
            let mut calls = 0;
            write(base,a,b,|dst| {
                calls += 1;
                assert_eq!(dst as usize,base+a);
                for &i in &expected { assert!(matches!(STRIPES[i].try_lock(),Err(TryLockError::WouldBlock))); }
                // SAFETY: the allocated buffer covers the exact tested span.
                unsafe { std::ptr::write_bytes(dst,0x5A,b-a); }
            });
            assert_eq!(calls,1);
            assert!(data[..a].iter().all(|&v|v==0xA5));
            assert!(data[a..b].iter().all(|&v|v==0x5A));
            assert_eq!(data[b],0xA5);
            for i in expected { assert!(STRIPES[i].try_lock().is_ok()); }
        }
    }

    #[test]
    fn overlapping_writes_stay_serialized_and_poison_is_recovered() {
        let _serial = TEST_SERIAL.lock().unwrap();
        // Recover the same stripe after a writer panics.
        let a = 42usize << STRIPE_SHIFT;
        let start=Arc::new(Barrier::new(8));
        let value=Arc::new(AtomicUsize::new(0));
        std::thread::scope(|scope| {
            for _ in 0..8 {
                let start=start.clone();let value=value.clone();
                scope.spawn(move || {
                    start.wait();
                    for _ in 0..1000 {
                        write(0,a,a+1,|_| {
                            let old=value.load(AtomicOrdering::Relaxed);
                            std::thread::yield_now();
                            value.store(old+1,AtomicOrdering::Relaxed);
                        });
                    }
                });
            }
        });
        assert_eq!(value.load(AtomicOrdering::Relaxed),8000);
        let _=std::thread::spawn(move || write(0,a,a+1,|_|panic!("poison fixture"))).join();
        write(0,a,a+1,|_| value.store(8001,AtomicOrdering::Relaxed));
        assert_eq!(value.load(AtomicOrdering::Relaxed),8001);
        STRIPES[42].clear_poison();
    }
}
