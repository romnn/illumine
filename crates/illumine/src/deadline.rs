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
    /// The thread's CPU time at which it runs out, `None` when the clock could not be read.
    at: Option<Duration>,
    cancel: Option<&'a AtomicBool>,
    /// Keeps it on the thread whose clock `at` is on.
    thread: PhantomData<*const ()>,
}

impl Deadline<'static> {
    /// The deadline `budget` of the current thread's CPU time from now, with nothing to cancel
    /// it.
    #[must_use]
    pub fn after(budget: Duration) -> Self {
        Self {
            at: cpu_time_after(budget),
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
        is_set(self.cancel) || passed(self.at)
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
        let at = self
            .at
            .zip(cpu_time_after(budget))
            .map(|(at, cap)| at.min(cap));
        Self { at, ..self }
    }
}

/// One text's highlighting under a [`Deadline`], which records whether it stopped for lack of
/// CPU time.
///
/// Whatever asks [`Self::expired`] or [`Self::spent`] stops once the answer is yes,
/// so a recorded answer is a stop that happened.
/// It is [`Sync`] so that tree-house's budget can hold its check, and it lives only within the
/// one synchronous call that highlights, on the deadline's thread.
pub(crate) struct Meter<'a> {
    at: Duration,
    cancel: Option<&'a AtomicBool>,
    out_of_time: AtomicBool,
}

impl<'a> Meter<'a> {
    /// The meter of `deadline`, or `None` when the thread's CPU clock could not be read.
    pub(crate) fn new(deadline: Deadline<'a>) -> Option<Self> {
        Some(Self {
            at: deadline.at?,
            cancel: deadline.cancel,
            out_of_time: AtomicBool::new(false),
        })
    }

    /// Whether the highlighting was cancelled or has spent its CPU time; the cancel flag is read
    /// first.
    pub(crate) fn expired(&self) -> bool {
        is_set(self.cancel) || self.spent()
    }

    /// Whether the highlighting has spent its CPU time, which it records when it has.
    ///
    /// A clock that cannot be read counts as spent, so highlighting never runs unbounded.
    pub(crate) fn spent(&self) -> bool {
        let spent = passed(Some(self.at));
        if spent {
            self.out_of_time.store(true, Ordering::Relaxed);
        }
        spent
    }

    /// Whether highlighting stopped for lack of CPU time.
    pub(crate) fn ran_out(&self) -> bool {
        self.out_of_time.load(Ordering::Relaxed)
    }

    /// The flag that cancels the highlighting.
    pub(crate) fn cancel(&self) -> Option<&'a AtomicBool> {
        self.cancel
    }
}

/// The current thread's CPU time `budget` from now, `None` when its clock cannot be read.
fn cpu_time_after(budget: Duration) -> Option<Duration> {
    cpu::thread_time().map(|now| now.saturating_add(budget))
}

/// Whether the current thread's CPU time has reached `at`, which it has when either cannot be
/// read.
fn passed(at: Option<Duration>) -> bool {
    at.zip(cpu::thread_time()).is_none_or(|(at, now)| now >= at)
}

fn is_set(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|cancel| cancel.load(Ordering::Relaxed))
}
