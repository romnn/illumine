use std::time::{Duration, Instant};

use super::thread_time;

/// The thread's CPU clock advances while the thread works and stands still while it sleeps, so
/// a deadline on it never counts the time the thread waits for a busy machine.
#[test]
fn the_clock_counts_work_and_not_sleep() {
    let before_sleep = thread_time().expect("the thread's CPU clock reads");
    std::thread::sleep(Duration::from_millis(300));
    let after_sleep = thread_time().expect("the thread's CPU clock reads");
    let slept = after_sleep.saturating_sub(before_sleep);
    assert!(
        slept < Duration::from_millis(100),
        "{slept:?} of CPU time asleep"
    );

    // Spin until the clock has counted 20 ms of work, which takes no longer than a few seconds
    // even on a loaded machine.
    let started = Instant::now();
    let mut spins = 0_u64;
    let worked = loop {
        spins = std::hint::black_box(spins.wrapping_add(1));
        let worked = thread_time()
            .expect("the thread's CPU clock reads")
            .saturating_sub(after_sleep);
        if worked >= Duration::from_millis(20) || started.elapsed() > Duration::from_secs(10) {
            break worked;
        }
    };
    assert!(
        worked >= Duration::from_millis(20),
        "{worked:?} of CPU time in 10 s of work"
    );
}
