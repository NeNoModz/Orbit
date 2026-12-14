//! Standalone CPU probe for descriptor occupancy search. No D3D12 calls.
#[path = "../../crates/jaxe-gpu/src/descriptor/slots.rs"]
mod slots;
use std::{hint::black_box, time::Instant};

fn original(taken: &[bool], cursor: u32, count: u32) -> Option<u32> {
    let n = count as usize;
    let mut run = 0;
    let mut last = usize::MAX;
    for at in (cursor as usize..taken.len()).chain(0..cursor as usize) {
        if at != last.wrapping_add(1) { run = 0; }
        last = at;
        run = if taken[at] { 0 } else { run + 1 };
        if run == n { return Some((at + 1 - n) as u32); }
    }
    None
}

fn main() {
    let len = 1u32 << 17;
    for scenario in ["empty", "occupied", "fragmented", "nearly_full", "cursor_split"] {
        let mut old = vec![false; len as usize];
        for i in 0..len as usize {
            old[i] = match scenario {
                "occupied" => true,
                "fragmented" => i % 17 == 0,
                "nearly_full" => i < len as usize - 32,
                "cursor_split" => i == 0,
                _ => false,
            };
        }
        let mut new = slots::Slots::new(len, 0);
        for (i, &taken) in old.iter().enumerate() { if taken { new.take(i as u32, 1); } }
        // Exercise release as well, outside the timed region.
        assert_eq!(new.release_range(len, 1).count(), 0);
        let (cursor, count) = if scenario == "cursor_split" { (len/2, len-1) } else { (0, 64) };
        let old_result = original(&old, cursor, count);
        let new_result = new.find(cursor, count);
        if old_result.is_some() { assert_eq!(old_result, new_result); }
        if scenario == "cursor_split" { assert_eq!(old_result, None); assert_eq!(new_result, Some(1)); }
        let mut samples = [Vec::new(), Vec::new()];
        for trial in 0..12 {
            for side in [trial%2, 1-trial%2] {
                let start = Instant::now();
                for _ in 0..200 {
                    black_box(if side == 0 { original(black_box(&old), black_box(cursor), black_box(count)) }
                              else { black_box(&new).find(black_box(cursor), black_box(count)) });
                }
                if trial > 0 { samples[side].push(start.elapsed().as_nanos()/200); }
            }
        }
        for s in &mut samples { s.sort_unstable(); }
        println!("descriptor {scenario}: scalar={} ns bitset={} ns old={old_result:?} new={new_result:?}", samples[0][5], samples[1][5]);
    }
    // A complete occupancy bookkeeping cycle, excluding COM resource
    // retirement and locks. Observe state changes so stores are not elided.
    let mut old = vec![false; len as usize];
    let mut new = slots::Slots::new(len, 1);
    old[0] = true;
    let mut samples = [Vec::new(), Vec::new()];
    for trial in 0..12 {
        for side in [trial%2, 1-trial%2] {
            let start = Instant::now();
            for _ in 0..10000 {
                if side == 0 {
                    let first = original(black_box(&old), 0, 64).unwrap() as usize;
                    old[first..first+64].fill(true);
                    black_box(&old);
                    let mut released = 0;
                    for taken in &mut old[first..first+64] {
                        if *taken { *taken = false; released += 1; }
                    }
                    black_box(released);
                    black_box(&old);
                } else {
                    let first = black_box(&new).find(0, 64).unwrap();
                    new.take(first, 64);
                    black_box(&new);
                    black_box(new.release_range(first, 64).count());
                    black_box(&new);
                }
            }
            if trial != 0 { samples[side].push(start.elapsed().as_nanos()/10000); }
        }
    }
    for s in &mut samples { s.sort_unstable(); }
    println!("descriptor allocate/release 64: scalar={} ns bitset={} ns", samples[0][5], samples[1][5]);
    println!("Occupancy storage: 131072 -> 16384 bytes (excludes Vec metadata and all resource records).");
    println!("CPU synthetic probe only. GPU/game FPS and heap mutex contention are not measured.");
}
