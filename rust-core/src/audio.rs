//! System-audio capture (Windows WASAPI loopback) and lightweight spectrum
//! analysis used by the PC-side rhythm lighting engine.
//!
//! Loopback capture records whatever is playing through the default output
//! device, so no microphone is needed. Analysis runs on a dedicated thread and
//! publishes the latest audio frame to the UI/engine thread.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

pub const BANDS: usize = 32;
pub const WAVE: usize = 32;

#[derive(Clone, Copy)]
pub struct AudioFrame {
    /// Normalised band energies (0..=1).
    pub low: f32,
    pub mid: f32,
    pub high: f32,
    pub energy: f32,
    /// Decaying beat envelope (0..=1).
    pub beat: f32,
    /// Log-spaced spectrum bins for equaliser / wave modes.
    pub bands: [f32; BANDS],
    /// Downsampled oscilloscope waveform (-1..=1).
    pub wave: [f32; WAVE],
}

impl Default for AudioFrame {
    fn default() -> Self {
        AudioFrame {
            low: 0.0,
            mid: 0.0,
            high: 0.0,
            energy: 0.0,
            beat: 0.0,
            bands: [0.0; BANDS],
            wave: [0.0; WAVE],
        }
    }
}

#[derive(Clone)]
pub enum CaptureStatus {
    Stopped,
    Starting,
    Capturing,
    Error(String),
}

impl CaptureStatus {
    pub fn label(&self) -> String {
        match self {
            CaptureStatus::Stopped => "未采集".into(),
            CaptureStatus::Starting => "正在启动".into(),
            CaptureStatus::Capturing => "采集中".into(),
            CaptureStatus::Error(e) => format!("采集失败：{}", e),
        }
    }
    pub fn is_error(&self) -> Option<String> {
        match self {
            CaptureStatus::Error(e) => Some(e.clone()),
            _ => None,
        }
    }
}

pub struct AudioEngine {
    shared: Arc<Mutex<AudioFrame>>,
    status: Arc<Mutex<CaptureStatus>>,
    stop: Arc<AtomicBool>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl AudioEngine {
    pub fn new() -> AudioEngine {
        AudioEngine {
            shared: Arc::new(Mutex::new(AudioFrame::default())),
            status: Arc::new(Mutex::new(CaptureStatus::Stopped)),
            stop: Arc::new(AtomicBool::new(false)),
            join: None,
        }
    }

    pub fn snapshot(&self) -> AudioFrame {
        *self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn status(&self) -> CaptureStatus {
        self.status.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn start(&mut self) -> Result<(), String> {
        self.stop();
        *self.shared.lock().unwrap_or_else(|e| e.into_inner()) = AudioFrame::default();
        *self.status.lock().unwrap_or_else(|e| e.into_inner()) = CaptureStatus::Starting;
        self.stop.store(false, Ordering::SeqCst);
        let shared = self.shared.clone();
        let status = self.status.clone();
        let stop = self.stop.clone();
        let (init_tx, init_rx) = mpsc::channel::<Result<(), String>>();
        let handle = std::thread::spawn(move || {
            let res = capture_thread(shared.clone(), status.clone(), stop.clone(), init_tx);
            if let Err(e) = res {
                *status.lock().unwrap_or_else(|e| e.into_inner()) = CaptureStatus::Error(e);
            } else {
                *status.lock().unwrap_or_else(|e| e.into_inner()) = CaptureStatus::Stopped;
            }
            *shared.lock().unwrap_or_else(|e| e.into_inner()) = AudioFrame::default();
        });
        match init_rx.recv_timeout(Duration::from_millis(2500)) {
            Ok(Ok(())) => {
                self.join = Some(handle);
                Ok(())
            }
            Ok(Err(e)) => {
                let _ = handle.join();
                Err(e)
            }
            Err(_) => {
                self.stop.store(true, Ordering::SeqCst);
                Err("音频采集启动超时".into())
            }
        }
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.stop();
    }
}

// ------------------------------------------------------------------ demo source

/// Synthetic beat used only in `--demo` mode (no audio device needed) so the
/// rhythm modes remain inspectable in screenshots and on machines without audio.
pub fn demo_audio(t: f32) -> AudioFrame {
    let period = 0.46f32; // ~130 BPM
    let p = (t / period).fract();
    let kick = (-p * 6.0).exp();
    let snare_p = ((t / period) * 2.0 + 0.5).fract();
    let snare = (-snare_p * 9.0).exp();
    let hat_p = ((t / period) * 4.0).fract();
    let hat = (-hat_p * 18.0).exp();
    let sweep = 0.5 + 0.5 * (t * 0.9).sin();
    let bass = 0.30 + 0.16 * (t * 2.4).sin();
    let low = (kick * 0.82 + bass).clamp(0.0, 1.0);
    let mid = (snare * 0.78 + 0.22 * sweep).clamp(0.0, 1.0);
    let high = (hat * 0.9).clamp(0.0, 1.0);
    let energy = (low * 0.58 + mid * 0.27 + high * 0.15).clamp(0.0, 1.0);
    let mut bands = [0.0f32; BANDS];
    for (i, b) in bands.iter_mut().enumerate() {
        let x = i as f32 / (BANDS - 1) as f32;
        let low_w = (1.0 - x * 2.6).max(0.0);
        let mid_w = (1.0 - ((x - 0.42) * 2.8).abs()).max(0.0);
        let high_w = ((x - 0.62) * 2.4).clamp(0.0, 1.0);
        let wobble = 0.72 + 0.28 * (t * 5.0 + i as f32 * 0.55).sin();
        *b = ((low * low_w * 0.95 + mid * mid_w * 0.75 + high * high_w * 0.85) * wobble).clamp(0.0, 1.0);
    }
    let mut wave = [0.0f32; WAVE];
    for (i, w) in wave.iter_mut().enumerate() {
        let x = i as f32 / (WAVE - 1) as f32;
        let base = (x * std::f32::consts::TAU * 2.0 + t * 4.6).sin();
        let env = 0.22 + 0.78 * mid;
        *w = (base * env * 0.85 + (x * std::f32::consts::TAU * 5.0 - t * 7.0).sin() * high * 0.22).clamp(-1.0, 1.0);
    }
    AudioFrame { low, mid, high, energy, beat: kick, bands, wave }
}

// ------------------------------------------------------------------ Windows WASAPI

#[cfg(windows)]
fn capture_thread(
    shared: Arc<Mutex<AudioFrame>>,
    status: Arc<Mutex<CaptureStatus>>,
    stop: Arc<AtomicBool>,
    init_tx: mpsc::Sender<Result<(), String>>,
) -> Result<(), String> {
    use windows::core::GUID;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
        MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
        WAVEFORMATEXTENSIBLE,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED,
    };

    struct ComGuard;
    impl Drop for ComGuard {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }

    let init_res: Result<(), String> = (|| {
        unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            if hr.is_err() {
                return Err(format!("初始化 COM 失败：{}", hr));
            }
            let _guard = ComGuard;
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("找不到音频设备枚举器：{}", e))?;
            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .map_err(|e| format!("没有可用的声音输出设备：{}", e))?;
            let client: IAudioClient = device
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| format!("无法打开输出设备：{}", e))?;
            let fmt_ptr = client
                .GetMixFormat()
                .map_err(|e| format!("无法读取混音格式：{}", e))?;
            if fmt_ptr.is_null() {
                return Err("混音格式为空".into());
            }
            let wf = *fmt_ptr;
            let channels = wf.nChannels.max(1) as usize;
            let rate = wf.nSamplesPerSec.max(8000);
            let bits = wf.wBitsPerSample as usize;
            let block = (wf.nBlockAlign as usize).max(1);
            let mut is_float = wf.wFormatTag == 3;
            if wf.wFormatTag == 0xFFFE {
                let ext = std::ptr::read_unaligned(fmt_ptr as *const WAVEFORMATEXTENSIBLE);
                let sub = ext.SubFormat;
                let float_guid = GUID::from_u128(0x0000_0003_0000_0010_8000_00aa00389b71);
                is_float = sub == float_guid;
            }
            let init = client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                2_000_000, // 200 ms shared buffer
                0,
                fmt_ptr,
                None,
            );
            CoTaskMemFree(Some(fmt_ptr as *const core::ffi::c_void));
            init.map_err(|e| format!("无法初始化系统音频回环采集：{}", e))?;
            let capture: IAudioCaptureClient = client
                .GetService()
                .map_err(|e| format!("无法获取音频采集接口：{}", e))?;
            client.Start().map_err(|e| format!("无法启动系统音频采集：{}", e))?;

            *status.lock().unwrap_or_else(|e| e.into_inner()) = CaptureStatus::Capturing;
            let _ = init_tx.send(Ok(()));

            let mut analyzer = Analyzer::new(rate, channels, block, bits, is_float);
            let mut idle_polls = 0u32;
            let mut last_quiet = std::time::Instant::now();

            while !stop.load(Ordering::Relaxed) {
                let mut packet = match capture.GetNextPacketSize() {
                    Ok(n) => n,
                    Err(e) => {
                        client.Stop().ok();
                        return Err(format!("音频采集断开：{}", e));
                    }
                };
                if packet == 0 {
                    idle_polls += 1;
                    if idle_polls % 20 == 0 && last_quiet.elapsed() >= Duration::from_millis(90) {
                        last_quiet = std::time::Instant::now();
                        analyzer.decay_into(&shared);
                    }
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                }
                idle_polls = 0;
                last_quiet = std::time::Instant::now();
                while packet > 0 {
                    let mut data: *mut u8 = std::ptr::null_mut();
                    let mut frames = 0u32;
                    let mut flags = 0u32;
                    if let Err(e) = capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None) {
                        client.Stop().ok();
                        return Err(format!("读取系统音频失败：{}", e));
                    }
                    let silent = (flags & 2) != 0 || data.is_null();
                    if frames > 0 {
                        analyzer.feed(data, frames as usize, silent, &shared);
                    }
                    let _ = capture.ReleaseBuffer(frames);
                    packet = capture.GetNextPacketSize().unwrap_or(0);
                }
            }
            let _ = client.Stop();
            Ok(())
        }
    })();

    if let Err(e) = &init_res {
        let _ = init_tx.send(Err(e.clone()));
    }
    init_res
}

#[cfg(not(windows))]
fn capture_thread(
    _shared: Arc<Mutex<AudioFrame>>,
    _status: Arc<Mutex<CaptureStatus>>,
    _stop: Arc<AtomicBool>,
    init_tx: mpsc::Sender<Result<(), String>>,
) -> Result<(), String> {
    let e = "当前系统不支持 WASAPI 系统音频采集".to_string();
    let _ = init_tx.send(Err(e.clone()));
    Err(e)
}

// ------------------------------------------------------------------ analysis

#[cfg(windows)]
struct Analyzer {
    rate: f32,
    channels: usize,
    block: usize,
    bits: usize,
    is_float: bool,
    pending: Vec<f32>,
    band_peak: [f32; BANDS],
    peak_low: f32,
    peak_mid: f32,
    peak_high: f32,
    peak_rms: f32,
    avg_low: f32,
    beat_env: f32,
    beat_cool: f32,
    frame: AudioFrame,
}

#[cfg(windows)]
impl Analyzer {
    fn new(rate: u32, channels: usize, block: usize, bits: usize, is_float: bool) -> Analyzer {
        Analyzer {
            rate: rate as f32,
            channels,
            block,
            bits,
            is_float,
            pending: Vec::with_capacity(4096),
            band_peak: [0.004; BANDS],
            peak_low: 0.01,
            peak_mid: 0.01,
            peak_high: 0.01,
            peak_rms: 0.02,
            avg_low: 0.0,
            beat_env: 0.0,
            beat_cool: 0.0,
            frame: AudioFrame::default(),
        }
    }

    fn feed(&mut self, data: *mut u8, frames: usize, silent: bool, shared: &Arc<Mutex<AudioFrame>>) {
        if silent {
            for _ in 0..frames {
                self.pending.push(0.0);
            }
        } else {
            for f in 0..frames {
                let base = f * self.block;
                let mut sum = 0.0f32;
                for c in 0..self.channels {
                    let off = base + c * (self.block / self.channels).max(1);
                    let s = unsafe {
                        if self.is_float && self.bits == 32 {
                            (data.add(off) as *const f32).read_unaligned()
                        } else if self.bits == 16 {
                            (data.add(off) as *const i16).read_unaligned() as f32 / 32768.0
                        } else if self.bits == 32 {
                            (data.add(off) as *const i32).read_unaligned() as f32 / 2_147_483_648.0
                        } else if self.bits == 24 {
                            let p = data.add(off);
                            let v = (*p as i32) | ((*p.add(1) as i32) << 8) | ((*p.add(2) as i8 as i32) << 16);
                            v as f32 / 8_388_608.0
                        } else {
                            0.0
                        }
                    };
                    if s.is_finite() {
                        sum += s;
                    }
                }
                self.pending.push(sum / self.channels as f32);
            }
        }
        const N: usize = 1024;
        while self.pending.len() >= N {
            let tail = self.pending.len() - N;
            let block: Vec<f32> = self.pending[tail..].to_vec();
            self.pending.clear();
            self.analyze(&block, shared);
            self.pending.extend_from_slice(&[]);
            // After a full analysis window, keep only newer samples arriving next call.
            break;
        }
    }

    fn analyze(&mut self, samples: &[f32], shared: &Arc<Mutex<AudioFrame>>) {
        const N: usize = 1024;
        let mut re = [0.0f32; N];
        let mut im = [0.0f32; N];
        let mut sum_sq = 0.0f32;
        for i in 0..N {
            let s = samples.get(i).copied().unwrap_or(0.0);
            sum_sq += s * s;
            let w = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (N - 1) as f32).cos();
            re[i] = s * w;
        }
        let rms = (sum_sq / N as f32).sqrt();
        fft(&mut re, &mut im);
        let mut mag = [0.0f32; N / 2];
        for k in 0..N / 2 {
            mag[k] = (re[k] * re[k] + im[k] * im[k]).sqrt() * (4.0 / N as f32);
        }
        let bin_hz = self.rate / N as f32;
        let band_avg = |lo: f32, hi: f32, mag: &[f32; N / 2]| -> f32 {
            let a = ((lo / bin_hz).floor() as usize).max(1).min(N / 2 - 1);
            let b = ((hi / bin_hz).ceil() as usize).max(a + 1).min(N / 2);
            let mut sum = 0.0f32;
            for v in &mag[a..b] {
                sum += *v;
            }
            sum / (b - a) as f32
        };
        let raw_low = band_avg(30.0, 250.0, &mag);
        let raw_mid = band_avg(250.0, 2000.0, &mag);
        let raw_high = band_avg(2000.0, 12000.0, &mag);

        // Per-band automatic gain (fast attack, slow decay) keeps quiet music visible.
        let agc = |raw: f32, peak: &mut f32, attack: f32, decay: f32, floor: f32| -> f32 {
            if raw > *peak {
                *peak = *peak + (raw - *peak) * attack;
            } else {
                *peak *= decay;
            }
            let p = peak.max(floor);
            if raw < floor * 0.35 {
                0.0
            } else {
                (raw / p).clamp(0.0, 1.0).powf(1.15)
            }
        };
        let low = agc(raw_low, &mut self.peak_low, 0.65, 0.94, 0.006);
        let mid = agc(raw_mid, &mut self.peak_mid, 0.65, 0.95, 0.004);
        let high = agc(raw_high, &mut self.peak_high, 0.7, 0.96, 0.002);
        if rms > self.peak_rms {
            self.peak_rms = self.peak_rms * 0.4 + rms * 0.6;
        } else {
            self.peak_rms *= 0.995;
        }
        let energy = if rms < 0.002 {
            0.0
        } else {
            (rms / self.peak_rms.max(0.01)).clamp(0.0, 1.0).powf(1.2) * (rms * 18.0).clamp(0.0, 1.0).sqrt()
        };

        // 32 log-spaced bands 40 Hz .. 12 kHz.
        let mut bands = [0.0f32; BANDS];
        for (i, out) in bands.iter_mut().enumerate() {
            let t0 = i as f32 / BANDS as f32;
            let t1 = (i + 1) as f32 / BANDS as f32;
            let lo = 40.0 * (12000.0f32 / 40.0).powf(t0);
            let hi = 40.0 * (12000.0f32 / 40.0).powf(t1);
            let raw = band_avg(lo, hi.max(lo * 1.15), &mag);
            let peak = &mut self.band_peak[i];
            if raw > *peak {
                *peak = *peak + (raw - *peak) * 0.6;
            } else {
                *peak *= 0.955;
            }
            let p = peak.max(0.0035);
            *out = if raw < 0.0006 { 0.0 } else { (raw / p).clamp(0.0, 1.0).powf(0.9) };
        }

        // Oscilloscope waveform: 32 buckets averaged from the 1024-sample window.
        let mut wave = [0.0f32; WAVE];
        let per = N / WAVE;
        for (w, out) in wave.iter_mut().enumerate() {
            let mut s = 0.0f32;
            for k in 0..per {
                s += samples.get(w * per + k).copied().unwrap_or(0.0);
            }
            *out = (s / per as f32 * 2.2).clamp(-1.0, 1.0);
        }

        // Beat detection on the low band envelope.
        self.avg_low = self.avg_low * 0.93 + low * 0.07;
        self.beat_cool = (self.beat_cool - 0.021).max(0.0);
        if low > 0.55 && low > self.avg_low * 1.32 && self.beat_cool <= 0.0 {
            self.beat_env = 1.0;
            self.beat_cool = 0.16;
        } else {
            self.beat_env *= 0.72;
        }

        self.frame = AudioFrame {
            low,
            mid,
            high,
            energy,
            beat: self.beat_env,
            bands,
            wave,
        };
        *shared.lock().unwrap_or_else(|e| e.into_inner()) = self.frame;
    }

    fn decay_into(&mut self, shared: &Arc<Mutex<AudioFrame>>) {
        let f = self.frame;
        let next = AudioFrame {
            low: f.low * 0.35,
            mid: f.mid * 0.35,
            high: f.high * 0.35,
            energy: f.energy * 0.35,
            beat: f.beat * 0.35,
            bands: {
                let mut b = [0.0f32; BANDS];
                for i in 0..BANDS {
                    b[i] = f.bands[i] * 0.35;
                }
                b
            },
            wave: {
                let mut w = [0.0f32; WAVE];
                for i in 0..WAVE {
                    w[i] = f.wave[i] * 0.6;
                }
                w
            },
        };
        self.frame = next;
        *shared.lock().unwrap_or_else(|e| e.into_inner()) = next;
    }
}

/// In-place radix-2 FFT (length must be a power of two).
#[cfg(windows)]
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
        let ang = -std::f32::consts::TAU / len as f32;
        let wlen_r = ang.cos();
        let wlen_i = ang.sin();
        let mut i = 0usize;
        while i < n {
            let mut wr = 1.0f32;
            let mut wi = 0.0f32;
            for k in 0..len / 2 {
                let u_r = re[i + k];
                let u_i = im[i + k];
                let v_r = re[i + k + len / 2] * wr - im[i + k + len / 2] * wi;
                let v_i = re[i + k + len / 2] * wi + im[i + k + len / 2] * wr;
                re[i + k] = u_r + v_r;
                im[i + k] = u_i + v_i;
                re[i + k + len / 2] = u_r - v_r;
                im[i + k + len / 2] = u_i - v_i;
                let nwr = wr * wlen_r - wi * wlen_i;
                wi = wr * wlen_i + wi * wlen_r;
                wr = nwr;
            }
            i += len;
        }
        len <<= 1;
    }
}
