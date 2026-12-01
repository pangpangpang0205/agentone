pub mod provider;

use crate::model::SystemTelemetrySample;
use chrono::Utc;
use flume::Sender;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};

/// 后台硬件遥测采样器（每秒采集 CPU% 与内存 GB，绝不阻塞 UI 线程）。
pub struct SystemMonitor {
    stop: Arc<AtomicBool>,
}

impl SystemMonitor {
    pub fn spawn(tx: Sender<SystemTelemetrySample>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);

        std::thread::Builder::new()
            .name("sys-telemetry".to_string())
            .spawn(move || {
                let refresh = RefreshKind::nothing()
                    .with_cpu(CpuRefreshKind::everything())
                    .with_memory(MemoryRefreshKind::everything());
                let Ok(mut sys) = System::new_with_specifics(refresh) else {
                    return;
                };
                // 首次预热 CPU 采样基准
                sys.refresh_cpu_usage();
                std::thread::sleep(Duration::from_millis(200));

                while !stop_flag.load(Ordering::Relaxed) {
                    let sample = sample_once(&mut sys);
                    if tx.send(sample).is_err() {
                        break;
                    }
                    std::thread::sleep(Duration::from_secs(1));
                }
            })
            .expect("failed to spawn sys-telemetry thread");

        Self { stop }
    }
}

impl Drop for SystemMonitor {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn sample_once(sys: &mut System) -> SystemTelemetrySample {
    sys.refresh_cpu_usage();
    sys.refresh_memory();
    let cpu_percent = sys.global_cpu_usage().clamp(0.0, 100.0);
    let bytes_per_gib = 1024.0 * 1024.0 * 1024.0;
    let mem_used_gb = sys.used_memory() as f64 / bytes_per_gib;
    let mem_total_gb = (sys.total_memory() as f64 / bytes_per_gib).max(1.0);
    SystemTelemetrySample {
        cpu_percent,
        mem_used_gb,
        mem_total_gb,
        timestamp_ms: Utc::now().timestamp_millis(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TelemetryRingBuffer;

    #[test]
    fn ring_buffer_caps_at_60_and_samples_real_memory() {
        let refresh = RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::everything())
            .with_memory(MemoryRefreshKind::everything());
        let mut sys = System::new_with_specifics(refresh).expect("sysinfo init");
        let sample = sample_once(&mut sys);
        assert!(sample.mem_total_gb > 0.0);
        assert!((0.0..=100.0).contains(&sample.cpu_percent));

        let mut buf = TelemetryRingBuffer::new(60);
        for i in 0..75 {
            buf.push(SystemTelemetrySample {
                cpu_percent: i as f32,
                mem_used_gb: 8.0,
                mem_total_gb: 32.0,
                timestamp_ms: i,
            });
        }
        assert_eq!(buf.len(), 60);
        assert_eq!(buf.latest().unwrap().timestamp_ms, 74);
    }
}
