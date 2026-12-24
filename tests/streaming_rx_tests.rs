use sstv_crt::image::{psnr, render_card, Rgb, RgbImage, TestCard};
use sstv_crt::sstv::decode::DecodeConfig;
use sstv_crt::sstv::encode::{encode_image, EncodeConfig};
use sstv_crt::sstv::spec::SstvMode;
use sstv_crt::sstv::StreamingRx;

fn luma_image(src: &RgbImage) -> RgbImage {
    let mut out = src.clone();
    for px in &mut out.pixels {
        let y = px.luma();
        *px = Rgb::new(y, y, y);
    }
    out
}

fn stream_roundtrip(mode: SstvMode, card: TestCard, chunk: usize, min_psnr: f64) {
    let src = render_card(card, mode.width(), mode.height()).expect("card");
    let audio = encode_image(
        &src,
        &EncodeConfig {
            mode,
            sample_rate: 22_050,
        },
    )
    .expect("encode");
    let mut rx = StreamingRx::new(
        audio.sample_rate,
        DecodeConfig {
            mode: None,
            slant_percent: 0.0,
        },
    )
    .expect("rx");
    for piece in audio.samples.chunks(chunk) {
        rx.push_samples(piece).expect("push");
    }
    rx.finish().expect("finish");
    assert!(rx.status().vis_locked, "VIS lock for {}", mode.as_str());
    assert_eq!(rx.status().lines, mode.height());
    assert_eq!(rx.status().mode, Some(mode));
    assert_eq!(rx.image().width, mode.width());
    assert_eq!(rx.image().height, mode.height());
    let mut reference = src;
    if mode == SstvMode::Robot8Bw {
        reference = luma_image(&reference);
    }
    let score = psnr(&reference, rx.image()).expect("psnr");
    assert!(
        score > min_psnr,
        "{} chunk {chunk} PSNR {score:.2} below {min_psnr}",
        mode.as_str()
    );
}

#[test]
fn streaming_chunks_martin_m1() {
    stream_roundtrip(SstvMode::MartinM1, TestCard::OrbitalCard, 256, 24.0);
    stream_roundtrip(SstvMode::MartinM1, TestCard::OrbitalCard, 512, 24.0);
    stream_roundtrip(SstvMode::MartinM1, TestCard::OrbitalCard, 1024, 24.0);
}

#[test]
fn streaming_chunks_robot36() {
    stream_roundtrip(SstvMode::Robot36, TestCard::HorizonGrid, 512, 21.0);
}

#[test]
fn streaming_chunks_robot8() {
    stream_roundtrip(SstvMode::Robot8Bw, TestCard::LunarRecon, 256, 24.0);
}
