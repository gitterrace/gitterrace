//! Transient read faults answer 503, a fault that stays answers 500.
//!
//! A `.git` deleted and made again under a running server, or the server's own rebuild removing
//! cache files a reader still walks, fails reads of git and the cache for a moment. Such an
//! answer carries [`gitterrace_api::TransientFault`]. This layer turns it into a 503 with
//! `Retry-After`, reopens the repository and starts a rebuild, so the next try reads a sound
//! state. Faults that go on for [`SETTLE_FOR`] with no success in between are not settling:
//! they go out as the 500 they are, so a broken disk is seen.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;

use crate::app::App;

/// How long faults may go on with no success before they are a fault, not a settling state.
/// Several rebuilds of a small repository fit, each well within `Retry-After`; clients polling
/// faster than that see many faults in it, so the bound is time, not a count.
pub(crate) const SETTLE_FOR: Duration = Duration::from_secs(30);

/// The run of faults and the repair under way. Every answer passes here, so the success path
/// is one atomic load: no lock, no allocation.
pub(crate) struct Settle {
    /// Where `since` counts from.
    base: Instant,
    /// Milliseconds after `base` plus one when the current run of faults started, 0 after a
    /// success.
    since: AtomicU64,
    /// A reopen and rebuild is running: the faults meanwhile wait for it instead of starting
    /// another, so a burst of pollers triggers one repair, not one each.
    repairing: AtomicBool,
}

impl Default for Settle {
    fn default() -> Self {
        Self { base: Instant::now(), since: AtomicU64::new(0), repairing: AtomicBool::new(false) }
    }
}

impl Settle {
    /// Counts one more fault at `now`: true while the run of faults is shorter than
    /// [`SETTLE_FOR`].
    fn fault(&self, now: Instant) -> bool {
        let at = u64::try_from(now.saturating_duration_since(self.base).as_millis())
            .unwrap_or(u64::MAX - 1)
            + 1;
        // The first fault of a run sets the start; a later one keeps it.
        let first = match self.since.compare_exchange(0, at, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => at,
            Err(seen) => seen,
        };
        Duration::from_millis(at.saturating_sub(first)) < SETTLE_FOR
    }

    /// A success ends the run. Only a run in progress is written, so the common case reads.
    fn ok(&self) {
        if self.since.load(Ordering::Acquire) != 0 {
            self.since.store(0, Ordering::Release);
        }
    }

    /// True for the one caller that may start the repair now.
    fn start_repair(&self) -> bool {
        !self.repairing.swap(true, Ordering::AcqRel)
    }

    fn repaired(&self) {
        self.repairing.store(false, Ordering::Release);
    }
}

pub(crate) async fn settle(State(app): State<Arc<App>>, req: Request, next: Next) -> Response {
    // Two `stat` calls per handle: a `.git` made again is followed before this request reads,
    // so no read reaches the old object store. A swap that fails (the `.git` still half made)
    // is the transient state below.
    if app.epoch_moved() {
        let a = Arc::clone(&app);
        let swapped = tokio::task::spawn_blocking(move || a.follow_epoch()).await;
        if !matches!(swapped, Ok(Ok(_))) {
            tracing::warn!("following a .git made again failed: {swapped:?}");
            let mut res = Response::default();
            if !app.settle.fault(Instant::now()) {
                tracing::error!("the .git stayed unreadable for {SETTLE_FOR:?}, answering 500");
                *res.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
                return res;
            }
            return unavailable(res);
        }
    }
    let res = next.run(req).await;
    if res.extensions().get::<gitterrace_api::TransientFault>().is_none() {
        if res.status().is_success() {
            app.settle.ok();
        }
        return res;
    }
    if !app.settle.fault(Instant::now()) {
        tracing::error!("reads kept failing for {SETTLE_FOR:?}, answering 500");
        return res;
    }
    if app.settle.start_repair() {
        let a = Arc::clone(&app);
        // Off the request: a reopen and a cache wipe touch the disk.
        tokio::task::spawn_blocking(move || {
            if let Err(e) = a.repo.reopen() {
                tracing::warn!("reopening the repository after a failed read: {e}");
            }
            if let Some(api) = a.api() {
                api.reopen();
            }
            if let Err(e) = a.unreadable_now() {
                tracing::warn!("rebuilding after a failed read: {e}");
            }
            a.settle.repaired();
        });
    }
    unavailable(res)
}

/// `res` as a 503 with `Retry-After`.
fn unavailable(mut res: Response) -> Response {
    *res.status_mut() = StatusCode::SERVICE_UNAVAILABLE;
    res.headers_mut()
        .insert(header::RETRY_AFTER, HeaderValue::from_static(gitterrace_api::RETRY_AFTER_SECS));
    res
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{SETTLE_FOR, Settle};

    /// Faults inside the window settle however many there are, a run past it is a fault, and
    /// a success starts the window again.
    #[test]
    fn faults_settle_for_a_window_then_a_lasting_one_is_a_fault() {
        let s = Settle::default();
        let t0 = Instant::now();
        assert!((0..100).all(|i| s.fault(t0 + Duration::from_millis(i))), "a burst settles");
        assert!(!s.fault(t0 + SETTLE_FOR), "a fault that outlasts the window is one");
        s.ok();
        assert!(s.fault(t0 + SETTLE_FOR * 2), "a success starts the window again");
        assert!(s.start_repair() && !s.start_repair(), "one repair at a time");
        s.repaired();
        assert!(s.start_repair(), "the next fault after a repair may start one");
    }
}
