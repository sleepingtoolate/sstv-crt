use sstv_crt::image::{psnr, render_card, resize_bilinear, Rgb, RgbImage, TestCard};
use sstv_crt::sstv::decode::{decode_audio, DecodeConfig};
use sstv_crt::sstv::encode::{encode_image, EncodeConfig};
use sstv_crt::sstv::spec::SstvMode;

fn luma_image(src: &RgbImage) -> RgbImage {
    let mut out = src.clone();
    for px in &mut out.pixels {
        let y = px.luma();
        *px = Rgb::new(y, y, y);
    }
    out
}

fn roundtrip(mode: SstvMode, card: TestCard, min_psnr: f64) {
    let src = render_card(card, mode.width(), mode.height()).expect("card");
    let audio = encode_image(
        &src,
        &EncodeConfig {
            mode,
            sample_rate: 22_050,
        },
    )
    .expect("encode");
    let decoded = decode_audio(
        &audio,
        &DecodeConfig {
            mode: None,
            slant_percent: 0.0,
        },
    )
    .expect("decode");
    assert!(decoded.vis_locked, "VIS should lock for {}", mode.as_str());
    assert_eq!(decoded.mode, mode);
    assert_eq!(decoded.vis_code, mode.vis_code());
    assert_eq!(decoded.image.width, mode.width());
    assert_eq!(decoded.image.height, mode.height());
    let mut reference = if src.width == mode.width() && src.height == mode.height() {
        src
    } else {
        resize_bilinear(&src, mode.width(), mode.height()).expect("resize")
    };
    if mode == SstvMode::Robot8Bw {
        reference = luma_image(&reference);
    }
    let score = psnr(&reference, &decoded.image).expect("psnr");
    assert!(
        score > min_psnr,
        "{} PSNR {score:.2} dB below floor {min_psnr}",
        mode.as_str()
    );
}

#[test]
fn martin_m1_roundtrip() {
    roundtrip(SstvMode::MartinM1, TestCard::OrbitalCard, 24.0);
}

#[test]
fn robot36_roundtrip() {
    roundtrip(SstvMode::Robot36, TestCard::HorizonGrid, 21.0);
}

#[test]
fn robot8_roundtrip() {
    roundtrip(SstvMode::Robot8Bw, TestCard::LunarRecon, 24.0);
}
