use crate::error::{Error, Result};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

const MAX_SAMPLES: usize = 48_000_000;

#[derive(Debug, Clone)]
pub struct WavAudio {
    pub sample_rate: u32,
    pub samples: Vec<f32>,
}

impl WavAudio {
    pub fn duration_secs(&self) -> f64 {
        if self.sample_rate == 0 {
            0.0
        } else {
            self.samples.len() as f64 / self.sample_rate as f64
        }
    }
}

pub fn read_wav_path(path: &Path) -> Result<WavAudio> {
    let mut file = File::open(path)?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)?;
    read_wav_bytes(&buf)
}

pub fn write_wav_path(path: &Path, audio: &WavAudio) -> Result<()> {
    let bytes = write_wav_bytes(audio)?;
    let mut file = File::create(path)?;
    file.write_all(&bytes)?;
    Ok(())
}

pub fn read_wav_bytes(data: &[u8]) -> Result<WavAudio> {
    if data.len() < 12 {
        return Err(Error::Wav("truncated RIFF header".into()));
    }
    if &data[0..4] != b"RIFF" {
        return Err(Error::Wav("missing RIFF signature".into()));
    }
    if &data[8..12] != b"WAVE" {
        return Err(Error::Wav("missing WAVE signature".into()));
    }

    let mut offset = 12usize;
    let mut fmt_found = false;
    let mut audio_format = 0u16;
    let mut channels = 0u16;
    let mut sample_rate = 0u32;
    let mut bits_per_sample = 0u16;
    let mut data_chunk: Option<&[u8]> = None;

    while offset + 8 <= data.len() {
        let chunk_id = &data[offset..offset + 4];
        let chunk_size = u32::from_le_bytes(copy4(&data[offset + 4..offset + 8])?) as usize;
        offset += 8;
        if offset + chunk_size > data.len() {
            return Err(Error::Wav("truncated chunk payload".into()));
        }
        let payload = &data[offset..offset + chunk_size];
        if chunk_id == b"fmt " {
            if payload.len() < 16 {
                return Err(Error::Wav("fmt chunk too small".into()));
            }
            audio_format = u16::from_le_bytes([payload[0], payload[1]]);
            channels = u16::from_le_bytes([payload[2], payload[3]]);
            sample_rate = u32::from_le_bytes(copy4(&payload[4..8])?);
            bits_per_sample = u16::from_le_bytes([payload[14], payload[15]]);
            fmt_found = true;
        } else if chunk_id == b"data" {
            data_chunk = Some(payload);
        }
        offset += chunk_size;
        if chunk_size % 2 == 1 {
            offset = offset.saturating_add(1);
        }
    }

    if !fmt_found {
        return Err(Error::Wav("missing fmt chunk".into()));
    }
    let pcm = data_chunk.ok_or_else(|| Error::Wav("missing data chunk".into()))?;
    if audio_format != 1 {
        return Err(Error::Wav("only PCM format is supported".into()));
    }
    if bits_per_sample != 16 {
        return Err(Error::Wav("only 16-bit PCM is supported".into()));
    }
    if channels == 0 || channels > 2 {
        return Err(Error::Wav("channel count must be 1 or 2".into()));
    }
    if !(8_000..=192_000).contains(&sample_rate) {
        return Err(Error::Wav("sample rate out of range".into()));
    }
    let frame_bytes = 2 * channels as usize;
    if pcm.len() % frame_bytes != 0 {
        return Err(Error::Wav(
            "data chunk is not aligned to sample frames".into(),
        ));
    }
    let frames = pcm.len() / frame_bytes;
    if frames == 0 {
        return Err(Error::Wav("empty audio payload".into()));
    }
    if frames > MAX_SAMPLES {
        return Err(Error::Wav("audio payload exceeds safety limit".into()));
    }

    let mut samples = Vec::with_capacity(frames);
    for i in 0..frames {
        let base = i * frame_bytes;
        let left = i16::from_le_bytes([pcm[base], pcm[base + 1]]) as f32 / 32768.0;
        let mixed = if channels == 2 {
            let right = i16::from_le_bytes([pcm[base + 2], pcm[base + 3]]) as f32 / 32768.0;
            0.5 * (left + right)
        } else {
            left
        };
        samples.push(mixed);
    }

    Ok(WavAudio {
        sample_rate,
        samples,
    })
}

pub fn write_wav_bytes(audio: &WavAudio) -> Result<Vec<u8>> {
    if !(8_000..=192_000).contains(&audio.sample_rate) {
        return Err(Error::Wav("sample rate out of range".into()));
    }
    if audio.samples.is_empty() {
        return Err(Error::Wav("cannot write empty audio".into()));
    }
    if audio.samples.len() > MAX_SAMPLES {
        return Err(Error::Wav("audio payload exceeds safety limit".into()));
    }

    let data_bytes = audio.samples.len() * 2;
    let riff_size = 36 + data_bytes;
    let mut out = Vec::with_capacity(44 + data_bytes);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(riff_size as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&audio.sample_rate.to_le_bytes());
    let byte_rate = audio.sample_rate * 2;
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_bytes as u32).to_le_bytes());
    for sample in &audio.samples {
        let clipped = sample.clamp(-1.0, 1.0);
        let pcm = (clipped * 32767.0).round() as i16;
        out.extend_from_slice(&pcm.to_le_bytes());
    }
    Ok(out)
}

fn copy4(slice: &[u8]) -> Result<[u8; 4]> {
    if slice.len() < 4 {
        return Err(Error::Wav("truncated integer field".into()));
    }
    Ok([slice[0], slice[1], slice[2], slice[3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_roundtrip_preserves_samples() {
        let audio = WavAudio {
            sample_rate: 22_050,
            samples: (0..256)
                .map(|i| ((i as f32) / 128.0 - 1.0).clamp(-1.0, 1.0))
                .collect(),
        };
        let bytes = write_wav_bytes(&audio).expect("write");
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        let decoded = read_wav_bytes(&bytes).expect("read");
        assert_eq!(decoded.sample_rate, 22_050);
        assert_eq!(decoded.samples.len(), audio.samples.len());
        for (a, b) in audio.samples.iter().zip(decoded.samples.iter()) {
            assert!((a - b).abs() < 2.0 / 32767.0);
        }
    }

    #[test]
    fn rejects_truncated_and_empty() {
        assert!(read_wav_bytes(&[]).is_err());
        assert!(read_wav_bytes(&[0u8; 8]).is_err());
        assert!(read_wav_bytes(b"RIFF").is_err());
        let mut bad = b"RIFF\x24\x00\x00\x00WAVEfmt ".to_vec();
        bad.extend_from_slice(&[0u8; 4]);
        assert!(read_wav_bytes(&bad).is_err());
    }
}
