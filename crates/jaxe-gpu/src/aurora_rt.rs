//! Scratch for restoring prebuilt ray-tracing structures. Each recording
//! has its own slot. Only completed *recording calls* on the same list
//! may share it, with the existing global UAV barriers between calls.
//! This never aliases two builds inside a batch, or two command lists.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("AURORA_RT_REUSE").as_deref() == Ok("1"))
}

// Placed buffers already occupy whole 64 KiB tiles. Make the resource
// itself cover that range too, never just assume padding is addressable.
pub(crate) fn capacity(bytes: u64, reuse: bool) -> u64 {
    if reuse {
        bytes.checked_next_multiple_of(64 << 10).unwrap_or(bytes)
    } else {
        bytes
    }
}

static LIVE: AtomicU64 = AtomicU64::new(0);
static PEAK: AtomicU64 = AtomicU64::new(0);
static CREATED: AtomicU64 = AtomicU64::new(0);
static HITS: AtomicU64 = AtomicU64::new(0);
static AVOIDED: AtomicU64 = AtomicU64::new(0);

/// Addresses are valid only while Deferred::kept owns the resources.
/// A growth keeps every old allocation alive for commands already recorded.
#[derive(Default)]
pub(crate) struct Recording {
    base: u64,
    capacity: u64,
    retained: u64,
}

impl Recording {
    pub(crate) fn lookup(&self, bytes: u64) -> Option<u64> {
        if bytes == 0 || bytes > self.capacity {
            return None;
        }
        HITS.fetch_add(1, Relaxed);
        AVOIDED.fetch_add(bytes, Relaxed);
        Some(self.base)
    }

    /// Only after successful creation and retention by the command list.
    pub(crate) fn retain(&mut self, base: u64, bytes: u64) {
        self.base = base;
        self.capacity = bytes;
        self.retained += bytes;
        CREATED.fetch_add(1, Relaxed);
        let now = LIVE.fetch_add(bytes, Relaxed) + bytes;
        PEAK.fetch_max(now, Relaxed);
    }

    pub(crate) fn clear(&mut self) {
        if self.retained != 0 {
            LIVE.fetch_sub(self.retained, Relaxed);
            self.retained = 0;
            self.base = 0;
            self.capacity = 0;
        }
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.clear();
    }
}

/// Live and peak count requested resource widths held by lists, not
/// physical residency. Avoided bytes are cumulative, not peak savings.
pub(crate) fn report() -> impl std::fmt::Display {
    struct Report;
    impl std::fmt::Display for Report {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(
                f,
                "RT scratch reuse {} live {} MiB peak {} MiB created {} hits {} skipped requests {} MiB",
                enabled(),
                LIVE.load(Relaxed) >> 20,
                PEAK.load(Relaxed) >> 20,
                CREATED.load(Relaxed),
                HITS.load(Relaxed),
                AVOIDED.load(Relaxed) >> 20
            )
        }
    }
    Report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aurora_scratch_grows_without_forgetting_old_commands() {
        let mut a = Recording::default();
        let b = Recording::default();
        assert_eq!(a.lookup(256), None);
        a.retain(0x10000, capacity(256, true));
        assert_eq!(a.lookup(65536), Some(0x10000));
        assert_eq!(b.lookup(256), None);
        assert_eq!(a.lookup(65537), None);
        // A failed growth must leave the preceding entry valid.
        assert_eq!(a.lookup(256), Some(0x10000));
        a.retain(0x20000, capacity(65537, true));
        assert_eq!(a.lookup(65537), Some(0x20000));
        assert_eq!(a.retained, 3 * 65536);
        a.clear();
        a.clear();
        assert_eq!(a.lookup(256), None);
        assert_eq!(a.retained, 0);
    }

    #[test]
    fn aurora_scratch_alignment_and_legacy_size() {
        for n in [256, 65536, 65792, 32 << 20, (32 << 20) + 256, u64::MAX] {
            assert_eq!(capacity(n, false), n);
            let padded = capacity(n, true);
            assert!(padded >= n && padded - n < 65536);
            assert!(padded == n || padded.is_multiple_of(65536));
        }
    }

    #[test]
    fn aurora_scratch_batch_never_overlaps_and_reset_forgets_address() {
        let mut list = Recording::default();
        for _ in 0..3 {
            let mut next = 65536;
            for batch in [[256, 256, 256], [32768, 32768, 256], [512, 256, 256]] {
                let size = batch.iter().sum();
                let base = list.lookup(size).unwrap_or_else(|| {
                    let at = next;
                    next += capacity(size, true);
                    list.retain(at, capacity(size, true));
                    at
                });
                let mut at = base;
                for n in batch {
                    assert!(at.is_multiple_of(256));
                    at += n;
                    assert!(at <= base + list.capacity);
                }
            }
            assert_eq!(list.retained, 3 * 65536);
            list.clear();
        }
    }
}
