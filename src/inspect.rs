use crate::error::Result;
use crate::sstv::decode::{decode_audio, demodulate, DecodeConfig};
use crate::sstv::spec::SstvMode;
use crate::sstv::spectrum::{estimate_snr_db, sync_quality};
use crate::wav::WavAudio;

#[derive(Debug, Clone)]
pub struct InspectReport {
    pub sample_rate: u32,
    pub duration_secs: f64,
    pub samples: usize,
    pub vis_locked: bool,
    pub vis_code: Option<u8>,
    pub mode: Option<SstvMode>,
    pub snr_db: f32,
    pub sync_quality: f32,
}

pub fn inspect_audio(audio: &WavAudio) -> Result<InspectReport> {
    let freq = demodulate(&audio.samples, audio.sample_rate)?;
    let decoded = decode_audio(
        audio,
        &DecodeConfig {
            mode: None,
            slant_percent: 0.0,
        },
    );
    let (vis_locked, vis_code, mode) = match decoded {
        Ok(result) => (result.vis_locked, Some(result.vis_code), Some(result.mode)),
        Err(_) => (false, None, None),
    };
    Ok(InspectReport {
        sample_rate: audio.sample_rate,
        duration_secs: audio.duration_secs(),
        samples: audio.samples.len(),
        vis_locked,
        vis_code,
        mode,
        snr_db: estimate_snr_db(&audio.samples, audio.sample_rate),
        sync_quality: sync_quality(&freq, audio.sample_rate),
    })
}

pub fn format_report(report: &InspectReport) -> String {
    let mode = report
        .mode
        .map(|m| m.display_name().to_string())
        .unwrap_or_else(|| "unknown".into());
    let vis = report
        .vis_code
        .map(|c| c.to_string())
        .unwrap_or_else(|| "--".into());
    format!(
        "SSTV-CRT INSPECT\n\
         sample rate     {} Hz\n\
         duration        {:.3} s\n\
         samples         {}\n\
         VIS lock        {}\n\
         VIS code        {}\n\
         mode            {}\n\
         carrier SNR     {:.1} dB\n\
         sync quality    {:.3}\n",
        report.sample_rate,
        report.duration_secs,
        report.samples,
        if report.vis_locked { "LOCKED" } else { "OPEN" },
        vis,
        mode,
        report.snr_db,
        report.sync_quality
    )
}
