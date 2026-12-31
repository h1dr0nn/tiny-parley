//! Long work on several cores.

use crossbeam_channel::RecvTimeoutError;
use std::{
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

/// About the fast cores, and never the whole machine.
pub fn cores() -> usize {
    (std::thread::available_parallelism().map_or(2, |n| n.get()) / 2).clamp(1, 4)
}

/// Does `work` for each item, `workers` of them at once. It adds to the counter what it has done. `got` is told several times a
/// second how much that is, with the results that are next in order. False when an item gave None, which ends it all.
pub fn in_order<T: Sync, R: Send>(items: &[T], workers: usize, work: impl Fn(&T, &AtomicUsize) -> Option<R> + Sync, mut got: impl FnMut(usize, Vec<R>)) -> bool {
    let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let (tx, rx) = crossbeam_channel::unbounded();
    let mut results: Vec<Option<R>> = items.iter().map(|_| None).collect();
    let mut told = 0;
    std::thread::scope(|scope| {
        for _ in 0..workers.min(items.len()) {
            let (tx, work, next, done) = (tx.clone(), &work, &next, &done);
            scope.spawn(move || {
                let mut behind = false;
                loop {
                    if !behind && RECORDING.load(Ordering::Relaxed) > 0 {
                        step_back();
                        behind = true;
                    }
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(i) else { return };
                    let Some(r) = work(item, done) else { return next.store(items.len(), Ordering::Relaxed) };
                    let _ = tx.send((i, r));
                }
            });
        }
        drop(tx);
        loop {
            match rx.recv_timeout(Duration::from_millis(250)) {
                Ok((i, r)) => results[i] = Some(r),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            let ready: Vec<R> = results[told..].iter_mut().map_while(Option::take).collect();
            told += ready.len();
            got(done.load(Ordering::Relaxed), ready);
        }
    });
    told == items.len()
}

static RECORDING: AtomicUsize = AtomicUsize::new(0);

/// While one exists, long work lets it go first. Otherwise somebody is waiting for that work.
pub struct Recording(());

impl Recording {
    pub fn begin() -> Self {
        RECORDING.fetch_add(1, Ordering::Relaxed);
        Self(())
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        RECORDING.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Lets others go before this thread.
fn step_back() {
    #[cfg(target_os = "macos")]
    // SAFETY: only changes how this thread is scheduled
    unsafe {
        unsafe extern "C" {
            fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
        }
        const UTILITY: u32 = 0x11;
        pthread_set_qos_class_self_np(UTILITY, 0);
    }
    #[cfg(target_os = "android")]
    // SAFETY: only changes how this thread is scheduled; 0 is the calling thread
    unsafe {
        unsafe extern "C" {
            fn setpriority(which: i32, who: u32, nice: i32) -> i32;
        }
        setpriority(0, 0, 10);
    }
    #[cfg(windows)]
    // SAFETY: only changes how this thread is scheduled
    unsafe {
        use windows::Win32::System::Threading::*;
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_order_and_stops() {
        let items: Vec<u64> = (0..40).collect();
        let slow = |i: &u64, done: &AtomicUsize| {
            std::thread::sleep(Duration::from_millis((40 - i) % 7));
            done.fetch_add(1, Ordering::Relaxed);
            Some(*i)
        };
        let mut all = vec![];
        assert!(in_order(&items, 4, slow, |_, r| all.extend(r)));
        assert_eq!(all, items);

        all.clear();
        assert!(!in_order(&items, 4, |i, d| if *i == 9 { None } else { slow(i, d) }, |_, r| all.extend(r)));
        assert!(all.len() <= 9 && all[..] == items[..all.len()]);
        assert!(in_order(&[] as &[u64], 4, slow, |_, _| {}));
    }
}
