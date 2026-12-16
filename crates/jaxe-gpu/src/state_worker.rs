//! Owned value-command replay on one worker, with a bounded handoff queue.
//!
//! The caller serializes batches for each state and waits before using,
//! resetting, detaching or releasing it. No title pointers or host-list
//! references cross this queue.

use std::sync::{Arc, Mutex, mpsc};

use crate::state_stream::Command;

const QUEUE_CAPACITY: usize = 64;

pub(crate) struct Worker<T> {
    sender: mpsc::SyncSender<Job<T>>,
    apply: fn(&mut T, Command),
}

pub(crate) struct Ticket {
    done: mpsc::Receiver<Result<(), String>>,
}

impl Ticket {
    pub(crate) fn wait(self) -> Result<(), String> {
        self.done.recv().map_err(|_| "state worker disconnected before completing its batch".to_owned())?
    }
}

struct Job<T> {
    state: Arc<Mutex<T>>,
    commands: Vec<Command>,
    apply: fn(&mut T, Command),
    done: mpsc::Sender<Result<(), String>>,
}

impl<T> Job<T> {
    fn run(self) {
        let Self { state, commands, apply, done } = self;
        // The closure owns the Arc. Its guard and Arc disappear both on
        // normal return and on unwind, before completion can be observed.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let mut state = state.lock().map_err(|_| "deferred state was poisoned".to_owned())?;
            for command in commands {
                apply(&mut *state, command);
            }
            Ok(())
        }));
        let result = match result {
            Ok(result) => result,
            Err(payload) => {
                let message = payload.downcast_ref::<String>().map(String::as_str)
                    .or_else(|| payload.downcast_ref::<&str>().copied())
                    .unwrap_or("unknown panic");
                Err(format!("deferred state replay panicked: {message}"))
            }
        };
        // Even an abandoned ticket does not cancel its job.
        let _ = done.send(result);
    }
}

impl<T: Send + 'static> Worker<T> {
    pub(crate) fn new(apply: fn(&mut T, Command)) -> std::io::Result<Self> {
        let (sender, receiver) = mpsc::sync_channel::<Job<T>>(QUEUE_CAPACITY);
        std::thread::Builder::new().name("orbit-state".to_owned()).spawn(move || {
            while let Ok(job) = receiver.recv() {
                job.run();
            }
        })?;
        Ok(Self { sender, apply })
    }

    /// Transfer an owned batch. If the shared queue cannot accept it,
    /// execute it inline instead; no command is dropped by queue pressure.
    /// The caller must finish the previous ticket for this state first.
    pub(crate) fn submit(&self, state: Arc<Mutex<T>>, commands: Vec<Command>) -> Ticket {
        let (done, receiver) = mpsc::channel();
        let job = Job { state, commands, apply: self.apply, done };
        match self.sender.try_send(job) {
            Ok(()) => {}
            Err(mpsc::TrySendError::Full(job) | mpsc::TrySendError::Disconnected(job)) => job.run(),
        }
        Ticket { done: receiver }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn constant(value: u32) -> Command {
        Command::Constant { compute: false, slot: 1, value, offset: 0 }
    }

    fn view(value: u64) -> Command {
        Command::View { compute: true, slot: 2, address: value, size: 16 }
    }

    fn record(state: &mut Vec<Command>, command: Command) {
        state.push(command);
    }

    #[test]
    fn actual_worker_preserves_fifo_and_releases_arc_before_ticket() {
        let worker = Worker::new(record).unwrap();
        let state = Arc::new(Mutex::new(Vec::new()));
        let commands = vec![constant(3), view(9), constant(4)];
        worker.submit(state.clone(), commands.clone()).wait().unwrap();
        assert_eq!(Arc::strong_count(&state), 1);
        assert_eq!(*state.lock().unwrap(), commands);
        worker.submit(state.clone(), vec![view(10)]).wait().unwrap();
        assert_eq!(*state.lock().unwrap(), [constant(3), view(9), constant(4), view(10)]);
        assert_eq!(Arc::strong_count(&state), 1);
    }

    #[test]
    fn full_queue_executes_inline() {
        // A rendezvous channel and no receiving thread guarantees Full.
        let (sender, _receiver) = mpsc::sync_channel::<Job<Vec<Command>>>(0);
        let worker = Worker { sender, apply: record };
        let state = Arc::new(Mutex::new(Vec::new()));
        let commands = vec![view(5), constant(6)];
        let ticket = worker.submit(state.clone(), commands.clone());
        assert_eq!(Arc::strong_count(&state), 1);
        ticket.wait().unwrap();
        assert_eq!(*state.lock().unwrap(), commands);
    }

    #[test]
    fn disconnected_queue_executes_inline() {
        let (sender, receiver) = mpsc::sync_channel::<Job<Vec<Command>>>(1);
        drop(receiver);
        let worker = Worker { sender, apply: record };
        let state = Arc::new(Mutex::new(Vec::new()));
        worker.submit(state.clone(), vec![constant(1), view(7)]).wait().unwrap();
        assert_eq!(Arc::strong_count(&state), 1);
        assert_eq!(*state.lock().unwrap(), [constant(1), view(7)]);
    }

    #[test]
    fn panic_signals_error_and_other_batches_can_continue() {
        fn record_or_panic(state: &mut Vec<Command>, command: Command) {
            if command == constant(0) {
                panic!("intentional failure");
            }
            record(state, command);
        }
        let worker = Worker::new(record_or_panic).unwrap();
        let failed = Arc::new(Mutex::new(Vec::new()));
        let err = worker.submit(failed.clone(), vec![constant(1), constant(0), view(9)])
            .wait().unwrap_err();
        assert!(err.contains("intentional failure"));
        assert_eq!(Arc::strong_count(&failed), 1);
        assert!(failed.is_poisoned());
        let good = Arc::new(Mutex::new(Vec::new()));
        worker.submit(good.clone(), vec![view(12)]).wait().unwrap();
        assert_eq!(*good.lock().unwrap(), [view(12)]);
        assert_eq!(Arc::strong_count(&good), 1);
    }

    #[test]
    fn worker_needs_send_but_not_sync_state() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Worker<std::cell::Cell<u32>>>();
    }
}
