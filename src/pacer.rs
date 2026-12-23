//! Per-client request pacing (OASIS allows about one request per five seconds).

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tokio::time::Instant;

#[cfg(test)]
#[derive(Debug, Default)]
struct FakeClock {
    now: AtomicU64,
}

/// Hands out request slots at least `interval` apart.
///
/// The state is one atomic offset, so callers never wait on a lock: each caller
/// reserves the next free slot with a compare-and-swap, then sleeps until it.
/// One pacer belongs to one [`Client`](crate::Client); separate clients do not
/// share it.
#[derive(Debug)]
pub struct Pacer {
    origin: Instant,
    interval: Duration,
    /// Nanoseconds after `origin` at which the next slot opens.
    next_slot: AtomicU64,
    #[cfg(test)]
    fake_clock: Option<std::sync::Arc<FakeClock>>,
}

fn nanos(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
}

impl Pacer {
    /// A pacer whose first slot is open immediately.
    #[must_use]
    pub fn new(interval: Duration) -> Self {
        Self {
            origin: Instant::now(),
            interval,
            next_slot: AtomicU64::new(0),
            #[cfg(test)]
            fake_clock: None,
        }
    }

    #[cfg(test)]
    fn with_fake_clock(interval: Duration, fake_clock: std::sync::Arc<FakeClock>) -> Self {
        Self {
            origin: Instant::now(),
            interval,
            next_slot: AtomicU64::new(0),
            fake_clock: Some(fake_clock),
        }
    }

    fn elapsed(&self) -> Duration {
        #[cfg(test)]
        if let Some(fake_clock) = &self.fake_clock {
            return Duration::from_nanos(fake_clock.now.load(Ordering::Acquire));
        }
        self.origin.elapsed()
    }

    /// The configured gap between slots.
    #[must_use]
    pub fn interval(&self) -> Duration {
        self.interval
    }

    /// Claims the next slot and returns its offset from the pacer's origin.
    fn reserve(&self) -> Duration {
        let now = nanos(self.elapsed());
        let step = nanos(self.interval);
        let mut current = self.next_slot.load(Ordering::Acquire);
        loop {
            let slot = current.max(now);
            match self.next_slot.compare_exchange_weak(
                current,
                slot.saturating_add(step),
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return Duration::from_nanos(slot),
                Err(seen) => current = seen,
            }
        }
    }

    /// Sleeps until this caller's slot opens.
    pub async fn wait(&self) {
        let slot = self.reserve();
        #[cfg(test)]
        if let Some(fake_clock) = &self.fake_clock {
            fake_clock.now.fetch_max(nanos(slot), Ordering::AcqRel);
            return;
        }
        tokio::time::sleep_until(self.origin + slot).await;
    }

    /// Pushes the next slot out to at least `delay` from now.
    ///
    /// Used after a 429: the server said to back off, so every later request
    /// from this client honours it.
    pub fn defer(&self, delay: Duration) {
        let floor = nanos(self.elapsed()).saturating_add(nanos(delay));
        self.next_slot.fetch_max(floor, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("build test runtime")
            .block_on(future)
    }

    #[test]
    fn slots_are_spaced_by_the_interval() {
        block_on(async {
            let clock = std::sync::Arc::new(FakeClock::default());
            let pacer =
                Pacer::with_fake_clock(Duration::from_secs(5), std::sync::Arc::clone(&clock));
            pacer.wait().await;
            assert_eq!(clock.now.load(Ordering::Acquire), 0, "first slot is free");
            pacer.wait().await;
            assert_eq!(
                clock.now.load(Ordering::Acquire),
                nanos(Duration::from_secs(5))
            );
            pacer.wait().await;
            assert_eq!(
                clock.now.load(Ordering::Acquire),
                nanos(Duration::from_secs(10))
            );
        });
    }

    #[test]
    fn concurrent_callers_get_distinct_slots() {
        let clock = std::sync::Arc::new(FakeClock::default());
        let pacer = std::sync::Arc::new(Pacer::with_fake_clock(Duration::from_secs(5), clock));
        let threads: Vec<_> = (0..3)
            .map(|_| {
                let pacer = std::sync::Arc::clone(&pacer);
                std::thread::spawn(move || pacer.reserve())
            })
            .collect();
        let mut slots: Vec<_> = threads
            .into_iter()
            .map(|thread| thread.join().expect("reservation thread joins"))
            .collect();
        slots.sort();
        assert_eq!(
            slots,
            [
                Duration::ZERO,
                Duration::from_secs(5),
                Duration::from_secs(10)
            ]
        );
    }

    #[test]
    fn defer_extends_the_wait() {
        block_on(async {
            let clock = std::sync::Arc::new(FakeClock::default());
            let pacer =
                Pacer::with_fake_clock(Duration::from_secs(1), std::sync::Arc::clone(&clock));
            pacer.defer(Duration::from_secs(7));
            pacer.wait().await;
            assert_eq!(
                clock.now.load(Ordering::Acquire),
                nanos(Duration::from_secs(7))
            );
        });
    }
}
