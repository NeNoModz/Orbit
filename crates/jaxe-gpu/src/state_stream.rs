//! Bounded, ordered value-only commands for deferred list state.
//!
//! This buffer does not own a host list, refer to title memory, or schedule
//! work. The caller drains it before changing the associated recording.

const CAPACITY: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Constant {
        compute: bool,
        slot: u32,
        value: u32,
        offset: u32,
    },
    View {
        compute: bool,
        slot: u32,
        address: u64,
        size: u64,
    },
}

pub(crate) struct Buffer {
    commands: Vec<Command>,
}

impl Buffer {
    pub(crate) fn new() -> Self {
        Self { commands: Vec::with_capacity(CAPACITY) }
    }

    /// A full stream is unchanged; the caller must drain and retry the
    /// returned command before accepting any later command.
    pub(crate) fn push(&mut self, command: Command) -> Result<(), Command> {
        if self.commands.len() == CAPACITY {
            return Err(command);
        }
        self.commands.push(command);
        Ok(())
    }

    /// Commands are replayed FIFO. Keep capacity for the next recording.
    pub(crate) fn drain(&mut self) -> std::vec::Drain<'_, Command> {
        self.commands.drain(..)
    }

    /// Discard an abandoned recording without executing its commands.
    pub(crate) fn clear(&mut self) {
        self.commands.clear();
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }
}

/// Production readiness, overflow and reset logic, independent of GPU objects.
pub(crate) struct Pending {
    ready: std::sync::atomic::AtomicBool,
    buffer: std::sync::Mutex<Buffer>,
}
impl Pending {
    pub(crate) fn new() -> Self {
        Self { ready: std::sync::atomic::AtomicBool::new(false), buffer: std::sync::Mutex::new(Buffer::new()) }
    }
    pub(crate) fn enqueue(&self, command: Command, replay: impl FnOnce(std::vec::Drain<'_, Command>)) {
        let mut buffer = self.buffer.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(command) = buffer.push(command) {
            replay(buffer.drain());
            buffer.push(command).expect("drained state stream has capacity");
        }
        self.ready.store(true, std::sync::atomic::Ordering::Release);
    }
    pub(crate) fn flush(&self, replay: impl FnOnce(std::vec::Drain<'_, Command>)) {
        if !self.ready.load(std::sync::atomic::Ordering::Acquire) { return; }
        let mut buffer = self.buffer.lock().unwrap_or_else(|e| e.into_inner());
        if !buffer.is_empty() { replay(buffer.drain()); }
        self.ready.store(false, std::sync::atomic::Ordering::Release);
    }
    pub(crate) fn discard(&self) {
        let mut buffer = self.buffer.lock().unwrap_or_else(|e| e.into_inner());
        buffer.clear();
        self.ready.store(false, std::sync::atomic::Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn constant(compute: bool, value: u32) -> Command {
        Command::Constant { compute, slot: 3, value, offset: 1 }
    }

    fn view(compute: bool, address: u64, size: u64) -> Command {
        Command::View { compute, slot: 3, address, size }
    }

    #[test]
    fn full_returns_exact_command_without_losing_or_reordering_existing_work() {
        let mut buffer = Buffer::new();
        for value in 0..CAPACITY as u32 {
            buffer.push(constant(value % 2 == 0, value)).unwrap();
        }
        let overflow = Command::View { compute: true, slot: u32::MAX, address: u64::MAX, size: 45 };
        assert_eq!(buffer.push(overflow), Err(overflow));
        assert!(buffer.drain().eq((0..CAPACITY as u32).map(|value| constant(value % 2 == 0, value))));
        assert!(buffer.is_empty());
        buffer.push(overflow).unwrap();
        assert!(buffer.drain().eq([overflow]));
    }

    #[test]
    fn fifo_preserves_compute_and_graphics_order() {
        let mut buffer = Buffer::new();
        let commands = [constant(true, 1), view(false, 2, 0), constant(false, 3), view(true, 4, 16)];
        for command in commands {
            buffer.push(command).unwrap();
        }
        assert!(buffer.drain().eq(commands));
        assert!(buffer.is_empty());
    }

    #[test]
    fn copies_values_at_recording_time() {
        let mut buffer = Buffer::new();
        let mut value = 41;
        let mut address = 0x1000;
        buffer.push(constant(false, value)).unwrap();
        buffer.push(view(true, address, 8)).unwrap();
        value = 42;
        address = 0x2000;
        buffer.push(constant(false, value)).unwrap();
        buffer.push(view(true, address, 8)).unwrap();
        assert!(buffer.drain().eq([
            constant(false, 41), view(true, 0x1000, 8),
            constant(false, 42), view(true, 0x2000, 8),
        ]));
    }

    #[test]
    fn abandoned_reset_discards_pending_state() {
        let mut buffer = Buffer::new();
        buffer.push(constant(false, 99)).unwrap();
        buffer.push(view(true, 15, 64)).unwrap();
        buffer.clear();
        assert!(buffer.is_empty());
        buffer.push(constant(false, 7)).unwrap();
        assert!(buffer.drain().eq([constant(false, 7)]));
    }

    #[test]
    fn drain_between_parts_keeps_generation_and_replay_order() {
        let mut buffer = Buffer::new();
        let capacity = buffer.commands.capacity();
        let mut replay = Vec::new();
        buffer.push(constant(false, 1)).unwrap();
        buffer.push(view(true, 2, 4)).unwrap();
        replay.extend(buffer.drain().map(|command| (0, command)));
        // Synchronous cut/reset boundary: the next part uses a new host
        // list. No earlier command should arrive in the later part.
        assert!(buffer.is_empty());
        buffer.push(view(false, 3, 8)).unwrap();
        replay.extend(buffer.drain().map(|command| (1, command)));
        assert_eq!(replay, [
            (0, constant(false, 1)),
            (0, view(true, 2, 4)),
            (1, view(false, 3, 8)),
        ]);
        assert_eq!(buffer.commands.capacity(), capacity);
    }
}

#[cfg(test)]
mod pending_tests {
    use super::*;
    fn command(value: u32) -> Command {
        Command::Constant { compute: value % 2 == 0, slot: 0, value, offset: 0 }
    }
    #[test]
    fn overflow_flush_and_next_boundary_keep_every_command_once() {
        let pending = Pending::new(); let mut applied = Vec::new();
        for value in 0..(CAPACITY as u32 * 3 + 7) {
            pending.enqueue(command(value), |drain| applied.extend(drain));
        }
        assert!(pending.ready.load(std::sync::atomic::Ordering::Acquire));
        pending.flush(|drain| applied.extend(drain));
        assert_eq!(applied, (0..(CAPACITY as u32 * 3 + 7)).map(command).collect::<Vec<_>>());
        assert!(!pending.ready.load(std::sync::atomic::Ordering::Acquire));
        pending.flush(|_| panic!("empty boundary must not lock draw state"));
    }
    #[test]
    fn reset_discards_old_generation_and_boundary_observes_new_values() {
        let pending = Pending::new(); let mut observed = Vec::new();
        pending.enqueue(command(1), |_| panic!("not full"));
        pending.discard();
        pending.flush(|_| panic!("abandoned recording must not replay"));
        pending.enqueue(command(2), |_| panic!("not full"));
        pending.flush(|drain| observed.extend(drain));
        pending.enqueue(command(3), |_| panic!("not full"));
        pending.flush(|drain| observed.extend(drain));
        assert_eq!(observed, vec![command(2), command(3)]);
    }
}
