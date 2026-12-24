use crate::error::{Error, Result};
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn luma(self) -> u8 {
        let y = 0.299 * self.r as f32 + 0.587 * self.g as f32 + 0.114 * self.b as f32;
        y.round().clamp(0.0, 255.0) as u8
    }
}

#[derive(Debug, Clone)]
pub struct RgbImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<Rgb>,
}

impl RgbImage {
    pub fn new(width: u32, height: u32, fill: Rgb) -> Result<Self> {
        if width == 0 || height == 0 || width > 4096 || height > 4096 {
            return Err(Error::Png("image dimensions out of range".into()));
        }
        let count = (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| Error::Png("image dimensions overflow".into()))?;
        Ok(Self {
            width,
            height,
            pixels: vec![fill; count],
        })
    }

    pub fn get(&self, x: u32, y: u32) -> Rgb {
        if x >= self.width || y >= self.height {
            return Rgb::new(0, 0, 0);
        }
        self.pixels[(y * self.width + x) as usize]
    }

    pub fn set(&mut self, x: u32, y: u32, color: Rgb) {
        if x < self.width && y < self.height {
            self.pixels[(y * self.width + x) as usize] = color;
        }
    }

    pub fn fill_rect(&mut self, x: u32, y: u32, w: u32, h: u32, color: Rgb) {
        let x1 = x.saturating_add(w).min(self.width);
        let y1 = y.saturating_add(h).min(self.height);
        for yy in y..y1 {
            for xx in x..x1 {
                self.set(xx, yy, color);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestCard {
    OrbitalCard,
    LabBlueprint,
    LunarRecon,
    HorizonGrid,
}

impl TestCard {
    pub fn parse(name: &str) -> Result<Self> {
        match name {
            "orbital-card" => Ok(Self::OrbitalCard),
            "lab-blueprint" => Ok(Self::LabBlueprint),
            "lunar-recon" => Ok(Self::LunarRecon),
            "horizon-grid" => Ok(Self::HorizonGrid),
            other => Err(Error::msg(format!("unknown test card '{other}'"))),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::OrbitalCard => "orbital-card",
            Self::LabBlueprint => "lab-blueprint",
            Self::LunarRecon => "lunar-recon",
            Self::HorizonGrid => "horizon-grid",
        }
    }

    pub fn all() -> [Self; 4] {
        [
            Self::OrbitalCard,
            Self::LabBlueprint,
            Self::LunarRecon,
            Self::HorizonGrid,
        ]
    }
}

pub fn render_card(card: TestCard, width: u32, height: u32) -> Result<RgbImage> {
    match card {
        TestCard::OrbitalCard => orbital_card(width, height),
        TestCard::LabBlueprint => lab_blueprint(width, height),
        TestCard::LunarRecon => lunar_recon(width, height),
        TestCard::HorizonGrid => horizon_grid(width, height),
    }
}

pub fn read_png_path(path: &Path) -> Result<RgbImage> {
    let file = File::open(path)?;
    read_png_reader(file)
}

pub fn read_png_bytes(data: &[u8]) -> Result<RgbImage> {
    if data.len() < 8 {
        return Err(Error::Png("truncated PNG signature".into()));
    }
    read_png_reader(data)
}

fn read_png_reader<R: std::io::Read>(reader: R) -> Result<RgbImage> {
    let mut decoder = png::Decoder::new(reader);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|e| Error::Png(format!("invalid PNG header: {e}")))?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| Error::Png(format!("invalid PNG frame: {e}")))?;
    let width = info.width;
    let height = info.height;
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return Err(Error::Png("PNG dimensions out of range".into()));
    }
    let mut image = RgbImage::new(width, height, Rgb::new(0, 0, 0))?;
    match info.color_type {
        png::ColorType::Rgb => {
            for (i, px) in image.pixels.iter_mut().enumerate() {
                let o = i * 3;
                if o + 2 >= buf.len() {
                    return Err(Error::Png("truncated RGB payload".into()));
                }
                *px = Rgb::new(buf[o], buf[o + 1], buf[o + 2]);
            }
        }
        png::ColorType::Rgba => {
            for (i, px) in image.pixels.iter_mut().enumerate() {
                let o = i * 4;
                if o + 3 >= buf.len() {
                    return Err(Error::Png("truncated RGBA payload".into()));
                }
                let a = buf[o + 3] as f32 / 255.0;
                *px = Rgb::new(
                    (buf[o] as f32 * a).round() as u8,
                    (buf[o + 1] as f32 * a).round() as u8,
                    (buf[o + 2] as f32 * a).round() as u8,
                );
            }
        }
        png::ColorType::Grayscale => {
            for (i, px) in image.pixels.iter_mut().enumerate() {
                if i >= buf.len() {
                    return Err(Error::Png("truncated grayscale payload".into()));
                }
                let v = buf[i];
                *px = Rgb::new(v, v, v);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for (i, px) in image.pixels.iter_mut().enumerate() {
                let o = i * 2;
                if o + 1 >= buf.len() {
                    return Err(Error::Png("truncated gray-alpha payload".into()));
                }
                let a = buf[o + 1] as f32 / 255.0;
                let v = (buf[o] as f32 * a).round() as u8;
                *px = Rgb::new(v, v, v);
            }
        }
        png::ColorType::Indexed => {
            return Err(Error::Png(
                "indexed PNG is not supported; convert to RGB".into(),
            ));
        }
    }
    Ok(image)
}

pub fn write_png_path(path: &Path, image: &RgbImage) -> Result<()> {
    let file = File::create(path)?;
    let writer = BufWriter::new(file);
    write_png_writer(writer, image)
}

pub fn write_png_bytes(image: &RgbImage) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    write_png_writer(&mut out, image)?;
    Ok(out)
}

fn write_png_writer<W: std::io::Write>(writer: W, image: &RgbImage) -> Result<()> {
    let mut encoder = png::Encoder::new(writer, image.width, image.height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder
        .write_header()
        .map_err(|e| Error::Png(format!("PNG header write failed: {e}")))?;
    let mut raw = Vec::with_capacity(image.pixels.len() * 3);
    for px in &image.pixels {
        raw.push(px.r);
        raw.push(px.g);
        raw.push(px.b);
    }
    writer
        .write_image_data(&raw)
        .map_err(|e| Error::Png(format!("PNG data write failed: {e}")))?;
    Ok(())
}

pub fn resize_nearest(src: &RgbImage, width: u32, height: u32) -> Result<RgbImage> {
    let mut dst = RgbImage::new(width, height, Rgb::new(0, 0, 0))?;
    if src.width == 0 || src.height == 0 {
        return Err(Error::Png("cannot resize empty image".into()));
    }
    for y in 0..height {
        let sy = ((y as u64 * src.height as u64) / height as u64) as u32;
        for x in 0..width {
            let sx = ((x as u64 * src.width as u64) / width as u64) as u32;
            dst.set(x, y, src.get(sx.min(src.width - 1), sy.min(src.height - 1)));
        }
    }
    Ok(dst)
}

pub fn resize_bilinear(src: &RgbImage, width: u32, height: u32) -> Result<RgbImage> {
    let mut dst = RgbImage::new(width, height, Rgb::new(0, 0, 0))?;
    if src.width == 0 || src.height == 0 {
        return Err(Error::Png("cannot resize empty image".into()));
    }
    let x_scale = if width > 1 {
        (src.width - 1) as f32 / (width - 1) as f32
    } else {
        0.0
    };
    let y_scale = if height > 1 {
        (src.height - 1) as f32 / (height - 1) as f32
    } else {
        0.0
    };
    for y in 0..height {
        let fy = y as f32 * y_scale;
        let y0 = fy.floor() as u32;
        let y1 = (y0 + 1).min(src.height - 1);
        let ty = fy - y0 as f32;
        for x in 0..width {
            let fx = x as f32 * x_scale;
            let x0 = fx.floor() as u32;
            let x1 = (x0 + 1).min(src.width - 1);
            let tx = fx - x0 as f32;
            let p00 = src.get(x0, y0);
            let p10 = src.get(x1, y0);
            let p01 = src.get(x0, y1);
            let p11 = src.get(x1, y1);
            dst.set(
                x,
                y,
                Rgb::new(
                    bilerp(p00.r, p10.r, p01.r, p11.r, tx, ty),
                    bilerp(p00.g, p10.g, p01.g, p11.g, tx, ty),
                    bilerp(p00.b, p10.b, p01.b, p11.b, tx, ty),
                ),
            );
        }
    }
    Ok(dst)
}

fn bilerp(a: u8, b: u8, c: u8, d: u8, tx: f32, ty: f32) -> u8 {
    let top = a as f32 + (b as f32 - a as f32) * tx;
    let bot = c as f32 + (d as f32 - c as f32) * tx;
    (top + (bot - top) * ty).round().clamp(0.0, 255.0) as u8
}

pub fn psnr(a: &RgbImage, b: &RgbImage) -> Result<f64> {
    if a.width != b.width || a.height != b.height {
        return Err(Error::msg("PSNR requires matching dimensions"));
    }
    if a.pixels.is_empty() {
        return Err(Error::msg("PSNR requires non-empty images"));
    }
    let mut sse = 0.0f64;
    for (pa, pb) in a.pixels.iter().zip(b.pixels.iter()) {
        let dr = pa.r as f64 - pb.r as f64;
        let dg = pa.g as f64 - pb.g as f64;
        let db = pa.b as f64 - pb.b as f64;
        sse += dr * dr + dg * dg + db * db;
    }
    let mse = sse / (a.pixels.len() as f64 * 3.0);
    if mse <= 1e-12 {
        return Ok(99.0);
    }
    Ok(10.0 * (255.0 * 255.0 / mse).log10())
}

fn orbital_card(width: u32, height: u32) -> Result<RgbImage> {
    let mut img = RgbImage::new(width, height, Rgb::new(8, 10, 14))?;
    let bars = [
        Rgb::new(192, 192, 192),
        Rgb::new(192, 192, 0),
        Rgb::new(0, 192, 192),
        Rgb::new(0, 192, 0),
        Rgb::new(192, 0, 192),
        Rgb::new(192, 0, 0),
        Rgb::new(0, 0, 192),
    ];
    let bar_h = height * 42 / 100;
    let bar_w = (width / 7).max(1);
    for (i, color) in bars.iter().enumerate() {
        let x = i as u32 * bar_w;
        let w = if i == 6 { width - x } else { bar_w };
        img.fill_rect(x, 0, w, bar_h, *color);
    }
    let ramp_y = bar_h;
    let ramp_h = height * 10 / 100;
    for x in 0..width {
        let v = ((x as f32 / width.max(1) as f32) * 255.0) as u8;
        img.fill_rect(x, ramp_y, 1, ramp_h, Rgb::new(v, v, v));
    }
    let body_y = ramp_y + ramp_h;
    img.fill_rect(0, body_y, width, height - body_y, Rgb::new(12, 16, 22));

    let cx = width / 2;
    let cy = body_y + (height - body_y) / 2;
    for x in 0..width {
        img.set(x, cy, Rgb::new(40, 90, 70));
    }
    for y in body_y..height {
        img.set(cx, y, Rgb::new(40, 90, 70));
    }
    let arm = (width.min(height) / 8).max(6);
    for d in 0..arm {
        img.set(cx.saturating_sub(d), cy, Rgb::new(210, 210, 180));
        img.set((cx + d).min(width - 1), cy, Rgb::new(210, 210, 180));
        img.set(
            cx,
            cy.saturating_sub(d).max(body_y),
            Rgb::new(210, 210, 180),
        );
        img.set(cx, (cy + d).min(height - 1), Rgb::new(210, 210, 180));
    }
    draw_circle(&mut img, cx, cy, arm / 2, Rgb::new(220, 180, 60));
    draw_circle(&mut img, cx, cy, arm, Rgb::new(80, 140, 110));

    let box_w = width * 28 / 100;
    let box_h = height * 16 / 100;
    img.fill_rect(8, body_y + 8, box_w, box_h, Rgb::new(18, 28, 24));
    stroke_rect(
        &mut img,
        8,
        body_y + 8,
        box_w,
        box_h,
        Rgb::new(90, 170, 120),
    );
    draw_text(
        &mut img,
        14,
        body_y + 14,
        "ISS-TEST",
        Rgb::new(180, 230, 170),
        2,
    );
    draw_text(
        &mut img,
        14,
        body_y + 32,
        "145.800 MHZ",
        Rgb::new(160, 200, 150),
        1,
    );
    draw_text(
        &mut img,
        14,
        height.saturating_sub(18),
        "SSTV-CRT  MARTIN/ROBOT",
        Rgb::new(120, 150, 130),
        1,
    );

    for i in 0..8 {
        let y = body_y + 6 + i * 6;
        img.fill_rect(
            width.saturating_sub(28),
            y,
            18,
            3,
            Rgb::new(70 + i as u8 * 18, 90, 60),
        );
    }
    Ok(img)
}

fn lab_blueprint(width: u32, height: u32) -> Result<RgbImage> {
    let mut img = RgbImage::new(width, height, Rgb::new(6, 18, 28))?;
    let grid = Rgb::new(18, 52, 72);
    let major = Rgb::new(28, 84, 112);
    for x in (0..width).step_by(8) {
        let color = if x % 32 == 0 { major } else { grid };
        for y in 0..height {
            img.set(x, y, color);
        }
    }
    for y in (0..height).step_by(8) {
        let color = if y % 32 == 0 { major } else { grid };
        for x in 0..width {
            img.set(x, y, color);
        }
    }

    let cx = width as i32 / 2;
    let cy = height as i32 / 2 + 8;
    let s = (width.min(height) as i32) / 5;
    let iso = |x: i32, y: i32, z: i32| -> (i32, i32) {
        let px = cx + (x - z) * s / 24;
        let py = cy + (x + z) * s / 48 - y * s / 24;
        (px, py)
    };
    let corners = [
        iso(-20, -20, -20),
        iso(20, -20, -20),
        iso(20, -20, 20),
        iso(-20, -20, 20),
        iso(-20, 20, -20),
        iso(20, 20, -20),
        iso(20, 20, 20),
        iso(-20, 20, 20),
    ];
    let edges = [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    let ink = Rgb::new(170, 230, 210);
    for (a, b) in edges {
        draw_line(
            &mut img,
            corners[a].0,
            corners[a].1,
            corners[b].0,
            corners[b].1,
            ink,
        );
    }
    draw_line(
        &mut img,
        corners[0].0,
        corners[0].1,
        corners[6].0,
        corners[6].1,
        Rgb::new(80, 160, 150),
    );
    draw_text(
        &mut img,
        10,
        10,
        "LAB BLUEPRINT",
        Rgb::new(190, 230, 220),
        2,
    );
    draw_text(
        &mut img,
        10,
        height.saturating_sub(16),
        "ISOMETRIC CAL CUBE  GRID 8PX",
        Rgb::new(120, 180, 170),
        1,
    );
    Ok(img)
}

fn lunar_recon(width: u32, height: u32) -> Result<RgbImage> {
    let mut img = RgbImage::new(width, height, Rgb::new(0, 0, 0))?;
    for y in 0..height {
        for x in 0..width {
            let nx = x as f32 / width.max(1) as f32;
            let ny = y as f32 / height.max(1) as f32;
            let mut h = 0.42
                + 0.20 * ((nx * 7.0).sin() * (ny * 5.5).cos())
                + 0.08 * ((nx * 14.0 + ny * 9.0).sin())
                + 0.03 * ((nx * 27.0).cos() * (ny * 19.0).sin());
            h -= crater(nx, ny, 0.28, 0.38, 0.16);
            h -= crater(nx, ny, 0.62, 0.30, 0.11);
            h -= crater(nx, ny, 0.48, 0.68, 0.20);
            h -= crater(nx, ny, 0.78, 0.62, 0.09);
            h -= crater(nx, ny, 0.18, 0.74, 0.08);
            let shade = (0.25 + 0.75 * h.clamp(0.0, 1.0) + 0.18 * (nx - 0.3)).clamp(0.0, 1.0);
            let v = (shade * 255.0) as u8;
            img.set(x, y, Rgb::new(v, v, v));
        }
    }
    for i in 0..6 {
        let y = height * (i + 1) / 7;
        for x in 0..width {
            if x % 6 < 3 {
                let p = img.get(x, y);
                img.set(x, y, Rgb::new(p.r.saturating_add(30), p.g, p.b));
            }
        }
        draw_text(
            &mut img,
            4,
            y.saturating_sub(8),
            &format!("E{}", 1200 + i * 80),
            Rgb::new(230, 230, 230),
            1,
        );
    }
    draw_text(&mut img, 8, 8, "LUNAR RECON", Rgb::new(245, 245, 245), 2);
    Ok(img)
}

fn crater(nx: f32, ny: f32, cx: f32, cy: f32, radius: f32) -> f32 {
    let dx = nx - cx;
    let dy = ny - cy;
    let d = (dx * dx + dy * dy).sqrt();
    if d > radius * 1.25 {
        0.0
    } else if d > radius {
        0.10 * (1.0 - (d - radius) / (radius * 0.25))
    } else {
        let t = d / radius;
        0.28 * (1.0 - t * t) - 0.08
    }
}

fn horizon_grid(width: u32, height: u32) -> Result<RgbImage> {
    let mut img = RgbImage::new(width, height, Rgb::new(10, 8, 16))?;
    let horizon = height * 58 / 100;
    for y in 0..horizon {
        let t = y as f32 / horizon.max(1) as f32;
        let r = (20.0 + 40.0 * t) as u8;
        let g = (12.0 + 18.0 * t) as u8;
        let b = (28.0 + 50.0 * (1.0 - t)) as u8;
        img.fill_rect(0, y, width, 1, Rgb::new(r, g, b));
    }
    let sun_cx = width / 2;
    let sun_cy = horizon.saturating_sub(height / 10);
    let sun_r = width.min(height) / 7;
    for y in 0..horizon {
        for x in 0..width {
            let dx = x as i32 - sun_cx as i32;
            let dy = y as i32 - sun_cy as i32;
            let d2 = dx * dx + dy * dy;
            let r2 = (sun_r * sun_r) as i32;
            if d2 <= r2 {
                let band = ((y / 3) % 2) == 0;
                let color = if band {
                    Rgb::new(232, 168, 48)
                } else {
                    Rgb::new(196, 92, 36)
                };
                img.set(x, y, color);
            }
        }
    }
    for y in horizon..height {
        let t = (y - horizon) as f32 / (height - horizon).max(1) as f32;
        img.fill_rect(
            0,
            y,
            width,
            1,
            Rgb::new((18.0 + 10.0 * t) as u8, (10.0 + 6.0 * t) as u8, 14),
        );
    }
    let vanish_x = width as i32 / 2;
    let vanish_y = horizon as i32;
    for i in -8..=8 {
        let x1 = vanish_x + i * (width as i32 / 8);
        draw_line(
            &mut img,
            vanish_x,
            vanish_y,
            x1,
            height as i32 - 1,
            Rgb::new(70, 160, 90),
        );
    }
    for i in 1..10 {
        let t = i as f32 / 10.0;
        let y = horizon + ((height - horizon) as f32 * t * t) as u32;
        for x in 0..width {
            img.set(x, y.min(height - 1), Rgb::new(50, 120, 70));
        }
    }
    for x in 0..width {
        let v = (x as f32 / width.max(1) as f32 * 255.0) as u8;
        img.fill_rect(x, height.saturating_sub(14), 1, 6, Rgb::new(v, 40, 255 - v));
        img.fill_rect(x, height.saturating_sub(7), 1, 6, Rgb::new(40, v, 80));
    }
    draw_text(&mut img, 10, 10, "HORIZON GRID", Rgb::new(230, 210, 140), 2);
    Ok(img)
}

fn draw_circle(img: &mut RgbImage, cx: u32, cy: u32, radius: u32, color: Rgb) {
    if radius == 0 {
        img.set(cx, cy, color);
        return;
    }
    let r = radius as i32;
    let mut x = r;
    let mut y = 0;
    let mut err = 1 - r;
    while x >= y {
        plot_circle_points(img, cx as i32, cy as i32, x, y, color);
        y += 1;
        if err < 0 {
            err += 2 * y + 1;
        } else {
            x -= 1;
            err += 2 * (y - x) + 1;
        }
    }
}

fn plot_circle_points(img: &mut RgbImage, cx: i32, cy: i32, x: i32, y: i32, color: Rgb) {
    let pts = [
        (cx + x, cy + y),
        (cx - x, cy + y),
        (cx + x, cy - y),
        (cx - x, cy - y),
        (cx + y, cy + x),
        (cx - y, cy + x),
        (cx + y, cy - x),
        (cx - y, cy - x),
    ];
    for (px, py) in pts {
        if px >= 0 && py >= 0 {
            img.set(px as u32, py as u32, color);
        }
    }
}

fn stroke_rect(img: &mut RgbImage, x: u32, y: u32, w: u32, h: u32, color: Rgb) {
    if w == 0 || h == 0 {
        return;
    }
    img.fill_rect(x, y, w, 1, color);
    img.fill_rect(x, y + h - 1, w, 1, color);
    img.fill_rect(x, y, 1, h, color);
    img.fill_rect(x + w - 1, y, 1, h, color);
}

pub fn draw_line(img: &mut RgbImage, mut x0: i32, mut y0: i32, x1: i32, y1: i32, color: Rgb) {
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    loop {
        if x0 >= 0 && y0 >= 0 {
            img.set(x0 as u32, y0 as u32, color);
        }
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x0 += sx;
        }
        if e2 <= dx {
            err += dx;
            y0 += sy;
        }
    }
}

pub fn draw_text(img: &mut RgbImage, x: u32, y: u32, text: &str, color: Rgb, scale: u32) {
    let scale = scale.max(1);
    let mut cx = x;
    for ch in text.chars() {
        draw_glyph(img, cx, y, ch, color, scale);
        cx = cx.saturating_add(6 * scale);
    }
}

fn draw_glyph(img: &mut RgbImage, x: u32, y: u32, ch: char, color: Rgb, scale: u32) {
    let glyph = glyph5x7(ch);
    for (row, bits) in glyph.iter().enumerate() {
        for col in 0..5 {
            if bits & (1 << (4 - col)) != 0 {
                img.fill_rect(x + col * scale, y + row as u32 * scale, scale, scale, color);
            }
        }
    }
}

fn glyph5x7(ch: char) -> [u8; 7] {
    match ch {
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
        _ => [0x1F, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1F],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_roundtrip_and_cards() {
        let card = render_card(TestCard::OrbitalCard, 320, 256).expect("card");
        let bytes = write_png_bytes(&card).expect("png");
        let decoded = read_png_bytes(&bytes).expect("decode");
        assert_eq!(decoded.width, 320);
        assert_eq!(decoded.height, 256);
        assert_eq!(decoded.get(10, 10), card.get(10, 10));
    }

    #[test]
    fn rejects_bad_png() {
        assert!(read_png_bytes(&[]).is_err());
        assert!(read_png_bytes(b"not a png").is_err());
        assert!(read_png_bytes(&[0u8; 32]).is_err());
    }
}
