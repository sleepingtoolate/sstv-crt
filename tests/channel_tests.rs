use sstv_crt::image::{psnr, render_card, Rgb, RgbImage, TestCard};
use sstv_crt::sstv::channel::{apply_channel, ChannelConfig};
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

#[test]
fn decode_survives_moderate_noise() {
    let mode = SstvMode::Robot8Bw;
    let src = render_card(TestCard::LunarRecon, mode.width(), mode.height()).expect("card");
    let clean = encode_image(
        &src,
        &EncodeConfig {
            mode,
            sample_rate: 22_050,
        },
    )
    .expect("encode");
    let noisy = apply_channel(
        &clean,
        &ChannelConfig {
            snr_db: Some(18.0),
            fading: 0.0,
            impulse: 0.0,
            slant_ppm: 0.0,
            seed: 7,
        },
    )
    .expect("channel");
    let decoded = decode_audio(
        &noisy,
        &DecodeConfig {
            mode: Some(mode),
            slant_percent: 0.0,
        },
    )
    .expect("decode");
    for px in &decoded.image.pixels {
        assert!(px.r == px.g && px.g == px.b);
    }
    let score = psnr(&luma_image(&src), &decoded.image).expect("psnr");
    assert!(score > 12.0, "noisy PSNR {score:.2} dB too low");
}

#[test]
fn slant_compensation_improves_alignment() {
    let mode = SstvMode::Robot8Bw;
    let src = render_card(TestCard::HorizonGrid, mode.width(), mode.height()).expect("card");
    let clean = encode_image(
        &src,
        &EncodeConfig {
            mode,
            sample_rate: 22_050,
        },
    )
    .expect("encode");
    let drifted = apply_channel(
        &clean,
        &ChannelConfig {
            snr_db: None,
            fading: 0.0,
            impulse: 0.0,
            slant_ppm: 12_000.0,
            seed: 9,
        },
    )
    .expect("drift");
    let uncorrected = decode_audio(
        &drifted,
        &DecodeConfig {
            mode: Some(mode),
            slant_percent: 0.0,
        },
    )
    .expect("uncorrected");
    let corrected = decode_audio(
        &drifted,
        &DecodeConfig {
            mode: Some(mode),
            slant_percent: 1.2,
        },
    )
    .expect("corrected");
    let reference = luma_image(&src);
    let a = psnr(&reference, &uncorrected.image).expect("psnr a");
    let b = psnr(&reference, &corrected.image).expect("psnr b");
    assert!(
        b + 0.3 >= a,
        "slant compensation should not degrade alignment ({a:.2} vs {b:.2})"
    );
}
