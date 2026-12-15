//! Local to the object-upload -> fed-heap-upload window in one locked
//! host submission. No pending work can escape this call. Never collect
//! pieces, title lists, readbacks, or lists on a different queue.
use super::*;
use orbit_renderer::copy_batch::{self, Domain, Entry};

pub(super) fn enabled() -> bool {
    static ACTIVE: OnceLock<bool> = OnceLock::new();
    let selected = *ACTIVE.get_or_init(|| {
        copy_batch::selected(
            crate::orbit_live::enabled(),
            std::env::var("ORBIT_COPY_BATCH").ok().as_deref(),
            cfg!(feature = "diagnostics"),
        )
    });
    selected && !crate::cardzones::times()
}

#[derive(Default)]
pub(crate) struct Pair {
    packets: smallvec::SmallVec<[(Entry, usize); 2]>,
    commands: SubmissionList<Option<ID3D12CommandList>>,
    leases: SubmissionIndex<Small>,
}

impl Pair {
    pub(super) fn record(
        &mut self,
        host: &Host,
        number: u64,
        class: CopyClass,
        lists: impl ExactSizeIterator<Item = Option<ID3D12CommandList>>,
        closed: impl Iterator<Item = Small>,
    ) {
        let domain = match class {
            CopyClass::Object => Some(Domain::UploadedObjects),
            CopyClass::Heap => Some(Domain::FedHeap),
            _ => None,
        };
        let packet = domain.map_or(Entry::Unknown, |domain| Entry::Upload {
            submission: number,
            queue: host.copy_queue.as_raw() as usize,
            domain,
            lists: lists.len(),
        });
        self.commands.extend(lists);
        self.packets.push((packet, self.commands.len()));
        self.leases.extend(closed);
    }

    pub(super) fn submit(self, host: &Host, number: u64) {
        let execute = |slice: &[Option<ID3D12CommandList>]| {
            // SAFETY: unchanged closed lists, retained leases and staging
            // allocations, same queue and order as copy_send_raw.
            crate::submitzones::host(|| unsafe { host.copy_queue.ExecuteCommandLists(slice) });
            COPIES_UNSIGNALLED.store(true, Ordering::Relaxed);
        };
        let start = std::time::Instant::now();
        if let [(a, _), (b, _)] = self.packets.as_slice()
            && copy_batch::join(&[*a, *b])
        {
            static FIRST: std::sync::Once = std::sync::Once::new();
            FIRST.call_once(|| {
                tracing::info!("Orbit copy batch: adjacent object and fed heap uploads")
            });
            execute(&self.commands);
        } else {
            let mut first = 0;
            for &(_, end) in &self.packets {
                execute(&self.commands[first..end]);
                first = end;
            }
        }
        // Only now publish closed lists for reuse at the same completion.
        let mut pool = COPY_LISTS.lock().unwrap_or_else(|e| e.into_inner());
        for (lease, list) in self.leases {
            pool.push_back((number, Some(lease), list));
        }
        drop(pool);
        COPY_STATS[7].fetch_add(start.elapsed().as_micros() as u64, Ordering::Relaxed);
    }
}
