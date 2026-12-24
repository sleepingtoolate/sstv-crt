use crate::error::{Error, Result};
use crate::image::{render_card, write_png_bytes, TestCard};
use crate::sstv::channel::{apply_channel, ChannelConfig};
use crate::sstv::decode::{decode_audio, DecodeConfig};
use crate::sstv::encode::{encode_image, EncodeConfig};
use crate::sstv::spec::SstvMode;
use crate::wav::{read_wav_bytes, write_wav_bytes};
use crate::web;
use serde::Serialize;
use std::io::Read;
use std::process::Command;
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub port: u16,
    pub open: bool,
    pub mode: SstvMode,
    pub card: TestCard,
}

#[derive(Serialize)]
struct CardInfo {
    id: &'static str,
    width: u32,
    height: u32,
}

pub fn serve(config: ServerConfig) -> Result<()> {
    web::ensure_assets_present()?;
    let addr = format!("127.0.0.1:{}", config.port);
    let server = Server::http(&addr).map_err(|e| Error::msg(format!("bind {addr}: {e}")))?;
    println!("SSTV-CRT lab  http://{addr}");
    println!(
        "default mode {}   card {}",
        config.mode.as_str(),
        config.card.as_str()
    );
    if config.open {
        open_browser(&format!("http://{addr}"));
    }
    for request in server.incoming_requests() {
        if let Err(err) = handle(request) {
            eprintln!("request error: {err}");
        }
    }
    Ok(())
}

fn handle(mut request: Request) -> Result<()> {
    if !allow_request(&request) {
        let response =
            Response::from_string("cross-site request refused").with_status_code(StatusCode(403));
        request.respond(response).map_err(http_err)?;
        return Ok(());
    }
    let url = request.url().to_string();
    let method = request.method().clone();
    match (method, url.as_str()) {
        (Method::Get, "/") | (Method::Get, "/index.html") => {
            respond_text(request, "text/html; charset=utf-8", &web::served_index())
        }
        (Method::Get, "/lab.css") => respond_text(request, "text/css; charset=utf-8", web::LAB_CSS),
        (Method::Get, "/lab.js") => respond_text(
            request,
            "application/javascript; charset=utf-8",
            web::LAB_JS,
        ),
        (Method::Get, "/favicon.ico") => {
            let response = Response::from_data(Vec::<u8>::new()).with_status_code(StatusCode(204));
            request.respond(response).map_err(http_err)?;
            Ok(())
        }
        (Method::Get, "/api/cards") => {
            let cards: Vec<CardInfo> = TestCard::all()
                .into_iter()
                .map(|c| CardInfo {
                    id: c.as_str(),
                    width: 320,
                    height: 256,
                })
                .collect();
            let body = serde_json::to_string(&cards).map_err(|e| Error::msg(e.to_string()))?;
            respond_text(request, "application/json", &body)
        }
        (Method::Get, path) if path.starts_with("/api/card/") => {
            let name = path.trim_start_matches("/api/card/");
            let card = TestCard::parse(name)?;
            let image = render_card(card, 320, 256)?;
            let png = write_png_bytes(&image)?;
            respond_bytes(request, "image/png", png)
        }
        (Method::Post, "/api/encode") => {
            let mut body = Vec::new();
            request
                .as_reader()
                .take(12_000_000)
                .read_to_end(&mut body)
                .map_err(Error::from)?;
            let wav = api_encode(&body)?;
            respond_bytes(request, "audio/wav", wav)
        }
        (Method::Post, "/api/decode") => {
            let mut body = Vec::new();
            request
                .as_reader()
                .take(24_000_000)
                .read_to_end(&mut body)
                .map_err(Error::from)?;
            let png = api_decode(&body)?;
            respond_bytes(request, "image/png", png)
        }
        _ => {
            let response = Response::from_string("not found").with_status_code(StatusCode(404));
            request.respond(response).map_err(http_err)?;
            Ok(())
        }
    }
}

fn api_encode(body: &[u8]) -> Result<Vec<u8>> {
    let value: serde_json::Value =
        serde_json::from_slice(body).map_err(|e| Error::msg(format!("bad encode JSON: {e}")))?;
    let mode = SstvMode::parse(
        value
            .get("mode")
            .and_then(|v| v.as_str())
            .unwrap_or("martin-m1"),
    )?;
    let sample_rate = value
        .get("sample_rate")
        .and_then(|v| v.as_u64())
        .unwrap_or(44_100) as u32;
    let image = if let Some(card) = value.get("card").and_then(|v| v.as_str()) {
        render_card(TestCard::parse(card)?, mode.width(), mode.height())?
    } else if let Some(pixels) = value.get("pixels").and_then(|v| v.as_array()) {
        pixels_to_image(pixels, mode.width(), mode.height())?
    } else {
        return Err(Error::msg("encode needs card or pixels"));
    };
    let mut audio = encode_image(&image, &EncodeConfig { mode, sample_rate })?;
    let channel = ChannelConfig {
        snr_db: value
            .get("snr_db")
            .and_then(|v| v.as_f64())
            .map(|v| v as f32),
        fading: value.get("fading").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
        impulse: value.get("impulse").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
        slant_ppm: value
            .get("slant_ppm")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0) as f32,
        seed: 0x5353_5456,
    };
    if !channel.is_identity() {
        audio = apply_channel(&audio, &channel)?;
    }
    write_wav_bytes(&audio)
}

fn api_decode(body: &[u8]) -> Result<Vec<u8>> {
    let audio = read_wav_bytes(body)?;
    let result = decode_audio(&audio, &DecodeConfig::default())?;
    write_png_bytes(&result.image)
}

fn pixels_to_image(
    pixels: &[serde_json::Value],
    width: u32,
    height: u32,
) -> Result<crate::image::RgbImage> {
    let mut image = crate::image::RgbImage::new(width, height, crate::image::Rgb::new(0, 0, 0))?;
    let expected = (width * height) as usize;
    if pixels.len() < expected {
        return Err(Error::msg("pixel array shorter than frame"));
    }
    for (i, pixel) in pixels.iter().enumerate().take(expected) {
        let p = pixel
            .as_array()
            .ok_or_else(|| Error::msg("pixel must be [r,g,b]"))?;
        if p.len() < 3 {
            return Err(Error::msg("pixel must be [r,g,b]"));
        }
        let r = p[0].as_u64().unwrap_or(0) as u8;
        let g = p[1].as_u64().unwrap_or(0) as u8;
        let b = p[2].as_u64().unwrap_or(0) as u8;
        image.pixels[i] = crate::image::Rgb::new(r, g, b);
    }
    Ok(image)
}

fn allow_request(request: &Request) -> bool {
    let method = request.method();
    if *method == Method::Get || *method == Method::Head {
        return true;
    }
    for header in request.headers() {
        if header.field.equiv("Sec-Fetch-Site") {
            let value = header.value.as_str();
            return value == "same-origin" || value == "none";
        }
    }
    true
}

fn respond_text(request: Request, content_type: &str, body: &str) -> Result<()> {
    let header = Header::from_bytes("Content-Type", content_type)
        .map_err(|_| Error::msg("invalid content type"))?;
    let response = Response::from_string(body).with_header(header);
    request.respond(response).map_err(http_err)
}

fn respond_bytes(request: Request, content_type: &str, body: Vec<u8>) -> Result<()> {
    let header = Header::from_bytes("Content-Type", content_type)
        .map_err(|_| Error::msg("invalid content type"))?;
    let response = Response::from_data(body).with_header(header);
    request.respond(response).map_err(http_err)
}

fn http_err<E: std::fmt::Display>(err: E) -> Error {
    Error::msg(format!("http response failed: {err}"))
}

fn open_browser(url: &str) {
    let _ = if cfg!(target_os = "macos") {
        Command::new("open").arg(url).status()
    } else if cfg!(target_os = "windows") {
        Command::new("cmd").args(["/C", "start", url]).status()
    } else {
        Command::new("xdg-open").arg(url).status()
    };
}
