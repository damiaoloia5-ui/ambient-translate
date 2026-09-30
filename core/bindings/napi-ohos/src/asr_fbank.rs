// Streaming 80-dim fbank — Rust port of KaldiFbank.kt (validated
// protocol: reflection-padded frames, DC removal, 0.97 preemphasis,
// povey window, 512-point radix-2 FFT, slaney-mel filterbank with
// Hz-linear ramps and no norm, natural log).

const ZF_FRAME_SHIFT: usize = 160;
const ZF_FRAME_LENGTH: usize = 400;
const ZF_FFT_SIZE: usize = 512;
const ZF_PREEMPH: f32 = 0.97;
const ZF_BINS: usize = 80;

pub struct KaldiFbank {
    pcm: Vec<f32>,
    window: Vec<f32>,
    bank: Vec<Vec<f64>>,
    fft_bins: usize,
}

fn slaney_mel(f: f64) -> f64 {
    if f < 1000.0 {
        f * 3.0 / 200.0
    } else {
        15.0 + (27.0 / (6.4f64).ln()) * (f / 1000.0).ln()
    }
}

fn inv_slaney_mel(m: f64) -> f64 {
    if m < 15.0 {
        m * 200.0 / 3.0
    } else {
        1000.0 * (((6.4f64).ln() / 27.0) * (m - 15.0)).exp()
    }
}

impl KaldiFbank {
    pub fn new() -> Self {
        let n = ZF_FRAME_LENGTH;
        let a = 2.0 * std::f64::consts::PI / (n - 1) as f64;
        let window: Vec<f32> = (0..n)
            .map(|i| {
                let b = 0.5 - 0.5 * (a * i as f64).cos();
                b.powf(0.85) as f32
            })
            .collect();
        let sr = 16000.0f64;
        let (low, high) = (20.0, sr / 2.0 - 400.0);
        let num_fft_bins = ZF_FFT_SIZE / 2 + 1;
        let m_low = slaney_mel(low);
        let m_high = slaney_mel(high);
        let delta = (m_high - m_low) / (ZF_BINS + 1) as f64;
        let bin_width = sr / ZF_FFT_SIZE as f64;
        let mut bank = vec![vec![0.0f64; num_fft_bins]; ZF_BINS];
        for b in 0..ZF_BINS {
            let left = inv_slaney_mel(m_low + b as f64 * delta);
            let center = inv_slaney_mel(m_low + (b + 1) as f64 * delta);
            let right = inv_slaney_mel(m_low + (b + 2) as f64 * delta);
            for k in 0..num_fft_bins {
                let hz = bin_width * k as f64;
                if hz > left && hz < right {
                    bank[b][k] = if hz <= center {
                        (hz - left) / (center - left)
                    } else {
                        (right - hz) / (right - center)
                    };
                }
            }
        }
        KaldiFbank { pcm: Vec::new(), window, bank, fft_bins: num_fft_bins }
    }

    pub fn reset(&mut self) {
        self.pcm.clear();
    }

    pub fn accept_pcm16(&mut self, s: &[i16]) {
        for v in s {
            self.pcm.push(*v as f32 / 32768.0);
        }
    }

    pub fn num_frames_ready(&self) -> usize {
        (self.pcm.len() + ZF_FRAME_SHIFT / 2) / ZF_FRAME_SHIFT
    }

    pub fn frame(&self, t: usize) -> Vec<f32> {
        let start = t * ZF_FRAME_SHIFT + ZF_FRAME_SHIFT / 2 - ZF_FRAME_LENGTH / 2;
        let mut x = vec![0f32; ZF_FRAME_LENGTH];
        let n = self.pcm.len() as isize;
        for i in 0..ZF_FRAME_LENGTH {
            let mut idx = start as isize + i as isize;
            while idx < 0 || idx >= n {
                idx = if idx < 0 { -idx - 1 } else { 2 * n - 1 - idx };
            }
            x[i] = self.pcm[idx as usize];
        }
        let mean = x.iter().sum::<f32>() / ZF_FRAME_LENGTH as f32;
        for v in x.iter_mut() {
            *v -= mean;
        }
        for i in (1..ZF_FRAME_LENGTH).rev() {
            x[i] -= ZF_PREEMPH * x[i - 1];
        }
        x[0] -= ZF_PREEMPH * x[0];
        for i in 0..ZF_FRAME_LENGTH {
            x[i] *= self.window[i];
        }
        let mut re = vec![0f32; ZF_FFT_SIZE];
        let mut im = vec![0f32; ZF_FFT_SIZE];
        re[..ZF_FRAME_LENGTH].copy_from_slice(&x);
        fft(&mut re, &mut im);
        let mut out = vec![0f32; ZF_BINS];
        for b in 0..ZF_BINS {
            let mut e = 0.0f64;
            for k in 0..self.fft_bins {
                e += self.bank[b][k] * (re[k] as f64 * re[k] as f64 + im[k] as f64 * im[k] as f64);
            }
            out[b] = e.max(1e-10).ln() as f32;
        }
        out
    }
}

fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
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
        let ang = -2.0 * std::f64::consts::PI / len as f64;
        let wr = ang.cos() as f32;
        let wi = ang.sin() as f32;
        let mut i = 0usize;
        while i < n {
            let mut cur_r = 1f32;
            let mut cur_i = 0f32;
            for k in 0..len / 2 {
                let (ur, ui) = (re[i + k], im[i + k]);
                let (xr, xi) = (re[i + k + len / 2], im[i + k + len / 2]);
                let vr = xr * cur_r - xi * cur_i;
                let vi = xr * cur_i + xi * cur_r;
                re[i + k] = ur + vr;
                im[i + k] = ui + vi;
                re[i + k + len / 2] = ur - vr;
                im[i + k + len / 2] = ui - vi;
                let nr = cur_r * wr - cur_i * wi;
                cur_i = cur_r * wi + cur_i * wr;
                cur_r = nr;
            }
            i += len;
        }
        len <<= 1;
    }
}
