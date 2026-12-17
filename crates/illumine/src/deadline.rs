//! The CPU time one text's highlighting may take, and the cancellation that can end it sooner.

use std::marker::PhantomData;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::cpu;

/// The CPU time one text's highlighting may spend, or less once its cancellation is set.
///
/// It counts the CPU time of the thread that created it, from the moment it was created, so a
/// machine busy with other work makes highlighting take longer but never leaves it plain, while
/// a pathological text still stops.
/// Create it on the thread that highlights, just before highlighting.
/// It is neither [`Send`] nor [`Sync`], so it cannot move to a thread whose clock it would read
/// instead:
///
/// ```compile_fail
/// let deadline = illumine::Deadline::after(std::time::Duration::from_secs(2));
/// std::thread::spawn(move || deadline.expired());
/// ```
///
/// Whatever is not highlighted when it runs out stays plain, and
/// [`Highlighted::out_of_time`](crate::Highlighted::out_of_time) says so.
/// tree-house's parse, injections, locals and queries and syntect's line loop all spend the one
/// budget: tree-house checks it inside a running parse or query, syntect only between lines.
/// A caller's own work on the same text can share it through [`Self::expired`] and
/// [`Self::cancel`].
///
/// When the thread's CPU clock cannot be read as it is created, highlighting is unavailable and
/// the text stays plain.
#[derive(Debug, Clone, Copy)]
pub struct Deadline<'a> {
    /// When it runs out, `None` when the clock could not be read.
    limit: Option<Limit>,
    cancel: Option<&'a AtomicBool>,
    /// Keeps it on the thread whose clock `limit` is on.
    thread: PhantomData<*const ()>,
}

impl Deadline<'static> {
    /// The deadline `budget` of the current thread's CPU time from now, with nothing to cancel
    /// it.
    #[must_use]
    pub fn after(budget: Duration) -> Self {
        Self {
            limit: Limit::after(budget),
            cancel: None,
            thread: PhantomData,
        }
    }
}

impl<'a> Deadline<'a> {
    /// This deadline, ended early as well once `cancel` is set.
    #[must_use]
    pub fn cancelled_by(self, cancel: Option<&'a AtomicBool>) -> Self {
        Self { cancel, ..self }
    }

    /// Whether the highlighting was cancelled or has spent its CPU time.
    #[must_use]
    pub fn expired(self) -> bool {
        self.cancel
            .is_some_and(|cancel| cancel.load(Ordering::Relaxed))
            || self.limit.is_none_or(Limit::reached)
    }

    /// The flag that cancels the highlighting, for the parts that check it themselves.
    #[must_use]
    pub fn cancel(self) -> Option<&'a AtomicBool> {
        self.cancel
    }

    /// This deadline, or `budget` of the current thread's CPU time from now when that comes
    /// first.
    #[must_use]
    pub fn capped(self, budget: Duration) -> Self {
        let limit = self
            .limit
            .zip(Limit::after(budget))
            .map(|(limit, cap)| limit.min(cap));
        Self { limit, ..self }
    }

    /// When the deadline runs out, `None` when the thread's CPU clock could not be read as it
    /// was created.
    pub(crate) fn limit(self) -> Option<Limit> {
        self.limit
    }
}

/// A moment on the CPU clock of the thread that set it.
///
/// Unlike a [`Deadline`] it can be shared with tree-house's budget check, which is called on
/// the deadline's thread within the one synchronous call that highlights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Limit {
    at: Duration,
}

impl Limit {
    /// The current thread's CPU time `budget` from now, `None` when its clock cannot be read.
    fn after(budget: Duration) -> Option<Self> {
        let now = cpu::thread_time()?;
        Some(Self {
            at: now.saturating_add(budget),
        })
    }

    /// Whether the current thread's CPU time has reached it, which it has when the clock
    /// cannot be read, so highlighting never runs unbounded.
    pub(crate) fn reached(self) -> bool {
        cpu::thread_time().is_none_or(|now| now >= self.at)
    }
}
