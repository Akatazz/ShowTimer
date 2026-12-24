use std::collections::{BTreeSet, HashMap};
use std::sync::Mutex;

use crate::config::{DmxBehavior, DmxMergeMode, DmxProtocol};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChannelKey {
    pub protocol: DmxProtocol,
    pub universe: u16,
    /// 1-indexed DMX address (1..=512).
    pub channel: u16,
}

#[derive(Debug, Clone)]
struct ActiveEffect {
    behavior: DmxBehavior,
    start_ms: i64,
    start_value: u8,
    progress_ratio: f64,
}

/// Real-time 512-channel DMX compositor supporting Static holds, timed Pulses,
/// smooth interpolated Fades, Continuous progress mapping, and HTP/LTP merging.
pub struct DmxCompositor {
    /// Stacked effects per (protocol, universe, channel) keyed by cue/source ID so multiple cues merge cleanly.
    layers: Mutex<HashMap<(ChannelKey, String), ActiveEffect>>,
    /// Cached last output values per channel for smooth fade start points.
    last_values: Mutex<HashMap<ChannelKey, u8>>,
}

impl Default for DmxCompositor {
    fn default() -> Self {
        Self::new()
    }
}

impl DmxCompositor {
    pub fn new() -> Self {
        Self {
            layers: Mutex::new(HashMap::new()),
            last_values: Mutex::new(HashMap::new()),
        }
    }

    pub fn apply_action(
        &self,
        source_id: &str,
        protocol: DmxProtocol,
        universe: u16,
        channel: u16,
        behavior: DmxBehavior,
        now_ms: i64,
    ) {
        if !(1..=512).contains(&channel) {
            return;
        }
        let targets: Vec<DmxProtocol> = match protocol {
            DmxProtocol::Both => vec![DmxProtocol::ArtNet, DmxProtocol::Sacn],
            single => vec![single],
        };
        let last_vals = self.last_values.lock().expect("dmx last_values");
        let mut layers = self.layers.lock().expect("dmx layers");

        for proto in targets {
            let key = ChannelKey {
                protocol: proto,
                universe,
                channel,
            };
            let start_value = last_vals.get(&key).copied().unwrap_or(0);
            layers.insert(
                (key, source_id.to_string()),
                ActiveEffect {
                    behavior: behavior.clone(),
                    start_ms: now_ms,
                    start_value,
                    progress_ratio: 0.0,
                },
            );
        }
    }

    pub fn update_continuous_progress(&self, progress_ratio: f64) {
        let clamped = progress_ratio.clamp(0.0, 1.0);
        let mut layers = self.layers.lock().expect("dmx layers");
        for eff in layers.values_mut() {
            if matches!(eff.behavior, DmxBehavior::ContinuousProgress { .. }) {
                eff.progress_ratio = clamped;
            }
        }
    }

    /// Evaluates a 512-byte DMX frame for a given protocol and universe at `now_ms`.
    pub fn render_universe(
        &self,
        protocol: DmxProtocol,
        universe: u16,
        merge_mode: DmxMergeMode,
        now_ms: i64,
    ) -> [u8; 512] {
        let mut frame = [0u8; 512];
        let mut ltp_timestamps = [i64::MIN; 512];
        let mut has_value = [false; 512];

        let mut layers = self.layers.lock().expect("dmx layers");
        let mut expired_keys = Vec::new();

        for ((key, src), eff) in layers.iter() {
            if key.protocol != protocol || key.universe != universe {
                continue;
            }
            let idx = (key.channel - 1) as usize;
            let elapsed = now_ms.saturating_sub(eff.start_ms).max(0) as u64;

            let (val, finished_pulse) = match eff.behavior {
                DmxBehavior::Static { value } => (value, false),
                DmxBehavior::Pulse {
                    value,
                    baseline,
                    duration_ms,
                } => {
                    if elapsed < duration_ms {
                        (value, false)
                    } else {
                        (baseline, baseline == 0)
                    }
                }
                DmxBehavior::Fade {
                    target,
                    duration_ms,
                } => {
                    if duration_ms == 0 || elapsed >= duration_ms {
                        (target, false)
                    } else {
                        let t = elapsed as f64 / duration_ms as f64;
                        let start = eff.start_value as f64;
                        let end = target as f64;
                        (
                            (start + (end - start) * t).round().clamp(0.0, 255.0) as u8,
                            false,
                        )
                    }
                }
                DmxBehavior::ContinuousProgress {
                    min_value,
                    max_value,
                } => {
                    let lo = min_value as f64;
                    let hi = max_value as f64;
                    let v = (lo + (hi - lo) * eff.progress_ratio)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    (v, false)
                }
            };

            if finished_pulse {
                expired_keys.push((*key, src.clone()));
            }

            match merge_mode {
                DmxMergeMode::Htp => {
                    frame[idx] = frame[idx].max(val);
                    has_value[idx] = true;
                }
                DmxMergeMode::Ltp => {
                    if !has_value[idx] || eff.start_ms >= ltp_timestamps[idx] {
                        frame[idx] = val;
                        ltp_timestamps[idx] = eff.start_ms;
                        has_value[idx] = true;
                    }
                }
            }
        }

        for k in expired_keys {
            layers.remove(&k);
        }
        drop(layers);

        let mut last_vals = self.last_values.lock().expect("dmx last_values");
        for (i, &val) in frame.iter().enumerate() {
            if has_value[i] {
                last_vals.insert(
                    ChannelKey {
                        protocol,
                        universe,
                        channel: (i + 1) as u16,
                    },
                    val,
                );
            }
        }

        frame
    }

    pub fn active_universes(&self, protocol: DmxProtocol) -> Vec<u16> {
        let layers = self.layers.lock().expect("dmx layers");
        let set: BTreeSet<u16> = layers
            .keys()
            .filter(|(k, _)| k.protocol == protocol)
            .map(|(k, _)| k.universe)
            .collect();
        set.into_iter().collect()
    }

    /// Emergency release / Panic blackout: clears all active cues and zeroes cached values.
    pub fn release_all(&self) {
        self.layers.lock().expect("dmx layers").clear();
        self.last_values.lock().expect("dmx last_values").clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pulse_fade_and_htp_ltp_merge_behave_accurately() {
        let comp = DmxCompositor::new();

        // Pulse Ch 1 to 255 for 300ms
        comp.apply_action(
            "cue1",
            DmxProtocol::Sacn,
            1,
            1,
            DmxBehavior::Pulse {
                value: 255,
                baseline: 0,
                duration_ms: 300,
            },
            1000,
        );
        assert_eq!(
            comp.render_universe(DmxProtocol::Sacn, 1, DmxMergeMode::Ltp, 1100)[0],
            255
        );
        assert_eq!(
            comp.render_universe(DmxProtocol::Sacn, 1, DmxMergeMode::Ltp, 1350)[0],
            0
        );

        // Fade Ch 2 from 0 -> 200 over 400ms
        comp.apply_action(
            "cue2",
            DmxProtocol::ArtNet,
            0,
            2,
            DmxBehavior::Fade {
                target: 200,
                duration_ms: 400,
            },
            2000,
        );
        assert_eq!(
            comp.render_universe(DmxProtocol::ArtNet, 0, DmxMergeMode::Ltp, 2200)[1],
            100
        );
        assert_eq!(
            comp.render_universe(DmxProtocol::ArtNet, 0, DmxMergeMode::Ltp, 2400)[1],
            200
        );

        // HTP vs LTP on Ch 3
        comp.apply_action(
            "a",
            DmxProtocol::Sacn,
            1,
            3,
            DmxBehavior::Static { value: 220 },
            3000,
        );
        comp.apply_action(
            "b",
            DmxProtocol::Sacn,
            1,
            3,
            DmxBehavior::Static { value: 80 },
            3100,
        );
        assert_eq!(
            comp.render_universe(DmxProtocol::Sacn, 1, DmxMergeMode::Htp, 3200)[2],
            220
        );
        assert_eq!(
            comp.render_universe(DmxProtocol::Sacn, 1, DmxMergeMode::Ltp, 3200)[2],
            80
        );
    }
}
