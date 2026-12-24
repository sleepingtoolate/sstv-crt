use crate::audio::{AudioBackend, AudioEngine};
use crate::gui::dialog::{self, DialogAction, DialogKind, FileDialog};
use crate::gui::theme98::{self, face};
use crate::image::{read_png_path, render_card, write_png_path, Rgb, RgbImage, TestCard};
use crate::sstv::channel::{apply_channel, ChannelConfig};
use crate::sstv::decode::DecodeConfig;
use crate::sstv::encode::{encode_image, EncodeConfig};
use crate::sstv::spec::SstvMode;
use crate::sstv::spectrum::waterfall_column;
use crate::sstv::StreamingRx;
use crate::wav::{read_wav_path, write_wav_path, WavAudio};
use egui::{pos2, Color32, ColorImage, Context, Rect, TextureHandle, TextureOptions, Ui, Vec2};
use std::path::PathBuf;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phosphor {
    Color,
    Green,
    Amber,
    Paper,
}

impl Phosphor {
    fn label(self) -> &'static str {
        match self {
            Self::Color => "Color CRT",
            Self::Green => "P31 Green Phosphor",
            Self::Amber => "P3 Amber",
            Self::Paper => "B&W Paper",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Transport {
    Idle,
    Tx,
    RxMic,
    DecodeWav,
}

pub struct SstvApp {
    mode: SstvMode,
    card: TestCard,
    source: RgbImage,
    phosphor: Phosphor,
    putty: bool,
    scanlines: bool,
    audio_out: bool,
    auto_vis: bool,
    snr_db: f32,
    fading: f32,
    tx_slant: f32,
    rx_slant: f32,
    speed: f32,
    transport: Transport,
    audio: AudioEngine,
    rx: Option<StreamingRx>,
    tx_audio: Option<WavAudio>,
    started: Instant,
    waterfall: Vec<[f32; 64]>,
    spectrum: [f32; 64],
    crt_tex: Option<TextureHandle>,
    wf_tex: Option<TextureHandle>,
    menu: Option<&'static str>,
    dialog: Option<FileDialog>,
    status_note: String,
    vis_led: bool,
    sync_led: bool,
}

impl SstvApp {
    pub fn new(mode: SstvMode, card: TestCard) -> Self {
        let source = render_card(card, 320, 256).unwrap_or(RgbImage {
            width: 320,
            height: 256,
            pixels: vec![Rgb::new(0, 0, 0); 320 * 256],
        });
        Self {
            mode,
            card,
            source,
            phosphor: Phosphor::Color,
            putty: false,
            scanlines: true,
            audio_out: true,
            auto_vis: true,
            snr_db: 40.0,
            fading: 0.0,
            tx_slant: 0.0,
            rx_slant: 0.0,
            speed: 1.0,
            transport: Transport::Idle,
            audio: AudioEngine::new(),
            rx: None,
            tx_audio: None,
            started: Instant::now(),
            waterfall: Vec::new(),
            spectrum: [0.0; 64],
            crt_tex: None,
            wf_tex: None,
            menu: None,
            dialog: None,
            status_note: "Ready".into(),
            vis_led: false,
            sync_led: false,
        }
    }

    fn load_card(&mut self) {
        if let Ok(img) = render_card(self.card, 320, 256) {
            self.source = img;
            self.status_note = format!("Card {}", self.card.as_str());
        }
    }

    fn open_path(&mut self, path: PathBuf) {
        if path.is_dir() {
            self.status_note = format!("Not a file: {}", path.display());
            return;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "bmp") {
            match read_picture(&path) {
                Ok(img) => {
                    self.stop();
                    self.source = img;
                    self.crt_tex = None;
                    self.status_note = format!("Opened {}", path.display());
                }
                Err(err) => self.status_note = err,
            }
        } else if ext == "wav" {
            match read_wav_path(&path) {
                Ok(audio) => self.start_wav_decode(audio),
                Err(err) => self.status_note = err.to_string(),
            }
        } else {
            self.status_note = format!("Unsupported file: {}", path.display());
        }
    }

    fn start_tx(&mut self) {
        self.stop();
        let prepared = match crate::image::resize_bilinear(
            &self.source,
            self.mode.width(),
            self.mode.height(),
        ) {
            Ok(img) => img,
            Err(err) => {
                self.status_note = err.to_string();
                return;
            }
        };
        let encoded = match encode_image(
            &prepared,
            &EncodeConfig {
                mode: self.mode,
                sample_rate: 44_100,
            },
        ) {
            Ok(audio) => audio,
            Err(err) => {
                self.status_note = err.to_string();
                return;
            }
        };
        let channel = ChannelConfig {
            snr_db: if self.snr_db >= 39.5 {
                None
            } else {
                Some(self.snr_db)
            },
            fading: self.fading,
            impulse: 0.0,
            slant_ppm: self.tx_slant * 10_000.0,
            seed: 0x5353_5456,
        };
        let audio = if channel.is_identity() {
            encoded
        } else {
            match apply_channel(&encoded, &channel) {
                Ok(a) => a,
                Err(err) => {
                    self.status_note = err.to_string();
                    return;
                }
            }
        };
        let config = DecodeConfig {
            mode: if self.auto_vis { None } else { Some(self.mode) },
            slant_percent: self.rx_slant,
        };
        match StreamingRx::new(audio.sample_rate, config) {
            Ok(rx) => self.rx = Some(rx),
            Err(err) => {
                self.status_note = err.to_string();
                return;
            }
        }
        if self.audio_out {
            if let Err(err) =
                self.audio
                    .start_playback(audio.samples.clone(), audio.sample_rate, self.speed)
            {
                self.status_note = format!("Audio fallback: {err}");
                self.audio = AudioEngine::simulated();
            }
        }
        self.tx_audio = Some(audio);
        self.transport = Transport::Tx;
        self.started = Instant::now();
        self.waterfall.clear();
        self.status_note = "TX".into();
    }

    fn start_rx_mic(&mut self) {
        self.stop();
        if let Err(err) = self.audio.start_capture() {
            self.status_note = format!("Mic unavailable: {err}");
            self.audio.backend = AudioBackend::Simulated;
            self.audio.label = "Simulated".into();
            return;
        }
        let rate = self.audio.input_rate();
        let config = DecodeConfig {
            mode: if self.auto_vis { None } else { Some(self.mode) },
            slant_percent: self.rx_slant,
        };
        match StreamingRx::new(rate, config) {
            Ok(rx) => {
                self.rx = Some(rx);
                self.transport = Transport::RxMic;
                self.status_note = "RX Mic".into();
            }
            Err(err) => self.status_note = err.to_string(),
        }
    }

    fn start_wav_decode(&mut self, audio: WavAudio) {
        self.stop();
        let config = DecodeConfig {
            mode: if self.auto_vis { None } else { Some(self.mode) },
            slant_percent: self.rx_slant,
        };
        match StreamingRx::new(audio.sample_rate, config) {
            Ok(rx) => self.rx = Some(rx),
            Err(err) => {
                self.status_note = err.to_string();
                return;
            }
        }
        if self.audio_out {
            let _ = self
                .audio
                .start_playback(audio.samples.clone(), audio.sample_rate, self.speed);
        }
        self.tx_audio = Some(audio);
        self.transport = Transport::DecodeWav;
        self.started = Instant::now();
        self.status_note = "Decode WAV".into();
    }

    fn stop(&mut self) {
        self.audio.stop_playback();
        self.audio.stop_capture();
        self.transport = Transport::Idle;
        self.rx = None;
        self.status_note = "Stopped".into();
    }

    fn force_sync(&mut self) {
        if let Some(rx) = self.rx.as_mut() {
            rx.force_sync();
            self.status_note = "Force Sync".into();
        }
    }

    fn tick_transport(&mut self) {
        match self.transport {
            Transport::Idle => {}
            Transport::RxMic => {
                let chunk = self.audio.take_capture();
                if let Some(rx) = self.rx.as_mut() {
                    let _ = rx.push_samples(&chunk);
                }
                if let Some(rx) = self.rx.as_ref() {
                    let samples = rx.samples().to_vec();
                    let rate = rx.sample_rate();
                    self.push_scope(&samples, rate);
                }
            }
            Transport::Tx | Transport::DecodeWav => {
                let Some(audio) = self.tx_audio.as_ref() else {
                    return;
                };
                let pos = if self.audio.backend == AudioBackend::Hardware && self.audio_out {
                    self.audio.playback_position().min(audio.samples.len())
                } else {
                    let elapsed = self.started.elapsed().as_secs_f32() * self.speed;
                    ((elapsed * audio.sample_rate as f32) as usize).min(audio.samples.len())
                };
                if let Some(rx) = self.rx.as_mut() {
                    let already = rx.samples().len();
                    if pos > already {
                        let _ = rx.push_samples(&audio.samples[already..pos]);
                    }
                    if pos >= audio.samples.len() {
                        let _ = rx.finish();
                        if self.transport != Transport::Idle && rx.status().complete {
                            self.status_note = "Frame complete".into();
                        }
                    }
                }
                if let Some(rx) = self.rx.as_ref() {
                    let samples = rx.samples().to_vec();
                    let rate = rx.sample_rate();
                    self.push_scope(&samples, rate);
                }
            }
        }
        if let Some(rx) = self.rx.as_ref() {
            self.vis_led = rx.status().vis_locked;
            self.sync_led = rx.status().sync_locked;
        }
    }

    fn push_scope(&mut self, samples: &[f32], sample_rate: u32) {
        if samples.len() < 512 {
            return;
        }
        let col = waterfall_column(&samples[samples.len() - 512..], sample_rate);
        self.spectrum = col;
        self.waterfall.push(col);
        if self.waterfall.len() > 180 {
            self.waterfall.remove(0);
        }
    }

    fn phosphor_rgb(&self, px: Rgb) -> [u8; 3] {
        match self.phosphor {
            Phosphor::Color => [px.r, px.g, px.b],
            Phosphor::Green => {
                let y = px.luma();
                [y / 5, y, y / 4]
            }
            Phosphor::Amber => {
                let y = px.luma();
                [y, (y as u16 * 180 / 255) as u8, y / 6]
            }
            Phosphor::Paper => {
                let y = px.luma();
                [y, y, y]
            }
        }
    }

    fn crt_image(&self) -> ColorImage {
        let src = self
            .rx
            .as_ref()
            .map(|rx| rx.image())
            .unwrap_or(&self.source);
        let lines = self.rx.as_ref().map(|rx| rx.status().lines).unwrap_or(0);
        let w = 320usize;
        let h = 256usize;
        let mut pixels = vec![Color32::BLACK; w * h];
        for y in 0..h {
            let sy = (y as u32 * src.height / h as u32).min(src.height.saturating_sub(1));
            for x in 0..w {
                let sx = (x as u32 * src.width / w as u32).min(src.width.saturating_sub(1));
                let mut rgb = if self.transport == Transport::Idle {
                    self.phosphor_rgb(self.source.get(
                        (x as u32 * self.source.width / w as u32).min(self.source.width - 1),
                        (y as u32 * self.source.height / h as u32).min(self.source.height - 1),
                    ))
                } else if lines > 0 && sy < lines {
                    self.phosphor_rgb(src.get(sx, sy))
                } else {
                    [0, 0, 0]
                };
                if self.transport != Transport::Idle && sy + 1 == lines {
                    rgb[0] = rgb[0].saturating_add(40);
                    rgb[1] = rgb[1].saturating_add(50);
                    rgb[2] = rgb[2].saturating_add(20);
                }
                if self.scanlines && y % 2 == 1 {
                    rgb[0] = rgb[0].saturating_sub(18);
                    rgb[1] = rgb[1].saturating_sub(18);
                    rgb[2] = rgb[2].saturating_sub(18);
                }
                pixels[y * w + x] = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
            }
        }
        ColorImage {
            size: [w, h],
            pixels,
        }
    }

    fn waterfall_image(&self) -> ColorImage {
        let w = 180usize;
        let h = 64usize;
        let mut pixels = vec![Color32::BLACK; w * h];
        for (x, col) in self.waterfall.iter().enumerate() {
            if x >= w {
                break;
            }
            for (bin, mag) in col.iter().enumerate() {
                let y = h - 1 - bin;
                let v = (*mag * 255.0).clamp(0.0, 255.0) as u8;
                pixels[y * w + x] = Color32::from_rgb(v / 4, v, v / 5);
            }
        }
        ColorImage {
            size: [w, h],
            pixels,
        }
    }
}

impl eframe::App for SstvApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint();
        self.tick_transport();
        self.handle_drops(ctx);

        let fill = face(self.putty);
        let mut visuals = egui::Visuals::light();
        visuals.window_rounding = 0.0.into();
        visuals.menu_rounding = 0.0.into();
        visuals.widgets.noninteractive.rounding = 0.0.into();
        visuals.widgets.inactive.rounding = 0.0.into();
        visuals.widgets.hovered.rounding = 0.0.into();
        visuals.widgets.active.rounding = 0.0.into();
        visuals.override_text_color = Some(theme98::TEXT);
        ctx.set_visuals(visuals);

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(fill))
            .show(ctx, |ui| {
                self.paint_ui(ui, fill);
            });
    }
}

impl SstvApp {
    fn handle_drops(&mut self, ctx: &Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for file in dropped {
            if let Some(path) = file.path {
                self.open_path(path);
            }
        }
    }

    fn paint_ui(&mut self, ui: &mut Ui, fill: Color32) {
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, fill);
        self.paint_menu(ui, full, fill);

        let body = Rect::from_min_max(
            pos2(full.left() + 6.0, full.top() + 26.0),
            pos2(full.right() - 6.0, full.bottom() - 26.0),
        );
        let right_w = 292.0_f32.min((body.width() * 0.36).max(250.0));
        let crt_well = Rect::from_min_max(
            body.min,
            pos2((body.right() - right_w - 8.0).max(body.left() + 160.0), body.bottom()),
        );
        let right = Rect::from_min_max(
            pos2(crt_well.right() + 8.0, body.top()),
            body.max,
        );
        theme98::draw_sunken_bevel(ui.painter(), crt_well);
        let crt = crt_well.shrink(3.0);
        let image = self.crt_image();
        let tex = self.crt_tex.get_or_insert_with(|| {
            ui.ctx()
                .load_texture("crt", image.clone(), TextureOptions::NEAREST)
        });
        tex.set(image, TextureOptions::NEAREST);
        ui.painter().with_clip_rect(crt).image(
            tex.id(),
            crt,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );

        self.paint_right(ui, right, fill);
        self.paint_status(ui, full, fill);
        if let Some(menu) = self.menu {
            self.paint_menu_popup(ui, menu, fill);
        }

        if let Some(dialog) = self.dialog.as_mut() {
            match dialog::show(ui, dialog, fill) {
                DialogAction::Cancel => self.dialog = None,
                DialogAction::Confirm(path) => {
                    let kind = dialog.kind;
                    self.dialog = None;
                    match kind {
                        DialogKind::Open => self.open_path(path),
                        DialogKind::SaveWav => {
                            if let Some(audio) = self.tx_audio.as_ref() {
                                match write_wav_path(&path, audio) {
                                    Ok(()) => {
                                        self.status_note = format!("Saved {}", path.display())
                                    }
                                    Err(err) => self.status_note = err.to_string(),
                                }
                            }
                        }
                        DialogKind::SavePng => {
                            let img = self
                                .rx
                                .as_ref()
                                .map(|rx| rx.image().clone())
                                .unwrap_or_else(|| self.source.clone());
                            match write_png_path(&path, &img) {
                                Ok(()) => self.status_note = format!("Saved {}", path.display()),
                                Err(err) => self.status_note = err.to_string(),
                            }
                        }
                    }
                }
                DialogAction::None => {}
            }
        }
    }

    fn paint_menu(&mut self, ui: &mut Ui, full: Rect, fill: Color32) {
        let bar = Rect::from_min_size(full.min, Vec2::new(full.width(), 22.0));
        ui.painter().rect_filled(bar, 0.0, fill);
        ui.painter().line_segment(
            [
                pos2(bar.left(), bar.bottom()),
                pos2(bar.right(), bar.bottom()),
            ],
            egui::Stroke::new(1.0_f32, theme98::SHADOW),
        );
        let items = ["File", "Mode", "Test Card", "Phosphor", "Signal", "View"];
        let mut x = bar.left() + 4.0;
        for item in items {
            let w = item.len() as f32 * 8.0 + 16.0;
            let rect = Rect::from_min_size(pos2(x, bar.top() + 2.0), Vec2::new(w, 18.0));
            if theme98::draw_menu_item(ui, rect, item, self.menu == Some(item), fill).clicked() {
                self.menu = if self.menu == Some(item) {
                    None
                } else {
                    Some(item)
                };
            }
            x += w;
        }
    }

    fn paint_menu_popup(&mut self, ui: &mut Ui, menu: &str, fill: Color32) {
        let entries: Vec<String> = match menu {
            "File" => vec![
                "Open PNG/WAV...".into(),
                "Save WAV".into(),
                "Save PNG".into(),
                "Exit".into(),
            ],
            "Mode" => vec!["Martin M1".into(), "Robot 36".into(), "Robot 8".into()],
            "Test Card" => TestCard::all()
                .into_iter()
                .map(|c| c.as_str().to_string())
                .collect(),
            "Phosphor" => vec![
                Phosphor::Color.label().into(),
                Phosphor::Green.label().into(),
                Phosphor::Amber.label().into(),
                Phosphor::Paper.label().into(),
            ],
            "Signal" => vec![
                "TX".into(),
                "RX Mic".into(),
                "Force Sync".into(),
                "Stop".into(),
            ],
            "View" => vec![
                "Win98 Grey".into(),
                "Motif Putty".into(),
                "Scanlines".into(),
            ],
            _ => Vec::new(),
        };
        let x = match menu {
            "File" => 4.0,
            "Mode" => 52.0,
            "Test Card" => 108.0,
            "Phosphor" => 196.0,
            "Signal" => 276.0,
            _ => 340.0,
        };
        let rect = Rect::from_min_size(
            pos2(x, 22.0),
            Vec2::new(160.0, entries.len() as f32 * 18.0 + 6.0),
        );
        theme98::draw_raised_bevel(ui.painter(), rect);
        for (i, entry) in entries.iter().enumerate() {
            let row = Rect::from_min_size(
                pos2(rect.left() + 3.0, rect.top() + 3.0 + i as f32 * 18.0),
                Vec2::new(rect.width() - 6.0, 18.0),
            );
            if theme98::draw_menu_item(ui, row, entry, false, fill).clicked() {
                self.apply_menu(menu, entry);
                self.menu = None;
            }
        }
    }

    fn apply_menu(&mut self, menu: &str, entry: &str) {
        match (menu, entry) {
            ("File", "Open PNG/WAV...") => self.dialog = Some(FileDialog::open(DialogKind::Open)),
            ("File", "Save WAV") => self.dialog = Some(FileDialog::open(DialogKind::SaveWav)),
            ("File", "Save PNG") => self.dialog = Some(FileDialog::open(DialogKind::SavePng)),
            ("File", "Exit") => std::process::exit(0),
            ("Mode", "Martin M1") => self.mode = SstvMode::MartinM1,
            ("Mode", "Robot 36") => self.mode = SstvMode::Robot36,
            ("Mode", "Robot 8") => self.mode = SstvMode::Robot8Bw,
            ("Test Card", name) => {
                if let Ok(card) = TestCard::parse(name) {
                    self.card = card;
                    self.load_card();
                }
            }
            ("Phosphor", "Color CRT") => self.phosphor = Phosphor::Color,
            ("Phosphor", "P31 Green Phosphor") => self.phosphor = Phosphor::Green,
            ("Phosphor", "P3 Amber") => self.phosphor = Phosphor::Amber,
            ("Phosphor", "B&W Paper") => self.phosphor = Phosphor::Paper,
            ("Signal", "TX") => self.start_tx(),
            ("Signal", "RX Mic") => self.start_rx_mic(),
            ("Signal", "Force Sync") => self.force_sync(),
            ("Signal", "Stop") => self.stop(),
            ("View", "Win98 Grey") => self.putty = false,
            ("View", "Motif Putty") => self.putty = true,
            ("View", "Scanlines") => self.scanlines = !self.scanlines,
            _ => {}
        }
    }

    fn paint_right(&mut self, ui: &mut Ui, right: Rect, fill: Color32) {
        let tune = Rect::from_min_size(right.min, Vec2::new(right.width(), 36.0));
        theme98::draw_sunken_bevel(ui.painter(), tune);
        self.paint_tuning(ui, tune.shrink(3.0));

        let water = Rect::from_min_size(
            pos2(right.left(), tune.bottom() + 6.0),
            Vec2::new(right.width(), 150.0),
        );
        theme98::draw_sunken_bevel(ui.painter(), water);
        let image = self.waterfall_image();
        let tex = self.wf_tex.get_or_insert_with(|| {
            ui.ctx()
                .load_texture("wf", image.clone(), TextureOptions::NEAREST)
        });
        tex.set(image, TextureOptions::NEAREST);
        ui.painter().image(
            tex.id(),
            water.shrink(3.0),
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        self.paint_freq_ticks(ui, water);

        let tele = Rect::from_min_size(
            pos2(right.left(), water.bottom() + 6.0),
            Vec2::new(right.width(), 48.0),
        );
        theme98::draw_sunken_bevel(ui.painter(), tele);
        self.paint_telemetry(ui, tele.shrink(4.0));

        let mode_box = Rect::from_min_size(
            pos2(right.left(), tele.bottom() + 8.0),
            Vec2::new(right.width(), 78.0),
        );
        theme98::draw_group_box(ui.painter(), mode_box, "Mode", fill);
        self.paint_mode_box(ui, mode_box, fill);

        let rf_box = Rect::from_min_size(
            pos2(right.left(), mode_box.bottom() + 8.0),
            Vec2::new(right.width(), 118.0),
        );
        theme98::draw_group_box(ui.painter(), rf_box, "RF Channel", fill);
        self.paint_rf_box(ui, rf_box, fill);

        let tx_box = Rect::from_min_size(
            pos2(right.left(), rf_box.bottom() + 8.0),
            Vec2::new(right.width(), 86.0),
        );
        theme98::draw_group_box(ui.painter(), tx_box, "Transport", fill);
        self.paint_transport(ui, tx_box, fill);
    }

    fn paint_tuning(&self, ui: &mut Ui, rect: Rect) {
        let mut peak = 0usize;
        let mut best = 0.0;
        for (i, v) in self.spectrum.iter().enumerate() {
            let x0 = rect.left() + i as f32 * rect.width() / 64.0;
            let h = v * (rect.height() - 2.0);
            ui.painter().rect_filled(
                Rect::from_min_max(
                    pos2(x0, rect.bottom() - h),
                    pos2(x0 + rect.width() / 64.0, rect.bottom()),
                ),
                0.0,
                Color32::from_rgb(0x20, 0xC0, 0x40),
            );
            if *v > best {
                best = *v;
                peak = i;
            }
        }
        let _ = peak;
        for (hz, color) in [
            (1200.0, Color32::from_rgb(0xFF, 0x40, 0x40)),
            (1500.0, Color32::from_rgb(0xE0, 0xD0, 0x40)),
            (1900.0, Color32::from_rgb(0xE0, 0xD0, 0x40)),
            (2300.0, Color32::from_rgb(0xE0, 0xD0, 0x40)),
        ] {
            let t = ((hz - 1000.0) / 1500.0) as f32;
            let x = rect.left() + t * rect.width();
            ui.painter().line_segment(
                [pos2(x, rect.top()), pos2(x, rect.bottom())],
                egui::Stroke::new(1.0_f32, color),
            );
        }
    }

    fn paint_freq_ticks(&self, ui: &mut Ui, water: Rect) {
        for hz in [1200.0, 1500.0, 1900.0, 2300.0] {
            let t = ((hz - 1000.0) / 1500.0) as f32;
            let y = water.bottom() - 3.0 - t * (water.height() - 6.0);
            ui.painter().text(
                pos2(water.right() - 34.0, y),
                egui::Align2::LEFT_CENTER,
                format!("{hz:.0}"),
                egui::FontId::monospace(9.0),
                Color32::from_rgb(0xA0, 0xA0, 0x40),
            );
        }
    }

    fn paint_telemetry(&self, ui: &mut Ui, rect: Rect) {
        let lamps = [
            ("VIS", self.vis_led),
            ("SYNC", self.sync_led),
            ("TX", self.transport == Transport::Tx),
            ("MIC", self.transport == Transport::RxMic),
        ];
        for (i, (label, on)) in lamps.iter().enumerate() {
            let r = Rect::from_min_size(
                pos2(rect.left() + i as f32 * 52.0, rect.top() + 4.0),
                Vec2::splat(14.0),
            );
            theme98::draw_led_lamp(
                ui.painter(),
                r,
                *on,
                if *label == "SYNC" {
                    theme98::LED_AMBER
                } else {
                    theme98::LED_GREEN
                },
            );
            ui.painter().text(
                pos2(r.right() + 3.0, r.center().y),
                egui::Align2::LEFT_CENTER,
                *label,
                egui::FontId::proportional(10.0),
                Color32::from_rgb(0xC0, 0xC0, 0xC0),
            );
        }
        let hz = self
            .rx
            .as_ref()
            .map(|rx| rx.status().instant_hz)
            .unwrap_or(0.0);
        let vis = self
            .rx
            .as_ref()
            .and_then(|rx| rx.status().vis_code)
            .map(|v| v.to_string())
            .unwrap_or_else(|| "--".into());
        theme98::lcd_text(
            ui.painter(),
            pos2(rect.left() + 8.0, rect.bottom() - 8.0),
            &format!("{hz:4.0} Hz   VIS {vis}"),
        );
    }

    fn paint_mode_box(&mut self, ui: &mut Ui, rect: Rect, fill: Color32) {
        let modes = [
            (SstvMode::MartinM1, "Martin M1"),
            (SstvMode::Robot36, "Robot 36"),
            (SstvMode::Robot8Bw, "Robot 8"),
        ];
        for (i, (mode, label)) in modes.iter().enumerate() {
            let r = Rect::from_min_size(
                pos2(rect.left() + 8.0 + i as f32 * 78.0, rect.top() + 18.0),
                Vec2::new(74.0, 20.0),
            );
            if theme98::draw_bevel_button(ui, r, label, fill).clicked() {
                self.mode = *mode;
            }
        }
        ui.painter().text(
            pos2(rect.left() + 8.0, rect.top() + 50.0),
            egui::Align2::LEFT_CENTER,
            format!("Card: {}", self.card.as_str()),
            egui::FontId::proportional(12.0),
            theme98::TEXT,
        );
        theme98::draw_checkbox(
            ui,
            Rect::from_min_size(
                pos2(rect.left() + 150.0, rect.top() + 44.0),
                Vec2::new(90.0, 14.0),
            ),
            "Auto VIS",
            &mut self.auto_vis,
        );
    }

    fn paint_rf_box(&mut self, ui: &mut Ui, rect: Rect, _fill: Color32) {
        self.track_row(ui, rect, 18.0, "SNR", true);
        self.track_row(ui, rect, 40.0, "Fade", false);
        self.track_row(ui, rect, 62.0, "TX", false);
        self.track_row(ui, rect, 84.0, "RX", false);
        ui.painter().text(
            pos2(rect.left() + 8.0, rect.bottom() - 14.0),
            egui::Align2::LEFT_CENTER,
            format!("Speed: {:.0}x", self.speed),
            egui::FontId::proportional(12.0),
            theme98::TEXT,
        );
        for (i, speed) in [1.0, 2.0, 4.0].iter().enumerate() {
            let r = Rect::from_min_size(
                pos2(rect.left() + 80.0 + i as f32 * 36.0, rect.bottom() - 24.0),
                Vec2::new(32.0, 18.0),
            );
            if theme98::draw_bevel_button(ui, r, &format!("{speed:.0}x"), face(self.putty))
                .clicked()
            {
                self.speed = *speed;
            }
        }
    }

    fn track_row(&mut self, ui: &mut Ui, rect: Rect, y: f32, which: &str, _snr: bool) {
        let track = Rect::from_min_size(
            pos2(rect.left() + 8.0, rect.top() + y),
            Vec2::new(rect.width() - 110.0, 16.0),
        );
        let label = match which {
            "SNR" => {
                theme98::draw_trackbar(ui, track, &mut self.snr_db, 6.0, 40.0);
                format!("SNR: {:.0} dB", self.snr_db)
            }
            "Fade" => {
                theme98::draw_trackbar(ui, track, &mut self.fading, 0.0, 1.0);
                format!("Fade: {:.2}", self.fading)
            }
            "TX" => {
                theme98::draw_trackbar(ui, track, &mut self.tx_slant, -3.0, 3.0);
                format!("Slant: {:.2}%", self.tx_slant)
            }
            _ => {
                theme98::draw_trackbar(ui, track, &mut self.rx_slant, -3.0, 3.0);
                format!("RX: {:.2}%", self.rx_slant)
            }
        };
        ui.painter().text(
            pos2(track.right() + 6.0, track.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::monospace(11.0),
            theme98::TEXT,
        );
    }

    fn paint_transport(&mut self, ui: &mut Ui, rect: Rect, fill: Color32) {
        let labels = ["TX", "RX Mic", "Stop", "Open...", "Save WAV", "Save PNG"];
        for (i, label) in labels.iter().enumerate() {
            let col = i % 3;
            let row = i / 3;
            let r = Rect::from_min_size(
                pos2(
                    rect.left() + 8.0 + col as f32 * 78.0,
                    rect.top() + 18.0 + row as f32 * 24.0,
                ),
                Vec2::new(74.0, 20.0),
            );
            if theme98::draw_bevel_button(ui, r, label, fill).clicked() {
                match *label {
                    "TX" => self.start_tx(),
                    "RX Mic" => self.start_rx_mic(),
                    "Stop" => self.stop(),
                    "Open..." => self.dialog = Some(FileDialog::open(DialogKind::Open)),
                    "Save WAV" => self.dialog = Some(FileDialog::open(DialogKind::SaveWav)),
                    "Save PNG" => self.dialog = Some(FileDialog::open(DialogKind::SavePng)),
                    _ => {}
                }
            }
        }
        theme98::draw_checkbox(
            ui,
            Rect::from_min_size(
                pos2(rect.left() + 8.0, rect.bottom() - 16.0),
                Vec2::new(80.0, 14.0),
            ),
            "Audio Out",
            &mut self.audio_out,
        );
        theme98::draw_checkbox(
            ui,
            Rect::from_min_size(
                pos2(rect.left() + 100.0, rect.bottom() - 16.0),
                Vec2::new(80.0, 14.0),
            ),
            "Scanlines",
            &mut self.scanlines,
        );
    }

    fn paint_status(&self, ui: &mut Ui, full: Rect, fill: Color32) {
        let bar = Rect::from_min_max(
            pos2(full.left() + 2.0, full.bottom() - 22.0),
            pos2(full.right() - 2.0, full.bottom() - 2.0),
        );
        let cells = [
            format!(
                "Mode: {} (VIS {})",
                self.mode.display_name(),
                self.mode.vis_code()
            ),
            format!(
                "Line: {} / {}",
                self.rx.as_ref().map(|r| r.status().lines).unwrap_or(0),
                self.mode.height()
            ),
            format!("Sync: {}", if self.sync_led { "LOCKED" } else { "OPEN" }),
            format!("Audio: {}", self.audio.label),
            self.status_note.clone(),
        ];
        let w = bar.width() / cells.len() as f32;
        for (i, text) in cells.iter().enumerate() {
            let cell = Rect::from_min_size(
                pos2(bar.left() + i as f32 * w, bar.top()),
                Vec2::new(w - 2.0, bar.height()),
            );
            theme98::draw_status_cell(ui.painter(), cell, text, fill);
        }
    }
}

fn read_picture(path: &PathBuf) -> Result<RgbImage, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "png" {
        return read_png_path(path).map_err(|e| e.to_string());
    }
    let img = image::open(path).map_err(|e| e.to_string())?.to_rgb8();
    let (width, height) = img.dimensions();
    let mut out = RgbImage::new(width, height, crate::image::Rgb::new(0, 0, 0))
        .map_err(|e| e.to_string())?;
    for y in 0..height {
        for x in 0..width {
            let px = img.get_pixel(x, y).0;
            out.set(x, y, crate::image::Rgb::new(px[0], px[1], px[2]));
        }
    }
    Ok(out)
}
