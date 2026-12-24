use crate::error::{Error, Result};

pub const DEFAULT_SAMPLE_RATE: u32 = 44_100;
pub const FREQ_SYNC: f64 = 1200.0;
pub const FREQ_BLACK: f64 = 1500.0;
pub const FREQ_WHITE: f64 = 2300.0;
pub const FREQ_VIS_ONE: f64 = 1100.0;
pub const FREQ_VIS_ZERO: f64 = 1300.0;
pub const FREQ_LEADER: f64 = 1900.0;
pub const FREQ_PORCH_CHROMA: f64 = 1900.0;
pub const FREQ_SEP_BY: f64 = 2300.0;

pub const LEADER_MS: f64 = 300.0;
pub const BREAK_MS: f64 = 10.0;
pub const VIS_BIT_MS: f64 = 30.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SstvMode {
    MartinM1,
    Robot36,
    Robot8Bw,
}

impl SstvMode {
    pub fn parse(name: &str) -> Result<Self> {
        match name {
            "martin-m1" | "m1" | "martin" => Ok(Self::MartinM1),
            "robot-36" | "r36" | "robot36" => Ok(Self::Robot36),
            "robot-8" | "robot-8-bw" | "r8" | "robot8" => Ok(Self::Robot8Bw),
            other => Err(Error::msg(format!("unknown SSTV mode '{other}'"))),
        }
    }

    pub fn parse_decode(name: &str) -> Result<Option<Self>> {
        if name == "auto" {
            Ok(None)
        } else {
            Ok(Some(Self::parse(name)?))
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::MartinM1 => "martin-m1",
            Self::Robot36 => "robot-36",
            Self::Robot8Bw => "robot-8",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::MartinM1 => "Martin M1",
            Self::Robot36 => "Robot 36",
            Self::Robot8Bw => "Robot 8 B&W",
        }
    }

    pub fn vis_code(self) -> u8 {
        match self {
            Self::MartinM1 => 44,
            Self::Robot36 => 8,
            Self::Robot8Bw => 2,
        }
    }

    pub fn from_vis(code: u8) -> Option<Self> {
        match code {
            44 => Some(Self::MartinM1),
            8 => Some(Self::Robot36),
            2 => Some(Self::Robot8Bw),
            _ => None,
        }
    }

    pub fn width(self) -> u32 {
        match self {
            Self::MartinM1 | Self::Robot36 => 320,
            Self::Robot8Bw => 160,
        }
    }

    pub fn height(self) -> u32 {
        match self {
            Self::MartinM1 => 256,
            Self::Robot36 => 240,
            Self::Robot8Bw => 120,
        }
    }

    pub fn spec(self) -> ModeSpec {
        match self {
            Self::MartinM1 => ModeSpec {
                mode: self,
                vis: 44,
                width: 320,
                height: 256,
                sync_ms: 4.862,
                porch_ms: 0.572,
                septr_ms: 0.572,
                scan_ms: 146.432,
                chroma_ms: 0.0,
                chroma_porch_ms: 0.0,
                line_ms: 446.446,
            },
            Self::Robot36 => ModeSpec {
                mode: self,
                vis: 8,
                width: 320,
                height: 240,
                sync_ms: 9.0,
                porch_ms: 3.0,
                septr_ms: 4.5,
                scan_ms: 88.0,
                chroma_ms: 44.0,
                chroma_porch_ms: 1.5,
                line_ms: 150.0,
            },
            Self::Robot8Bw => ModeSpec {
                mode: self,
                vis: 2,
                width: 160,
                height: 120,
                sync_ms: 7.0,
                porch_ms: 0.0,
                septr_ms: 0.0,
                scan_ms: 60.0,
                chroma_ms: 0.0,
                chroma_porch_ms: 0.0,
                line_ms: 67.0,
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ModeSpec {
    pub mode: SstvMode,
    pub vis: u8,
    pub width: u32,
    pub height: u32,
    pub sync_ms: f64,
    pub porch_ms: f64,
    pub septr_ms: f64,
    pub scan_ms: f64,
    pub chroma_ms: f64,
    pub chroma_porch_ms: f64,
    pub line_ms: f64,
}

pub fn pixel_to_freq(value: u8) -> f64 {
    FREQ_BLACK + (value as f64) * (FREQ_WHITE - FREQ_BLACK) / 255.0
}

pub fn freq_to_pixel(freq: f64) -> u8 {
    let t = ((freq - FREQ_BLACK) / (FREQ_WHITE - FREQ_BLACK)).clamp(0.0, 1.0);
    (t * 255.0).round() as u8
}

pub fn vis_bits(code: u8) -> [bool; 8] {
    let mut bits = [false; 8];
    let mut ones = 0u8;
    for (i, bit) in bits.iter_mut().enumerate().take(7) {
        let set = ((code >> i) & 1) == 1;
        *bit = set;
        if set {
            ones += 1;
        }
    }
    bits[7] = ones % 2 == 1;
    bits
}

pub fn ms_to_samples(ms: f64, sample_rate: u32) -> usize {
    ((ms * 0.001) * sample_rate as f64).round().max(0.0) as usize
}

pub fn header_duration_ms() -> f64 {
    LEADER_MS + BREAK_MS + LEADER_MS + VIS_BIT_MS * 10.0
}
