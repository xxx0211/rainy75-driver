//! 音乐律动：用 WASAPI loopback 抓「系统正在播放的声音」，做 FFT，输出 16 段能量。
//!
//! 为什么用 loopback：键盘灯要跟着你电脑里的歌 / 视频 / 游戏动，而不是跟着麦克风。
//! loopback 就是录音「扬声器正在放的东西」，不需要任何虚拟声卡。
//!
//! 采集格式沿用系统混音格式（一般是 32 位浮点 / 48kHz / 立体声），
//! 每帧把左右声道平均成单声道，累积够 512 点做一次 FFT，按对数分 16 段。

use windows::core::{GUID, Interface};
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};

/// {BCDE0395-E52F-467C-8E3D-C4579291692E}
const CLSID_MMDEVICE_ENUMERATOR: GUID = GUID::from_u128(0xBCDE0395_E52F_467C_8E3D_C4579291692E);

const FFT: usize = 512;
pub const BANDS: usize = 16;

/// 系统声音监听器（抓不到就静默降级，不影响其它功能）
pub struct AudioWatcher {
    client: Option<IAudioClient>,
    capture: Option<IAudioCaptureClient>,
    channels: usize,
    rate: u32,
    /// 累积的单声道样本
    acc: Vec<f32>,
    /// 每段上一次的值，用于快升慢落
    bands: [f32; BANDS],
    /// 总体能量
    pub level: f32,
    pub attached: bool,
    pub error: Option<String>,
}

impl Default for AudioWatcher {
    fn default() -> Self {
        AudioWatcher {
            client: None,
            capture: None,
            channels: 2,
            rate: 48000,
            acc: Vec::new(),
            bands: [0.0; BANDS],
            level: 0.0,
            attached: false,
            error: None,
        }
    }
}

impl AudioWatcher {
    pub fn new() -> Self {
        Self::default()
    }

    /// 开始监听默认播放设备。失败只记录原因，不影响主流程。
    pub fn attach(&mut self) -> Result<(), String> {
        let r = unsafe { self.open() };
        match &r {
            Ok(()) => {
                self.attached = true;
                self.error = None;
            }
            Err(e) => {
                self.attached = false;
                self.error = Some(e.clone());
            }
        }
        r
    }

    unsafe fn open(&mut self) -> Result<(), String> {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

        let enumr: IMMDeviceEnumerator =
            CoCreateInstance(&CLSID_MMDEVICE_ENUMERATOR, None, CLSCTX_ALL).map_err(|e| format!("声音设备枚举失败：{e}"))?;
        let dev = enumr
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .map_err(|e| format!("找不到默认播放设备：{e}"))?;
        let client: IAudioClient = dev.Activate(CLSCTX_ALL, None).map_err(|e| format!("打开音频客户端失败：{e}"))?;

        let pwfx = client.GetMixFormat().map_err(|e| format!("读取混音格式失败：{e}"))?;
        if pwfx.is_null() {
            return Err("混音格式为空".to_string());
        }
        let wfx: WAVEFORMATEX = *pwfx;
        self.channels = wfx.nChannels.max(1) as usize;
        self.rate = wfx.nSamplesPerSec.max(8000);

        // 100ms 缓冲，loopback 必须用事件/轮询且周期设为 0
        client
            .Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 100_000_000, 0, pwfx, None)
            .map_err(|e| format!("初始化 loopback 失败：{e}"))?;
        let capture: IAudioCaptureClient = client.GetService().map_err(|e| format!("取采集接口失败：{e}"))?;
        client.Start().map_err(|e| format!("启动采集失败：{e}"))?;

        self.client = Some(client);
        self.capture = Some(capture);
        self.acc.clear();
        Ok(())
    }

    pub fn stop(&mut self) {
        if let Some(c) = self.client.take() {
            unsafe {
                let _ = c.Stop();
            }
        }
        self.capture = None;
        self.attached = false;
        self.acc.clear();
        self.bands = [0.0; BANDS];
        self.level = 0.0;
    }

    /// 抓一批数据并算频谱；返回 16 段能量（0..1）
    pub fn poll(&mut self) -> Option<[f32; BANDS]> {
        let capture = self.capture.clone()?;
        // 32 位浮点 / 16 位整数：混音格式绝大多数是 float32
        let mut new_samples = 0usize;
        unsafe {
            for _ in 0..32 {
                let n = capture.GetNextPacketSize().unwrap_or(0);
                if n == 0 {
                    break;
                }
                let mut data: *mut u8 = std::ptr::null_mut();
                let mut frames: u32 = 0;
                let mut flags: u32 = 0;
                if capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None).is_err() {
                    break;
                }
                if frames > 0 && !data.is_null() {
                    let ch = self.channels;
                    let raw = std::slice::from_raw_parts(data as *const f32, frames as usize * ch);
                    for f in 0..frames as usize {
                        let mut sum = 0.0f32;
                        for c in 0..ch {
                            sum += raw[f * ch + c];
                        }
                        self.acc.push(sum / ch as f32);
                        new_samples += 1;
                    }
                }
                let _ = capture.ReleaseBuffer(frames);
            }
        }
        if new_samples == 0 {
            // 没新数据也做衰减，让灯慢慢落下来
            for b in self.bands.iter_mut() {
                *b *= 0.92;
            }
            self.level *= 0.92;
            return Some(self.bands);
        }
        // 只保留最近一窗
        if self.acc.len() > FFT * 2 {
            let cut = self.acc.len() - FFT;
            self.acc.drain(0..cut);
        }
        if self.acc.len() < FFT {
            // 补零到一窗
            self.acc.resize(FFT, 0.0);
        }
        let window = &self.acc[self.acc.len() - FFT..];
        let spec = spectrum(window);
        let out = bands_from(&spec, self.rate, FFT);
        for (i, b) in self.bands.iter_mut().enumerate() {
            let v = out[i];
            // 上升快、回落慢，观感像硬件电平表
            if v > *b {
                *b = *b + (v - *b) * 0.7;
            } else {
                *b = *b + (v - *b) * 0.16;
            }
        }
        let avg = self.bands.iter().sum::<f32>() / BANDS as f32;
        self.level += (avg - self.level) * 0.35;
        Some(self.bands)
    }

    pub fn bands(&self) -> [f32; BANDS] {
        self.bands
    }
}

/// 给自检用：把一段采样走完整条链路，返回 16 段能量
pub fn bands_for_test(samples: &[f32]) -> [f32; BANDS] {
    let spec = spectrum(samples);
    bands_from(&spec, 48_000, FFT)
}

/// 512 点基 2 FFT，返回幅度谱（长度 FFT/2）
fn spectrum(samples: &[f32]) -> Vec<f32> {
    let n = samples.len().min(FFT);
    let mut re = vec![0.0f32; FFT];
    let mut im = vec![0.0f32; FFT];
    for i in 0..n {
        // Hann 窗，减少泄漏
        let w = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / n as f32).cos();
        re[i] = samples[i] * w;
    }
    // 位反转
    let bits = FFT.trailing_zeros();
    for i in 0..FFT {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if j > i {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= FFT {
        let ang = -2.0 * std::f32::consts::PI / len as f32;
        let (wr, wi) = (ang.cos(), ang.sin());
        let mut i = 0;
        while i < FFT {
            let mut cur_r = 1.0f32;
            let mut cur_i = 0.0f32;
            for k in 0..len / 2 {
                let (ur, ui) = (re[i + k], im[i + k]);
                let (vr, vi) = (re[i + k + len / 2], im[i + k + len / 2]);
                let tr = vr * cur_r - vi * cur_i;
                let ti = vr * cur_i + vi * cur_r;
                re[i + k] = ur + tr;
                im[i + k] = ui + ti;
                re[i + k + len / 2] = ur - tr;
                im[i + k + len / 2] = ui - ti;
                let nr = cur_r * wr - cur_i * wi;
                cur_i = cur_r * wi + cur_i * wr;
                cur_r = nr;
            }
            i += len;
        }
        len *= 2;
    }
    (0..FFT / 2)
        .map(|i| (re[i] * re[i] + im[i] * im[i]).sqrt() * 2.0 / FFT as f32)
        .collect()
}

/// 按对数把谱线分 16 段，压缩到 0..1
fn bands_from(spec: &[f32], _rate: u32, _n: usize) -> [f32; BANDS] {
    let mut out = [0.0f32; BANDS];
    let nbins = spec.len().max(2);
    // 从第 1 根谱线到 nbins-1，按指数分布切 16 段
    let lo = 1.0f32;
    let hi = nbins as f32 - 1.0;
    for b in 0..BANDS {
        let t0 = b as f32 / BANDS as f32;
        let t1 = (b + 1) as f32 / BANDS as f32;
        let a = lo * (hi / lo).powf(t0);
        let z = lo * (hi / lo).powf(t1);
        let s = a as usize;
        let e = (z as usize).max(s + 1).min(nbins);
        let mut peak = 0.0f32;
        for v in &spec[s..e] {
            if *v > peak {
                peak = *v;
            }
        }
        // 对数压缩，再限幅
        let db = 20.0 * (peak + 1e-7).log10();
        let norm = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
        out[b] = norm;
    }
    out
}

/// 让类型系统确认用到的标识（避免未使用告警）
#[allow(dead_code)]
fn _assert_traits<T: Interface>() {}
