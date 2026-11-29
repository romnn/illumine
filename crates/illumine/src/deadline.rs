//! The time one text's highlighting may take, and the cancellation that can end it sooner.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The moment one text's highlighting must stop, or sooner once its cancellation is set.
///
/// Whatever is not highlighted when it passes stays plain.
/// tree-house stops at it by itself: its parse, injections and locals take the time left as
/// their timeout and the flag, and its highlighter's queries a `tree_house::Budget` of the time
/// left after them and the flag.
/// syntect's line loop checks it cooperatively between lines, so syntect stops only after the
/// line it is on.
/// A caller's own work on the same text can share it through [`Self::instant`] and
/// [`Self::cancel`], so one deadline bounds both.
#[derive(Debug, Clone, Copy)]
pub struct Deadline<'a> {
    at: Instant,
    cancel: Option<&'a AtomicBool>,
}

impl Deadline<'static> {
    /// The deadline `budget` from now, with nothing to cancel it.
    #[must_use]
    pub fn after(budget: Duration) -> Self {
        let now = Instant::now();
        Self {
            at: now.checked_add(budget).unwrap_or(now),
            cancel: None,
        }
    }
}

impl<'a> Deadline<'a> {
    /// This deadline, ended early as well once `cancel` is set.
    #[must_use]
    pub fn cancelled_by(self, cancel: Option<&'a AtomicBool>) -> Self {
        Self { cancel, ..self }
    }

    /// Whether the deadline has passed or the highlighting was cancelled.
    #[must_use]
    pub fn expired(self) -> bool {
        self.is_cancelled() || Instant::now() >= self.at
    }

    /// The time left until the deadline, zero once it has passed or the highlighting was
    /// cancelled.
    #[must_use]
    pub fn remaining(self) -> Duration {
        if self.is_cancelled() {
            return Duration::ZERO;
        }
        self.at.saturating_duration_since(Instant::now())
    }

    /// The moment of the deadline.
    #[must_use]
    pub fn instant(self) -> Instant {
        self.at
    }

    /// The flag that cancels the highlighting, for the parts that check it themselves.
    #[must_use]
    pub fn cancel(self) -> Option<&'a AtomicBool> {
        self.cancel
    }

    /// This deadline, or `budget` from now when that comes first.
    #[must_use]
    pub fn capped(self, budget: Duration) -> Self {
        Self {
            at: self.at.min(Deadline::after(budget).at),
            cancel: self.cancel,
        }
    }

    fn is_cancelled(self) -> bool {
        self.cancel
            .is_some_and(|cancel| cancel.load(Ordering::Relaxed))
    }
}
