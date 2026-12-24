use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Abstraction over wall-clock UTC time and a continuous monotonic clock
/// that keeps advancing across OS screen locks and sleep/standby states.
pub trait ClockProvider: Send + Sync {
    /// Current wall-clock UTC time in milliseconds since UNIX_EPOCH.
    fn wall_utc_ms(&self) -> i64;

    /// Monotonic continuous clock in nanoseconds. Advances even when the
    /// screen is locked or the OS suspends/sleeps.
    fn continuous_boot_ns(&self) -> u128;
}

/// Production system clock combining continuous OS boot clocks with UTC wall time.
pub struct SystemClock {
    start_instant: Instant,
    start_boot_ms: u64,
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemClock {
    pub fn new() -> Self {
        Self {
            start_instant: Instant::now(),
            start_boot_ms: platform_continuous_ms(),
        }
    }
}

impl ClockProvider for SystemClock {
    fn wall_utc_ms(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    }

    fn continuous_boot_ns(&self) -> u128 {
        #[cfg(target_os = "macos")]
        {
            platform_continuous_ns()
        }
        #[cfg(target_os = "windows")]
        {
            // GetTickCount64 advances reliably across Windows sleep/screen lock.
            // Combine with Instant sub-millisecond delta when not sleeping for smooth display.
            let boot_ms = platform_continuous_ms().saturating_sub(self.start_boot_ms);
            let instant_ns = self.start_instant.elapsed().as_nanos();
            let boot_ns = (boot_ms as u128) * 1_000_000;
            // If boot_ns jumped ahead of instant_ns by > 50ms (e.g. standby), trust boot_ns.
            if boot_ns > instant_ns.saturating_add(50_000_000) {
                boot_ns
            } else {
                instant_ns.max(boot_ns)
            }
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            let _ = self.start_boot_ms;
            self.start_instant.elapsed().as_nanos()
        }
    }
}

#[cfg(target_os = "windows")]
fn platform_continuous_ms() -> u64 {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetTickCount64() -> u64;
    }
    // SAFETY: GetTickCount64 has no preconditions and returns monotonic ms since boot including sleep.
    unsafe { GetTickCount64() }
}

#[cfg(target_os = "macos")]
fn platform_continuous_ms() -> u64 {
    (platform_continuous_ns() / 1_000_000) as u64
}

#[cfg(target_os = "macos")]
fn platform_continuous_ns() -> u128 {
    // CLOCK_MONOTONIC on macOS is continuous across system sleep (unlike CLOCK_UPTIME_RAW).
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: ts is a valid mutable pointer to a timespec struct.
    let rc = unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    if rc == 0 {
        (ts.tv_sec as u128) * 1_000_000_000 + (ts.tv_nsec as u128)
    } else {
        0
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn platform_continuous_ms() -> u64 {
    0
}

/// Deterministic virtual clock for unit and soak testing (sleep, NTP jumps, multi-hour drift).
pub struct MockClock {
    wall_ms: AtomicI64,
    boot_ns: AtomicU64,
}

impl MockClock {
    pub fn new(initial_wall_utc_ms: i64) -> Self {
        Self {
            wall_ms: AtomicI64::new(initial_wall_utc_ms),
            boot_ns: AtomicU64::new(1_000_000_000), // start at 1s boot time
        }
    }

    /// Advance both wall-clock and monotonic boot clock together (normal passage of time).
    pub fn advance_ms(&self, delta_ms: i64) {
        assert!(delta_ms >= 0, "advance_ms requires non-negative delta");
        self.wall_ms.fetch_add(delta_ms, Ordering::SeqCst);
        self.boot_ns
            .fetch_add((delta_ms as u64) * 1_000_000, Ordering::SeqCst);
    }

    /// Simulate OS screen lock or standby where both continuous boot time and wall time jump.
    pub fn simulate_sleep_ms(&self, sleep_ms: i64) {
        self.advance_ms(sleep_ms);
    }

    /// Simulate an NTP wall-clock adjustment (can be forward or backward) without altering
    /// monotonic continuous boot time.
    pub fn simulate_ntp_jump_ms(&self, wall_delta_ms: i64) {
        self.wall_ms.fetch_add(wall_delta_ms, Ordering::SeqCst);
    }

    pub fn set_wall_utc_ms(&self, wall_utc_ms: i64) {
        self.wall_ms.store(wall_utc_ms, Ordering::SeqCst);
    }
}

impl ClockProvider for MockClock {
    fn wall_utc_ms(&self) -> i64 {
        self.wall_ms.load(Ordering::SeqCst)
    }

    fn continuous_boot_ns(&self) -> u128 {
        self.boot_ns.load(Ordering::SeqCst) as u128
    }
}
