pub mod app;
pub mod dialog;
pub mod theme98;

use crate::error::{Error, Result};
use crate::image::TestCard;
use crate::sstv::spec::SstvMode;

pub fn run(mode: SstvMode, card: TestCard) -> Result<()> {
    let icon = app_icon();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([980.0, 620.0])
            .with_min_inner_size([900.0, 580.0])
            .with_title("sstv-crt — Slow-Scan Television Transceiver")
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native(
        "sstv-crt",
        options,
        Box::new(move |_cc| Ok(Box::new(app::SstvApp::new(mode, card)))),
    )
    .map_err(|e| Error::msg(format!("native window failed: {e}")))
}

fn app_icon() -> egui::IconData {
    let w = 32u32;
    let h = 32u32;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let edge = x < 2 || y < 2 || x >= w - 2 || y >= h - 2;
            let cross = x == 15 || x == 16 || y == 15 || y == 16;
            let ring = {
                let dx = x as i32 - 16;
                let dy = y as i32 - 16;
                let d2 = dx * dx + dy * dy;
                (36..64).contains(&d2)
            };
            let (r, g, b) = if edge {
                (0xC0, 0xC0, 0xC0)
            } else if cross || ring {
                (0x30, 0xFF, 0x60)
            } else {
                (0x00, 0x00, 0x00)
            };
            rgba[i] = r;
            rgba[i + 1] = g;
            rgba[i + 2] = b;
            rgba[i + 3] = 255;
        }
    }
    egui::IconData {
        rgba,
        width: w,
        height: h,
    }
}
