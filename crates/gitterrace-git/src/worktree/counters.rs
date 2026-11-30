//! Test-only counters the worktree code bumps, so a test can prove what a call did or skipped.

/// Count of file bytes alive at once, and its peak.
pub(super) mod held {
    use std::cell::Cell;

    thread_local! {
        static NOW: Cell<usize> = const { Cell::new(0) };
        static PEAK: Cell<usize> = const { Cell::new(0) };
    }

    pub(in crate::worktree) fn add(n: usize) {
        let now = NOW.get() + n;
        NOW.set(now);
        PEAK.set(PEAK.get().max(now));
    }

    pub(in crate::worktree) fn sub(n: usize) {
        NOW.set(NOW.get().saturating_sub(n));
    }

    /// Resets the peak and returns the one before.
    pub(in crate::worktree) fn take_peak() -> usize {
        PEAK.replace(NOW.get())
    }
}

/// Count of working tree scans on this thread, so a caller can prove it skipped one.
pub(crate) mod scans {
    use std::cell::Cell;

    thread_local! {
        static N: Cell<usize> = const { Cell::new(0) };
    }

    pub(in crate::worktree) fn bump() {
        N.set(N.get() + 1);
    }

    /// The scans so far on this thread.
    pub(crate) fn count() -> usize {
        N.get()
    }
}
