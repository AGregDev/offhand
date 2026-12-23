//! The one power action waiting to happen. Every action goes through here, so there is always
//! a moment to cancel it.

use crate::pc::Power;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

/// Longest wait between looks at the clock while an action is pending.
const LOOK: Duration = Duration::from_secs(5);
/// An action this late was slept through. It is dropped: a PC someone has just woken must not
/// turn itself off.
const TOO_LATE: Duration = Duration::from_secs(30);

#[derive(Clone, Copy)]
struct Pending {
    action: Power,
    due: SystemTime,
}

#[derive(Default)]
struct Inner {
    pending: Option<Pending>,
    failed: Option<Power>,
}

#[derive(Default)]
pub struct Timer {
    inner: Mutex<Inner>,
    changed: Condvar,
}

#[derive(Debug, PartialEq)]
enum Verdict {
    Wait(Duration),
    Fire,
    Drop,
}

fn judge(due: SystemTime, now: SystemTime) -> Verdict {
    match due.duration_since(now) {
        Ok(left) if !left.is_zero() => Verdict::Wait(left.min(LOOK)),
        Ok(_) => Verdict::Fire,
        Err(late) if late.duration() <= TOO_LATE => Verdict::Fire,
        Err(_) => Verdict::Drop,
    }
}

impl Timer {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Replaces whatever was waiting.
    pub fn set(&self, action: Power, delay: Duration) {
        *self.lock() = Inner { pending: Some(Pending { action, due: SystemTime::now() + delay }), failed: None };
        self.changed.notify_one();
    }

    pub fn cancel(&self) {
        *self.lock() = Inner::default();
        self.changed.notify_one();
    }

    /// The waiting action and the seconds left, rounded up.
    pub fn pending(&self) -> Option<(Power, u64)> {
        let p = self.lock().pending?;
        let left = p.due.duration_since(SystemTime::now()).unwrap_or_default();
        Some((p.action, left.as_millis().div_ceil(1000).try_into().unwrap_or(u64::MAX)))
    }

    /// The last action, if Windows refused it.
    pub fn failed(&self) -> Option<Power> {
        self.lock().failed
    }

    /// Carries out actions when they are due. Sleeps without waking while nothing is pending.
    pub fn run(&self, act: impl Fn(Power) -> bool) {
        let mut inner = self.lock();
        loop {
            let Some(p) = inner.pending else {
                inner = self.changed.wait(inner).unwrap_or_else(PoisonError::into_inner);
                continue;
            };
            match judge(p.due, SystemTime::now()) {
                Verdict::Wait(d) => {
                    inner = self.changed.wait_timeout(inner, d).unwrap_or_else(PoisonError::into_inner).0;
                }
                Verdict::Drop => inner.pending = None,
                Verdict::Fire => {
                    inner.pending = None;
                    drop(inner);
                    let done = act(p.action);
                    inner = self.lock();
                    if !done {
                        inner.failed = Some(p.action);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, mpsc};

    #[test]
    fn waits_fires_and_drops_what_was_slept_through() {
        let now = SystemTime::now();
        let s = Duration::from_secs;
        assert_eq!(judge(now + s(2), now), Verdict::Wait(s(2)));
        assert_eq!(judge(now + s(3600), now), Verdict::Wait(LOOK));
        assert_eq!(judge(now, now), Verdict::Fire);
        assert_eq!(judge(now - s(5), now), Verdict::Fire);
        assert_eq!(judge(now - s(31), now), Verdict::Drop);
    }

    #[test]
    fn a_replaced_or_cancelled_action_never_fires() {
        let timer = Arc::new(Timer::default());
        let (tx, rx) = mpsc::channel();
        {
            let timer = timer.clone();
            std::thread::spawn(move || {
                timer.run(|a| {
                    let _ = tx.send(a);
                    a != Power::Restart
                })
            });
        }
        timer.set(Power::ShutDown, Duration::from_millis(150));
        timer.cancel();
        assert!(rx.recv_timeout(Duration::from_millis(400)).is_err());
        timer.set(Power::ShutDown, Duration::from_millis(300));
        timer.set(Power::Restart, Duration::from_millis(50));
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)), Ok(Power::Restart));
        assert!(rx.recv_timeout(Duration::from_millis(500)).is_err());
        assert_eq!(timer.failed(), Some(Power::Restart));
        assert!(timer.pending().is_none());
    }
}
