use crate::error::{Error, Result};
use crate::image::{render_card, Rgb, RgbImage, TestCard};
use crate::sstv::channel::{apply_channel, ChannelConfig};
use crate::sstv::decode::{decode_streaming, DecodeConfig, DecodeSnapshot};
use crate::sstv::encode::{encode_image, EncodeConfig};
use crate::sstv::spec::SstvMode;
use crate::sstv::spectrum::waterfall_column;
use crate::wav::WavAudio;
use gif::{Encoder, Frame, Repeat};
use std::fs::File;
use std::path::Path;

const FRAME_W: u32 = 720;
const FRAME_H: u32 = 460;
const FPS_DELAY: u16 = 6;
const GREY: Rgb = Rgb {
    r: 0xC0,
    g: 0xC0,
    b: 0xC0,
};
const WHITE: Rgb = Rgb {
    r: 0xFF,
    g: 0xFF,
    b: 0xFF,
};
const HILIGHT: Rgb = Rgb {
    r: 0xDF,
    g: 0xDF,
    b: 0xDF,
};
const SHADOW: Rgb = Rgb {
    r: 0x80,
    g: 0x80,
    b: 0x80,
};
const DKSHADOW: Rgb = Rgb {
    r: 0x40,
    g: 0x40,
    b: 0x40,
};
const NAVY: Rgb = Rgb {
    r: 0x00,
    g: 0x00,
    b: 0x80,
};
const BLACK: Rgb = Rgb {
    r: 0x00,
    g: 0x00,
    b: 0x00,
};

#[derive(Clone, Copy)]
enum Phosphor {
    Pvm,
    Amber,
    Green,
}

pub fn render_all(out_dir: &Path) -> Result<()> {
    std::fs::create_dir_all(out_dir)?;
    render_live_decode(&out_dir.join("live-decode.gif"))?;
    render_rf_interference(&out_dir.join("rf-interference.gif"))?;
    render_modes_compare(&out_dir.join("modes-compare.gif"))?;
    Ok(())
}

fn render_live_decode(path: &Path) -> Result<()> {
    let card = render_card(TestCard::OrbitalCard, 320, 256)?;
    let audio = encode_image(
        &card,
        &EncodeConfig {
            mode: SstvMode::MartinM1,
            sample_rate: 22_050,
        },
    )?;
    let (_result, snaps) = decode_streaming(
        &audio,
        &DecodeConfig {
            mode: Some(SstvMode::MartinM1),
            slant_percent: 0.0,
        },
        4,
    )?;
    write_decode_gif(path, &audio, &snaps, Phosphor::Pvm, "MARTIN M1", false)
}

fn render_rf_interference(path: &Path) -> Result<()> {
    let card = render_card(TestCard::LabBlueprint, 320, 240)?;
    let clean = encode_image(
        &card,
        &EncodeConfig {
            mode: SstvMode::Robot36,
            sample_rate: 22_050,
        },
    )?;
    let mut impaired = apply_channel(
        &clean,
        &ChannelConfig {
            snr_db: Some(22.0),
            fading: 0.15,
            impulse: 0.05,
            slant_ppm: 0.0,
            seed: 0x51A7_2026,
        },
    )?;
    let start = impaired.samples.len() * 38 / 100;
    let end = impaired.samples.len() * 62 / 100;
    let burst = apply_channel(
        &WavAudio {
            sample_rate: clean.sample_rate,
            samples: clean.samples[start..end].to_vec(),
        },
        &ChannelConfig {
            snr_db: Some(8.0),
            fading: 0.55,
            impulse: 0.85,
            slant_ppm: 1800.0,
            seed: 0xC0FF_EE11,
        },
    )?;
    let copy_len = (end - start).min(burst.samples.len());
    impaired.samples[start..start + copy_len].copy_from_slice(&burst.samples[..copy_len]);
    let (_result, snaps) = decode_streaming(
        &impaired,
        &DecodeConfig {
            mode: Some(SstvMode::Robot36),
            slant_percent: 0.0,
        },
        4,
    )?;
    write_decode_gif_n(
        path,
        &impaired,
        &snaps,
        Phosphor::Amber,
        "ROBOT 36",
        true,
        36,
    )
}

fn render_modes_compare(path: &Path) -> Result<()> {
    let mut frames = Vec::new();
    let jobs = [
        (
            SstvMode::MartinM1,
            TestCard::HorizonGrid,
            Phosphor::Pvm,
            "MARTIN M1",
        ),
        (
            SstvMode::Robot36,
            TestCard::LabBlueprint,
            Phosphor::Amber,
            "ROBOT 36",
        ),
        (
            SstvMode::Robot8Bw,
            TestCard::LunarRecon,
            Phosphor::Green,
            "ROBOT 8 BW",
        ),
    ];
    for (mode, card, phosphor, label) in jobs {
        let image = render_card(card, mode.width(), mode.height())?;
        let audio = encode_image(
            &image,
            &EncodeConfig {
                mode,
                sample_rate: 22_050,
            },
        )?;
        let (_result, snaps) = decode_streaming(
            &audio,
            &DecodeConfig {
                mode: Some(mode),
                slant_percent: 0.0,
            },
            8,
        )?;
        let take = subsample(&snaps, 18);
        for snap in take {
            frames.push(compose_frame(&audio, snap, phosphor, label, false)?);
        }
    }
    write_gif(path, &frames)
}

fn write_decode_gif(
    path: &Path,
    audio: &WavAudio,
    snaps: &[DecodeSnapshot],
    phosphor: Phosphor,
    label: &str,
    interference: bool,
) -> Result<()> {
    write_decode_gif_n(path, audio, snaps, phosphor, label, interference, 48)
}

fn write_decode_gif_n(
    path: &Path,
    audio: &WavAudio,
    snaps: &[DecodeSnapshot],
    phosphor: Phosphor,
    label: &str,
    interference: bool,
    frames_n: usize,
) -> Result<()> {
    let chosen = subsample(snaps, frames_n);
    let mut frames = Vec::new();
    for snap in chosen {
        frames.push(compose_frame(audio, snap, phosphor, label, interference)?);
    }
    write_gif(path, &frames)
}

fn subsample(snaps: &[DecodeSnapshot], max_frames: usize) -> Vec<&DecodeSnapshot> {
    if snaps.is_empty() {
        return Vec::new();
    }
    if snaps.len() <= max_frames {
        return snaps.iter().collect();
    }
    let mut out = Vec::with_capacity(max_frames);
    for i in 0..max_frames {
        let idx = i * (snaps.len() - 1) / (max_frames - 1);
        out.push(&snaps[idx]);
    }
    out
}

fn compose_frame(
    audio: &WavAudio,
    snap: &DecodeSnapshot,
    phosphor: Phosphor,
    label: &str,
    interference: bool,
) -> Result<RgbImage> {
    let mut frame = RgbImage::new(FRAME_W, FRAME_H, GREY)?;
    raised(&mut frame, 0, 0, FRAME_W, FRAME_H);
    frame.fill_rect(3, 3, FRAME_W - 6, 18, NAVY);
    gif_draw_text(
        &mut frame,
        8,
        7,
        "SSTV-CRT - SLOW-SCAN TELEVISION TRANSCEIVER",
        WHITE,
        1,
    );
    gif_draw_text(
        &mut frame,
        8,
        24,
        "FILE  MODE  TEST CARD  PHOSPHOR  SIGNAL  VIEW",
        BLACK,
        1,
    );

    let crt_x = 10;
    let crt_y = 40;
    let crt_w = 430;
    let crt_h = 344;
    sunken(&mut frame, crt_x, crt_y, crt_w, crt_h);
    paint_crt(
        &mut frame,
        crt_x + 3,
        crt_y + 3,
        crt_w - 6,
        crt_h - 6,
        snap,
        phosphor,
    );

    let tune_x = 450;
    let tune_y = 40;
    sunken(&mut frame, tune_x, tune_y, 258, 36);
    paint_tuning(
        &mut frame,
        tune_x + 3,
        tune_y + 3,
        252,
        30,
        audio,
        snap.sample_index,
    );

    let wf_x = 450;
    let wf_y = 82;
    let wf_w = 258;
    let wf_h = 168;
    sunken(&mut frame, wf_x, wf_y, wf_w, wf_h);
    paint_waterfall(
        &mut frame,
        wf_x + 3,
        wf_y + 3,
        wf_w - 6,
        wf_h - 6,
        audio,
        snap.sample_index,
    );

    let vis_on = snap.vis_locked;
    let sync_on = (snap.instant_hz - 1200.0).abs() < 60.0;
    sunken(&mut frame, 450, 256, 258, 36);
    led(&mut frame, 456, 266, vis_on, "VIS");
    led(&mut frame, 510, 266, sync_on, "SYNC");
    let hz = format!("{:.0} Hz  VIS {}", snap.instant_hz, snap.mode.vis_code());
    gif_draw_text(&mut frame, 580, 268, &hz, Rgb::new(0x30, 0xFF, 0x60), 1);

    group(&mut frame, 450, 300, 258, 52, "Mode");
    gif_draw_text(&mut frame, 458, 318, label, BLACK, 1);
    group(&mut frame, 450, 356, 258, 52, "Transport");
    gif_draw_text(&mut frame, 458, 374, "TX   STOP   SAVE WAV", BLACK, 1);

    status_cell(&mut frame, 8, 430, 170, 22, label);
    let line = format!("LINE {}", snap.line);
    status_cell(&mut frame, 182, 430, 150, 22, &line);
    status_cell(
        &mut frame,
        336,
        430,
        120,
        22,
        if vis_on { "SYNC: LOCKED" } else { "SYNC: OPEN" },
    );
    status_cell(&mut frame, 460, 430, 120, 22, "AUDIO: DSP");
    if interference && snap.line > 80 && snap.line < 150 {
        gif_draw_text(
            &mut frame,
            586,
            436,
            "RF BURST",
            Rgb::new(0x80, 0x00, 0x00),
            1,
        );
    }
    Ok(frame)
}

fn status_cell(img: &mut RgbImage, x: u32, y: u32, w: u32, h: u32, text: &str) {
    img.fill_rect(x, y, w, h, GREY);
    stroke_box(img, x, y, w, h, SHADOW, WHITE);
    if w > 2 && h > 2 {
        stroke_box(img, x + 1, y + 1, w - 2, h - 2, DKSHADOW, HILIGHT);
    }
    gif_draw_text(img, x + 4, y + 6, text, BLACK, 1);
}

fn raised(img: &mut RgbImage, x: u32, y: u32, w: u32, h: u32) {
    stroke_box(img, x, y, w, h, WHITE, DKSHADOW);
    if w > 2 && h > 2 {
        stroke_box(img, x + 1, y + 1, w - 2, h - 2, HILIGHT, SHADOW);
    }
}

fn sunken(img: &mut RgbImage, x: u32, y: u32, w: u32, h: u32) {
    img.fill_rect(x, y, w, h, BLACK);
    stroke_box(img, x, y, w, h, SHADOW, WHITE);
    if w > 2 && h > 2 {
        stroke_box(img, x + 1, y + 1, w - 2, h - 2, DKSHADOW, HILIGHT);
    }
}

fn group(img: &mut RgbImage, x: u32, y: u32, w: u32, h: u32, title: &str) {
    let border_y = y + 6;
    stroke_box(img, x, border_y, w, h - 6, SHADOW, WHITE);
    let text_x = x + 8;
    let text_w = title.chars().count() as u32 * 6;
    let pad = 3;
    let mask_x = text_x.saturating_sub(pad);
    let mask_w = text_w + pad * 2;
    let text_y = border_y.saturating_sub(3);
    img.fill_rect(mask_x, text_y, mask_w, 7, GREY);
    gif_draw_text(img, text_x, text_y, title, BLACK, 1);
}

fn stroke_box(img: &mut RgbImage, x: u32, y: u32, w: u32, h: u32, tl: Rgb, br: Rgb) {
    if w == 0 || h == 0 {
        return;
    }
    img.fill_rect(x, y, w, 1, tl);
    img.fill_rect(x, y, 1, h, tl);
    img.fill_rect(x, y + h - 1, w, 1, br);
    img.fill_rect(x + w - 1, y, 1, h, br);
}

fn paint_tuning(
    frame: &mut RgbImage,
    x0: u32,
    y0: u32,
    w: u32,
    h: u32,
    audio: &WavAudio,
    sample_index: usize,
) {
    let start = sample_index.saturating_sub(512);
    if sample_index <= start || start >= audio.samples.len() {
        return;
    }
    let bins = waterfall_column(
        &audio.samples[start..sample_index.min(audio.samples.len())],
        audio.sample_rate,
    );
    for (i, mag) in bins.iter().enumerate() {
        let x = x0 + i as u32 * w / bins.len() as u32;
        let bh = ((*mag) * h as f32) as u32;
        frame.fill_rect(
            x,
            y0 + h.saturating_sub(bh),
            3,
            bh,
            Rgb::new(0x20, 0xC0, 0x40),
        );
    }
}

fn paint_crt(
    frame: &mut RgbImage,
    x0: u32,
    y0: u32,
    w: u32,
    h: u32,
    snap: &DecodeSnapshot,
    phosphor: Phosphor,
) {
    let img = &snap.image;
    for y in 0..h {
        let sy = y * img.height / h;
        for x in 0..w {
            let sx = x * img.width / w;
            let mut px = if sy < snap.line {
                img.get(sx, sy)
            } else {
                Rgb::new(4, 6, 4)
            };
            px = tint(px, phosphor);
            if sy + 1 == snap.line {
                px = Rgb::new(
                    px.r.saturating_add(40),
                    px.g.saturating_add(50),
                    px.b.saturating_add(20),
                );
            }
            if y % 2 == 1 {
                px = Rgb::new(
                    px.r.saturating_sub(8),
                    px.g.saturating_sub(8),
                    px.b.saturating_sub(6),
                );
            }
            let dx = x as i32 - w as i32 / 2;
            let dy = y as i32 - h as i32 / 2;
            let vignette = ((dx * dx + dy * dy) as f32).sqrt() / (w as f32 * 0.72);
            if vignette > 0.92 {
                px = Rgb::new(px.r / 3, px.g / 3, px.b / 3);
            }
            frame.set(x0 + x, y0 + y, px);
        }
    }
}

fn tint(px: Rgb, phosphor: Phosphor) -> Rgb {
    match phosphor {
        Phosphor::Pvm => px,
        Phosphor::Amber => {
            let y = px.luma();
            Rgb::new(y, (y as u16 * 180 / 255) as u8, y / 6)
        }
        Phosphor::Green => {
            let y = px.luma();
            Rgb::new(y / 5, y, y / 4)
        }
    }
}

fn paint_waterfall(
    frame: &mut RgbImage,
    x0: u32,
    y0: u32,
    w: u32,
    h: u32,
    audio: &WavAudio,
    sample_index: usize,
) {
    let cols = w as usize;
    let hop = (audio.sample_rate as usize / 40).max(64);
    for col in 0..cols {
        let end = sample_index.saturating_sub((cols - 1 - col) * hop / 3);
        let start = end.saturating_sub(512);
        if end <= start || start >= audio.samples.len() {
            continue;
        }
        let slice = &audio.samples[start..end.min(audio.samples.len())];
        let bins = waterfall_column(slice, audio.sample_rate);
        for (bi, mag) in bins.iter().enumerate() {
            let y = y0 + h - 1 - (bi as u32 * h / bins.len() as u32);
            let v = (*mag * 255.0).clamp(0.0, 255.0) as u8;
            let color = Rgb::new(v / 3, v, v / 5);
            let x = x0 + col as u32;
            frame.set(x, y, color);
            if y + 1 < y0 + h {
                frame.set(x, y + 1, color);
            }
        }
    }
    let sync_y = y0 + h - 1 - ((1200.0 - 1000.0) / 1500.0 * h as f64) as u32;
    for x in x0..x0 + w {
        let p = frame.get(x, sync_y);
        frame.set(x, sync_y, Rgb::new(p.r.saturating_add(20), p.g, p.b));
    }
}

fn led(frame: &mut RgbImage, x: u32, y: u32, on: bool, label: &str) {
    let color = if on {
        Rgb::new(140, 210, 90)
    } else {
        Rgb::new(40, 44, 36)
    };
    frame.fill_rect(x, y, 10, 10, color);
    gif_draw_text(frame, x + 14, y + 1, label, BLACK, 1);
}

fn write_gif(path: &Path, frames: &[RgbImage]) -> Result<()> {
    if frames.is_empty() {
        return Err(Error::Gif("no frames to encode".into()));
    }
    let file = File::create(path)?;
    let mut encoder = Encoder::new(file, FRAME_W as u16, FRAME_H as u16, &[])
        .map_err(|e| Error::Gif(format!("GIF encoder init failed: {e}")))?;
    encoder
        .set_repeat(Repeat::Infinite)
        .map_err(|e| Error::Gif(format!("GIF repeat failed: {e}")))?;
    for image in frames {
        let mut rgb = Vec::with_capacity(image.pixels.len() * 3);
        for px in &image.pixels {
            rgb.push(px.r);
            rgb.push(px.g);
            rgb.push(px.b);
        }
        let mut frame = Frame::from_rgb_speed(FRAME_W as u16, FRAME_H as u16, &rgb, 10);
        frame.delay = FPS_DELAY;
        encoder
            .write_frame(&frame)
            .map_err(|e| Error::Gif(format!("GIF frame write failed: {e}")))?;
    }
    Ok(())
}

fn gif_draw_text(img: &mut RgbImage, x: u32, y: u32, text: &str, color: Rgb, scale: u32) {
    let scale = scale.max(1);
    let mut cx = x;
    for ch in text.chars() {
        gif_draw_glyph(img, cx, y, ch, color, scale);
        cx = cx.saturating_add(6 * scale);
    }
}

fn gif_draw_glyph(img: &mut RgbImage, x: u32, y: u32, ch: char, color: Rgb, scale: u32) {
    let Some(glyph) = gif_glyph(ch) else {
        return;
    };
    for (row, bits) in glyph.iter().enumerate() {
        for col in 0..5 {
            if bits & (1 << (4 - col)) != 0 {
                img.fill_rect(x + col * scale, y + row as u32 * scale, scale, scale, color);
            }
        }
    }
}

fn gif_glyph(ch: char) -> Option<[u8; 7]> {
    Some(match ch {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0E],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x01, 0x01, 0x01, 0x01, 0x11, 0x11, 0x0E],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0E, 0x11, 0x10, 0x0E, 0x01, 0x11, 0x0E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        'a' => [0x00, 0x00, 0x0E, 0x01, 0x0F, 0x11, 0x0F],
        'b' => [0x10, 0x10, 0x1E, 0x11, 0x11, 0x11, 0x1E],
        'c' => [0x00, 0x00, 0x0E, 0x11, 0x10, 0x11, 0x0E],
        'd' => [0x01, 0x01, 0x0F, 0x11, 0x11, 0x11, 0x0F],
        'e' => [0x00, 0x00, 0x0E, 0x11, 0x1F, 0x10, 0x0E],
        'f' => [0x06, 0x08, 0x1C, 0x08, 0x08, 0x08, 0x08],
        'g' => [0x00, 0x00, 0x0F, 0x11, 0x0F, 0x01, 0x0E],
        'h' => [0x10, 0x10, 0x1E, 0x11, 0x11, 0x11, 0x11],
        'i' => [0x04, 0x00, 0x0C, 0x04, 0x04, 0x04, 0x0E],
        'j' => [0x02, 0x00, 0x06, 0x02, 0x02, 0x12, 0x0C],
        'k' => [0x10, 0x10, 0x12, 0x14, 0x18, 0x14, 0x12],
        'l' => [0x0C, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'm' => [0x00, 0x00, 0x1A, 0x15, 0x15, 0x15, 0x15],
        'n' => [0x00, 0x00, 0x1E, 0x11, 0x11, 0x11, 0x11],
        'o' => [0x00, 0x00, 0x0E, 0x11, 0x11, 0x11, 0x0E],
        'p' => [0x00, 0x00, 0x1E, 0x11, 0x1E, 0x10, 0x10],
        'q' => [0x00, 0x00, 0x0F, 0x11, 0x0F, 0x01, 0x01],
        'r' => [0x00, 0x00, 0x16, 0x19, 0x10, 0x10, 0x10],
        's' => [0x00, 0x00, 0x0F, 0x10, 0x0E, 0x01, 0x1E],
        't' => [0x08, 0x08, 0x1C, 0x08, 0x08, 0x09, 0x06],
        'u' => [0x00, 0x00, 0x11, 0x11, 0x11, 0x13, 0x0D],
        'v' => [0x00, 0x00, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'w' => [0x00, 0x00, 0x11, 0x11, 0x15, 0x15, 0x0A],
        'x' => [0x00, 0x00, 0x11, 0x0A, 0x04, 0x0A, 0x11],
        'y' => [0x00, 0x00, 0x11, 0x11, 0x0F, 0x01, 0x0E],
        'z' => [0x00, 0x00, 0x1F, 0x02, 0x04, 0x08, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        ' ' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gif_font_covers_hz_mode_transport() {
        for text in ["1459 Hz", "Mode", "Transport"] {
            let missing: String = text.chars().filter(|ch| gif_glyph(*ch).is_none()).collect();
            assert!(
                missing.is_empty(),
                "{text:?} has unmapped glyphs: {missing:?}"
            );
        }
        for ch in 'a'..='z' {
            assert!(gif_glyph(ch).is_some(), "missing lowercase glyph {ch}");
        }
    }
}
