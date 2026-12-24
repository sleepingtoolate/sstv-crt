use crate::error::{Error, Result};
use crate::image::{Rgb, RgbImage};
use crate::sstv::encode::ycbcr_to_rgb;
use crate::sstv::spec::{
    freq_to_pixel, ms_to_samples, ModeSpec, SstvMode, BREAK_MS, FREQ_LEADER, FREQ_SYNC,
    FREQ_VIS_ONE, FREQ_VIS_ZERO, LEADER_MS, VIS_BIT_MS,
};
use crate::wav::WavAudio;
use std::f64::consts::PI;

#[derive(Debug, Clone)]
pub struct DecodeConfig {
    pub mode: Option<SstvMode>,
    pub slant_percent: f32,
}

impl Default for DecodeConfig {
    fn default() -> Self {
        Self {
            mode: None,
            slant_percent: 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DecodeResult {
    pub image: RgbImage,
    pub mode: SstvMode,
    pub vis_code: u8,
    pub vis_locked: bool,
    pub lines_decoded: u32,
}

#[derive(Debug, Clone)]
pub struct DecodeSnapshot {
    pub image: RgbImage,
    pub line: u32,
    pub mode: SstvMode,
    pub vis_locked: bool,
    pub instant_hz: f64,
    pub sample_index: usize,
}

pub fn decode_audio(audio: &WavAudio, config: &DecodeConfig) -> Result<DecodeResult> {
    let freq = demodulate(&audio.samples, audio.sample_rate)?;
    decode_from_freq(&freq, audio.sample_rate, config, None)
}

pub fn decode_streaming(
    audio: &WavAudio,
    config: &DecodeConfig,
    snapshot_every_lines: u32,
) -> Result<(DecodeResult, Vec<DecodeSnapshot>)> {
    let freq = demodulate(&audio.samples, audio.sample_rate)?;
    let mut snapshots = Vec::new();
    let result = decode_from_freq(
        &freq,
        audio.sample_rate,
        config,
        Some((&mut snapshots, snapshot_every_lines.max(1))),
    )?;
    Ok((result, snapshots))
}

pub fn demodulate(samples: &[f32], sample_rate: u32) -> Result<Vec<f64>> {
    if samples.len() < 64 {
        return Err(Error::Sstv("audio too short to demodulate".into()));
    }
    if sample_rate < 8_000 {
        return Err(Error::Sstv("sample rate too low".into()));
    }
    let mut demod = DemodState::new(sample_rate);
    let mut freq = Vec::with_capacity(samples.len());
    for sample in samples {
        freq.push(demod.push(*sample));
    }
    Ok(freq)
}

pub struct DemodState {
    sample_rate: u32,
    hp: Biquad,
    lp: Biquad,
    i_lp: CascadeLp,
    q_lp: CascadeLp,
    phase_osc: f64,
    prev_phase: f64,
    started: bool,
    smooth: Vec<f64>,
    smooth_acc: f64,
    smooth_win: usize,
}

impl DemodState {
    pub fn new(sample_rate: u32) -> Self {
        let win = ((sample_rate as f64) * 0.00080).round().max(5.0) as usize;
        Self {
            sample_rate,
            hp: Biquad::highpass(sample_rate, 950.0, 0.707),
            lp: Biquad::lowpass(sample_rate, 2550.0, 0.707),
            i_lp: CascadeLp::new(sample_rate, 700.0),
            q_lp: CascadeLp::new(sample_rate, 700.0),
            phase_osc: 0.0,
            prev_phase: 0.0,
            started: false,
            smooth: Vec::with_capacity(win),
            smooth_acc: 0.0,
            smooth_win: win,
        }
    }

    pub fn push(&mut self, sample: f32) -> f64 {
        let filtered = self.lp.process(self.hp.process(sample));
        let filtered = if filtered.is_finite() { filtered } else { 0.0 };
        let fs = self.sample_rate as f64;
        let f0 = 1900.0;
        let step = 2.0 * PI * f0 / fs;
        let i = self.i_lp.process(filtered as f64 * self.phase_osc.cos());
        let q = self.q_lp.process(filtered as f64 * -self.phase_osc.sin());
        self.phase_osc += step;
        if self.phase_osc >= 2.0 * PI {
            self.phase_osc -= 2.0 * PI;
        }
        let phase = q.atan2(i);
        let inst = if !self.started {
            self.started = true;
            self.prev_phase = phase;
            f0
        } else {
            let mut dphi = phase - self.prev_phase;
            while dphi > PI {
                dphi -= 2.0 * PI;
            }
            while dphi < -PI {
                dphi += 2.0 * PI;
            }
            self.prev_phase = phase;
            let value = f0 + dphi * fs / (2.0 * PI);
            if value.is_finite() {
                value.clamp(800.0, 2800.0)
            } else {
                FREQ_LEADER
            }
        };
        self.smooth.push(inst);
        self.smooth_acc += inst;
        if self.smooth.len() > self.smooth_win {
            if let Some(old) = self.smooth.first().copied() {
                self.smooth_acc -= old;
            }
            self.smooth.remove(0);
        }
        let n = self.smooth.len().max(1) as f64;
        self.smooth_acc / n
    }
}

pub(crate) fn decode_from_freq(
    freq: &[f64],
    sample_rate: u32,
    config: &DecodeConfig,
    mut snapshots: Option<(&mut Vec<DecodeSnapshot>, u32)>,
) -> Result<DecodeResult> {
    if !(config.slant_percent >= -3.0 && config.slant_percent <= 3.0) {
        return Err(Error::Sstv(
            "slant must be within -3.0..=+3.0 percent".into(),
        ));
    }
    let scale = 1.0 + config.slant_percent as f64 / 100.0;
    let vis = detect_vis(freq, sample_rate);
    let (mode, vis_code, vis_locked, image_start) = match (config.mode, vis) {
        (Some(forced), Some(found)) => (forced, found.code, true, found.image_start),
        (Some(forced), None) => {
            let start = find_first_sync(freq, sample_rate, 0).unwrap_or(0);
            (forced, forced.vis_code(), false, start)
        }
        (None, Some(found)) => {
            let mode = SstvMode::from_vis(found.code)
                .ok_or_else(|| Error::Sstv(format!("unsupported VIS code {}", found.code)))?;
            (mode, found.code, true, found.image_start)
        }
        (None, None) => {
            return Err(Error::Sstv(
                "VIS header not found; pass --mode to force a decoder".into(),
            ))
        }
    };

    let spec = mode.spec();
    let mut image = RgbImage::new(spec.width, spec.height, Rgb::new(0, 0, 0))?;
    let mut y_plane = vec![0u8; (spec.width * spec.height) as usize];
    let mut cb_plane = vec![128u8; (spec.width * spec.height) as usize];
    let mut cr_plane = vec![128u8; (spec.width * spec.height) as usize];

    let line_samples = ((spec.line_ms * scale) * 0.001 * sample_rate as f64).round() as usize;
    let mut cursor = image_start;
    let mut lines_decoded = 0u32;

    for line in 0..spec.height {
        let search_from = cursor.saturating_sub(ms_to_samples(4.0 * scale, sample_rate));
        let sync =
            find_sync_near(freq, sample_rate, search_from, spec.sync_ms * scale).unwrap_or(cursor);
        cursor = sync;
        match spec.mode {
            SstvMode::MartinM1 => {
                decode_martin_line(freq, sample_rate, spec, scale, cursor, line, &mut image)
            }
            SstvMode::Robot8Bw => {
                decode_robot8_line(freq, sample_rate, spec, scale, cursor, line, &mut image)
            }
            SstvMode::Robot36 => decode_robot36_line(
                freq,
                sample_rate,
                spec,
                scale,
                cursor,
                line,
                RobotPlanes {
                    y: &mut y_plane,
                    cb: &mut cb_plane,
                    cr: &mut cr_plane,
                },
            ),
        }
        lines_decoded += 1;
        cursor = cursor.saturating_add(line_samples.max(1));
        if cursor >= freq.len() && line + 1 < spec.height {
            break;
        }
        if let Some((snaps, every)) = snapshots.as_mut() {
            if line % *every == 0 || line + 1 == spec.height {
                let mut frame = image.clone();
                if spec.mode == SstvMode::Robot36 {
                    compose_robot36(&mut frame, spec, &y_plane, &cb_plane, &cr_plane, line);
                }
                snaps.push(DecodeSnapshot {
                    image: frame,
                    line: line + 1,
                    mode: spec.mode,
                    vis_locked,
                    instant_hz: freq.get(cursor.min(freq.len() - 1)).copied().unwrap_or(0.0),
                    sample_index: cursor.min(freq.len()),
                });
            }
        }
    }

    if spec.mode == SstvMode::Robot36 {
        compose_robot36(
            &mut image,
            spec,
            &y_plane,
            &cb_plane,
            &cr_plane,
            spec.height.saturating_sub(1),
        );
    }

    Ok(DecodeResult {
        image,
        mode,
        vis_code,
        vis_locked,
        lines_decoded,
    })
}

pub(crate) struct VisLock {
    pub code: u8,
    pub image_start: usize,
}

pub(crate) fn detect_vis(freq: &[f64], sample_rate: u32) -> Option<VisLock> {
    let leader = ms_to_samples(LEADER_MS, sample_rate);
    let break_n = ms_to_samples(BREAK_MS, sample_rate);
    let bit_n = ms_to_samples(VIS_BIT_MS, sample_rate);
    if freq.len() < leader + break_n + leader + bit_n * 10 {
        return None;
    }
    let hop = (sample_rate as usize / 400).max(8);
    let search_limit = freq
        .len()
        .saturating_sub(leader + break_n + leader + bit_n * 10);
    let mut best: Option<(f64, usize)> = None;
    let mut i = 0usize;
    while i < search_limit {
        let score = tone_score(freq, i, leader / 2, FREQ_LEADER, 80.0);
        if score > 0.72 {
            let br = i + leader;
            let br_score = tone_score(freq, br, break_n, FREQ_SYNC, 70.0);
            let ld2 = br + break_n;
            let ld2_score = tone_score(freq, ld2, leader / 2, FREQ_LEADER, 80.0);
            if br_score > 0.45 && ld2_score > 0.65 {
                let total = score + br_score + ld2_score;
                if best.map(|(s, _)| total > s).unwrap_or(true) {
                    best = Some((total, i));
                }
            }
        }
        i += hop;
    }
    let start = best?.1;
    let vis_start = start + leader + break_n + leader;
    let start_f = mean_freq(freq, vis_start + bit_n / 4, bit_n / 2);
    if (start_f - FREQ_SYNC).abs() > 120.0 {
        return None;
    }
    let mut code = 0u8;
    let mut ones = 0u8;
    for bit in 0..7 {
        let at = vis_start + bit_n * (bit + 1);
        let f = mean_freq(freq, at + bit_n / 4, bit_n / 2);
        let one = (f - FREQ_VIS_ONE).abs() < (f - FREQ_VIS_ZERO).abs();
        if one {
            code |= 1 << bit;
            ones += 1;
        }
    }
    let parity_at = vis_start + bit_n * 8;
    let pf = mean_freq(freq, parity_at + bit_n / 5, bit_n * 3 / 5);
    let parity_one = (pf - FREQ_VIS_ONE).abs() < (pf - FREQ_VIS_ZERO).abs();
    if parity_one {
        ones += 1;
    }
    let _ = ones;
    let stop_at = vis_start + bit_n * 9;
    let image_start = stop_at + bit_n;
    Some(VisLock { code, image_start })
}

pub(crate) fn decode_martin_line(
    freq: &[f64],
    sample_rate: u32,
    spec: ModeSpec,
    scale: f64,
    sync_at: usize,
    line: u32,
    image: &mut RgbImage,
) {
    let mut t = sync_at + ms_to_samples(spec.sync_ms * scale, sample_rate);
    t += ms_to_samples(spec.porch_ms * scale, sample_rate);
    let g = sample_scan(freq, t, spec.scan_ms * scale, spec.width, sample_rate);
    t += ms_to_samples(spec.scan_ms * scale, sample_rate);
    t += ms_to_samples(spec.septr_ms * scale, sample_rate);
    let b = sample_scan(freq, t, spec.scan_ms * scale, spec.width, sample_rate);
    t += ms_to_samples(spec.scan_ms * scale, sample_rate);
    t += ms_to_samples(spec.septr_ms * scale, sample_rate);
    let r = sample_scan(freq, t, spec.scan_ms * scale, spec.width, sample_rate);
    for x in 0..spec.width {
        image.set(
            x,
            line,
            Rgb::new(r[x as usize], g[x as usize], b[x as usize]),
        );
    }
}

pub(crate) fn decode_robot8_line(
    freq: &[f64],
    sample_rate: u32,
    spec: ModeSpec,
    scale: f64,
    sync_at: usize,
    line: u32,
    image: &mut RgbImage,
) {
    let t = sync_at + ms_to_samples(spec.sync_ms * scale, sample_rate);
    let y = sample_scan(freq, t, spec.scan_ms * scale, spec.width, sample_rate);
    for x in 0..spec.width {
        let v = y[x as usize];
        image.set(x, line, Rgb::new(v, v, v));
    }
    repair_scan_edges(image, line);
}

pub(crate) struct RobotPlanes<'a> {
    pub y: &'a mut [u8],
    pub cb: &'a mut [u8],
    pub cr: &'a mut [u8],
}

pub(crate) fn decode_robot36_line(
    freq: &[f64],
    sample_rate: u32,
    spec: ModeSpec,
    scale: f64,
    sync_at: usize,
    line: u32,
    planes: RobotPlanes<'_>,
) {
    let y_plane = planes.y;
    let cb_plane = planes.cb;
    let cr_plane = planes.cr;
    let mut t = sync_at + ms_to_samples(spec.sync_ms * scale, sample_rate);
    t += ms_to_samples(spec.porch_ms * scale, sample_rate);
    let y = sample_scan(freq, t, spec.scan_ms * scale, spec.width, sample_rate);
    t += ms_to_samples(spec.scan_ms * scale, sample_rate);
    t += ms_to_samples(spec.septr_ms * scale, sample_rate);
    t += ms_to_samples(spec.chroma_porch_ms * scale, sample_rate);
    let c = sample_scan(freq, t, spec.chroma_ms * scale, spec.width, sample_rate);
    let even = line.is_multiple_of(2);
    for x in 0..spec.width {
        let idx = (line * spec.width + x) as usize;
        if idx < y_plane.len() {
            y_plane[idx] = y[x as usize];
            if even {
                cr_plane[idx] = c[x as usize];
                if line + 1 < spec.height {
                    let nidx = ((line + 1) * spec.width + x) as usize;
                    if nidx < cr_plane.len() {
                        cr_plane[nidx] = c[x as usize];
                    }
                }
            } else {
                cb_plane[idx] = c[x as usize];
                let pidx = ((line - 1) * spec.width + x) as usize;
                if pidx < cb_plane.len() {
                    cb_plane[pidx] = c[x as usize];
                }
            }
        }
    }
}

pub(crate) fn compose_robot36(
    image: &mut RgbImage,
    spec: ModeSpec,
    y_plane: &[u8],
    cb_plane: &[u8],
    cr_plane: &[u8],
    upto_line: u32,
) {
    let last = upto_line.min(spec.height.saturating_sub(1));
    for y in 0..=last {
        for x in 0..spec.width {
            let idx = (y * spec.width + x) as usize;
            if idx < y_plane.len() {
                image.set(
                    x,
                    y,
                    ycbcr_to_rgb(y_plane[idx], cb_plane[idx], cr_plane[idx]),
                );
            }
        }
    }
}

fn sample_scan(freq: &[f64], start: usize, scan_ms: f64, width: u32, sample_rate: u32) -> Vec<u8> {
    let total = ms_to_samples(scan_ms, sample_rate).max(width as usize);
    let mut out = vec![0u8; width as usize];
    for (x, slot) in out.iter_mut().enumerate() {
        let a = start + (x * total) / width as usize;
        let b = start + ((x + 1) * total) / width as usize;
        let margin = ((b.saturating_sub(a)) / 6).max(1);
        let s = a.saturating_add(margin);
        let e = b.saturating_sub(margin).max(s + 1);
        let f = mean_freq(freq, s, e.saturating_sub(s));
        *slot = freq_to_pixel(f);
    }
    out
}

fn repair_scan_edges(image: &mut RgbImage, line: u32) {
    let w = image.width;
    if w < 6 {
        return;
    }
    let left = image.get(2, line);
    let right = image.get(w - 3, line);
    image.set(0, line, left);
    image.set(1, line, left);
    image.set(w - 1, line, right);
    image.set(w - 2, line, right);
}

fn find_first_sync(freq: &[f64], sample_rate: u32, from: usize) -> Option<usize> {
    find_sync_near(freq, sample_rate, from, 5.0)
}

pub(crate) fn find_sync_near(
    freq: &[f64],
    sample_rate: u32,
    from: usize,
    sync_ms: f64,
) -> Option<usize> {
    let sync_n = ms_to_samples(sync_ms, sample_rate).max(8);
    let window = ms_to_samples(12.0, sample_rate);
    let start = from.min(freq.len().saturating_sub(1));
    let end = (start + window).min(freq.len().saturating_sub(sync_n));
    let mut best_i = start;
    let mut best = -1.0;
    let hop = (sync_n / 8).max(1);
    let mut i = start;
    while i <= end {
        let score = tone_score(freq, i, sync_n, FREQ_SYNC, 55.0);
        if score > best {
            best = score;
            best_i = i;
        }
        i += hop;
    }
    if best > 0.28 {
        Some(best_i)
    } else {
        Some(start)
    }
}

fn tone_score(freq: &[f64], start: usize, len: usize, target: f64, tol: f64) -> f64 {
    if len == 0 || start >= freq.len() {
        return 0.0;
    }
    let end = (start + len).min(freq.len());
    if end <= start {
        return 0.0;
    }
    let mut hit = 0usize;
    for f in &freq[start..end] {
        if (*f - target).abs() <= tol {
            hit += 1;
        }
    }
    hit as f64 / (end - start) as f64
}

fn mean_freq(freq: &[f64], start: usize, len: usize) -> f64 {
    if freq.is_empty() {
        return FREQ_LEADER;
    }
    let start = start.min(freq.len() - 1);
    let end = (start + len.max(1)).min(freq.len());
    if end <= start {
        return freq[start];
    }
    let slice = &freq[start..end];
    let mut vals = slice.to_vec();
    vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    vals[vals.len() / 2]
}

struct OnePole {
    alpha: f64,
    z: f64,
}

impl OnePole {
    fn new(sample_rate: u32, cutoff: f64) -> Self {
        let x = (-2.0 * PI * cutoff / sample_rate as f64).exp();
        Self {
            alpha: 1.0 - x,
            z: 0.0,
        }
    }

    fn process(&mut self, x: f64) -> f64 {
        self.z += self.alpha * (x - self.z);
        self.z
    }
}

struct CascadeLp {
    a: OnePole,
    b: OnePole,
    c: OnePole,
}

impl CascadeLp {
    fn new(sample_rate: u32, cutoff: f64) -> Self {
        Self {
            a: OnePole::new(sample_rate, cutoff),
            b: OnePole::new(sample_rate, cutoff),
            c: OnePole::new(sample_rate, cutoff),
        }
    }

    fn process(&mut self, x: f64) -> f64 {
        self.c.process(self.b.process(self.a.process(x)))
    }
}

struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Biquad {
    fn lowpass(sample_rate: u32, freq: f64, q: f64) -> Self {
        let w0 = 2.0 * PI * freq / sample_rate as f64;
        let cos = w0.cos();
        let sin = w0.sin();
        let alpha = sin / (2.0 * q);
        let b0 = (1.0 - cos) / 2.0;
        let b1 = 1.0 - cos;
        let b2 = (1.0 - cos) / 2.0;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos;
        let a2 = 1.0 - alpha;
        Self::norm(b0, b1, b2, a0, a1, a2)
    }

    fn highpass(sample_rate: u32, freq: f64, q: f64) -> Self {
        let w0 = 2.0 * PI * freq / sample_rate as f64;
        let cos = w0.cos();
        let sin = w0.sin();
        let alpha = sin / (2.0 * q);
        let b0 = (1.0 + cos) / 2.0;
        let b1 = -(1.0 + cos);
        let b2 = (1.0 + cos) / 2.0;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos;
        let a2 = 1.0 - alpha;
        Self::norm(b0, b1, b2, a0, a1, a2)
    }

    fn norm(b0: f64, b1: f64, b2: f64, a0: f64, a1: f64, a2: f64) -> Self {
        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn process(&mut self, x: f32) -> f32 {
        let x = x as f64;
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y as f32
    }
}
