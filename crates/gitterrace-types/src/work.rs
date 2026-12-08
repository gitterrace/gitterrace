//! Counters of deterministic work, for the benches that count instead of time.
//!
//! A clock moves with the machine, a count does not: the same page, scanned the same way,
//! costs the same number of steps on a laptop and on a hosted runner. A change that makes the
//! work per page grow with the page count, or with the page's own size, moves a count at once
//! and by a lot, and no band of milliseconds has to be guessed.
//!
//! Off in every shipped build. The `count-work` feature is switched on by the one test run that
//! reads the counts (`make work-check`), and `make work-guard` fails when a dist build
//! would carry it. Without the feature [`bump`] is an empty function and [`read`] is zero.
//! The counters are process-wide: a run that reads them owns its process.

#[cfg(feature = "count-work")]
use std::sync::atomic::{AtomicU64, Ordering};

/// Whether this build counts. False in a shipped binary.
pub const ENABLED: bool = cfg!(feature = "count-work");

/// One kind of counted work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counter {
    /// Tree listings, blob headers and blob contents read for pages (`gitterrace-git`).
    ObjectsRead = 0,
    /// Bytes of a page the link scan examined, a rescan counted again: the export's own work.
    LinkScanSteps = 1,
    /// Bytes of pages handed to the link scan, each call counted once.
    BytesScanned = 2,
    /// Pages the export counted against its budget.
    PagesRendered = 3,
}

impl Counter {
    /// Every kind, in the order the counters are listed.
    pub const ALL: [Self; 4] =
        [Self::ObjectsRead, Self::LinkScanSteps, Self::BytesScanned, Self::PagesRendered];

    /// The key a baseline file and a drift message use.
    pub const fn name(self) -> &'static str {
        match self {
            Self::ObjectsRead => "objects_read",
            Self::LinkScanSteps => "link_scan_steps",
            Self::BytesScanned => "bytes_scanned",
            Self::PagesRendered => "pages_rendered",
        }
    }
}

#[cfg(feature = "count-work")]
static COUNTS: [AtomicU64; Counter::ALL.len()] = [const { AtomicU64::new(0) }; Counter::ALL.len()];

/// Adds `n` to the counter of `kind`.
#[cfg(feature = "count-work")]
pub fn bump(kind: Counter, n: u64) {
    COUNTS[kind as usize].fetch_add(n, Ordering::Relaxed);
}

/// Adds `n` to the counter of `kind`: nothing in a build that does not count.
#[cfg(not(feature = "count-work"))]
pub const fn bump(_kind: Counter, _n: u64) {}

/// The counter of `kind` now.
#[cfg(feature = "count-work")]
pub fn read(kind: Counter) -> u64 {
    COUNTS[kind as usize].load(Ordering::Relaxed)
}

/// The counter of `kind` now: always zero in a build that does not count.
#[cfg(not(feature = "count-work"))]
pub const fn read(_kind: Counter) -> u64 {
    0
}

/// Sets every counter to zero.
#[cfg(feature = "count-work")]
pub fn reset() {
    for c in &COUNTS {
        c.store(0, Ordering::Relaxed);
    }
}

/// Sets every counter to zero: nothing to do in a build that does not count.
#[cfg(not(feature = "count-work"))]
pub const fn reset() {}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::Counter;

    #[test]
    fn every_kind_has_its_own_name_and_slot() {
        let names: BTreeSet<_> = Counter::ALL.iter().map(|k| k.name()).collect();
        assert_eq!(names.len(), Counter::ALL.len());
        for (i, k) in Counter::ALL.iter().enumerate() {
            assert_eq!(*k as usize, i, "{} is listed out of order", k.name());
        }
    }
}
