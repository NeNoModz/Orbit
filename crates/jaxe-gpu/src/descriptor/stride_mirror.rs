//! CPU-side mirror of a zero-initialized GPU stride table.
//! A slot's existing record lock must cover both the comparison and mapped
//! write. This suppresses only writes of an identical value, not descriptor
//! publication, resource lifetime changes or buffer membership updates.
//! Narrow adaptation of the stride-mirror idea in ByBogdy/victory-bogdy
//! v2.4.0 c04aca8, crates/bogdy-gpu/src/renderopt.rs (GPL-3.0).

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

pub(crate) struct StrideMirror {
    values: Box<[AtomicU32]>,
}

impl StrideMirror {
    pub(crate) fn new(count: usize) -> Self {
        Self { values: (0..count).map(|_| AtomicU32::new(0)).collect() }
    }
}

/// Write the exact value unless this same mapping already holds it. A
/// missing mirror or an untracked slot always follows the original path.
/// The callback runs first so a failed write cannot mark a value current.
pub(crate) fn publish(mirror: Option<&StrideMirror>, index: usize, value: u32, write: impl FnOnce(u32)) {
    let Some(cached) = mirror.and_then(|mirror| mirror.values.get(index)) else {
        write(value);
        return;
    };
    if cached.load(Relaxed) != value {
        write(value);
        cached.store(value, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suppresses_only_identical_values_and_preserves_zero_transitions() {
        let mirror = StrideMirror::new(2);
        let mut mapping = [0, 0];
        let mut written = Vec::new();
        for (index, value) in [(0, 0), (0, 16), (0, 16), (1, 16), (0, 0), (0, 0), (1, u32::MAX)] {
            publish(Some(&mirror), index, value, |v| {
                mapping[index] = v;
                written.push((index, v));
            });
            assert_eq!(mapping[index], value);
        }
        assert_eq!(written, [(0, 16), (1, 16), (0, 0), (1, u32::MAX)]);
    }

    #[test]
    fn disabled_and_untracked_slots_always_publish() {
        let mirror = StrideMirror::new(1);
        let mut calls = Vec::new();
        for value in [0, 7, 7, 0] {
            publish(None, 0, value, |v| calls.push(v));
            publish(Some(&mirror), 1, value, |v| calls.push(v));
        }
        assert_eq!(calls, [0, 0, 7, 7, 7, 7, 0, 0]);
    }

    #[test]
    fn independent_mappings_do_not_reuse_old_strides() {
        let first = StrideMirror::new(1);
        publish(Some(&first), 0, 32, |_| {});
        let second = StrideMirror::new(1);
        let mut writes = Vec::new();
        publish(Some(&second), 0, 32, |v| writes.push(v));
        publish(Some(&first), 0, 32, |v| writes.push(v));
        assert_eq!(writes, [32]);
    }

    #[test]
    fn failed_write_does_not_publish_mirror_value() {
        let mirror = StrideMirror::new(1);
        let failed = std::panic::catch_unwind(|| publish(Some(&mirror), 0, 4, |_| panic!("fixture")));
        assert!(failed.is_err());
        let mut writes = Vec::new();
        publish(Some(&mirror), 0, 4, |v| writes.push(v));
        assert_eq!(writes, [4]);
    }
}
