use crate::error::{Error, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioBackend {
    Hardware,
    Simulated,
}

pub struct AudioEngine {
    pub backend: AudioBackend,
    pub label: String,
    output: Option<Stream>,
    input: Option<Stream>,
    play: Arc<Mutex<PlayState>>,
    capture: Arc<Mutex<Vec<f32>>>,
    out_rate: u32,
}

struct PlayState {
    samples: Vec<f32>,
    pos: f64,
    src_rate: u32,
    speed: f32,
    playing: bool,
}

impl AudioEngine {
    pub fn new() -> Self {
        let host = cpal::default_host();
        let out = host.default_output_device();
        let inp = host.default_input_device();
        if out.is_some() {
            let label = audio_host_label();
            Self {
                backend: AudioBackend::Hardware,
                label,
                output: None,
                input: None,
                play: Arc::new(Mutex::new(PlayState {
                    samples: Vec::new(),
                    pos: 0.0,
                    src_rate: 44_100,
                    speed: 1.0,
                    playing: false,
                })),
                capture: Arc::new(Mutex::new(Vec::new())),
                out_rate: 44_100,
            }
        } else {
            let _ = inp;
            Self::simulated()
        }
    }

    pub fn simulated() -> Self {
        Self {
            backend: AudioBackend::Simulated,
            label: "Simulated".into(),
            output: None,
            input: None,
            play: Arc::new(Mutex::new(PlayState {
                samples: Vec::new(),
                pos: 0.0,
                src_rate: 44_100,
                speed: 1.0,
                playing: false,
            })),
            capture: Arc::new(Mutex::new(Vec::new())),
            out_rate: 44_100,
        }
    }

    pub fn start_playback(&mut self, samples: Vec<f32>, src_rate: u32, speed: f32) -> Result<()> {
        self.stop_playback();
        {
            let mut state = self
                .play
                .lock()
                .map_err(|_| Error::msg("audio lock poisoned"))?;
            state.samples = samples;
            state.pos = 0.0;
            state.src_rate = src_rate.max(1);
            state.speed = speed.max(0.25);
            state.playing = true;
        }
        if self.backend == AudioBackend::Simulated {
            return Ok(());
        }
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| Error::msg("no output device"))?;
        let config = device
            .default_output_config()
            .map_err(|e| Error::msg(format!("output config: {e}")))?;
        self.out_rate = config.sample_rate().0;
        let play = Arc::clone(&self.play);
        let out_rate = self.out_rate;
        let channels = config.channels() as usize;
        let stream = match config.sample_format() {
            SampleFormat::F32 => device
                .build_output_stream(
                    &config.clone().into(),
                    move |data: &mut [f32], _| write_frames(data, channels, out_rate, &play),
                    |err| eprintln!("audio output: {err}"),
                    None,
                )
                .map_err(|e| Error::msg(format!("output stream: {e}")))?,
            SampleFormat::I16 => device
                .build_output_stream(
                    &config.clone().into(),
                    move |data: &mut [i16], _| {
                        let mut tmp = vec![0.0f32; data.len()];
                        write_frames(&mut tmp, channels, out_rate, &play);
                        for (dst, src) in data.iter_mut().zip(tmp.iter()) {
                            *dst = (src.clamp(-1.0, 1.0) * 32767.0) as i16;
                        }
                    },
                    |err| eprintln!("audio output: {err}"),
                    None,
                )
                .map_err(|e| Error::msg(format!("output stream: {e}")))?,
            _ => return Err(Error::msg("unsupported output sample format")),
        };
        stream
            .play()
            .map_err(|e| Error::msg(format!("output play: {e}")))?;
        self.output = Some(stream);
        Ok(())
    }

    pub fn stop_playback(&mut self) {
        if let Ok(mut state) = self.play.lock() {
            state.playing = false;
        }
        self.output = None;
    }

    pub fn playback_position(&self) -> usize {
        self.play.lock().map(|s| s.pos as usize).unwrap_or(0)
    }

    pub fn is_playing(&self) -> bool {
        self.play.lock().map(|s| s.playing).unwrap_or(false)
    }

    pub fn start_capture(&mut self) -> Result<()> {
        self.stop_capture();
        if self.backend == AudioBackend::Simulated {
            return Err(Error::msg("no microphone"));
        }
        let host = cpal::default_host();
        let device = host
            .default_input_device()
            .ok_or_else(|| Error::msg("no input device"))?;
        let config = device
            .default_input_config()
            .map_err(|e| Error::msg(format!("input config: {e}")))?;
        let capture = Arc::clone(&self.capture);
        let channels = config.channels() as usize;
        let stream = match config.sample_format() {
            SampleFormat::F32 => device
                .build_input_stream(
                    &config.clone().into(),
                    move |data: &[f32], _| push_capture(&capture, data, channels),
                    |err| eprintln!("audio input: {err}"),
                    None,
                )
                .map_err(|e| Error::msg(format!("input stream: {e}")))?,
            SampleFormat::I16 => device
                .build_input_stream(
                    &config.clone().into(),
                    move |data: &[i16], _| {
                        let tmp: Vec<f32> = data.iter().map(|s| *s as f32 / 32768.0).collect();
                        push_capture(&capture, &tmp, channels);
                    },
                    |err| eprintln!("audio input: {err}"),
                    None,
                )
                .map_err(|e| Error::msg(format!("input stream: {e}")))?,
            _ => return Err(Error::msg("unsupported input sample format")),
        };
        stream
            .play()
            .map_err(|e| Error::msg(format!("input play: {e}")))?;
        self.input = Some(stream);
        Ok(())
    }

    pub fn stop_capture(&mut self) {
        self.input = None;
        if let Ok(mut buf) = self.capture.lock() {
            buf.clear();
        }
    }

    pub fn take_capture(&self) -> Vec<f32> {
        self.capture
            .lock()
            .map(|mut buf| buf.drain(..).collect())
            .unwrap_or_default()
    }

    pub fn input_rate(&self) -> u32 {
        cpal::default_host()
            .default_input_device()
            .and_then(|d| d.default_input_config().ok())
            .map(|c| c.sample_rate().0)
            .unwrap_or(44_100)
    }
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

fn audio_host_label() -> String {
    #[cfg(target_os = "windows")]
    {
        "WASAPI".into()
    }
    #[cfg(target_os = "macos")]
    {
        "CoreAudio".into()
    }
    #[cfg(target_os = "linux")]
    {
        "ALSA".into()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        "Host".into()
    }
}

fn write_frames(data: &mut [f32], channels: usize, out_rate: u32, play: &Arc<Mutex<PlayState>>) {
    let Ok(mut state) = play.lock() else {
        data.fill(0.0);
        return;
    };
    if !state.playing || state.samples.is_empty() {
        data.fill(0.0);
        return;
    }
    let step = (state.src_rate as f64 / out_rate.max(1) as f64) * state.speed as f64;
    let frames = data.len() / channels.max(1);
    for frame in 0..frames {
        let idx = state.pos as usize;
        let sample = if idx + 1 < state.samples.len() {
            let t = (state.pos - idx as f64) as f32;
            let a = state.samples[idx];
            let b = state.samples[idx + 1];
            a + (b - a) * t
        } else if idx < state.samples.len() {
            state.samples[idx]
        } else {
            state.playing = false;
            0.0
        };
        for ch in 0..channels {
            data[frame * channels + ch] = sample;
        }
        state.pos += step;
        if state.pos as usize >= state.samples.len() {
            state.playing = false;
        }
    }
}

fn push_capture(capture: &Arc<Mutex<Vec<f32>>>, data: &[f32], channels: usize) {
    if let Ok(mut buf) = capture.lock() {
        if channels <= 1 {
            buf.extend_from_slice(data);
        } else {
            for frame in data.chunks(channels) {
                let mut acc = 0.0;
                for s in frame {
                    acc += *s;
                }
                buf.push(acc / channels as f32);
            }
        }
        if buf.len() > 44_100 * 8 {
            let extra = buf.len() - 44_100 * 4;
            buf.drain(..extra);
        }
    }
}
