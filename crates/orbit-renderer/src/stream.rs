//! Replay one submission at a time, without a frame-end flush. This is a
//! transcript of work and observable cuts, not a scheduler or a device queue.

use crate::Use;
use crate::packet::{Bindings, ListKey, LogicalQueue, Packet, RecordedUse, ResolveError};
use std::collections::BTreeMap;

pub type Part = Vec<Packet<RecordedUse>>;

/// Standalone packets allow queue operations and layer work between executions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Execute(ListKey),
    Standalone(Packet<RecordedUse>),
}

/// Uniquely identifies one execution within a submission, even on replay
/// of the same recording. The ordinal counts executions, not standalone items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Execution {
    pub list: ListKey,
    pub ordinal: usize,
}

/// Empty lists and parts still have boundaries. Packet order is exactly the
/// order supplied by the adapter, including cuts inside a part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    BeginList(Execution),
    BeginPart(usize),
    Packet(Packet<Use>),
    EndPart(usize),
    EndList(Execution),
}

/// The stable event address is (submission sequence, event slice index).
/// Neither number denotes a fence or a completion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Submission {
    sequence: u64,
    queue: LogicalQueue,
    events: Vec<Event>,
}

impl Submission {
    pub fn sequence(&self) -> u64 {
        self.sequence
    }

    pub fn queue(&self) -> LogicalQueue {
        self.queue
    }

    pub fn events(&self) -> &[Event] {
        &self.events
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamError {
    GenerationExhausted,
    SequenceExhausted,
    InvalidList(ListKey),
    Resolve {
        item: usize,
        /// Part and packet indices, or None for a standalone packet.
        location: Option<(usize, usize)>,
        cause: ResolveError,
    },
}

/// One stream spans all logical queues and frame boundaries of a session.
/// It retains only current recordings, not a growing history of submissions.
#[derive(Default)]
pub struct Stream {
    generation: u64,
    sequence: u64,
    lists: BTreeMap<u64, (ListKey, Vec<Part>)>,
}

impl Stream {
    /// Install a closed list. Replacing an ID invalidates its previous key.
    /// Generation allocation is session-wide so a removed ID cannot revive.
    pub fn record(&mut self, id: u64, parts: Vec<Part>) -> Result<ListKey, StreamError> {
        self.generation = self
            .generation
            .checked_add(1)
            .ok_or(StreamError::GenerationExhausted)?;
        let key = ListKey {
            id,
            generation: self.generation,
        };
        self.lists.insert(id, (key, parts));
        Ok(key)
    }

    /// Invalidate immediately when the title resets or destroys a list.
    /// An old reset cannot discard a newer recording of the same ID.
    pub fn reset(&mut self, key: ListKey) -> Result<(), StreamError> {
        self.parts(key)?;
        self.lists.remove(&key.id);
        Ok(())
    }

    fn parts(&self, key: ListKey) -> Result<&[Part], StreamError> {
        match self.lists.get(&key.id) {
            Some((current, parts)) if *current == key => Ok(parts),
            _ => Err(StreamError::InvalidList(key)),
        }
    }

    /// Resolve the entire input against one immutable snapshot. Never publish
    /// a partial submission or consume a sequence number on rejection. The
    /// caller owns the backing and payload leases identified by the result.
    pub fn submit(
        &mut self,
        queue: LogicalQueue,
        items: &[Item],
        bindings: &Bindings,
    ) -> Result<Submission, StreamError> {
        let sequence = self
            .sequence
            .checked_add(1)
            .ok_or(StreamError::SequenceExhausted)?;
        let mut events = Vec::new();
        let mut ordinal = 0;
        for (item, input) in items.iter().enumerate() {
            let resolve = |packet: &Packet<RecordedUse>, location| {
                packet
                    .resolve(bindings)
                    .map(Event::Packet)
                    .map_err(|cause| StreamError::Resolve {
                        item,
                        location,
                        cause,
                    })
            };
            match input {
                Item::Standalone(packet) => events.push(resolve(packet, None)?),
                Item::Execute(list) => {
                    let parts = self.parts(*list)?;
                    let execution = Execution {
                        list: *list,
                        ordinal,
                    };
                    ordinal += 1;
                    events.push(Event::BeginList(execution));
                    for (part, packets) in parts.iter().enumerate() {
                        events.push(Event::BeginPart(part));
                        for (index, packet) in packets.iter().enumerate() {
                            events.push(resolve(packet, Some((part, index)))?);
                        }
                        events.push(Event::EndPart(part));
                    }
                    events.push(Event::EndList(execution));
                }
            }
        }
        self.sequence = sequence;
        Ok(Submission {
            sequence,
            queue,
            events,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Queue;
    use crate::packet::{Binding, Cut, Phase, Work};

    const GRAPHICS: LogicalQueue = LogicalQueue {
        class: Queue::Graphics,
        index: 0,
    };

    #[test]
    fn no_partial_publish_or_sequence_gap_on_lookup_failure() {
        let mut stream = Stream::default();
        let binding = Binding(99);
        let late = Packet::Work(Work {
            phase: Phase::Body,
            payload: 10,
            opaque: false,
            uses: vec![RecordedUse::Late {
                binding,
                access: crate::Access::Read,
                subresources: (0, 0),
            }],
        });
        let mark = Packet::Cut(Cut::BottomMark(1));
        let list = stream
            .record(7, vec![vec![], vec![mark.clone(), late.clone()]])
            .unwrap();
        let first = Item::Standalone(mark);
        let bindings = Bindings::new();
        let cause = ResolveError::Missing(binding);
        assert_eq!(
            stream.submit(GRAPHICS, &[first.clone(), Item::Execute(list)], &bindings),
            Err(StreamError::Resolve {
                item: 1,
                location: Some((1, 1)),
                cause
            })
        );
        assert_eq!(
            stream.submit(GRAPHICS, &[Item::Standalone(late)], &bindings),
            Err(StreamError::Resolve {
                item: 0,
                location: None,
                cause
            })
        );
        let accepted = stream.submit(GRAPHICS, &[first], &bindings).unwrap();
        assert_eq!(accepted.sequence(), 1);
        assert_eq!(
            accepted.events(),
            &[Event::Packet(Packet::Cut(Cut::BottomMark(1)))]
        );
    }

    #[test]
    fn stale_keys_cannot_execute_or_reset_a_replacement() {
        let mut stream = Stream::default();
        let old = stream.record(5, vec![]).unwrap();
        let current = stream.record(5, vec![]).unwrap();
        let bindings = Bindings::new();
        assert_eq!(stream.reset(old), Err(StreamError::InvalidList(old)));
        assert_eq!(
            stream.submit(
                GRAPHICS,
                &[Item::Execute(current), Item::Execute(old)],
                &bindings
            ),
            Err(StreamError::InvalidList(old))
        );
        let result = stream
            .submit(GRAPHICS, &[Item::Execute(current)], &bindings)
            .unwrap();
        let exec = Execution {
            list: current,
            ordinal: 0,
        };
        assert_eq!(result.sequence(), 1);
        assert_eq!(
            result.events(),
            &[Event::BeginList(exec), Event::EndList(exec)]
        );
    }

    #[test]
    fn counters_never_wrap_or_replace_on_exhaustion() {
        let mut stream = Stream {
            generation: u64::MAX - 1,
            sequence: u64::MAX - 1,
            ..Default::default()
        };
        let key = stream.record(2, vec![]).unwrap();
        assert_eq!(
            stream.record(2, vec![]),
            Err(StreamError::GenerationExhausted)
        );
        let result = stream
            .submit(GRAPHICS, &[Item::Execute(key)], &Bindings::new())
            .unwrap();
        assert_eq!(result.sequence(), u64::MAX);
        assert_eq!(
            stream.submit(GRAPHICS, &[], &Bindings::new()),
            Err(StreamError::SequenceExhausted)
        );
    }
}
