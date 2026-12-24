use std::sync::atomic::{AtomicBool, Ordering};

/// Prevents Windows display/system sleep while a live show timer is actively running,
/// and releases the execution state cleanly when paused or idle.
pub struct SleepGuard {
    active: AtomicBool,
}

impl Default for SleepGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl SleepGuard {
    pub fn new() -> Self {
        Self {
            active: AtomicBool::new(false),
        }
    }

    pub fn set_keep_awake(&self, keep_awake: bool) {
        let prev = self.active.swap(keep_awake, Ordering::SeqCst);
        if prev == keep_awake {
            return;
        }
        apply_platform_keep_awake(keep_awake);
    }
}

impl Drop for SleepGuard {
    fn drop(&mut self) {
        if self.active.load(Ordering::SeqCst) {
            apply_platform_keep_awake(false);
        }
    }
}

#[cfg(target_os = "windows")]
fn apply_platform_keep_awake(keep_awake: bool) {
    const ES_CONTINUOUS: u32 = 0x8000_0000;
    const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
    const ES_DISPLAY_REQUIRED: u32 = 0x0000_0002;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetThreadExecutionState(es_flags: u32) -> u32;
    }

    let flags = if keep_awake {
        ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
    } else {
        ES_CONTINUOUS
    };
    // SAFETY: SetThreadExecutionState is a standard thread-level power API with no pointer inputs.
    unsafe {
        let _ = SetThreadExecutionState(flags);
    }
}

#[cfg(not(target_os = "windows"))]
fn apply_platform_keep_awake(_keep_awake: bool) {}
