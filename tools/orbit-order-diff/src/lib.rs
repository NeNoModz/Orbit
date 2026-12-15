//! Offline only. Parse complete canonical traces and compare without planning,
//! sorting, merging, executing, or making any equivalence assumptions.
#![forbid(unsafe_code)]

use orbit_renderer::packet::{Cut, Packet};
use orbit_renderer::stream::{Event, Submission};
use std::fmt::Write;

const MAGIC: &str = "orbit-order-v1";

/// Serialize the ordered projection of one complete Stream session. Resource
/// identities, timings and byte content are deliberately outside this format.
pub fn encode(submissions: &[Submission]) -> String {
    let mut out = format!("{MAGIC}\n");
    for s in submissions {
        writeln!(
            out,
            "submit {} {:?} {}",
            s.sequence(),
            s.queue().class,
            s.queue().index
        )
        .unwrap();
        for event in s.events() {
            match event {
                Event::BeginList(x) => writeln!(
                    out,
                    "list {} {} {}",
                    x.list.id, x.list.generation, x.ordinal
                ),
                Event::EndList(_) => writeln!(out, "end-list"),
                Event::BeginPart(n) => writeln!(out, "part {n}"),
                Event::EndPart(_) => writeln!(out, "end-part"),
                Event::Packet(Packet::Work(w)) => writeln!(
                    out,
                    "work {:?} {} {}",
                    w.phase,
                    w.payload,
                    u8::from(w.opaque)
                ),
                Event::Packet(Packet::Cut(cut)) => match cut {
                    Cut::Wait(f) => writeln!(out, "wait {} {}", f.fence, f.value),
                    Cut::Signal(f) => writeln!(out, "signal {} {}", f.fence, f.value),
                    Cut::MemoryWait(id) => writeln!(out, "memory-wait {id}"),
                    Cut::BottomMark(id) => writeln!(out, "mark {id}"),
                    Cut::CpuObserve(id) => writeln!(out, "observe {id}"),
                    Cut::External(id) => writeln!(out, "external {id}"),
                    Cut::Present(id) => writeln!(out, "present {id}"),
                },
            }
            .unwrap();
        }
        writeln!(out, "end-submit").unwrap();
    }
    writeln!(out, "finish {}", submissions.len()).unwrap();
    out
}

#[derive(PartialEq, Eq)]
enum Scope {
    Outside,
    Submission,
    List,
    Part,
    Finished,
}

fn number(v: &str) -> Option<u64> {
    if !v.bytes().all(|b| b.is_ascii_digit()) || (v.len() > 1 && v.starts_with('0')) {
        return None;
    }
    v.parse().ok()
}

fn validate(text: &str) -> Result<usize, String> {
    use Scope::*;
    let mut scope = Outside;
    let mut submissions = 0u64;
    let mut ordinal = 0;
    let mut part = 0;
    let mut events = 0;
    let mut lines = text.lines();
    if lines.next() != Some(MAGIC) {
        return Err("expected orbit-order-v1 at line 1".into());
    }
    for (i, line) in lines.enumerate() {
        let packet = matches!(scope, Submission | Part);
        let fields: Vec<_> = line.split(' ').collect();
        match fields.as_slice() {
            ["submit", seq, "Graphics" | "Compute" | "Copy", index]
                if scope == Outside
                    && number(seq) == Some(submissions + 1)
                    && number(index).is_some_and(|n| u32::try_from(n).is_ok()) =>
            {
                scope = Submission;
                submissions += 1;
                ordinal = 0;
            }
            ["list", id, generation, occurrence]
                if scope == Submission
                    && number(id).is_some()
                    && number(generation).is_some_and(|n| n != 0)
                    && number(occurrence) == Some(ordinal) =>
            {
                scope = List;
                ordinal += 1;
                part = 0;
            }
            ["part", n] if scope == List && number(n) == Some(part) => {
                scope = Part;
                part += 1;
            }
            ["end-part"] if scope == Part => scope = List,
            ["end-list"] if scope == List => scope = Submission,
            ["end-submit"] if scope == Submission => scope = Outside,
            [
                "work",
                "Setup" | "Upload" | "Prelude" | "Body" | "Copyback",
                id,
                "0" | "1",
            ] if packet && number(id).is_some() => events += 1,
            ["wait" | "signal", fence, value]
                if packet && number(fence).is_some() && number(value).is_some() =>
            {
                events += 1
            }
            [
                "memory-wait" | "mark" | "observe" | "external" | "present",
                id,
            ] if packet && number(id).is_some() => events += 1,
            ["finish", n] if scope == Outside && events != 0 && number(n) == Some(submissions) => {
                scope = Finished
            }
            _ => {
                return Err(format!(
                    "invalid event, order or boundary at line {}: {line}",
                    i + 2
                ));
            }
        }
    }
    if scope != Finished {
        return Err("incomplete evidence: missing finish".into());
    }
    Ok(events)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Difference {
    Invalid(String),
    Mismatch {
        line: usize,
        reference: String,
        candidate: String,
    },
}

pub fn compare(reference: &str, candidate: &str) -> Result<usize, Difference> {
    let count = validate(reference).map_err(|e| Difference::Invalid(format!("reference: {e}")))?;
    validate(candidate).map_err(|e| Difference::Invalid(format!("candidate: {e}")))?;
    // A valid trace ends in exactly one finish record, so unequal lengths
    // necessarily differ at or before the shorter trace's finish.
    for (i, (left, right)) in reference.lines().zip(candidate.lines()).enumerate() {
        if left != right {
            return Err(Difference::Mismatch {
                line: i + 1,
                reference: left.into(),
                candidate: right.into(),
            });
        }
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use orbit_renderer::Queue;
    use orbit_renderer::packet::{Bindings, FenceValue, LogicalQueue, Phase, Work};
    use orbit_renderer::stream::{Item, Stream};

    const GOLDEN: &str = include_str!("../sample.order");
    #[test]
    fn public_stream_export_matches_hand_written_evidence() {
        let mut stream = Stream::default();
        let work = |phase, payload| {
            Packet::Work(Work {
                phase,
                payload,
                uses: vec![],
                opaque: true,
            })
        };
        let key = stream
            .record(
                7,
                vec![
                    vec![
                        work(Phase::Prelude, 1),
                        work(Phase::Body, 2),
                        Packet::Cut(Cut::BottomMark(3)),
                    ],
                    vec![Packet::Cut(Cut::MemoryWait(9)), work(Phase::Copyback, 4)],
                ],
            )
            .unwrap();
        let fence = FenceValue {
            fence: 8,
            value: 42,
        };
        let a = stream
            .submit(
                LogicalQueue {
                    class: Queue::Compute,
                    index: 2,
                },
                &[
                    Item::Execute(key),
                    Item::Execute(key),
                    Item::Standalone(Packet::Cut(Cut::Signal(fence))),
                ],
                &Bindings::new(),
            )
            .unwrap();
        let b = stream
            .submit(
                LogicalQueue {
                    class: Queue::Graphics,
                    index: 0,
                },
                &[
                    Item::Standalone(Packet::Cut(Cut::Wait(fence))),
                    Item::Standalone(Packet::Cut(Cut::Present(1))),
                ],
                &Bindings::new(),
            )
            .unwrap();
        assert_eq!(compare(GOLDEN, &encode(&[a, b])), Ok(13));
    }

    #[test]
    fn valid_evidence_reports_first_difference_even_with_same_counts() {
        // Autocrlf checkouts must still mutate the multiline event pair.
        let lf = GOLDEN.replace("\r\n", "\n");
        for (before, after) in [
            ("list 7 1 0", "list 7 2 0"),
            ("Compute 2", "Compute 3"),
            ("wait 8 42", "wait 9 42"),
            ("work Body 2 1\nmark 3", "mark 3\nwork Body 2 1"),
            ("Copyback", "Upload"),
            ("present 1", "external 1"),
            ("present 1", "present 1\npresent 1"),
            (
                "present 1",
                "present 1\nend-submit\nsubmit 3 Copy 0\nobserve 2",
            ),
        ] {
            let mut changed = lf.replacen(before, after, 1);
            assert_ne!(changed, lf, "fixture did not contain {before:?}");
            if after.contains("submit 3") {
                changed = changed.replace("finish 2", "finish 3");
            }
            assert!(matches!(
                compare(GOLDEN, &changed),
                Err(Difference::Mismatch { .. })
            ));
        }
        assert_eq!(compare(&lf, &lf.replace('\n', "\r\n")), Ok(13));
    }

    #[test]
    fn identical_bad_files_never_count_as_a_match() {
        for bad in [
            String::new(),
            GOLDEN.replace("finish 2", ""),
            GOLDEN.replace("part 1", "part 2"),
            GOLDEN.replace("end-part", "end-list"),
            GOLDEN.replace("list 7 1 1", "list 7 1 0"),
            GOLDEN.replace("mark 3", "mark -3"),
            GOLDEN.replace("submit 2", "submit 3"),
            GOLDEN.replace("present 1", "unknown 1"),
            GOLDEN.replace("finish 2", "finish 2\nobserve 1"),
            "orbit-order-v1\nfinish 0".into(),
        ] {
            assert!(matches!(compare(&bad, &bad), Err(Difference::Invalid(_))));
        }
    }
}
