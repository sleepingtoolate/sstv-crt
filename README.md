# sstv-crt

Standalone Slow-Scan Television transceiver: a spec-compliant encoder, continuous-phase FM demodulator, and CRT phosphor scanline receiver.

The signal is real SSTV audio. A picture is converted to tones, a VIS header names the mode, 1200 Hz pulses mark each line, and pixel brightness rides between 1500 Hz and 2300 Hz. The receiver locks that header, tracks sync, and paints the recovered raster one line at a time.

![Martin M1 live decode of the orbital test card](docs/live-decode.gif)

![Robot 36 decode under RF noise and clock drift](docs/rf-interference.gif)

![Martin M1, Robot 36, and Robot 8 B&W progressive comparison](docs/modes-compare.gif)

## Modes

| Mode | VIS | Raster | Notes |
| --- | --- | --- | --- |
| Martin M1 | 44 | 320 x 256 RGB | G-B-R sequential color, about 114 s |
| Robot 36 | 8 | 320 x 240 YCbCr | Y plus alternating R-Y / B-Y, about 36 s |
| Robot 8 B&W | 2 | 160 x 120 | Fast monochrome phosphor scan, about 8 s |

Timing tables, VIS bit order, and the demodulator pipeline are in [docs/PROTOCOL.md](docs/PROTOCOL.md).

## Desktop utility

Download a release binary for Windows, macOS, or Linux from the GitHub Releases page of `sleepingtoolate/sstv-crt`, or build from source:

```sh
cargo build --release
```

Running `sstv-crt` with no arguments opens the native transceiver window. Drop a PNG or WAV onto the CRT, press TX to send a card, or RX Mic to decode acoustic SSTV from a speaker or radio. Phosphor modes affect only the recessed CRT: Color CRT, P31 Green Phosphor, P3 Amber, B&W Paper.

Install from source:

```sh
sh scripts/install.sh
```

The install script clones `sleepingtoolate/sstv-crt`. Override the remote with `SSTV_CRT_REPO` if needed.

## CLI

Encode a card or PNG to a mono 16-bit WAV:

```sh
sstv-crt encode --card orbital-card --out orbital-m1.wav --mode martin-m1
sstv-crt encode photo.png --out photo-r36.wav --mode robot-36 --snr-db 18 --slant-ppm 800
```

Decode, inspect, export a single-file browser demo, or render the showcase GIFs:

```sh
sstv-crt decode orbital-m1.wav --out recovered.png --mode auto
sstv-crt inspect orbital-m1.wav
sstv-crt export-web --out sstv-crt-lab.html
sstv-crt demo-gif --out-dir docs
```

`--slant` on decode is receive compensation in percent, limited to `-3.0 .. +3.0`.

## Test cards

All four cards are generated in process. No external image assets are required.

- `orbital-card` — SMPTE-style bars, reticle, `ISS-TEST / 145.800 MHz`
- `lab-blueprint` — isometric calibration cube on a technical grid
- `lunar-recon` — shaded crater field with elevation ticks
- `horizon-grid` — retro sun, perspective grid, color ramps

## License

MIT. See [LICENSE](LICENSE).
