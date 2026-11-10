use sdl3::audio::{AudioCallback, AudioFormat, AudioSpec, AudioStream, AudioStreamWithCallback};
use std::{
    collections::VecDeque,
    path::Path,
    sync::{Arc, Mutex},
};

pub struct Samples(Arc<Mutex<VecDeque<f32>>>);
impl AudioCallback<f32> for Samples {
    fn callback(&mut self, stream: &mut AudioStream, requested: i32) {
        // SDL callback requests are bounded before allocating.
        let count = (requested.max(0) as usize).min(48000);
        let mut out = vec![0.0; count];
        if let Ok(mut q) = self.0.lock() {
            for v in &mut out {
                *v = q.pop_front().unwrap_or(0.0);
            }
        }
        let _ = stream.put_data_f32(&out);
    }
}
pub struct Audio {
    queue: Arc<Mutex<VecDeque<f32>>>,
    _stream: AudioStreamWithCallback<Samples>,
}
impl Audio {
    pub fn new(sdl: &sdl3::Sdl) -> Result<Self, String> {
        let audio = sdl.audio().map_err(|e| e.to_string())?;
        let queue = Arc::new(Mutex::new(VecDeque::new()));
        let spec = AudioSpec {
            freq: Some(48000),
            channels: Some(1),
            format: Some(AudioFormat::f32_sys()),
        };
        let stream = audio
            .open_playback_stream(&spec, Samples(queue.clone()))
            .map_err(|e| e.to_string())?;
        stream.resume().map_err(|e| e.to_string())?;
        Ok(Self {
            queue,
            _stream: stream,
        })
    }
    pub fn tone(&self, hz: f32, ms: u64) {
        let count = (ms.min(10000) * 48) as usize;
        if let Ok(mut q) = self.queue.lock() {
            q.clear();
            q.extend((0..count).map(|i| {
                if (i as f32 * hz / 48000.0) % 1.0 < 0.5 {
                    0.1
                } else {
                    -0.1
                }
            }));
        }
    }
    pub fn stop(&self) {
        if let Ok(mut q) = self.queue.lock() {
            q.clear();
        }
    }
    pub fn wav(&self, path: &Path) -> Result<(), String> {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
            return Err("Not a RIFF WAV".into());
        }
        let (mut pos, mut pcm, mut data) = (12, false, None);
        while pos + 8 <= bytes.len() {
            let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
            let end = pos.checked_add(8 + size).ok_or("WAV overflow")?;
            if end > bytes.len() {
                return Err("Truncated WAV".into());
            }
            if &bytes[pos..pos + 4] == b"fmt " && size >= 16 {
                let f = &bytes[pos + 8..end];
                pcm = u16::from_le_bytes(f[..2].try_into().unwrap()) == 1
                    && u16::from_le_bytes(f[2..4].try_into().unwrap()) == 1
                    && u32::from_le_bytes(f[4..8].try_into().unwrap()) == 48000
                    && u16::from_le_bytes(f[14..16].try_into().unwrap()) == 16;
            }
            if &bytes[pos..pos + 4] == b"data" {
                data = Some(&bytes[pos + 8..end]);
            }
            pos = end + (size % 2);
        }
        if !pcm {
            return Err("Expected mono 48kHz PCM16 WAV".into());
        }
        let data = data.ok_or("Missing WAV data")?;
        if let Ok(mut q) = self.queue.lock() {
            q.clear();
            q.extend(
                data.chunks_exact(2)
                    .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0 * 0.65),
            );
        }
        Ok(())
    }
}
