use std::f32::consts::TAU;
use std::time::Duration;

use crate::model::AlertSound;

/// Synthesized audio cue tones & optional custom WAV/OGG playback using `rodio`.
/// Designed to degrade gracefully on headless servers/CI machines without audio hardware.
pub struct AudioCuePlayer;

impl AudioCuePlayer {
    /// Lists available audio output device names for operator routing (e.g., cue headphones vs stage PA).
    pub fn list_output_devices() -> Vec<String> {
        #[cfg(feature = "audio")]
        {
            use rodio::cpal::traits::{DeviceTrait, HostTrait};
            let host = rodio::cpal::default_host();
            match host.output_devices() {
                Ok(devices) => devices.filter_map(|d| d.name().ok()).collect(),
                Err(_) => Vec::new(),
            }
        }
        #[cfg(not(feature = "audio"))]
        {
            Vec::new()
        }
    }

    /// Plays a non-blocking cue alert sound on the preferred device (or system default).
    pub fn play_async(sound: AlertSound, volume: f32, device_name: Option<String>) {
        if matches!(sound, AlertSound::None) || volume <= 0.001 {
            return;
        }
        #[cfg(feature = "audio")]
        {
            std::thread::spawn(move || {
                let _ = play_blocking(sound, volume.clamp(0.0, 1.0), device_name);
            });
        }
        #[cfg(not(feature = "audio"))]
        {
            let _ = (sound, volume, device_name);
        }
    }
}

#[cfg(feature = "audio")]
fn play_blocking(
    sound: AlertSound,
    volume: f32,
    device_name: Option<String>,
) -> Result<(), String> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    use rodio::{Decoder, OutputStream, Sink, Source};
    use std::fs::File;
    use std::io::BufReader;

    let (_stream, handle) = if let Some(ref target_name) = device_name {
        let host = rodio::cpal::default_host();
        let chosen = host.output_devices().ok().and_then(|mut iter| {
            iter.find(|d| d.name().ok().as_deref() == Some(target_name.as_str()))
        });
        match chosen {
            Some(dev) => OutputStream::try_from_device(&dev).map_err(|e| e.to_string())?,
            None => OutputStream::try_default().map_err(|e| e.to_string())?,
        }
    } else {
        OutputStream::try_default().map_err(|e| e.to_string())?
    };

    let sink = Sink::try_new(&handle).map_err(|e| e.to_string())?;
    sink.set_volume(volume);

    match sound {
        AlertSound::None => return Ok(()),
        AlertSound::SoftChime => {
            sink.append(ChimeWave::new(587.33, 240)); // D5 soft cue
        }
        AlertSound::DoubleChime => {
            sink.append(ChimeWave::new(587.33, 160));
            sink.append(
                rodio::source::Zero::<f32>::new(1, 44_100).take_duration(Duration::from_millis(80)),
            );
            sink.append(ChimeWave::new(880.0, 220));
        }
        AlertSound::WrapPulse => {
            for _ in 0..2 {
                sink.append(ChimeWave::new(783.99, 130));
                sink.append(
                    rodio::source::Zero::<f32>::new(1, 44_100)
                        .take_duration(Duration::from_millis(70)),
                );
            }
        }
        AlertSound::OvertimeBeep => {
            for _ in 0..3 {
                sink.append(ChimeWave::new(987.77, 110));
                sink.append(
                    rodio::source::Zero::<f32>::new(1, 44_100)
                        .take_duration(Duration::from_millis(60)),
                );
            }
        }
        AlertSound::CustomFile(path) => {
            let file = File::open(&path).map_err(|e| e.to_string())?;
            let source = Decoder::new(BufReader::new(file)).map_err(|e| e.to_string())?;
            sink.append(source);
        }
    }

    sink.sleep_until_end();
    Ok(())
}

/// Smooth sine wave with fast attack and exponential decay envelope (click-free cue chime).
#[cfg(feature = "audio")]
struct ChimeWave {
    freq: f32,
    sample_rate: u32,
    total_samples: usize,
    cursor: usize,
}

#[cfg(feature = "audio")]
impl ChimeWave {
    fn new(freq: f32, duration_ms: u64) -> Self {
        let sample_rate = 44_100;
        let total_samples = ((sample_rate as u64 * duration_ms) / 1000) as usize;
        Self {
            freq,
            sample_rate,
            total_samples,
            cursor: 0,
        }
    }
}

#[cfg(feature = "audio")]
impl Iterator for ChimeWave {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        if self.cursor >= self.total_samples {
            return None;
        }
        let t = self.cursor as f32 / self.sample_rate as f32;
        let progress = self.cursor as f32 / self.total_samples.max(1) as f32;
        let attack = (progress * 20.0).min(1.0);
        let decay = (1.0 - progress).powf(1.8);
        let sample = (TAU * self.freq * t).sin() * attack * decay * 0.45;
        self.cursor += 1;
        Some(sample)
    }
}

#[cfg(feature = "audio")]
impl rodio::Source for ChimeWave {
    fn current_frame_len(&self) -> Option<usize> {
        Some(self.total_samples.saturating_sub(self.cursor))
    }

    fn channels(&self) -> u16 {
        1
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        Some(Duration::from_secs_f32(
            self.total_samples as f32 / self.sample_rate as f32,
        ))
    }
}
