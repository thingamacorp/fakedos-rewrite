//! Audio model recovered from `DOSSound` (0x1000cccd0..0x1000ce720).
//!
//! The original runs two `AVAudioPlayerNode`s into the main mixer: a *tone* node
//! (volume 0.15, 0x1000ccdec) used by `tone` and `click`, and a *sample* node
//! (volume 0.5, 0x1000cceb0) used by recordings. The mixer here reproduces that
//! graph in software so it can be unit tested without an audio device.
use sdl3::audio::{AudioCallback, AudioFormat, AudioSpec, AudioStream, AudioStreamWithCallback};
use std::{
    collections::VecDeque,
    path::Path,
    sync::{Arc, Mutex},
};

/// Device rate we open. Generated sounds are 44100 Hz (0x10015f0e0), bundled WAVs 48000 Hz.
pub const DEVICE_RATE: u32 = 48000;
pub const TONE_RATE: u32 = 44100;
const TONE_NODE_VOLUME: f32 = 0.15;
const SAMPLE_NODE_VOLUME: f32 = 0.5;
/// Master volume: DOSLogic init stores 100 (0x1000b27ad), applied as value/100.
const MASTER_VOLUME: f32 = 1.0;

/// Square wave from `DOSSound.tone` (0x1000cd530): `fmod(i, rate/hz) < period/2` is high.
/// Amplitude is 0.8; the last `max(1, n/20)` frames fade linearly (0x1000cd8ae..0x1000cd916).
pub fn tone_samples(hz: f64, ms: u64) -> Vec<f32> {
    let n = (ms as f64 * TONE_RATE as f64 / 1000.0) as usize;
    if n == 0 || hz <= 0.0 {
        return Vec::new();
    }
    let period = TONE_RATE as f64 / hz;
    let mut s: Vec<f32> = (0..n)
        .map(|i| {
            if ((i as f64) % period) < period * 0.5 {
                0.8
            } else {
                -0.8
            }
        })
        .collect();
    let fade = if n >= 20 { n / 20 } else { 1 };
    for k in 0..fade {
        let index = n - fade + k;
        s[index] *= (fade - k) as f32 / fade as f32;
    }
    s
}

/// `DOSSound.click` (0x1000cd9a0): 44 frames of a 1100 Hz square wave (period 40.0909 =
/// 44100/1100, 0x10015f0f8) at 0.6, with frames 37...43 scaled by 7/8 ... 1/8.
pub fn click_samples() -> Vec<f32> {
    let period = TONE_RATE as f64 / 1100.0;
    let mut s: Vec<f32> = (0..44)
        .map(|i| {
            if ((i as f64) % period) < period * 0.5 {
                0.6
            } else {
                -0.6
            }
        })
        .collect();
    for (k, gain) in [0.875f32, 0.75, 0.625, 0.5, 0.375, 0.25, 0.125]
        .iter()
        .enumerate()
    {
        s[37 + k] *= gain;
    }
    s
}

#[derive(Default)]
struct Voice {
    queue: VecDeque<Buffer>,
}
struct Buffer {
    samples: Vec<f32>,
    rate: u32,
    position: f64,
    looping: bool,
}
impl Voice {
    fn clear(&mut self) {
        self.queue.clear();
    }
    fn push(&mut self, samples: Vec<f32>, rate: u32, looping: bool) {
        if !samples.is_empty() {
            self.queue.push_back(Buffer {
                samples,
                rate,
                position: 0.0,
                looping,
            });
        }
    }
    /// Add this voice's next `out.len()` device frames (linear resampling) into `out`.
    fn mix_into(&mut self, out: &mut [f32], gain: f32) {
        for o in out.iter_mut() {
            let Some(b) = self.queue.front_mut() else {
                break;
            };
            let i = b.position as usize;
            let next = if i + 1 < b.samples.len() {
                b.samples[i + 1]
            } else if b.looping {
                b.samples[0]
            } else {
                0.0
            };
            let frac = (b.position - i as f64) as f32;
            *o += (b.samples[i] + (next - b.samples[i]) * frac) * gain;
            b.position += b.rate as f64 / DEVICE_RATE as f64;
            if b.position as usize >= b.samples.len() {
                if b.looping {
                    b.position -= b.samples.len() as f64;
                } else {
                    self.queue.pop_front();
                }
            }
        }
    }
}

#[derive(Default)]
pub struct Mixer {
    tone_node: Voice,
    sample_node: Voice,
    /// `DOSSound.volume` (`VOLUME=` / 100); `None` is the default 100.
    volume: Option<f32>,
}
impl Mixer {
    /// `tone`: stops the node, schedules one buffer, plays (0x1000cd91b..0x1000cd948).
    pub fn tone(&mut self, hz: f64, ms: u64) {
        let s = tone_samples(hz, ms);
        if !s.is_empty() {
            self.tone_node.clear();
            self.tone_node.push(s, TONE_RATE, false);
        }
    }
    /// `click`: schedules without stopping, so clicks queue behind a running tone (0x1000cdc5b).
    pub fn click(&mut self) {
        self.tone_node.push(click_samples(), TONE_RATE, false);
    }
    /// `play` uses buffer option `.interrupts` (0x1000ce4a9, r8d = 2).
    pub fn play(&mut self, samples: Vec<f32>, rate: u32) {
        self.sample_node.clear();
        self.sample_node.push(samples, rate, false);
    }
    /// `queue` (flag 0, 0x1000ce530) appends after what is playing.
    pub fn queue(&mut self, samples: Vec<f32>, rate: u32) {
        self.sample_node.push(samples, rate, false);
    }
    /// `playLoop` (flag 1, 0x1000ce540) schedules with `.loops`.
    pub fn play_loop(&mut self, samples: Vec<f32>, rate: u32) {
        self.sample_node.push(samples, rate, true);
    }
    /// `stop` stops both player nodes (0x1000ce6b7..0x1000ce6c7).
    pub fn stop(&mut self) {
        self.tone_node.clear();
        self.sample_node.clear();
    }
    pub fn render(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        let volume = self.volume.unwrap_or(MASTER_VOLUME);
        self.tone_node.mix_into(out, TONE_NODE_VOLUME * volume);
        self.sample_node.mix_into(out, SAMPLE_NODE_VOLUME * volume);
        for v in out.iter_mut() {
            *v = v.clamp(-1.0, 1.0);
        }
    }
}

/// Decode the bundled recordings: mono 16-bit PCM WAV. The rate is taken from the file
/// (all seven shipped files are 48000 Hz).
pub fn parse_wav(bytes: &[u8]) -> Result<(Vec<f32>, u32), String> {
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("Not a RIFF WAV".into());
    }
    let (mut pos, mut rate, mut data) = (12usize, None, None);
    while pos + 8 <= bytes.len() {
        let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let end = pos.checked_add(8 + size).ok_or("WAV overflow")?;
        if end > bytes.len() {
            return Err("Truncated WAV".into());
        }
        if &bytes[pos..pos + 4] == b"fmt " && size >= 16 {
            let f = &bytes[pos + 8..end];
            let ok = u16::from_le_bytes(f[..2].try_into().unwrap()) == 1
                && u16::from_le_bytes(f[2..4].try_into().unwrap()) == 1
                && u16::from_le_bytes(f[14..16].try_into().unwrap()) == 16;
            if !ok {
                return Err("Expected mono PCM16 WAV".into());
            }
            rate = Some(u32::from_le_bytes(f[4..8].try_into().unwrap()));
        }
        if &bytes[pos..pos + 4] == b"data" {
            data = Some(&bytes[pos + 8..end]);
        }
        pos = end + (size % 2);
    }
    let rate = rate.ok_or("Missing WAV format")?;
    let data = data.ok_or("Missing WAV data")?;
    Ok((
        data.chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0)
            .collect(),
        rate,
    ))
}

pub struct Samples(Arc<Mutex<Mixer>>);
impl AudioCallback<f32> for Samples {
    fn callback(&mut self, stream: &mut AudioStream, requested: i32) {
        // SDL callback requests are bounded before allocating.
        // sdl3 already converts SDL's byte count into samples (audio.rs:1002).
        let count = (requested.max(0) as usize).min(DEVICE_RATE as usize);
        let mut out = vec![0.0; count];
        if let Ok(mut m) = self.0.lock() {
            m.render(&mut out);
        }
        let _ = stream.put_data_f32(&out);
    }
}
pub struct Audio {
    mixer: Arc<Mutex<Mixer>>,
    _stream: AudioStreamWithCallback<Samples>,
}
impl Audio {
    pub fn new(sdl: &sdl3::Sdl) -> Result<Self, String> {
        let audio = sdl.audio().map_err(|e| e.to_string())?;
        let mixer = Arc::new(Mutex::new(Mixer::default()));
        let spec = AudioSpec {
            freq: Some(DEVICE_RATE as i32),
            channels: Some(1),
            format: Some(AudioFormat::f32_sys()),
        };
        let stream = audio
            .open_playback_stream(&spec, Samples(mixer.clone()))
            .map_err(|e| e.to_string())?;
        stream.resume().map_err(|e| e.to_string())?;
        Ok(Self {
            mixer,
            _stream: stream,
        })
    }
    pub fn set_volume(&self, volume: f32) {
        if let Ok(mut m) = self.mixer.lock() {
            m.volume = Some(volume.clamp(0.0, 1.0));
        }
    }
    pub fn tone(&self, hz: f32, ms: u64) {
        if let Ok(mut m) = self.mixer.lock() {
            m.tone(hz as f64, ms);
        }
    }
    pub fn click(&self) {
        if let Ok(mut m) = self.mixer.lock() {
            m.click();
        }
    }
    pub fn stop(&self) {
        if let Ok(mut m) = self.mixer.lock() {
            m.stop();
        }
    }
    pub fn queue_wav(&self, path: &Path) -> Result<(), String> {
        let (samples, rate) = parse_wav(&std::fs::read(path).map_err(|e| e.to_string())?)?;
        if let Ok(mut m) = self.mixer.lock() {
            m.queue(samples, rate);
        }
        Ok(())
    }
    /// `playLoop`: repeat after what is playing, until `stop`.
    pub fn loop_wav(&self, path: &Path) -> Result<(), String> {
        let (samples, rate) = parse_wav(&std::fs::read(path).map_err(|e| e.to_string())?)?;
        if let Ok(mut m) = self.mixer.lock() {
            m.play_loop(samples, rate);
        }
        Ok(())
    }
    pub fn wav(&self, path: &Path) -> Result<(), String> {
        let (samples, rate) = parse_wav(&std::fs::read(path).map_err(|e| e.to_string())?)?;
        if let Ok(mut m) = self.mixer.lock() {
            m.play(samples, rate);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tone_is_44k_square_at_0_8_with_five_percent_fade() {
        let s = tone_samples(1000.0, 120); // 0x1000cd5a5: ms * 44100 / 1000
        assert_eq!(s.len(), 5292);
        assert_eq!(s[0], 0.8);
        assert_eq!(s[22], 0.8); // period 44.1: high until 22.05
        assert_eq!(s[23], -0.8);
        let fade = 5292 / 20;
        assert!((s[5292 - fade].abs() - 0.8).abs() < 1e-6); // ratio fade/fade = 1
        assert!(s[5291].abs() < 0.8 / fade as f32 + 1e-6); // ratio 1/fade
    }

    #[test]
    fn short_tone_fades_one_frame() {
        let s = tone_samples(1000.0, 0); // n = 0 -> nothing, as `testq %r13; jle`
        assert!(s.is_empty());
        let s = tone_samples(1000.0, 1); // 44 frames
        assert_eq!(s.len(), 44);
    }

    #[test]
    fn click_matches_constants() {
        let s = click_samples();
        assert_eq!(s.len(), 44);
        assert_eq!(s[0], 0.6);
        assert!((s[36].abs() - 0.6).abs() < 1e-6);
        assert!((s[37].abs() - 0.6 * 0.875).abs() < 1e-6);
        assert!((s[43].abs() - 0.6 * 0.125).abs() < 1e-6);
    }

    #[test]
    fn tone_replaces_but_click_queues() {
        let mut m = Mixer::default();
        m.tone(1000.0, 100);
        m.click();
        assert_eq!(m.tone_node.queue.len(), 2);
        m.tone(500.0, 100);
        assert_eq!(m.tone_node.queue.len(), 1);
    }

    #[test]
    fn recordings_interrupt_queue_and_loop() {
        let mut m = Mixer::default();
        m.play(vec![0.5; 10], DEVICE_RATE);
        m.play(vec![0.25; 10], DEVICE_RATE);
        assert_eq!(m.sample_node.queue.len(), 1);
        m.queue(vec![0.1; 10], DEVICE_RATE);
        assert_eq!(m.sample_node.queue.len(), 2);
        m.stop();
        m.play_loop(vec![0.5; 4], DEVICE_RATE);
        let mut out = [0.0; 20];
        m.render(&mut out);
        assert!(out.iter().all(|v| (*v - 0.25).abs() < 1e-6)); // 0.5 * node volume 0.5
    }

    #[test]
    fn node_volumes_are_applied() {
        let mut m = Mixer::default();
        m.tone(1000.0, 100);
        let mut out = [0.0; 4];
        m.render(&mut out);
        assert!((out[0] - 0.8 * 0.15).abs() < 1e-6);
    }

    #[test]
    fn wav_parser_reads_rate() {
        let mut w = Vec::new();
        w.extend(b"RIFF");
        w.extend(&(36u32 + 4).to_le_bytes());
        w.extend(b"WAVEfmt ");
        w.extend(&16u32.to_le_bytes());
        w.extend(&1u16.to_le_bytes());
        w.extend(&1u16.to_le_bytes());
        w.extend(&48000u32.to_le_bytes());
        w.extend(&96000u32.to_le_bytes());
        w.extend(&2u16.to_le_bytes());
        w.extend(&16u16.to_le_bytes());
        w.extend(b"data");
        w.extend(&4u32.to_le_bytes());
        w.extend(&16384i16.to_le_bytes());
        w.extend(&(-16384i16).to_le_bytes());
        let (s, r) = parse_wav(&w).unwrap();
        assert_eq!(r, 48000);
        assert_eq!(s, vec![0.5, -0.5]);
    }
}
