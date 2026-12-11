//! Mutex locking that survives a panic in another thread.
//!
//! `std::sync::Mutex` is "poisoned" when a thread panics while holding it, and
//! `lock().unwrap()` then panics in every later caller. In the helper and the
//! API that would turn one bug into a permanent outage of sign-in and
//! administrative sessions until the service restarts. The maps these locks
//! guard stay structurally valid after a panic, so recovering the guard is the
//! safer choice.
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Lock a mutex, recovering the guard if a previous holder panicked.
pub trait LockExt<T> {
    fn lock_unpoisoned(&self) -> MutexGuard<'_, T>;
}

impl<T> LockExt<T> for Mutex<T> {
    fn lock_unpoisoned(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::LockExt;
    use std::sync::{Arc, Mutex};

    #[test]
    fn a_poisoned_mutex_can_still_be_locked() {
        let shared = Arc::new(Mutex::new(vec![1]));
        let poisoner = Arc::clone(&shared);
        let result = std::thread::spawn(move || {
            let _guard = poisoner.lock().unwrap();
            panic!("simulated bug while holding the lock");
        })
        .join();
        assert!(result.is_err());
        assert!(shared.is_poisoned());
        shared.lock_unpoisoned().push(2);
        assert_eq!(*shared.lock_unpoisoned(), [1, 2]);
    }
}
