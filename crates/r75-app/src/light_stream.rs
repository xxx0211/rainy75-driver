//! 灯效推流后台线程：界面每帧渲染出的 164 字节逐键灯数据，交给这个线程去发 HID。
//!
//! 为什么单独开线程（NUT75 踩过的坑）：
//! - 界面线程原来每 30 ms 同步写一帧。真机上 2.4G 接收器单帧往返偶尔要几十毫秒，一慢就把
//!   消息循环和整窗重绘一起拖住，表现就是「灯效一顿一顿」「拖窗口卡」。
//! - 现在界面只把「最新一帧」塞进邮箱（新帧直接覆盖旧帧），线程按设备实际节奏发，
//!   键盘慢的时候自动跳帧，延迟不会越积越大。
//! - 设备句柄用 `Arc<Mutex<Session>>` 共享：界面读写参数与推流线程串行使用同一句柄，
//!   避免两条线程同时往厂商接口收发导致应答串包。
//! - 连续 3 帧失败就停流并记日志，由界面提示，不让它一直空耗。

use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use r75_hid::Session;

/// 一帧实时灯效数据（164 字节，协议 P_REALTIME）
pub type LedFrame = [u8; 164];

/// 共享的设备句柄类型（界面与推流线程共用）
pub type SharedSession = Arc<Mutex<Session>>;

pub fn lock_session(s: &SharedSession) -> std::sync::MutexGuard<'_, Session> {
    s.lock().unwrap_or_else(|e| e.into_inner())
}

struct Shared {
    session: SharedSession,
    state: Mutex<State>,
    cv: Condvar,
}

struct State {
    active: bool,
    quit: bool,
    pending: Option<LedFrame>,
    /// 每帧最短间隔（毫秒）：2.4G 无线下要靠它压住发送频率，别把带宽塞满
    min_gap_ms: u64,
    run_id: u64,
    consecutive_fail: u32,
    frames_sent: u64,
    last_send: Option<Instant>,
    error: Option<String>,
    // 统计窗口（每 ~10 秒写一行日志，远程判断真机实际帧率）
    stat_frames: u32,
    stat_ms: u64,
    stat_worst: u64,
    stat_since: Option<Instant>,
}

/// 推流线程句柄，由 Ui 独占持有
pub struct LightStreamer {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl LightStreamer {
    pub fn new(session: SharedSession) -> LightStreamer {
        let shared = Arc::new(Shared {
            session,
            state: Mutex::new(State {
                active: false,
                quit: false,
                pending: None,
                min_gap_ms: 30,
                run_id: 0,
                consecutive_fail: 0,
                frames_sent: 0,
                last_send: None,
                error: None,
                stat_frames: 0,
                stat_ms: 0,
                stat_worst: 0,
                stat_since: None,
            }),
            cv: Condvar::new(),
        });
        let sh = shared.clone();
        let thread = std::thread::Builder::new()
            .name("r75-light-stream".into())
            .spawn(move || worker(sh))
            .ok();
        LightStreamer { shared, thread }
    }

    /// 开始推流。`min_gap_ms`：有线 30 ms 左右（对齐界面刷新），无线放宽到 40-50 ms
    pub fn start(&self, min_gap_ms: u64) {
        let mut st = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        st.active = true;
        st.quit = false;
        st.pending = None;
        st.min_gap_ms = min_gap_ms.max(8);
        st.run_id = st.run_id.wrapping_add(1);
        st.consecutive_fail = 0;
        st.error = None;
        st.stat_frames = 0;
        st.stat_ms = 0;
        st.stat_worst = 0;
        st.stat_since = None;
    }

    /// 停止推流（不清邮箱，等待下一帧覆盖）
    pub fn stop(&self) {
        let mut st = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        st.active = false;
        st.pending = None;
        self.shared.cv.notify_all();
    }

    /// 投递一帧：覆盖旧帧（跳帧就是这里实现的），永不阻塞界面
    pub fn push(&self, frame: &LedFrame) {
        let mut st = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        if !st.active {
            return;
        }
        st.pending = Some(*frame);
        drop(st);
        self.shared.cv.notify_all();
    }

    /// 推流错误（连续失败后置位）
    pub fn error(&self) -> Option<String> {
        self.shared.state.lock().unwrap_or_else(|e| e.into_inner()).error.clone()
    }

    pub fn sent_frames(&self) -> u64 {
        self.shared.state.lock().unwrap_or_else(|e| e.into_inner()).frames_sent
    }

    /// 关线程：置 quit 并唤醒，等它退出
    pub fn shutdown(&mut self) {
        {
            let mut st = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            st.quit = true;
            st.active = false;
            st.pending = None;
            self.shared.cv.notify_all();
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for LightStreamer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn worker(sh: Arc<Shared>) {
    loop {
        // 等一帧（或退出信号）
        let frame = {
            let mut st = sh.state.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if st.quit {
                    return;
                }
                if st.active {
                    if let Some(f) = st.pending.take() {
                        // 节奏控制：距上一帧不足 min_gap 时等一会儿，避免把 2.4G 带宽塞满
                        if let Some(last) = st.last_send {
                            let gap = last.elapsed().as_millis() as u64;
                            if gap < st.min_gap_ms {
                                let wait = st.min_gap_ms - gap;
                                let (g, _) = sh
                                    .cv
                                    .wait_timeout(st, Duration::from_millis(wait))
                                    .unwrap_or_else(|e| e.into_inner());
                                st = g;
                                if st.quit {
                                    return;
                                }
                                // 等待期间可能有更新帧进来，重新取最新
                                if st.pending.is_some() {
                                    continue;
                                }
                            }
                        }
                        st.last_send = Some(Instant::now());
                        break f;
                    }
                }
                let (g, _) = sh
                    .cv
                    .wait_timeout(st, Duration::from_millis(120))
                    .unwrap_or_else(|e| e.into_inner());
                st = g;
            }
        };

        let t0 = Instant::now();
        let sent = {
            let mut s = lock_session(&sh.session);
            s.write_realtime(&frame).is_ok()
        };
        let cost = t0.elapsed().as_millis() as u64;

        let mut st = sh.state.lock().unwrap_or_else(|e| e.into_inner());
        if sent {
            st.frames_sent += 1;
            st.consecutive_fail = 0;
            st.stat_frames += 1;
            st.stat_ms += cost;
            st.stat_worst = st.stat_worst.max(cost);
            let since = *st.stat_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= Duration::from_secs(10) {
                let n = st.stat_frames.max(1);
                crate::diag::log(&format!(
                    "推流统计：{} 帧/10s，平均 {} ms，最慢 {} ms，累计 {} 帧",
                    st.stat_frames,
                    st.stat_ms / n as u64,
                    st.stat_worst,
                    st.frames_sent
                ));
                st.stat_frames = 0;
                st.stat_ms = 0;
                st.stat_worst = 0;
                st.stat_since = Some(Instant::now());
            }
        } else {
            st.consecutive_fail += 1;
            if st.consecutive_fail >= 3 {
                st.active = false;
                st.error = Some("灯效推流连续 3 帧发送失败，已停止".to_string());
                crate::diag::log("推流停止：连续 3 帧发送失败");
            }
        }
    }
}
