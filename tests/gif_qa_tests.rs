use gif::DecodeOptions;
use std::fs::File;
use std::path::Path;

fn gif_frames(path: &Path) -> (u16, u16, Vec<Vec<u8>>) {
    let file = File::open(path).unwrap_or_else(|_| panic!("missing {}", path.display()));
    let mut options = DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    let mut decoder = options.read_info(file).expect("gif header");
    let width = decoder.width();
    let height = decoder.height();
    let mut frames = Vec::new();
    while let Some(frame) = decoder.read_next_frame().expect("frame") {
        frames.push(frame.buffer.to_vec());
    }
    (width, height, frames)
}

fn lit_rows(frame: &[u8], width: u16, height: u16) -> u32 {
    let w = width as usize;
    let h = height as usize;
    let mut rows = 0u32;
    for y in 44..h.min(380) {
        let mut lit = 0u32;
        for x in 14..w.min(430) {
            let i = (y * w + x) * 4;
            if i + 2 < frame.len() {
                let v = frame[i] as u16 + frame[i + 1] as u16 + frame[i + 2] as u16;
                if v > 40 {
                    lit += 1;
                }
            }
        }
        if lit > 30 {
            rows += 1;
        }
    }
    rows
}

fn region_energy(frame: &[u8], width: u16, x0: usize, y0: usize, x1: usize, y1: usize) -> u64 {
    let w = width as usize;
    let mut sum = 0u64;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = (y * w + x) * 4;
            if i + 2 < frame.len() {
                sum += frame[i] as u64 + frame[i + 1] as u64 + frame[i + 2] as u64;
            }
        }
    }
    sum
}

fn grey_pixels(frame: &[u8]) -> usize {
    frame
        .chunks(4)
        .filter(|px| {
            (px[0] as i16 - 0xC0).abs() < 18
                && (px[1] as i16 - 0xC0).abs() < 18
                && (px[2] as i16 - 0xC0).abs() < 18
        })
        .count()
}

fn check_gif(path: &Path) {
    assert!(path.exists(), "missing {}", path.display());
    let meta = std::fs::metadata(path).expect("meta");
    assert!(
        meta.len() < 3_500_000,
        "{} is {} bytes",
        path.display(),
        meta.len()
    );
    let (w, h, frames) = gif_frames(path);
    assert!(w >= 320 && h >= 200);
    assert!(frames.len() >= 8, "too few frames in {}", path.display());
    let first = lit_rows(&frames[0], w, h);
    let last = lit_rows(frames.last().expect("last"), w, h);
    assert!(
        last + 2 >= first,
        "scanlines should grow or hold in {}",
        path.display()
    );
    let mut changed = false;
    for pair in frames.windows(2) {
        let a = region_energy(&pair[0], w, 453, 85, 700, 245);
        let b = region_energy(&pair[1], w, 453, 85, 700, 245);
        if a != b {
            changed = true;
            break;
        }
    }
    assert!(changed, "waterfall should change in {}", path.display());
    let grey = grey_pixels(frames.last().expect("last"));
    assert!(
        grey > 2000,
        "expected classic grey chrome in {}, found {grey}",
        path.display()
    );
    let mut min_v = 255u8;
    let mut max_v = 0u8;
    for px in frames.last().expect("last").chunks(4) {
        min_v = min_v.min(px[0]).min(px[1]).min(px[2]);
        max_v = max_v.max(px[0]).max(px[1]).max(px[2]);
    }
    assert!(max_v.saturating_sub(min_v) > 80, "weak contrast");
}

#[test]
fn showcase_gifs_meet_visual_qa() {
    let docs = Path::new("docs");
    sstv_crt::gif_demo::render_all(docs).expect("render gifs");
    check_gif(&docs.join("live-decode.gif"));
    check_gif(&docs.join("rf-interference.gif"));
    check_gif(&docs.join("modes-compare.gif"));
}
