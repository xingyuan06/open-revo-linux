//! 基于 RAPL 能量计数器的 CPU 功耗。
//!
//! 在 Ryzen 上，`intel_rapl` 驱动同样会注册 `package-0` 域
//! （`intel-rapl:0`）；计数器只能从 root 读取。这里没有功率限制：
//! 它们由 EC 按模式设置，而不是 powercap。

use std::fs;
use std::path::PathBuf;
use std::time::Instant;

fn read_u64(path: &PathBuf) -> Option<u64> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// powercap 中 `package-*` 域的目录。
fn package_domain() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir("/sys/class/powercap")
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();
    dirs.sort();
    dirs.into_iter().find(|d| {
        fs::read_to_string(d.join("name"))
            .map(|n| n.trim().starts_with("package"))
            .unwrap_or(false)
    })
}

pub struct EnergyCounter {
    dir: PathBuf,
}

impl EnergyCounter {
    pub fn open() -> Option<Self> {
        let dir = package_domain()?;
        read_u64(&dir.join("energy_uj"))?;
        Some(EnergyCounter { dir })
    }

    /// 封装能量计数器，μJ。
    pub fn read(&self) -> Option<(u64, Instant)> {
        read_u64(&self.dir.join("energy_uj")).map(|e| (e, Instant::now()))
    }

    /// 两次采样之间的平均功率，瓦特。
    pub fn average_w(&self, prev: (u64, Instant), now: (u64, Instant)) -> Option<f64> {
        let dt = now.1.duration_since(prev.1).as_secs_f64();
        if dt < 0.1 {
            return None;
        }
        let de = if now.0 >= prev.0 {
            now.0 - prev.0
        } else {
            // 计数器溢出。
            read_u64(&self.dir.join("max_energy_range_uj"))? - prev.0 + now.0
        };
        Some(de as f64 / 1e6 / dt)
    }
}
