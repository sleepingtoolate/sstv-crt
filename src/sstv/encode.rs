use crate::error::{Error, Result};
use crate::image::{resize_bilinear, Rgb, RgbImage};
use crate::sstv::spec::{
    header_duration_ms, ms_to_samples, pixel_to_freq, vis_bits, ModeSpec, SstvMode, BREAK_MS,
    FREQ_BLACK, FREQ_LEADER, FREQ_PORCH_CHROMA, FREQ_SEP_BY, FREQ_SYNC, FREQ_VIS_ONE,
    FREQ_VIS_ZERO, LEADER_MS, VIS_BIT_MS,
};
use crate::wav::WavAudio;
use std::f64::consts::PI;

#[derive(Debug, Clone)]
pub struct EncodeConfig {
    pub mode: SstvMode,
    pub sample_rate: u32,
}

impl Default for EncodeConfig {
    fn default() -> Self {
        Self {
            mode: SstvMode::MartinM1,
            sample_rate: 44_100,
        }
    }
}

pub fn encode_image(image: &RgbImage, config: &EncodeConfig) -> Result<WavAudio> {
    if !(8_000..=96_000).contains(&config.sample_rate) {
        return Err(Error::Sstv("sample rate must be 8000..=96000".into()));
    }
    let spec = config.mode.spec();
    let prepared = prepare_image(image, spec)?;
    let mut osc = PhaseOsc::new(config.sample_rate);
    let mut samples = Vec::new();
    write_header(&mut osc, &mut samples, spec.vis, config.sample_rate);
    match spec.mode {
        SstvMode::MartinM1 => {
            encode_martin(&prepared, spec, &mut osc, &mut samples, config.sample_rate)
        }
        SstvMode::Robot36 => {
            encode_robot36(&prepared, spec, &mut osc, &mut samples, config.sample_rate)
        }
        SstvMode::Robot8Bw => {
            encode_robot8(&prepared, spec, &mut osc, &mut samples, config.sample_rate)
        }
    }
    let _ = header_duration_ms();
    Ok(WavAudio {
        sample_rate: config.sample_rate,
        samples,
    })
}

fn prepare_image(image: &RgbImage, spec: ModeSpec) -> Result<RgbImage> {
    if image.width == spec.width && image.height == spec.height {
        Ok(image.clone())
    } else {
        resize_bilinear(image, spec.width, spec.height)
    }
}

struct PhaseOsc {
    phase: f64,
    sample_rate: f64,
}

impl PhaseOsc {
    fn new(sample_rate: u32) -> Self {
        Self {
            phase: 0.0,
            sample_rate: sample_rate as f64,
        }
    }

    fn tone(&mut self, freq: f64, count: usize, out: &mut Vec<f32>) {
        if count == 0 {
            return;
        }
        let step = 2.0 * PI * freq / self.sample_rate;
        for _ in 0..count {
            out.push((self.phase.sin() as f32) * 0.85);
            self.phase += step;
            if self.phase >= 2.0 * PI {
                self.phase -= 2.0 * PI;
            }
        }
    }

    fn tone_ms(&mut self, freq: f64, ms: f64, sample_rate: u32, out: &mut Vec<f32>) {
        self.tone(freq, ms_to_samples(ms, sample_rate), out);
    }
}

fn write_header(osc: &mut PhaseOsc, out: &mut Vec<f32>, vis: u8, sample_rate: u32) {
    osc.tone_ms(FREQ_LEADER, LEADER_MS, sample_rate, out);
    osc.tone_ms(FREQ_SYNC, BREAK_MS, sample_rate, out);
    osc.tone_ms(FREQ_LEADER, LEADER_MS, sample_rate, out);
    osc.tone_ms(FREQ_SYNC, VIS_BIT_MS, sample_rate, out);
    for bit in vis_bits(vis) {
        let freq = if bit { FREQ_VIS_ONE } else { FREQ_VIS_ZERO };
        osc.tone_ms(freq, VIS_BIT_MS, sample_rate, out);
    }
    osc.tone_ms(FREQ_SYNC, VIS_BIT_MS, sample_rate, out);
}

fn encode_martin(
    image: &RgbImage,
    spec: ModeSpec,
    osc: &mut PhaseOsc,
    out: &mut Vec<f32>,
    sample_rate: u32,
) {
    for y in 0..spec.height {
        osc.tone_ms(FREQ_SYNC, spec.sync_ms, sample_rate, out);
        osc.tone_ms(FREQ_BLACK, spec.porch_ms, sample_rate, out);
        scan_channel(image, y, Channel::G, spec, osc, out, sample_rate);
        osc.tone_ms(FREQ_BLACK, spec.septr_ms, sample_rate, out);
        scan_channel(image, y, Channel::B, spec, osc, out, sample_rate);
        osc.tone_ms(FREQ_BLACK, spec.septr_ms, sample_rate, out);
        scan_channel(image, y, Channel::R, spec, osc, out, sample_rate);
        osc.tone_ms(FREQ_BLACK, spec.septr_ms, sample_rate, out);
    }
}

fn encode_robot8(
    image: &RgbImage,
    spec: ModeSpec,
    osc: &mut PhaseOsc,
    out: &mut Vec<f32>,
    sample_rate: u32,
) {
    for y in 0..spec.height {
        osc.tone_ms(FREQ_SYNC, spec.sync_ms, sample_rate, out);
        scan_luma(image, y, spec, osc, out, sample_rate);
    }
}

fn encode_robot36(
    image: &RgbImage,
    spec: ModeSpec,
    osc: &mut PhaseOsc,
    out: &mut Vec<f32>,
    sample_rate: u32,
) {
    let height = spec.height;
    for y in 0..height {
        osc.tone_ms(FREQ_SYNC, spec.sync_ms, sample_rate, out);
        osc.tone_ms(FREQ_BLACK, spec.porch_ms, sample_rate, out);
        scan_y(image, y, spec, osc, out, sample_rate);
        let even = y % 2 == 0;
        if even {
            osc.tone_ms(FREQ_BLACK, spec.septr_ms, sample_rate, out);
        } else {
            osc.tone_ms(FREQ_SEP_BY, spec.septr_ms, sample_rate, out);
        }
        osc.tone_ms(FREQ_PORCH_CHROMA, spec.chroma_porch_ms, sample_rate, out);
        let y_pair = if even {
            (y + 1).min(height - 1)
        } else {
            y.saturating_sub(1)
        };
        scan_chroma(
            image,
            ChromaScan {
                y0: y,
                y1: y_pair,
                ry: even,
            },
            spec,
            osc,
            out,
            sample_rate,
        );
    }
}

#[derive(Clone, Copy)]
enum Channel {
    R,
    G,
    B,
}

fn scan_channel(
    image: &RgbImage,
    y: u32,
    channel: Channel,
    spec: ModeSpec,
    osc: &mut PhaseOsc,
    out: &mut Vec<f32>,
    sample_rate: u32,
) {
    let total = ms_to_samples(spec.scan_ms, sample_rate).max(spec.width as usize);
    for x in 0..spec.width {
        let start = (x as usize * total) / spec.width as usize;
        let end = ((x as usize + 1) * total) / spec.width as usize;
        let px = image.get(x, y);
        let value = match channel {
            Channel::R => px.r,
            Channel::G => px.g,
            Channel::B => px.b,
        };
        osc.tone(pixel_to_freq(value), end.saturating_sub(start), out);
    }
}

fn scan_luma(
    image: &RgbImage,
    y: u32,
    spec: ModeSpec,
    osc: &mut PhaseOsc,
    out: &mut Vec<f32>,
    sample_rate: u32,
) {
    let total = ms_to_samples(spec.scan_ms, sample_rate).max(spec.width as usize);
    for x in 0..spec.width {
        let start = (x as usize * total) / spec.width as usize;
        let end = ((x as usize + 1) * total) / spec.width as usize;
        osc.tone(
            pixel_to_freq(image.get(x, y).luma()),
            end.saturating_sub(start),
            out,
        );
    }
}

fn scan_y(
    image: &RgbImage,
    y: u32,
    spec: ModeSpec,
    osc: &mut PhaseOsc,
    out: &mut Vec<f32>,
    sample_rate: u32,
) {
    let total = ms_to_samples(spec.scan_ms, sample_rate).max(spec.width as usize);
    for x in 0..spec.width {
        let start = (x as usize * total) / spec.width as usize;
        let end = ((x as usize + 1) * total) / spec.width as usize;
        let (yy, _, _) = rgb_to_ycbcr(image.get(x, y));
        osc.tone(pixel_to_freq(yy), end.saturating_sub(start), out);
    }
}

struct ChromaScan {
    y0: u32,
    y1: u32,
    ry: bool,
}

fn scan_chroma(
    image: &RgbImage,
    chroma: ChromaScan,
    spec: ModeSpec,
    osc: &mut PhaseOsc,
    out: &mut Vec<f32>,
    sample_rate: u32,
) {
    let y0 = chroma.y0;
    let y1 = chroma.y1;
    let ry = chroma.ry;
    let total = ms_to_samples(spec.chroma_ms, sample_rate).max(spec.width as usize);
    for x in 0..spec.width {
        let start = (x as usize * total) / spec.width as usize;
        let end = ((x as usize + 1) * total) / spec.width as usize;
        let (_, cb0, cr0) = rgb_to_ycbcr(image.get(x, y0));
        let (_, cb1, cr1) = rgb_to_ycbcr(image.get(x, y1));
        let value = if ry {
            ((cr0 as u16 + cr1 as u16) / 2) as u8
        } else {
            ((cb0 as u16 + cb1 as u16) / 2) as u8
        };
        osc.tone(pixel_to_freq(value), end.saturating_sub(start), out);
    }
}

pub fn rgb_to_ycbcr(px: Rgb) -> (u8, u8, u8) {
    let r = px.r as f32;
    let g = px.g as f32;
    let b = px.b as f32;
    let y = 16.0 + 0.003906 * (65.738 * r + 129.057 * g + 25.064 * b);
    let cb = 128.0 + 0.003906 * (-37.945 * r - 74.494 * g + 112.439 * b);
    let cr = 128.0 + 0.003906 * (112.439 * r - 94.154 * g - 18.285 * b);
    (
        y.round().clamp(0.0, 255.0) as u8,
        cb.round().clamp(0.0, 255.0) as u8,
        cr.round().clamp(0.0, 255.0) as u8,
    )
}

pub fn ycbcr_to_rgb(y: u8, cb: u8, cr: u8) -> Rgb {
    let yy = y as f32;
    let u = cb as f32 - 128.0;
    let v = cr as f32 - 128.0;
    let r = yy + 1.402 * v;
    let g = yy - 0.344136 * u - 0.714136 * v;
    let b = yy + 1.772 * u;
    Rgb::new(
        r.round().clamp(0.0, 255.0) as u8,
        g.round().clamp(0.0, 255.0) as u8,
        b.round().clamp(0.0, 255.0) as u8,
    )
}
