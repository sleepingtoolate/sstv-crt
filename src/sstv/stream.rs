use crate::error::{Error, Result};
use crate::image::{Rgb, RgbImage};
use crate::sstv::decode::{
    compose_robot36, decode_martin_line, decode_robot36_line, decode_robot8_line, detect_vis,
    find_sync_near, DecodeConfig, DemodState, RobotPlanes,
};
use crate::sstv::spec::{ms_to_samples, SstvMode};

const MAX_FREQ: usize = 12_000_000;

#[derive(Debug, Clone)]
pub struct StreamStatus {
    pub vis_locked: bool,
    pub vis_code: Option<u8>,
    pub mode: Option<SstvMode>,
    pub lines: u32,
    pub height: u32,
    pub instant_hz: f64,
    pub sync_locked: bool,
    pub complete: bool,
}

pub struct StreamingRx {
    sample_rate: u32,
    config: DecodeConfig,
    demod: DemodState,
    samples: Vec<f32>,
    freq: Vec<f64>,
    image: RgbImage,
    y_plane: Vec<u8>,
    cb_plane: Vec<u8>,
    cr_plane: Vec<u8>,
    status: StreamStatus,
    force_sync: bool,
    image_start: Option<usize>,
    cursor: usize,
    next_line: u32,
    flushing: bool,
}

impl StreamingRx {
    pub fn new(sample_rate: u32, config: DecodeConfig) -> Result<Self> {
        if sample_rate < 8_000 {
            return Err(Error::Sstv("sample rate too low".into()));
        }
        let mode = config.mode.unwrap_or(SstvMode::MartinM1);
        let forced = config.mode;
        let pixels = (mode.width() * mode.height()) as usize;
        Ok(Self {
            sample_rate,
            config,
            demod: DemodState::new(sample_rate),
            samples: Vec::new(),
            freq: Vec::new(),
            image: RgbImage::new(mode.width(), mode.height(), Rgb::new(0, 0, 0))?,
            y_plane: vec![0; pixels],
            cb_plane: vec![128; pixels],
            cr_plane: vec![128; pixels],
            status: StreamStatus {
                vis_locked: false,
                vis_code: None,
                mode: forced,
                lines: 0,
                height: mode.height(),
                instant_hz: 0.0,
                sync_locked: false,
                complete: false,
            },
            force_sync: false,
            image_start: None,
            cursor: 0,
            next_line: 0,
            flushing: false,
        })
    }

    pub fn reset(&mut self, config: DecodeConfig) -> Result<()> {
        *self = Self::new(self.sample_rate, config)?;
        Ok(())
    }

    pub fn force_sync(&mut self) {
        self.force_sync = true;
        if self.config.mode.is_none() {
            self.config.mode = Some(SstvMode::MartinM1);
        }
        if self.image_start.is_none() {
            self.image_start = Some(self.freq.len());
            self.cursor = self.freq.len();
        }
    }

    pub fn push_samples(&mut self, chunk: &[f32]) -> Result<()> {
        if self.freq.len() + chunk.len() > MAX_FREQ {
            return Err(Error::Sstv("receive buffer exceeded safety limit".into()));
        }
        for sample in chunk {
            let hz = self.demod.push(*sample);
            self.samples.push(*sample);
            self.freq.push(hz);
            self.status.instant_hz = hz;
            if (hz - 1200.0).abs() < 55.0 {
                self.status.sync_locked = true;
            }
        }
        self.advance()?;
        Ok(())
    }

    pub fn finish(&mut self) -> Result<()> {
        self.flushing = true;
        self.advance()
    }

    pub fn image(&self) -> &RgbImage {
        &self.image
    }

    pub fn status(&self) -> &StreamStatus {
        &self.status
    }

    pub fn samples(&self) -> &[f32] {
        &self.samples
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn advance(&mut self) -> Result<()> {
        if !(self.config.slant_percent >= -3.0 && self.config.slant_percent <= 3.0) {
            return Err(Error::Sstv(
                "slant must be within -3.0..=+3.0 percent".into(),
            ));
        }
        if self.image_start.is_none() {
            if let Some(found) = detect_vis(&self.freq, self.sample_rate) {
                if let Some(mode) = SstvMode::from_vis(found.code) {
                    self.lock_mode(mode, found.code, true, found.image_start)?;
                } else if let Some(forced) = self.config.mode {
                    self.lock_mode(forced, found.code, true, found.image_start)?;
                }
            } else if self.force_sync {
                let mode = self.config.mode.unwrap_or(SstvMode::MartinM1);
                self.lock_mode(mode, mode.vis_code(), false, self.freq.len())?;
            } else {
                return Ok(());
            }
        }
        let Some(mode) = self.status.mode else {
            return Ok(());
        };
        let spec = mode.spec();
        let scale = 1.0 + self.config.slant_percent as f64 / 100.0;
        let line_samples =
            ((spec.line_ms * scale) * 0.001 * self.sample_rate as f64).round() as usize;
        while self.next_line < spec.height {
            let look = ms_to_samples(8.0 * scale, self.sample_rate);
            let need = self.cursor.saturating_add(line_samples.max(1));
            let ready = if self.next_line + 1 == spec.height {
                need
            } else {
                need.saturating_add(look)
            };
            if ready > self.freq.len() && !self.flushing {
                break;
            }
            if self.flushing && self.cursor >= self.freq.len() {
                break;
            }
            let search_from = self
                .cursor
                .saturating_sub(ms_to_samples(4.0 * scale, self.sample_rate));
            let sync = find_sync_near(
                self.freq.as_slice(),
                self.sample_rate,
                search_from,
                spec.sync_ms * scale,
            )
            .unwrap_or(self.cursor);
            self.cursor = sync;
            match spec.mode {
                SstvMode::MartinM1 => decode_martin_line(
                    &self.freq,
                    self.sample_rate,
                    spec,
                    scale,
                    self.cursor,
                    self.next_line,
                    &mut self.image,
                ),
                SstvMode::Robot8Bw => decode_robot8_line(
                    &self.freq,
                    self.sample_rate,
                    spec,
                    scale,
                    self.cursor,
                    self.next_line,
                    &mut self.image,
                ),
                SstvMode::Robot36 => decode_robot36_line(
                    &self.freq,
                    self.sample_rate,
                    spec,
                    scale,
                    self.cursor,
                    self.next_line,
                    RobotPlanes {
                        y: &mut self.y_plane,
                        cb: &mut self.cb_plane,
                        cr: &mut self.cr_plane,
                    },
                ),
            }
            if spec.mode == SstvMode::Robot36 {
                compose_robot36(
                    &mut self.image,
                    spec,
                    &self.y_plane,
                    &self.cb_plane,
                    &self.cr_plane,
                    self.next_line,
                );
            }
            self.next_line += 1;
            self.status.lines = self.next_line;
            self.cursor = self.cursor.saturating_add(line_samples.max(1));
        }
        self.status.complete = self.next_line >= spec.height;
        Ok(())
    }

    fn lock_mode(&mut self, mode: SstvMode, vis: u8, locked: bool, start: usize) -> Result<()> {
        self.status.mode = Some(mode);
        self.status.vis_code = Some(vis);
        self.status.vis_locked = locked;
        self.status.height = mode.height();
        self.image = RgbImage::new(mode.width(), mode.height(), Rgb::new(0, 0, 0))?;
        let pixels = (mode.width() * mode.height()) as usize;
        self.y_plane = vec![0; pixels];
        self.cb_plane = vec![128; pixels];
        self.cr_plane = vec![128; pixels];
        self.image_start = Some(start);
        self.cursor = start;
        self.next_line = 0;
        Ok(())
    }
}
