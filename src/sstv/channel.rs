use crate::error::{Error, Result};
use crate::wav::WavAudio;
use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;

#[derive(Debug, Clone)]
pub struct ChannelConfig {
    pub snr_db: Option<f32>,
    pub fading: f32,
    pub impulse: f32,
    pub slant_ppm: f32,
    pub seed: u64,
}

impl Default for ChannelConfig {
    fn default() -> Self {
        Self {
            snr_db: None,
            fading: 0.0,
            impulse: 0.0,
            slant_ppm: 0.0,
            seed: 0x5353_5456,
        }
    }
}

impl ChannelConfig {
    pub fn is_identity(&self) -> bool {
        self.snr_db.is_none()
            && self.fading <= 0.0
            && self.impulse <= 0.0
            && self.slant_ppm.abs() < 0.01
    }
}

pub fn apply_channel(audio: &WavAudio, config: &ChannelConfig) -> Result<WavAudio> {
    if audio.samples.is_empty() {
        return Err(Error::Sstv("cannot impair empty audio".into()));
    }
    let mut samples = audio.samples.clone();
    let mut rng = ChaCha8Rng::seed_from_u64(config.seed);

    if config.slant_ppm.abs() >= 0.01 {
        samples = resample_clock(&samples, config.slant_ppm)?;
    }
    if config.fading > 0.0 {
        apply_fading(&mut samples, audio.sample_rate, config.fading, &mut rng);
    }
    if let Some(snr) = config.snr_db {
        apply_awgn(&mut samples, snr, &mut rng);
    }
    if config.impulse > 0.0 {
        apply_impulse(&mut samples, config.impulse, &mut rng);
    }
    for s in &mut samples {
        if !s.is_finite() {
            *s = 0.0;
        }
        *s = s.clamp(-1.0, 1.0);
    }
    Ok(WavAudio {
        sample_rate: audio.sample_rate,
        samples,
    })
}

fn resample_clock(input: &[f32], slant_ppm: f32) -> Result<Vec<f32>> {
    let ratio = 1.0 + (slant_ppm as f64) * 1e-6;
    if !(0.90..=1.10).contains(&ratio) {
        return Err(Error::Sstv(
            "slant-ppm produces an unsafe resample ratio".into(),
        ));
    }
    let out_len = ((input.len() as f64) * ratio).round() as usize;
    if out_len == 0 {
        return Err(Error::Sstv("resample produced empty audio".into()));
    }
    let mut out = Vec::with_capacity(out_len);
    let last = input.len() - 1;
    for i in 0..out_len {
        let src = i as f64 / ratio;
        let i0 = src.floor() as usize;
        let i1 = (i0 + 1).min(last);
        let t = (src - i0 as f64) as f32;
        let s0 = input[i0.min(last)];
        let s1 = input[i1];
        out.push(s0 + (s1 - s0) * t);
    }
    Ok(out)
}

fn apply_awgn(samples: &mut [f32], snr_db: f32, rng: &mut ChaCha8Rng) {
    let mut power = 0.0f64;
    for s in samples.iter() {
        power += (*s as f64) * (*s as f64);
    }
    let rms = (power / samples.len().max(1) as f64).sqrt().max(1e-6);
    let noise_rms = rms / 10f64.powf(snr_db as f64 / 20.0);
    for s in samples.iter_mut() {
        let n = gaussian(rng) * noise_rms as f32;
        *s += n;
    }
}

fn apply_fading(samples: &mut [f32], sample_rate: u32, amount: f32, rng: &mut ChaCha8Rng) {
    let amount = amount.clamp(0.0, 1.0);
    let hop = (sample_rate as usize / 8).max(32);
    let mut env = 1.0f32;
    for (i, s) in samples.iter_mut().enumerate() {
        if i % hop == 0 {
            let u1 = rng.gen::<f32>().clamp(1e-6, 1.0);
            let u2 = rng.gen::<f32>();
            let rayleigh = (-2.0 * u1.ln()).sqrt() * (std::f32::consts::TAU * u2).cos().abs();
            let target = (1.0 - amount) + amount * rayleigh.clamp(0.05, 1.8);
            env = 0.65 * env + 0.35 * target;
        }
        *s *= env;
    }
}

fn apply_impulse(samples: &mut [f32], amount: f32, rng: &mut ChaCha8Rng) {
    let amount = amount.clamp(0.0, 1.0);
    let probability = 0.00015 + 0.0025 * amount;
    let mut i = 0usize;
    while i < samples.len() {
        if rng.gen::<f32>() < probability {
            let width = 8 + (rng.gen::<u32>() % 48) as usize;
            let amp = 0.45 + 0.55 * amount;
            for k in 0..width {
                if i + k >= samples.len() {
                    break;
                }
                let sign = if rng.gen::<bool>() { 1.0 } else { -1.0 };
                samples[i + k] += sign * amp * (1.0 - k as f32 / width as f32);
            }
            i += width;
        } else {
            i += 1;
        }
    }
}

fn gaussian(rng: &mut ChaCha8Rng) -> f32 {
    let u1 = rng.gen::<f32>().clamp(1e-7, 1.0);
    let u2 = rng.gen::<f32>();
    (-2.0 * u1.ln()).sqrt() * (std::f32::consts::TAU * u2).cos()
}
