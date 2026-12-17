//! The thread's CPU clock on Unix: `CLOCK_THREAD_CPUTIME_ID`.

use std::time::Duration;

use rustix::time::{ClockId, DynamicClockId, clock_gettime_dynamic};

pub(super) fn thread_time() -> Option<Duration> {
    let time = clock_gettime_dynamic(DynamicClockId::Known(ClockId::ThreadCPUTime)).ok()?;
    let seconds = u64::try_from(time.tv_sec).ok()?;
    let nanos = u32::try_from(time.tv_nsec).ok()?;
    Duration::from_secs(seconds).checked_add(Duration::from_nanos(u64::from(nanos)))
}
