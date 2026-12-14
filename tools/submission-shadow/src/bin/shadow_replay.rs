//! Replay a recorded frame file or stdin and print the shadow plan.
//!
//! Record format (one directive per line, `#` comments):
//!   SUB <gfx|cmp> <buffers> [w=<gfx|cmp>:<producer>,...]
//!   BUF <label> [r=<resource>,...] [w=<resource>,...] [--opaque]
//!
//! `SUB` appends a submission to its queue in file order (per-queue order
//! is what the plan needs). `w=` waits reference producer submissions by
//! index on the producer queue. `BUF` attaches a command buffer to the
//! most recent `SUB`. Example:
//!
//!   SUB cmp 1
//!   BUF upload w=tex0
//!   SUB gfx 2 -
//!   BUF copy r=albedo w=resolved
//!   BUF tonemap r=resolved w=swap
//!   SUB gfx 1 w=cmp:0
//!   BUF draw r=tex0 w=swap
//!
//! Exit code is 1 when the plan fails validation, 0 otherwise.

use orbit_shadow::model::{Buffer, Frame, Queue, Submission, Wait};
use orbit_shadow::report::ShadowReport;
use std::io::Read as _;

fn parse(text: &str) -> Result<Frame, String> {
    let mut frame = Frame::default();
    let mut current: Option<Queue> = None;
    for (line_number, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        match parts.next() {
            // Frame marker from the aurora_shadow hook: grouping only.
            Some("END") => {
                if parts.next().is_none() {
                    return Err(format!("line {}: END needs a marker", line_number + 1));
                }
            }
            Some("SUB") => {
                let queue = match parts.next() {
                    Some("gfx") => Queue::Graphics,
                    Some("cmp") => Queue::Compute,
                    other => return Err(format!("line {}: bad queue {other:?}", line_number + 1)),
                };
                let buffers_expect: usize = parts
                    .next()
                    .and_then(|n| n.parse().ok())
                    .ok_or_else(|| format!("line {}: missing buffer count", line_number + 1))?;
                let mut submission = Submission::default();
                for token in parts {
                    if token == "-" {
                        continue;
                    }
                    let Some(spec) = token.strip_prefix("w=") else {
                        return Err(format!("line {}: unknown token {token:?}", line_number + 1));
                    };
                    if let Some(external) = spec.strip_suffix("@ext") {
                        // Wait on a fence outside the observed submissions
                        // (e.g. the relay fetch): an edge with no producer.
                        let wait_queue = match external {
                            "gfx" => Queue::Graphics,
                            "cmp" => Queue::Compute,
                            other => {
                                return Err(format!(
                                    "line {}: bad external queue {other:?}",
                                    line_number + 1
                                ));
                            }
                        };
                        submission.waits.push(Wait {
                            queue: wait_queue,
                            producer: None,
                            debug_only: false,
                        });
                        continue;
                    }
                    for edge in spec.split(',') {
                        let (queue_name, index) = edge.split_once(':').ok_or_else(|| {
                            format!("line {}: bad wait {edge:?}", line_number + 1)
                        })?;
                        let wait_queue = match queue_name {
                            "gfx" => Queue::Graphics,
                            "cmp" => Queue::Compute,
                            other => {
                                return Err(format!(
                                    "line {}: bad wait queue {other:?}",
                                    line_number + 1
                                ));
                            }
                        };
                        let producer: u64 = index.parse().map_err(|_| {
                            format!("line {}: bad producer {index:?}", line_number + 1)
                        })?;
                        submission.waits.push(Wait {
                            queue: wait_queue,
                            producer: Some(producer),
                            debug_only: false,
                        });
                    }
                }
                submission.buffers.reserve(buffers_expect);
                frame.queues[queue as usize].push(submission);
                current = Some(queue);
            }
            Some("BUF") => {
                let queue = current.ok_or("BUF before SUB")?;
                let mut label = None;
                let mut reads = Vec::new();
                let mut writes = Vec::new();
                let mut opaque = false;
                for token in parts {
                    if token == "--opaque" {
                        opaque = true;
                    } else if let Some(list) = token.strip_prefix("r=") {
                        reads.extend(list.split(',').map(str::to_owned));
                    } else if let Some(list) = token.strip_prefix("w=") {
                        writes.extend(list.split(',').map(str::to_owned));
                    } else if label.is_none() {
                        label = Some(token.to_owned());
                    } else {
                        return Err(format!("line {}: extra token {token:?}", line_number + 1));
                    }
                }
                let Some(label) = label else {
                    return Err(format!("line {}: BUF needs a label", line_number + 1));
                };
                let buffer = if opaque {
                    Buffer::opaque(label)
                } else {
                    Buffer::known(label, reads, writes)
                };
                frame.queues[queue as usize]
                    .last_mut()
                    .ok_or("BUF before SUB")?
                    .buffers
                    .push(buffer);
            }
            other => {
                return Err(format!(
                    "line {}: unknown directive {other:?}",
                    line_number + 1
                ));
            }
        }
    }
    Ok(frame)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let text = match args.as_slice() {
        [] => {
            let mut buf = String::new();
            std::io::stdin()
                .read_to_string(&mut buf)
                .expect("read stdin");
            buf
        }
        [path] => std::fs::read_to_string(path).expect("read record file"),
        _ => {
            eprintln!("usage: shadow_replay [record-file]");
            std::process::exit(2);
        }
    };
    let frame = match parse(&text) {
        Ok(frame) => frame,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(2);
        }
    };
    let report = ShadowReport::analyze(&frame);
    print!("{}", report.render());
    if !report.violations.is_empty() {
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_documented_example() {
        let record = "\
SUB cmp 1
BUF upload w=tex0
SUB gfx 2 -
BUF copy r=albedo w=resolved
BUF tonemap r=resolved w=swap
SUB gfx 1 w=cmp:0
BUF draw r=tex0 w=swap
";
        let frame = parse(record).unwrap();
        assert_eq!(frame.submissions(Queue::Graphics).len(), 2);
        assert_eq!(frame.submissions(Queue::Compute).len(), 1);
        let report = ShadowReport::analyze(&frame);
        assert!(report.violations.is_empty());
        // gfx:0 has no wait but is consumed? no: cmp waits nothing, gfx:1
        // waits on cmp. gfx:0 -> gfx:1 merge is blocked by gfx:1's wait.
        assert!(report.plan.merges.is_empty());
    }

    #[test]
    fn parses_the_aurora_shadow_hook_format() {
        // Record lines as the aurora_shadow hook formats them, after the
        // documented `cut` drops the `AURORA_SHADOW ` prefix.
        let record = "\
SUB gfx 2
SUB cmp 1
#covered gfx
SUB gfx 1 w=cmp:0
END gfx 300
SUB cmp 2 w=gfx@ext
";
        let frame = parse(record).unwrap();
        assert_eq!(frame.submissions(Queue::Graphics).len(), 2);
        assert_eq!(frame.submissions(Queue::Compute).len(), 2);
        // cmp:1 has a relay wait on the graphics queue with no producer.
        let cmp = &frame.submissions(Queue::Compute)[1];
        assert_eq!(cmp.waits.len(), 1);
        assert_eq!(cmp.waits[0].queue, Queue::Graphics);
        assert_eq!(cmp.waits[0].producer, None);
        let report = ShadowReport::analyze(&frame);
        assert!(report.violations.is_empty());
    }
}
