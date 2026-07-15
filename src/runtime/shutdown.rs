use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

#[derive(Clone)]
pub struct ShutdownController {
    inner: Arc<ShutdownState>,
}

#[derive(Clone)]
pub struct ShutdownToken {
    inner: Arc<ShutdownState>,
}

struct ShutdownState {
    requested: AtomicBool,
    lock: Mutex<()>,
    condvar: Condvar,
}

impl ShutdownController {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(ShutdownState {
                requested: AtomicBool::new(false),
                lock: Mutex::new(()),
                condvar: Condvar::new(),
            }),
        }
    }

    pub fn token(&self) -> ShutdownToken {
        ShutdownToken {
            inner: Arc::clone(&self.inner),
        }
    }

    pub fn request_shutdown(&self) -> bool {
        let was_requested = self.inner.requested.swap(true, Ordering::SeqCst);
        if !was_requested {
            self.inner.condvar.notify_all();
        }
        !was_requested
    }
}

impl Default for ShutdownController {
    fn default() -> Self {
        Self::new()
    }
}

impl ShutdownToken {
    pub fn is_shutdown_requested(&self) -> bool {
        self.inner.requested.load(Ordering::SeqCst)
    }

    pub fn wait_timeout(&self, timeout: Duration) -> bool {
        if self.is_shutdown_requested() {
            return true;
        }

        let guard = match self.inner.lock.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let result = self
            .inner
            .condvar
            .wait_timeout_while(guard, timeout, |_| !self.is_shutdown_requested());
        match result {
            Ok(_) => self.is_shutdown_requested(),
            Err(poisoned) => {
                drop(poisoned.into_inner());
                self.is_shutdown_requested()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn shutdown_request_is_visible_to_token() {
        let controller = ShutdownController::new();
        let token = controller.token();

        assert!(!token.is_shutdown_requested());
        assert!(controller.request_shutdown());
        assert!(token.is_shutdown_requested());
        assert!(!controller.request_shutdown());
    }

    #[test]
    fn wait_timeout_returns_when_shutdown_is_requested() {
        let controller = ShutdownController::new();
        let token = controller.token();
        let thread_controller = controller.clone();

        let handle = std::thread::spawn(move || token.wait_timeout(Duration::from_secs(5)));
        std::thread::sleep(Duration::from_millis(10));
        thread_controller.request_shutdown();

        assert!(handle.join().unwrap());
    }
}
