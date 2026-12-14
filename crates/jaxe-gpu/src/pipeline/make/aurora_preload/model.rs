//! Bounded shutdown planning and disk history; independent of D3D12.
use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;

pub(super) const LIMIT: usize = 64;
pub(super) const MIN_WAIT_US: u64 = 2_000;
const FILE: &str = "orbit-late-v2.txt";
const LEGACY_FILE: &str = "orbit-late-v1.txt";
const MAX_BYTES: usize = LIMIT * 80;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Prior {
    pub peak_us: u64,
    pub late_runs: u32,
}

pub(super) type History = HashMap<String, Prior>;

fn valid(key: &str) -> bool {
    key.len() == 32
        && key
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn parse(body: &str, legacy: bool) -> Option<History> {
    if body.len() > MAX_BYTES || (!body.is_empty() && !body.ends_with('\n')) {
        return None;
    }
    let mut history = History::new();
    for line in body.lines() {
        let mut fields = line.split_ascii_whitespace();
        let key = fields.next()?;
        if !valid(key) {
            return None;
        }
        let prior = if legacy {
            Prior::default()
        } else {
            Prior {
                peak_us: fields.next()?.parse().ok()?,
                late_runs: fields.next()?.parse().ok()?,
            }
        };
        if fields.next().is_some()
            || history.insert(key.to_owned(), prior).is_some()
            || history.len() > LIMIT
        {
            return None;
        }
    }
    Some(history)
}

fn bounded_read(path: &Path, legacy: bool) -> io::Result<History> {
    let mut body = String::new();
    fs::File::open(path)?
        .take((MAX_BYTES + 1) as u64)
        .read_to_string(&mut body)?;
    Ok(parse(&body, legacy).unwrap_or_default())
}

pub(super) fn read(dir: &Path) -> History {
    match bounded_read(&dir.join(FILE), false) {
        Ok(history) => history,
        // A damaged v2 must not resurrect an obsolete v1 list.
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            bounded_read(&dir.join(LEGACY_FILE), true).unwrap_or_default()
        }
        Err(_) => History::new(),
    }
}

pub(super) fn publish(dir: &Path, entries: &[(String, Prior)]) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{FILE}.{}.tmp", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&tmp)?;
    let result = (|| {
        for (key, prior) in entries {
            writeln!(file, "{key} {} {}", prior.peak_us, prior.late_runs)?;
        }
        drop(file);
        fs::rename(&tmp, dir.join(FILE))
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

// Observe once per shared, successfully created graphics pipeline. Keep
// largest measured waits first, then evidence of repeated late runs.
// Used predictions remain candidates even when preloading avoids the wait.
#[derive(Default)]
pub(super) struct Plan {
    ranked: BTreeSet<(Reverse<u64>, Reverse<u32>, bool, u64, String)>,
    pub late: usize,
    pub reused: usize,
    pub longest_us: u64,
}

impl Plan {
    pub fn observe(
        &mut self,
        key: &str,
        frame: u64,
        wait_us: u64,
        dropped: bool,
        previous: Option<Prior>,
    ) {
        let late = wait_us >= MIN_WAIT_US || dropped;
        if frame == u64::MAX || (!late && previous.is_none()) || !valid(key) {
            return;
        }
        self.late += usize::from(late);
        self.reused += usize::from(previous.is_some());
        self.longest_us = self.longest_us.max(wait_us);
        let prior = previous.unwrap_or_default();
        let peak_us = prior.peak_us.max(wait_us);
        let runs = prior.late_runs.saturating_add(u32::from(late));
        self.ranked.insert((
            Reverse(peak_us),
            Reverse(runs),
            !late,
            frame,
            key.to_owned(),
        ));
        if self.ranked.len() > LIMIT {
            self.ranked.pop_last();
        }
    }

    pub fn len(&self) -> usize {
        self.ranked.len()
    }

    pub fn entries(self) -> Vec<(String, Prior)> {
        self.ranked
            .into_iter()
            .map(|(Reverse(peak_us), Reverse(late_runs), _, _, key)| {
                (key, Prior { peak_us, late_runs })
            })
            .collect()
    }
}

#[cfg(test)]
mod aurora_tests {
    use super::*;
    fn key(id: usize) -> String {
        format!("{id:032x}")
    }

    #[test]
    fn largest_blocking_waits_beat_early_small_misses() {
        let mut plan = Plan::default();
        for i in 0..100 {
            plan.observe(&key(i), i as u64, MIN_WAIT_US, false, None);
        }
        plan.observe(&key(101), 200, 500_000, false, None);
        assert_eq!(plan.len(), LIMIT);
        let entries = plan.entries();
        assert_eq!(entries.len(), LIMIT);
        assert_eq!(
            entries[0],
            (
                key(101),
                Prior {
                    peak_us: 500_000,
                    late_runs: 1
                }
            )
        );
        assert_eq!(entries[1].0, key(0));
        assert_eq!(entries[LIMIT - 1].0, key(62));
    }

    #[test]
    fn reuse_keeps_successful_preloads_and_counts_repeated_late_runs() {
        let prior = Prior {
            peak_us: 100_000,
            late_runs: 2,
        };
        let mut plan = Plan::default();
        plan.observe(&key(1), 3, 0, false, Some(prior));
        plan.observe(&key(2), 4, 90_000, false, Some(prior));
        plan.observe(&key(3), u64::MAX, 999_999, true, Some(prior));
        assert_eq!(plan.late, 1);
        assert_eq!(plan.reused, 2);
        assert_eq!(
            plan.entries(),
            vec![
                (
                    key(2),
                    Prior {
                        peak_us: 100_000,
                        late_runs: 3
                    }
                ),
                (key(1), prior),
            ]
        );
    }

    #[test]
    fn drops_without_elapsed_budget_still_learn_but_ready_unknowns_do_not() {
        let mut plan = Plan::default();
        plan.observe(&key(1), 2, 0, true, None);
        plan.observe(&key(2), 2, MIN_WAIT_US - 1, false, None);
        plan.observe(&key(3), 2, 0, false, None);
        plan.observe("bad", 2, MIN_WAIT_US, false, None);
        assert_eq!(
            plan.entries(),
            vec![(
                key(1),
                Prior {
                    peak_us: 0,
                    late_runs: 1
                }
            )]
        );
    }

    #[test]
    fn rank_is_deterministic_and_counters_saturate() {
        let prior = Prior {
            peak_us: u64::MAX,
            late_runs: u32::MAX,
        };
        let mut a = Plan::default();
        let mut b = Plan::default();
        for i in 0..100 {
            a.observe(&key(i), 7, u64::MAX, true, Some(prior));
        }
        for i in (0..100).rev() {
            b.observe(&key(i), 7, u64::MAX, true, Some(prior));
        }
        let entries = a.entries();
        assert_eq!(entries, b.entries());
        assert_eq!(entries[0], (key(0), prior));
        assert_eq!(entries.last().unwrap().0, key(63));
    }

    #[test]
    fn damaged_duplicate_truncated_and_oversized_history_is_rejected() {
        let line = format!("{} 5000 2\n", key(1));
        assert_eq!(
            parse(&line, false).unwrap()[&key(1)],
            Prior {
                peak_us: 5000,
                late_runs: 2
            }
        );
        for body in [
            line.trim_end().to_owned(),
            line.repeat(2),
            line.repeat(LIMIT + 1),
            format!("{} -1 2\n", key(1)),
            format!("{} 2 4294967296\n", key(1)),
            format!("{} 2 1 extra\n", key(1)),
            format!("{} 2 1\n", "A".repeat(32)),
            "x".repeat(MAX_BYTES + 1),
        ] {
            assert!(parse(&body, false).is_none());
        }
        let too_many: String = (0..=LIMIT).map(|i| format!("{} 2 1\n", key(i))).collect();
        assert!(parse(&too_many, false).is_none());
    }

    #[test]
    fn bounded_disk_round_trip_migrates_legacy_and_ignores_interrupted_write() {
        let dir = std::env::temp_dir().join(format!(
            "orbit-r9-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        assert!(read(&dir).is_empty());
        fs::write(dir.join(LEGACY_FILE), format!("{}\n", key(1))).unwrap();
        assert_eq!(read(&dir)[&key(1)], Prior::default());
        let prior = Prior {
            peak_us: u64::MAX,
            late_runs: u32::MAX,
        };
        let all: Vec<_> = (0..LIMIT).map(|i| (key(i), prior)).collect();
        publish(&dir, &all).unwrap();
        assert_eq!(read(&dir).len(), LIMIT);
        publish(&dir, &[(key(3), prior)]).unwrap();
        fs::write(dir.join(format!("{FILE}.interrupted.tmp")), "partial").unwrap();
        assert_eq!(read(&dir), HashMap::from([(key(3), prior)]));
        fs::write(dir.join(FILE), "partial").unwrap();
        assert!(read(&dir).is_empty());
        fs::remove_dir_all(dir).unwrap();
    }
}
