use std::f64::consts::PI;

pub const WATERFALL_BINS: usize = 64;
pub const WATERFALL_FMIN: f64 = 1000.0;
pub const WATERFALL_FMAX: f64 = 2500.0;

pub fn fft_radix2(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    if n != im.len() || n == 0 || n & (n - 1) != 0 {
        return;
    }
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2usize;
    while len <= n {
        let ang = -2.0 * PI / len as f64;
        let wlen_re = ang.cos();
        let wlen_im = ang.sin();
        let mut i = 0usize;
        while i < n {
            let mut w_re = 1.0;
            let mut w_im = 0.0;
            for k in 0..len / 2 {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let v_re = re[i + k + len / 2] * w_re - im[i + k + len / 2] * w_im;
                let v_im = re[i + k + len / 2] * w_im + im[i + k + len / 2] * w_re;
                re[i + k] = u_re + v_re;
                im[i + k] = u_im + v_im;
                re[i + k + len / 2] = u_re - v_re;
                im[i + k + len / 2] = u_im - v_im;
                let next_re = w_re * wlen_re - w_im * wlen_im;
                w_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_re;
            }
            i += len;
        }
        len <<= 1;
    }
}

pub fn goertzel_power(samples: &[f32], sample_rate: u32, freq: f64) -> f64 {
    if samples.is_empty() || sample_rate == 0 {
        return 0.0;
    }
    let n = samples.len() as f64;
    let k = (0.5 + n * freq / sample_rate as f64).floor();
    let w = 2.0 * PI * k / n;
    let coeff = 2.0 * w.cos();
    let mut s1 = 0.0;
    let mut s2 = 0.0;
    for sample in samples {
        let s0 = *sample as f64 + coeff * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    let real = s1 - s2 * w.cos();
    let imag = s2 * w.sin();
    real * real + imag * imag
}

pub fn waterfall_column(samples: &[f32], sample_rate: u32) -> [f32; WATERFALL_BINS] {
    let mut bins = [0.0f32; WATERFALL_BINS];
    if samples.is_empty() {
        return bins;
    }
    let nfft = 512usize;
    let mut re = vec![0.0f64; nfft];
    let mut im = vec![0.0f64; nfft];
    let take = samples.len().min(nfft);
    let start = samples.len() - take;
    for i in 0..take {
        let hann = 0.5 - 0.5 * (2.0 * PI * i as f64 / (take.max(2) - 1) as f64).cos();
        re[i] = samples[start + i] as f64 * hann;
    }
    fft_radix2(&mut re, &mut im);
    let df = sample_rate as f64 / nfft as f64;
    let mut peak = 1e-9f64;
    for (i, bin) in bins.iter_mut().enumerate() {
        let f0 =
            WATERFALL_FMIN + (WATERFALL_FMAX - WATERFALL_FMIN) * i as f64 / WATERFALL_BINS as f64;
        let f1 = WATERFALL_FMIN
            + (WATERFALL_FMAX - WATERFALL_FMIN) * (i + 1) as f64 / WATERFALL_BINS as f64;
        let k0 = (f0 / df).floor() as usize;
        let k1 = ((f1 / df).ceil() as usize).min(nfft / 2);
        let mut mag = 0.0;
        for k in k0..k1.max(k0 + 1) {
            if k < nfft {
                mag += (re[k] * re[k] + im[k] * im[k]).sqrt();
            }
        }
        *bin = mag as f32;
        if mag > peak {
            peak = mag;
        }
    }
    for bin in &mut bins {
        *bin = (*bin as f64 / peak) as f32;
    }
    bins
}

pub fn estimate_snr_db(samples: &[f32], sample_rate: u32) -> f32 {
    if samples.len() < 256 {
        return 0.0;
    }
    let window = samples.len().min(sample_rate as usize / 2).max(256);
    let slice = &samples[..window];
    let p_signal = goertzel_power(slice, sample_rate, 1900.0)
        + goertzel_power(slice, sample_rate, 1500.0)
        + goertzel_power(slice, sample_rate, 1200.0);
    let p_noise =
        goertzel_power(slice, sample_rate, 800.0) + goertzel_power(slice, sample_rate, 2800.0);
    let ratio = (p_signal / 3.0) / (p_noise / 2.0).max(1e-12);
    (10.0 * ratio.log10()) as f32
}

pub fn sync_quality(freq: &[f64], sample_rate: u32) -> f32 {
    if freq.is_empty() || sample_rate == 0 {
        return 0.0;
    }
    let mut hits = 0usize;
    let mut total = 0usize;
    let step = (sample_rate as usize / 200).max(1);
    for chunk in freq.chunks(step) {
        let mean = chunk.iter().copied().sum::<f64>() / chunk.len() as f64;
        total += 1;
        if (mean - 1200.0).abs() < 40.0 {
            hits += 1;
        }
    }
    if total == 0 {
        0.0
    } else {
        hits as f32 / total as f32
    }
}
