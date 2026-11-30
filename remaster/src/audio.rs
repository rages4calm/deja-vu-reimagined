//! The sound: the game's 48 kHz mono samples, queued the way src/platform_sdl.c queues them (wait
//! until about three frames are in, start over after a stall), played through cpal. A card that
//! wants another rate or more channels gets them by linear resampling and copying.
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

pub const TARGET_FRAMES: usize = 3;
const MAX_FRAMES: usize = 10;

#[derive(Default)]
struct Queue {
    samples: VecDeque<f32>,
    started: bool,
    // Where the card's clock is between two of the game's samples.
    phase: f64,
    last: f32,
}

pub struct Audio {
    queue: Arc<Mutex<Queue>>,
    rate: u32,
    _stream: cpal::Stream,
}

impl Audio {
    pub fn open(rate: u32) -> Result<Audio, String> {
        let host = cpal::default_host();
        let device = host.default_output_device().ok_or("no sound card")?;
        let supported = device.default_output_config().map_err(|e| e.to_string())?;
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
        let channels = config.channels as usize;
        let step = rate as f64 / config.sample_rate as f64;
        let queue = Arc::new(Mutex::new(Queue::default()));
        let q = queue.clone();
        let next = move || -> f32 {
            let mut q = q.lock().unwrap();
            if !q.started {
                return 0.0;
            }
            q.phase += step;
            while q.phase >= 1.0 {
                q.phase -= 1.0;
                if let Some(s) = q.samples.pop_front() {
                    q.last = s;
                }
            }
            let ahead = q.samples.front().copied().unwrap_or(q.last);
            q.last + (ahead - q.last) * q.phase as f32
        };
        let err = |e| eprintln!("dejavu: sound: {e}");
        let stream = match format {
            cpal::SampleFormat::F32 => device.build_output_stream(
                config.clone(),
                move |data: &mut [f32], _| {
                    for frame in data.chunks_mut(channels) {
                        let s = next();
                        frame.fill(s);
                    }
                },
                err,
                None,
            ),
            cpal::SampleFormat::I16 => device.build_output_stream(
                config.clone(),
                move |data: &mut [i16], _| {
                    for frame in data.chunks_mut(channels) {
                        let s = (next() * 32767.0) as i16;
                        frame.fill(s);
                    }
                },
                err,
                None,
            ),
            cpal::SampleFormat::U16 => device.build_output_stream(
                config.clone(),
                move |data: &mut [u16], _| {
                    for frame in data.chunks_mut(channels) {
                        let s = ((next() * 32767.0) as i32 + 32768) as u16;
                        frame.fill(s);
                    }
                },
                err,
                None,
            ),
            other => return Err(format!("a sound card that wants {other:?} samples")),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Audio { queue, rate, _stream: stream })
    }

    /// Samples waiting, in the game's units.
    pub fn waiting(&self) -> usize {
        self.queue.lock().unwrap().samples.len()
    }

    pub fn started(&self) -> bool {
        self.queue.lock().unwrap().started
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn push(&self, samples: &[i16], volume: i32) {
        let frame = self.rate as usize / 60;
        let mut q = self.queue.lock().unwrap();
        if q.samples.len() > frame * MAX_FRAMES {
            q.samples.clear(); // a stall: start over rather than play old sound late
            q.started = false;
        }
        let gain = volume as f32 / 100.0 / 32768.0;
        q.samples.extend(samples.iter().map(|&s| s as f32 * gain));
        if !q.started && q.samples.len() >= frame * TARGET_FRAMES {
            q.started = true;
        }
    }

    /// Forgets what's waiting (F9, pause, mute). It starts again once enough is in.
    pub fn clear(&self) {
        let mut q = self.queue.lock().unwrap();
        q.samples.clear();
        q.started = false;
    }

    /// Pause: stop taking samples without forgetting whether it was going.
    pub fn hold(&self, held: bool) {
        let mut q = self.queue.lock().unwrap();
        if held {
            q.samples.clear();
            q.started = false;
        }
    }
}
