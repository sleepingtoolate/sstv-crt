use sstv_crt::image::{read_png_bytes, render_card, write_png_bytes, TestCard};
use sstv_crt::wav::{read_wav_bytes, write_wav_bytes, WavAudio};

#[test]
fn wav_header_is_pcm16_mono() {
    let audio = WavAudio {
        sample_rate: 44_100,
        samples: vec![0.0, 0.25, -0.25, 0.5],
    };
    let bytes = write_wav_bytes(&audio).expect("write");
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    assert_eq!(&bytes[12..16], b"fmt ");
    assert_eq!(&bytes[36..40], b"data");
    assert_eq!(u16::from_le_bytes([bytes[20], bytes[21]]), 1);
    assert_eq!(u16::from_le_bytes([bytes[22], bytes[23]]), 1);
    assert_eq!(u16::from_le_bytes([bytes[34], bytes[35]]), 16);
    let decoded = read_wav_bytes(&bytes).expect("read");
    assert_eq!(decoded.samples.len(), 4);
}

#[test]
fn png_roundtrip() {
    let card = render_card(TestCard::LabBlueprint, 64, 48).expect("card");
    let bytes = write_png_bytes(&card).expect("png");
    let decoded = read_png_bytes(&bytes).expect("read");
    assert_eq!(decoded.width, 64);
    assert_eq!(decoded.height, 48);
    assert_eq!(decoded.get(3, 3), card.get(3, 3));
}

#[test]
fn malformed_buffers_return_err() {
    assert!(read_wav_bytes(&[]).is_err());
    assert!(read_wav_bytes(&[0u8; 3]).is_err());
    assert!(read_wav_bytes(b"RIFF....WAVE").is_err());
    assert!(read_wav_bytes(&[0xff; 64]).is_err());
    assert!(read_png_bytes(&[]).is_err());
    assert!(read_png_bytes(&[0u8; 16]).is_err());
    assert!(read_png_bytes(b"\x89PNG\r\n\x1a\ntruncated").is_err());
}
