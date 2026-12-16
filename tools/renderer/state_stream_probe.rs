//! Standalone tests for the exact production stream and worker implementations.
#[path = "../../crates/jaxe-gpu/src/state_stream.rs"]
mod state_stream;
#[path = "../../crates/jaxe-gpu/src/state_worker.rs"]
mod state_worker;

#[cfg(test)]
mod integration_tests {
    use super::{state_stream::{Command, Pending}, state_worker::{Ticket, Worker}};
    use std::sync::{Arc, Mutex};
    fn command(value: u32) -> Command {
        Command::Constant { compute: value % 2 == 0, slot: value % 16, value, offset: value % 4 }
    }
    fn apply(state: &mut Vec<Command>, command: Command) { state.push(command); }
    fn finish(ticket: &mut Option<Ticket>) {
        if let Some(ticket) = ticket.take() { ticket.wait().unwrap(); }
    }
    #[test]
    fn multiple_background_batches_and_inline_tail_keep_exact_order() {
        let worker = Worker::new(apply).unwrap();
        let pending = Pending::new();
        let state = Arc::new(Mutex::new(Vec::new()));
        let mut ticket = None;
        for value in 0..1000 {
            pending.enqueue(command(value), |commands| {
                finish(&mut ticket);
                ticket = Some(worker.submit(state.clone(), commands.collect()));
            });
        }
        finish(&mut ticket);
        pending.flush(|commands| state.lock().unwrap().extend(commands));
        assert_eq!(*state.lock().unwrap(), (0..1000).map(command).collect::<Vec<_>>());
        assert_eq!(Arc::strong_count(&state), 1);
        // New abandoned tail is discarded, never applied to the next generation.
        pending.enqueue(command(1001), |_| panic!("not full"));
        finish(&mut ticket);
        pending.discard();
        state.lock().unwrap().clear();
        pending.enqueue(command(2000), |_| panic!("not full"));
        finish(&mut ticket);
        pending.flush(|commands| state.lock().unwrap().extend(commands));
        assert_eq!(*state.lock().unwrap(), vec![command(2000)]);
    }
    #[test]
    fn finish_before_owner_release_leaves_no_worker_state_owner() {
        let worker = Worker::new(apply).unwrap();
        let state = Arc::new(Mutex::new(Vec::new()));
        let weak = Arc::downgrade(&state);
        let mut ticket = Some(worker.submit(state.clone(), vec![command(1)]));
        finish(&mut ticket);
        assert_eq!(Arc::strong_count(&state), 1);
        drop(state);
        assert!(weak.upgrade().is_none());
    }
}
