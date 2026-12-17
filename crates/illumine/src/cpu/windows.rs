//! The thread's CPU clock on Windows: `GetThreadTimes`' kernel and user times.
//!
//! They advance in whole scheduler ticks, about 15.6 ms by default, so a deadline on them is
//! noticed up to a tick late, on top of the work until the next check.

use std::time::Duration;

use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};

pub(super) fn thread_time() -> Option<Duration> {
    let mut creation = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: `GetCurrentThread` returns a pseudo handle that is always valid for the calling
    // thread, and every pointer is to a live, writable `FILETIME` of this frame.
    #[expect(
        unsafe_code,
        reason = "GetThreadTimes is the Win32 API for a thread's CPU time"
    )]
    let read = unsafe {
        GetThreadTimes(
            GetCurrentThread(),
            &raw mut creation,
            &raw mut exit,
            &raw mut kernel,
            &raw mut user,
        )
    };
    if read == 0 {
        return None;
    }
    // A `FILETIME` counts 100-nanosecond intervals.
    let ticks =
        |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    let total = ticks(kernel).checked_add(ticks(user))?;
    Some(Duration::from_nanos(total.checked_mul(100)?))
}
