use crate::error::{Error, Result};
use crate::image::{draw_text, render_card, Rgb, RgbImage, TestCard};
use crate::sstv::channel::{apply_channel, ChannelConfig};
use crate::sstv::decode::{decode_streaming, DecodeConfig, DecodeSnapshot};
use crate::sstv::encode::{encode_image, EncodeConfig};
use crate::sstv::spec::SstvMode;
use crate::sstv::spectrum::waterfall_column;
use crate::wav::WavAudio;
use gif::{Encoder, Frame, Repeat};
use std::fs::File;
use std::path::Path;

const FRAME_W: u32 = 640;
const FRAME_H: u32 = 400;
const FPS_DELAY: u16 = 6;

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
    write_decode_gif(path, &impaired, &snaps, Phosphor::Amber, "ROBOT 36", true)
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
    let chosen = subsample(snaps, 48);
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
    let mut frame = RgbImage::new(FRAME_W, FRAME_H, Rgb::new(18, 18, 16))?;
    frame.fill_rect(0, 0, FRAME_W, 28, Rgb::new(28, 28, 24));
    draw_text(
        &mut frame,
        12,
        8,
        "SSTV-CRT  TELEMETRY LAB",
        Rgb::new(210, 176, 78),
        1,
    );
    draw_text(&mut frame, 430, 8, label, Rgb::new(150, 196, 120), 1);

    let crt_x = 18;
    let crt_y = 42;
    let crt_w = 430;
    let crt_h = 330;
    frame.fill_rect(
        crt_x - 8,
        crt_y - 8,
        crt_w + 16,
        crt_h + 16,
        Rgb::new(36, 36, 32),
    );
    frame.fill_rect(
        crt_x - 4,
        crt_y - 4,
        crt_w + 8,
        crt_h + 8,
        Rgb::new(8, 8, 8),
    );
    paint_crt(&mut frame, crt_x, crt_y, crt_w, crt_h, snap, phosphor);

    let wf_x = 468;
    let wf_y = 42;
    let wf_w = 154;
    let wf_h = 250;
    frame.fill_rect(wf_x, wf_y, wf_w, wf_h, Rgb::new(6, 10, 6));
    draw_text(
        &mut frame,
        wf_x,
        wf_y - 12,
        "RF 1000-2500",
        Rgb::new(120, 130, 100),
        1,
    );
    paint_waterfall(&mut frame, wf_x, wf_y, wf_w, wf_h, audio, snap.sample_index);

    let vis_on = snap.vis_locked;
    let sync_on = (snap.instant_hz - 1200.0).abs() < 60.0;
    led(&mut frame, 468, 310, vis_on, "VIS LOCK");
    led(&mut frame, 468, 332, sync_on, "1200Hz SYNC");
    let hz = format!("{:.0} Hz", snap.instant_hz);
    draw_text(&mut frame, 468, 356, &hz, Rgb::new(220, 180, 70), 1);
    let line = format!("LINE {:03}", snap.line);
    draw_text(&mut frame, 468, 372, &line, Rgb::new(160, 190, 140), 1);
    if interference && snap.line > 80 && snap.line < 150 {
        draw_text(
            &mut frame,
            18,
            378,
            "RF BURST / CLOCK DRIFT",
            Rgb::new(210, 120, 60),
            1,
        );
    } else {
        draw_text(
            &mut frame,
            18,
            378,
            "PHOSPHOR SCAN  LIVE DSP",
            Rgb::new(110, 120, 100),
            1,
        );
    }
    Ok(frame)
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
    draw_text(frame, x + 16, y + 1, label, Rgb::new(170, 176, 150), 1);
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
