use std::collections::VecDeque;

#[derive(Debug, Clone, Copy)]
struct Sample {
    offset_ms: i64,
    rtt_ms: i64,
}

/// Sliding-window NTP-style clock offset filter (selects median offset of the lowest-RTT samples)
/// so Stage Displays and Follower consoles stay in tight visual lockstep despite Wi-Fi jitter.
pub struct ClockOffsetTracker {
    samples: VecDeque<Sample>,
    max_samples: usize,
    estimated_offset_ms: i64,
    estimated_rtt_ms: i64,
}

impl Default for ClockOffsetTracker {
    fn default() -> Self {
        Self::new(8)
    }
}

impl ClockOffsetTracker {
    pub fn new(max_samples: usize) -> Self {
        Self {
            samples: VecDeque::with_capacity(max_samples),
            max_samples: max_samples.max(1),
            estimated_offset_ms: 0,
            estimated_rtt_ms: 0,
        }
    }

    /// Record a completed ping/pong exchange:
    /// - `t0`: client send timestamp (ms)
    /// - `t1`: server receive timestamp (ms)
    /// - `t2`: server send timestamp (ms)
    /// - `t3`: client receive timestamp (ms)
    pub fn record(&mut self, t0: i64, t1: i64, t2: i64, t3: i64) {
        let rtt = ((t3 - t0) - (t2 - t1)).max(0);
        let offset = ((t1 - t0) + (t2 - t3)) / 2;

        if self.samples.len() >= self.max_samples {
            self.samples.pop_front();
        }
        self.samples.push_back(Sample {
            offset_ms: offset,
            rtt_ms: rtt,
        });

        let mut sorted: Vec<Sample> = self.samples.iter().copied().collect();
        sorted.sort_by_key(|s| s.rtt_ms);
        // Keep the fastest half of samples to reject congested/spiky Wi-Fi packets.
        let keep = (sorted.len() / 2).max(1);
        let best = &mut sorted[..keep];
        best.sort_by_key(|s| s.offset_ms);
        let mid = best[best.len() / 2];

        self.estimated_offset_ms = mid.offset_ms;
        self.estimated_rtt_ms = best.iter().map(|s| s.rtt_ms).min().unwrap_or(rtt);
    }

    /// Server time ≈ local_time + offset_ms.
    pub fn offset_ms(&self) -> i64 {
        self.estimated_offset_ms
    }

    pub fn rtt_ms(&self) -> i64 {
        self.estimated_rtt_ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_jitter_and_estimates_clock_offset() {
        let mut tracker = ClockOffsetTracker::new(8);
        // True server offset is +500ms, normal RTT is 10ms
        for _ in 0..4 {
            tracker.record(1000, 1505, 1505, 1010);
        }
        // Inject a huge asymmetric Wi-Fi jitter spike (RTT = 300ms)
        tracker.record(2000, 2750, 2750, 2300);

        assert!((tracker.offset_ms() - 500).abs() <= 2);
        assert_eq!(tracker.rtt_ms(), 10);
    }
}
