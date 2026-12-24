# SSTV protocol notes

The native `sstv-crt` window and the streaming receiver use the same VIS, sync, and FM mapping documented below. Live microphone capture feeds the streaming demodulator in small audio chunks; `Force Sync` starts line decode if the VIS header was missed.

This laboratory implements three analog Slow-Scan Television modes that real SSTV receivers can decode. Video is frequency-modulated audio. Black is 1500 Hz, white is 2300 Hz, and horizontal sync is 1200 Hz.

## VIS header

Every transmission begins with the Robot Research calibration header:

| Duration | Frequency | Meaning |
| --- | --- | --- |
| 300 ms | 1900 Hz | leader |
| 10 ms | 1200 Hz | break |
| 300 ms | 1900 Hz | leader |
| 30 ms | 1200 Hz | VIS start bit |
| 7 x 30 ms | 1100 Hz = 1, 1300 Hz = 0 | VIS code, LSB first |
| 30 ms | 1100 / 1300 Hz | even parity |
| 30 ms | 1200 Hz | VIS stop bit |

VIS codes used here:

| Mode | VIS | Raster | Color |
| --- | --- | --- | --- |
| Martin M1 | 44 | 320 x 256 | GBR sequential RGB |
| Robot 36 | 8 | 320 x 240 | Y, then alternating R-Y / B-Y |
| Robot 8 B&W | 2 | 160 x 120 | luminance |

## Scanline timing

Martin M1 line time is 446.446 ms:

1. 4.862 ms sync at 1200 Hz
2. 0.572 ms porch at 1500 Hz
3. 146.432 ms green
4. 0.572 ms separator at 1500 Hz
5. 146.432 ms blue
6. 0.572 ms separator at 1500 Hz
7. 146.432 ms red
8. 0.572 ms separator at 1500 Hz

Robot 36 line time is 150.0 ms:

1. 9.0 ms sync at 1200 Hz
2. 3.0 ms porch at 1500 Hz
3. 88.0 ms Y
4. 4.5 ms separator: 1500 Hz on even lines (R-Y), 2300 Hz on odd lines (B-Y)
5. 1.5 ms porch at 1900 Hz
6. 44.0 ms chrominance

Robot 8 B&W line time is 67.0 ms:

1. 7.0 ms sync at 1200 Hz
2. 60.0 ms luminance

Pixel intensity `0..=255` maps linearly onto `1500..=2300 Hz`.

## Encoder

The encoder is a continuous-phase oscillator:

```
phase[n+1] = phase[n] + 2*pi*f[n]/fs
sample[n]  = 0.85 * sin(phase[n])
```

Default sample rate is 44100 Hz. Tests may use 22050 Hz.

## Demodulator

1. Band-pass the audio from about 950 Hz to 2550 Hz.
2. Quadrature-mix against a 1900 Hz local oscillator.
3. Low-pass the I and Q arms with a cascaded one-pole filter.
4. Instantaneous frequency is `1900 + (fs/2*pi) * dphi/dt`.
5. Lock the VIS header, then track 1200 Hz line sync.
6. Sample each pixel window and invert the 1500-2300 Hz map.
7. Optional receive slant compensation scales every timing constant by `-3% .. +3%`.

Robot 36 rebuilds RGB from Y plus the most recent R-Y and B-Y pair.

## RF channel

Optional impairments:

- additive noise set by `--snr-db`
- Rayleigh fading dips
- impulse static bursts
- clock drift in ppm, which produces the classic diagonal SSTV slant
