//! The CPU time the current thread has spent, the clock a [`Deadline`](crate::Deadline) counts.

use std::time::Duration;

cfg_select! {
    unix => {
        mod unix;
        use unix as platform;
    }
    windows => {
        mod windows;
        use windows as platform;
    }
}

#[cfg(test)]
mod tests;

/// The CPU time the current thread has spent, user and system time together, or `None` when
/// the clock cannot be read.
pub(crate) fn thread_time() -> Option<Duration> {
    platform::thread_time()
}
