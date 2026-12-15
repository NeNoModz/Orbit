//! Cross-language probe. Production Rust logic is imported without edits.
#[allow(dead_code)]
#[path = "../../../crates/jaxe-gpu/src/descriptor/slots.rs"]
mod slots;
use std::{hint::black_box, time::Instant};
const NONE: u32 = u32::MAX;
unsafe extern "C" {
    fn orbit_cpp_slots_find(
        words: *const u64,
        word_count: usize,
        len: u32,
        cursor: u32,
        count: u32,
    ) -> u32;
    fn orbit_cpp_slots_take(
        words: *mut u64,
        word_count: usize,
        len: u32,
        first: u32,
        count: u32,
    ) -> u32;
    fn orbit_cpp_slots_release(
        words: *mut u64,
        word_count: usize,
        len: u32,
        first: u32,
        count: u32,
        indices: *mut u32,
        capacity: usize,
    ) -> u32;
}
struct Cpp {
    words: Vec<u64>,
    len: u32,
    indices: Vec<u32>,
}
impl Cpp {
    fn new(len: u32) -> Self {
        Self {
            words: vec![0; (len as usize).div_ceil(64)],
            len,
            indices: vec![0; len as usize],
        }
    }
    fn find(&self, cursor: u32, count: u32) -> u32 {
        // SAFETY: owned, aligned word storage covers len and remains alive.
        unsafe {
            orbit_cpp_slots_find(
                self.words.as_ptr(),
                self.words.len(),
                self.len,
                cursor,
                count,
            )
        }
    }
    fn take(&mut self, first: u32, count: u32) -> bool {
        // SAFETY: exclusive word storage; C++ checks request bounds.
        unsafe {
            orbit_cpp_slots_take(
                self.words.as_mut_ptr(),
                self.words.len(),
                self.len,
                first,
                count,
            ) != 0
        }
    }
    fn release(&mut self, first: u32, count: u32) -> &[u32] {
        // SAFETY: exclusive buffers cover occupancy and the largest possible
        // output. Buffers do not overlap and no pointers are retained by C++.
        let n = unsafe {
            orbit_cpp_slots_release(
                self.words.as_mut_ptr(),
                self.words.len(),
                self.len,
                first,
                count,
                self.indices.as_mut_ptr(),
                self.indices.len(),
            )
        };
        assert!(n != NONE && n as usize <= self.indices.len());
        &self.indices[..n as usize]
    }
}
fn scalar(state: &[bool], cursor: u32, n: u32) -> u32 {
    if n == 0 || n as usize > state.len() {
        return NONE;
    }
    for lo in [cursor.min(state.len() as u32) as usize, 0] {
        let mut run = 0;
        for at in lo..state.len() {
            run = if state[at] { 0 } else { run + 1 };
            if run == n {
                return at as u32 + 1 - n;
            }
        }
    }
    NONE
}
fn next(seed: &mut u32) -> u32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    *seed
}
fn correctness() {
    let mut checks = 0u64;
    for len in 0..=8 {
        for mask in 0..(1u32 << len) {
            let mut rust = slots::Slots::new(len, 0);
            let mut cpp = Cpp::new(len);
            let state: Vec<_> = (0..len).map(|i| mask & (1 << i) != 0).collect();
            for i in 0..len {
                if state[i as usize] {
                    rust.take(i, 1);
                    assert!(cpp.take(i, 1));
                }
            }
            for cursor in 0..=len + 1 {
                for n in 0..=len + 1 {
                    let expected = scalar(&state, cursor, n);
                    assert_eq!(rust.find(cursor, n).unwrap_or(NONE), expected);
                    assert_eq!(cpp.find(cursor, n), expected);
                    checks += 1;
                }
            }
        }
    }
    let mut seed = 0x7800abcd;
    for len in [0, 1, 2, 63, 64, 65, 127, 128, 129, 1024] {
        let mut rust = slots::Slots::new(len, 0);
        let mut cpp = Cpp::new(len);
        let mut state = vec![false; len as usize];
        for _ in 0..20000 {
            let cursor = next(&mut seed) % (len + 2);
            let n = next(&mut seed) % (len + 2);
            let expected = scalar(&state, cursor, n);
            assert_eq!(rust.find(cursor, n).unwrap_or(NONE), expected);
            assert_eq!(cpp.find(cursor, n), expected);
            let first = next(&mut seed) % (len + 2);
            if next(&mut seed) % 2 == 0 {
                let valid = first <= len && n <= len - first;
                assert_eq!(cpp.take(first, n), valid);
                if valid {
                    rust.take(first, n);
                    state[first as usize..(first + n) as usize].fill(true);
                }
            } else {
                let mut expected = Vec::new();
                for i in first..first.saturating_add(n).min(len) {
                    if state[i as usize] {
                        expected.push(i);
                    }
                    state[i as usize] = false;
                }
                assert_eq!(rust.release_range(first, n).collect::<Vec<_>>(), expected);
                assert_eq!(cpp.release(first, n), expected.as_slice());
            }
            checks += 1;
        }
        assert_eq!(cpp.find(u32::MAX, u32::MAX), NONE);
        assert!(!cpp.take(u32::MAX, 1));
        assert!(cpp.release(u32::MAX, u32::MAX).is_empty());
    }
    println!("CHECKS\t{checks}\tPASS");
}
#[derive(Clone, Copy)]
struct Query {
    cursor: u32,
    count: u32,
}
// This control isolates a non-inlined call boundary in Rust. The C++ path
// includes a real C ABI boundary plus argument checks and a different compiler.
#[inline(never)]
extern "C" fn rust_noinline(slots: *const slots::Slots, cursor: u32, count: u32) -> u32 {
    // SAFETY: only called with a live production Rust Slots instance.
    unsafe { (&*slots).find(cursor, count).unwrap_or(NONE) }
}
fn timed(
    mut action: impl FnMut(Query) -> u64,
    queries: &[Query],
    repetitions: usize,
) -> (f64, u64) {
    let start = Instant::now();
    let mut sum = 0u64;
    for _ in 0..repetitions {
        for &q in black_box(queries) {
            sum = sum.wrapping_add(black_box(action(black_box(q))));
        }
    }
    (
        start.elapsed().as_nanos() as f64 / (queries.len() * repetitions) as f64,
        black_box(sum),
    )
}
fn result(group: &str, scenario: &str, names: &[&str], samples: &mut [Vec<f64>]) {
    for (name, s) in names.iter().zip(samples) {
        s.sort_by(f64::total_cmp);
        println!(
            "RESULT\t{group}\t{scenario}\t{name}\t{:.3}\t{:.3}\t{:.3}",
            s[s.len() / 2],
            s[0],
            s[s.len() - 1]
        );
    }
}
fn benchmark() {
    let len = 1u32 << 17;
    for scenario in [
        "empty",
        "occupied",
        "fragmented",
        "nearly_full",
        "cursor_split",
        "mixed",
    ] {
        let mut state = vec![false; len as usize];
        for i in 0..len as usize {
            state[i] = match scenario {
                "occupied" => true,
                "fragmented" => i % 17 == 0,
                "nearly_full" => i < len as usize - 64,
                "cursor_split" => i == 0,
                "mixed" => i % 80 < 16,
                _ => i == 0,
            };
        }
        let mut rust = slots::Slots::new(len, 0);
        let mut cpp = Cpp::new(len);
        for (i, &taken) in state.iter().enumerate() {
            if taken {
                rust.take(i as u32, 1);
                assert!(cpp.take(i as u32, 1));
            }
        }
        let mut seed = 0x10207800;
        let queries: Vec<_> = (0..32)
            .map(|i| Query {
                cursor: next(&mut seed) % len,
                count: if scenario == "cursor_split" {
                    len - 1
                } else {
                    [1, 8, 16, 32, 64, 128, 512, 1024][i % 8]
                },
            })
            .collect();
        for &q in &queries {
            let expected = scalar(&state, q.cursor, q.count);
            assert_eq!(rust.find(q.cursor, q.count).unwrap_or(NONE), expected);
            assert_eq!(cpp.find(q.cursor, q.count), expected);
        }
        let repetitions = if scenario == "empty" { 1024 } else { 8 };
        let mut samples: [Vec<f64>; 3] = std::array::from_fn(|_| Vec::new());
        for trial in 0..12 {
            let mut checksum = None;
            for side in [trial % 3, (trial + 1) % 3, (trial + 2) % 3] {
                let (ns, sum) = match side {
                    0 => timed(
                        |q| black_box(&rust).find(q.cursor, q.count).unwrap_or(NONE) as u64,
                        &queries,
                        repetitions,
                    ),
                    1 => timed(
                        |q| rust_noinline(black_box(&rust), q.cursor, q.count) as u64,
                        &queries,
                        repetitions,
                    ),
                    _ => timed(
                        |q| black_box(&cpp).find(q.cursor, q.count) as u64,
                        &queries,
                        repetitions,
                    ),
                };
                if let Some(old) = checksum {
                    assert_eq!(old, sum);
                } else {
                    checksum = Some(sum);
                }
                if trial != 0 {
                    samples[side].push(ns);
                }
            }
        }
        result(
            "find",
            scenario,
            &["rust_inline", "rust_noinline", "cpp_ffi"],
            &mut samples,
        );
    }
    for count in [1, 16, 64, 256] {
        let mut rust = slots::Slots::new(len, 1);
        let mut cpp = Cpp::new(len);
        let mut indices = vec![0u32; len as usize];
        assert!(cpp.take(0, 1));
        let queries: Vec<_> = (0..32)
            .map(|i| Query {
                cursor: 1 + i * 3079,
                count,
            })
            .collect();
        let mut samples: [Vec<f64>; 3] = std::array::from_fn(|_| Vec::new());
        for trial in 0..12 {
            let mut checksum = None;
            for side in [trial % 3, (trial + 1) % 3, (trial + 2) % 3] {
                let (ns, sum) = match side {
                    0 => timed(
                        |q| {
                            let slots = black_box(&mut rust);
                            let first = slots.find(q.cursor, q.count).unwrap();
                            slots.take(first, q.count);
                            slots.release_range(first, q.count).map(u64::from).sum()
                        },
                        &queries,
                        128,
                    ),
                    // Match C++'s materialized index output without changing
                    // production Rust's iterator or allocating in the timer.
                    1 => timed(
                        |q| {
                            let slots = black_box(&mut rust);
                            let first = slots.find(q.cursor, q.count).unwrap();
                            slots.take(first, q.count);
                            let mut n = 0;
                            for index in slots.release_range(first, q.count) {
                                indices[n] = index;
                                n += 1;
                            }
                            black_box(&indices[..n]).iter().map(|&i| u64::from(i)).sum()
                        },
                        &queries,
                        128,
                    ),
                    _ => timed(
                        |q| {
                            let slots = black_box(&mut cpp);
                            let first = slots.find(q.cursor, q.count);
                            assert_ne!(first, NONE);
                            assert!(slots.take(first, q.count));
                            black_box(slots.release(first, q.count))
                                .iter()
                                .map(|&i| u64::from(i))
                                .sum()
                        },
                        &queries,
                        128,
                    ),
                };
                if let Some(old) = checksum {
                    assert_eq!(old, sum);
                } else {
                    checksum = Some(sum);
                }
                if trial != 0 {
                    samples[side].push(ns);
                }
            }
        }
        result(
            "cycle",
            &count.to_string(),
            &["rust_inline", "rust_buffered", "cpp_ffi_indices"],
            &mut samples,
        );
    }
    println!(
        "LIMIT\tSynthetic CPU bookkeeping and partial-port ABI cost only. No GPU, mutex, resource retirement, or game FPS measurements."
    );
}
fn main() {
    correctness();
    if !std::env::args().any(|a| a == "--check-only") {
        benchmark();
    }
}
