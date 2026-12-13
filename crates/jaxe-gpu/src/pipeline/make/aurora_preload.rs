//! Orbit 0.6. Learn only at shutdown. The draw path already tracks first use
//! and budget misses, so it needs no extra locks, timers or file operations.
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{collections::HashSet, fs, path::Path, sync::OnceLock};

const LIMIT: usize = 64;
const FILE: &str = "orbit-late-v1.txt";
static HISTORY: OnceLock<HashSet<String>> = OnceLock::new();

static FIRST_READY: AtomicUsize = AtomicUsize::new(0);

pub(super) fn first_ready(key: &str) {
    if predicted(key) {
        FIRST_READY.fetch_add(1, Ordering::Relaxed);
    }
}

fn valid(key: &str) -> bool {
    key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn read(dir: &Path) -> HashSet<String> {
    use std::io::Read;
    let mut content = String::new();
    let Ok(file) = fs::File::open(dir.join(FILE)) else { return HashSet::new() };
    let max = LIMIT * 33;
    if file.take((max + 1) as u64).read_to_string(&mut content).is_err()
        || content.len() > max || !content.ends_with('\n') {
        return HashSet::new();
    }
    content.lines().filter(|k| valid(k)).take(LIMIT).map(str::to_owned).collect()
}

fn publish(dir: &Path, keys: &[String]) -> std::io::Result<()> {
    use std::io::Write;
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{FILE}.{}.tmp", std::process::id()));
    let mut f = fs::OpenOptions::new().create_new(true).write(true).open(&tmp)?;
    let result = (|| {
        for key in keys { writeln!(f, "{key}")?; }
        drop(f);
        fs::rename(&tmp, dir.join(FILE))
    })();
    if result.is_err() { let _ = fs::remove_file(tmp); }
    result
}

pub(super) fn load(dir: Option<&Path>) {
    if std::env::var("AURORA_PRELOAD").as_deref() != Ok("1") { return; }
    if let Some(dir) = dir {
        let keys = HISTORY.get_or_init(|| read(dir));
        tracing::info!(learned = keys.len(), "Orbit graphics preload enabled");
    }
}

pub(super) fn predicted(key: &str) -> bool {
    HISTORY.get().is_some_and(|keys| keys.contains(key))
}

// One candidate per shared PSO. Prefer observed misses, then previously
// predicted PSOs actually used. Earliest use wins with stable tie breaking.
#[derive(Default)]
struct Plan {
    ranked: std::collections::BTreeSet<(bool, u64, String)>,
    late: usize,
    reused: usize,
}

impl Plan {
    fn observe(&mut self, key: &str, frame: u64, late: bool, known: bool) {
        if frame == u64::MAX || (!late && !known) || !valid(key) { return; }
        self.late += usize::from(late);
        self.reused += usize::from(known);
        self.ranked.insert((!late, frame, key.to_owned()));
        if self.ranked.len() > LIMIT { self.ranked.pop_last(); }
    }

    fn keys(self) -> Vec<String> {
        self.ranked.into_iter().map(|(_, _, key)| key).collect()
    }
}

pub(super) fn save(dir: Option<&Path>) {
    use std::sync::atomic::Ordering::Relaxed;
    let (Some(dir), Some(history)) = (dir, HISTORY.get()) else { return };
    let mut plan = Plan::default();
    let mut used = 0usize;
    {
        let Ok(lock) = super::SHARED.try_lock() else {
            tracing::debug!("Orbit preload history unchanged because pipeline table is busy");
            return;
        };
        let Some(shared) = lock.as_ref() else { return };
        for (key, p) in shared {
            let frame = p.asked.load(Relaxed);
            if frame == u64::MAX || !p.made.get().is_some_and(Option::is_some) || p.lasting() { continue; }
            used += 1;
            plan.observe(key, frame, p.dropped_once.load(Relaxed), history.contains(key));
        }
    }
    tracing::info!(used, late = plan.late, predictions_used = plan.reused,
        ready_on_first_use = FIRST_READY.load(Relaxed), next = plan.ranked.len(), "Orbit graphics preload summary");
    // Avoid wiping history on precompile or a short menu-only run.
    if used < LIMIT && plan.late == 0 { return; }
    if let Err(error) = publish(dir, &plan.keys()) {
        tracing::warn!(%error, "Orbit preload history write failed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(id: usize) -> String { format!("{id:032x}") }

    #[test]
    fn misses_beat_retained_and_unused() {
        let mut plan = Plan::default();
        for i in (0..100).rev() { plan.observe(&key(i), i as u64, false, true); }
        plan.observe(&key(101), 200, true, false);
        plan.observe(&key(102), u64::MAX, true, true);
        plan.observe(&key(103), 0, false, false);
        let keys = plan.keys();
        assert_eq!(keys.len(), LIMIT);
        assert_eq!(keys[0], key(101));
        assert_eq!(keys[1], key(0));
        assert_eq!(keys[LIMIT-1], key(62));
    }

    #[test]
    fn empty_first_session_then_reuse() {
        let mut first = Plan::default();
        first.observe(&key(2), 7, true, false);
        first.observe(&key(1), 7, true, false);
        assert_eq!(first.keys(), [key(1), key(2)]);
        let mut next = Plan::default();
        next.observe(&key(1), 3, false, true);
        next.observe(&key(2), u64::MAX, false, true);
        assert_eq!(next.keys(), [key(1)]);
    }

    #[test]
    fn bounded_disk_round_trip() {
        let dir = std::env::temp_dir().join(format!("orbit-test-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&dir).unwrap();
        assert!(read(&dir).is_empty());
        publish(&dir, &[key(1), key(2)]).unwrap();
        assert_eq!(read(&dir).len(), 2);
        publish(&dir, &[key(3)]).unwrap();
        assert_eq!(read(&dir), HashSet::from([key(3)]));
        for bad in [key(4), "bad\n".to_owned(), format!("{}\n",key(1)).repeat(LIMIT+1)] {
            fs::write(dir.join(FILE), bad).unwrap();
            assert!(read(&dir).is_empty());
        }
        fs::remove_file(dir.join(FILE)).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
