use crate::error::{Error, Result};
use crate::gif_demo;
use crate::image::{read_png_path, render_card, write_png_path, TestCard};
use crate::inspect::{format_report, inspect_audio};
use crate::server::{self, ServerConfig};
use crate::sstv::channel::{apply_channel, ChannelConfig};
use crate::sstv::decode::{decode_audio, DecodeConfig};
use crate::sstv::encode::{encode_image, EncodeConfig};
use crate::sstv::spec::{SstvMode, DEFAULT_SAMPLE_RATE};
use crate::wav::{read_wav_path, write_wav_path};
use crate::web;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "sstv-crt",
    about = "SSTV encoder, FM demodulator, and CRT phosphor scanline receiver",
    version
)]
pub struct Cli {
    #[arg(long, default_value_t = 18742)]
    pub port: u16,
    #[arg(long)]
    pub open: bool,
    #[arg(long, default_value = "martin-m1")]
    pub mode: String,
    #[arg(long, default_value = "orbital-card")]
    pub card: String,
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    Encode {
        input: Option<PathBuf>,
        #[arg(long)]
        card: Option<String>,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value = "martin-m1")]
        mode: String,
        #[arg(long)]
        snr_db: Option<f32>,
        #[arg(long, default_value_t = 0.0)]
        slant_ppm: f32,
        #[arg(long, default_value_t = DEFAULT_SAMPLE_RATE)]
        sample_rate: u32,
        #[arg(long, default_value_t = 0.0)]
        fading: f32,
        #[arg(long, default_value_t = 0.0)]
        impulse: f32,
    },
    Decode {
        input: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value = "auto")]
        mode: String,
        #[arg(long, default_value_t = 0.0)]
        slant: f32,
    },
    Inspect {
        input: PathBuf,
    },
    ExportWeb {
        #[arg(long)]
        out: PathBuf,
    },
    DemoGif {
        #[arg(long, default_value = "docs")]
        out_dir: PathBuf,
    },
}

pub fn run() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        None => {
            let mode = SstvMode::parse(&cli.mode)?;
            let card = TestCard::parse(&cli.card)?;
            server::serve(ServerConfig {
                port: cli.port,
                open: cli.open,
                mode,
                card,
            })
        }
        Some(Command::Encode {
            input,
            card,
            out,
            mode,
            snr_db,
            slant_ppm,
            sample_rate,
            fading,
            impulse,
        }) => {
            let image = load_source(input, card)?;
            let mode = SstvMode::parse(&mode)?;
            let mut audio = encode_image(&image, &EncodeConfig { mode, sample_rate })?;
            let channel = ChannelConfig {
                snr_db,
                fading,
                impulse,
                slant_ppm,
                seed: 0x5353_5456,
            };
            if !channel.is_identity() {
                audio = apply_channel(&audio, &channel)?;
            }
            write_wav_path(&out, &audio)?;
            println!(
                "encoded {}  {}  {:.2}s  {} samples  -> {}",
                mode.display_name(),
                sample_rate,
                audio.duration_secs(),
                audio.samples.len(),
                out.display()
            );
            Ok(())
        }
        Some(Command::Decode {
            input,
            out,
            mode,
            slant,
        }) => {
            let audio = read_wav_path(&input)?;
            let result = decode_audio(
                &audio,
                &DecodeConfig {
                    mode: SstvMode::parse_decode(&mode)?,
                    slant_percent: slant,
                },
            )?;
            write_png_path(&out, &result.image)?;
            println!(
                "decoded {}  VIS {}  {}x{}  lock={}  -> {}",
                result.mode.display_name(),
                result.vis_code,
                result.image.width,
                result.image.height,
                result.vis_locked,
                out.display()
            );
            Ok(())
        }
        Some(Command::Inspect { input }) => {
            let audio = read_wav_path(&input)?;
            let report = inspect_audio(&audio)?;
            print!("{}", format_report(&report));
            Ok(())
        }
        Some(Command::ExportWeb { out }) => {
            web::export_standalone(&out)?;
            println!("wrote standalone lab  {}", out.display());
            Ok(())
        }
        Some(Command::DemoGif { out_dir }) => gif_demo::render_all(&out_dir),
    }
}

fn load_source(input: Option<PathBuf>, card: Option<String>) -> Result<crate::image::RgbImage> {
    match (input, card) {
        (Some(path), None) => read_png_path(&path),
        (None, Some(name)) => {
            let card = TestCard::parse(&name)?;
            render_card(card, 320, 256)
        }
        (Some(_), Some(_)) => Err(Error::msg("pass either INPUT.png or --card, not both")),
        (None, None) => Err(Error::msg("encode needs INPUT.png or --card <name>")),
    }
}
