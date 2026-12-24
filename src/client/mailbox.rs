//! Single producer, single presenter. Only ownership transfers happen under
//! the lock; a slow clone, draw, flush or destructor never holds it.
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

struct Slots<T> {
    pending: Option<T>,
    spare: Option<T>,
    invalid_before: u64,
    closed: bool,
}

struct Mailbox<T> {
    slots: Mutex<Slots<T>>,
    ready: Condvar,
}

pub(super) struct Sender<T>(Arc<Mailbox<T>>);
pub(super) struct Receiver<T>(Arc<Mailbox<T>>);

pub(super) fn latest<T>() -> (Sender<T>, Receiver<T>) {
    let shared = Arc::new(Mailbox {
        slots: Mutex::new(Slots {
            pending: None,
            spare: None,
            invalid_before: 0,
            closed: false,
        }),
        ready: Condvar::new(),
    });
    (Sender(shared.clone()), Receiver(shared))
}

impl<T> Sender<T> {
    pub fn close(&self) {
        self.0.slots.lock().unwrap().closed = true;
        self.0.ready.notify_one();
    }

    pub fn invalidate(&self, tick: u64) {
        self.0.slots.lock().unwrap().invalid_before = tick;
    }

    pub fn spare(&mut self) -> Option<T> {
        self.0.slots.lock().unwrap().spare.take()
    }

    // None means disconnected; true means a pending frame was superseded.
    pub fn publish(&mut self, frame: T) -> Option<bool> {
        let mut slots = self.0.slots.lock().unwrap();
        if slots.closed {
            return None;
        }
        if let Some(old) = slots.pending.replace(frame) {
            let unused = slots.spare.replace(old);
            drop(slots);
            drop(unused);
            Some(true)
        } else {
            drop(slots);
            self.0.ready.notify_one();
            Some(false)
        }
    }
}

// Read-only admission check, plus cancellation on writer exit (including
// unwind). Never hold the mailbox mutex over rendering or terminal I/O.
pub(super) struct Watch<T>(Arc<Mailbox<T>>);
impl<T> Watch<T> {
    pub fn current(&self, tick: u64) -> bool {
        let slots = self.0.slots.lock().unwrap();
        !slots.closed && tick >= slots.invalid_before && slots.pending.is_none()
    }
}
impl<T> Drop for Watch<T> {
    fn drop(&mut self) {
        self.0.slots.lock().unwrap().closed = true;
        self.0.ready.notify_one();
    }
}
impl<T> Receiver<T> {
    pub fn watch(&self) -> Watch<T> {
        Watch(self.0.clone())
    }
    pub fn recycle(&mut self, finished: Option<T>) {
        let mut slots = self.0.slots.lock().unwrap();
        if slots.spare.is_none() {
            slots.spare = finished;
        }
    }

    // Wait for one display slot, keeping pending replaceable until then.
    // Shutdown interrupts the wait even if a frame is already pending.
    pub fn slot(&mut self, deadline: Instant, require_new: bool) -> Option<Option<T>> {
        let mut slots = self.0.slots.lock().unwrap();
        while !slots.closed {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if !remaining.is_zero() {
                slots = self.0.ready.wait_timeout(slots, remaining).unwrap().0;
            } else if require_new && slots.pending.is_none() {
                slots = self.0.ready.wait(slots).unwrap();
            } else {
                return Some(slots.pending.take());
            }
        }
        None
    }

    pub fn next(&mut self, finished: Option<T>) -> Option<T> {
        let mut slots = self.0.slots.lock().unwrap();
        if slots.spare.is_none() {
            slots.spare = finished;
        }
        while !slots.closed && slots.pending.is_none() {
            slots = self.0.ready.wait(slots).unwrap();
        }
        // On quit, finish only the in-flight write. Don't start another
        // potentially blocking draw while the caller restores the terminal.
        if slots.closed {
            None
        } else {
            slots.pending.take()
        }
    }
}

impl<T> Drop for Sender<T> {
    fn drop(&mut self) {
        self.close();
    }
}

impl<T> Drop for Receiver<T> {
    fn drop(&mut self) {
        self.0.slots.lock().unwrap().closed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busy_presenter_gets_only_the_latest_complete_frame() {
        let (mut tx, mut rx) = latest();
        assert_eq!(tx.publish(vec![0]), Some(false));
        let painting = rx.next(None).unwrap();
        for i in 1..1000 {
            let mut next = tx.spare().unwrap_or_default();
            next.clear();
            next.extend([i, i]);
            assert_eq!(tx.publish(next), Some(i > 1));
        }
        assert_eq!(painting, [0]);
        assert_eq!(tx.spare().unwrap(), [998, 998]);
        let storage = painting.as_ptr();
        assert_eq!(rx.next(Some(painting)).unwrap(), [999, 999]);
        let recycled = tx.spare().unwrap();
        assert_eq!(recycled.as_ptr(), storage);
        drop(rx);
        assert_eq!(tx.publish(vec![1000]), None);
    }

    #[test]
    fn close_wakes_idle_receiver_and_cancels_pending_work() {
        let (tx, mut rx) = latest::<usize>();
        std::thread::scope(|s| {
            let idle = s.spawn(move || rx.next(None));
            drop(tx);
            assert_eq!(idle.join().unwrap(), None);
        });
        let (mut tx, mut rx) = latest();
        assert_eq!(tx.publish(42), Some(false));
        drop(tx);
        assert_eq!(rx.next(None), None);
    }
}
