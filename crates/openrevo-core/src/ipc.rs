//! 守护进程（root）与客户端（GUI、CLI）之间的协议：
//! 一条 JSON 请求行——一条 JSON 响应行，经由 Unix 套接字。

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::protocol::{ChargeLimit, ChargeProfile, ChargeVoltage, KbdBacklight, PerfMode};
use crate::sysinfo::SysInfo;

pub const DEFAULT_SOCKET: &str = "/run/openrevo.sock";

/// 套接字路径：`$OPENREVO_SOCKET` 或系统默认值。
pub fn socket_path() -> String {
    std::env::var("OPENREVO_SOCKET").unwrap_or_else(|_| DEFAULT_SOCKET.to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Request {
    Status,
    SetPerfMode { mode: PerfMode },
    SetChargeProfile { profile: ChargeProfile },
    /// 充电上限，%；100 表示不限制。
    SetChargeLimit { percent: u8 },
    SetFnLock { enabled: bool },
    /// 风扇全速。
    SetFanMax { enabled: bool },
    /// 键盘背光亮度；0 表示关闭。
    SetKbdBrightness { brightness: u8 },
    SetKbdColor { color: [u8; 3] },
    SetUsbPowershare { enabled: bool },
    SetAcAutoBoot { enabled: bool },
    /// 重新应用已保存的模式、充电配置和充电上限。
    Reapply,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Status {
    pub backend: String,
    /// 原始 `0x0751`（见 [`PerfMode::from_raw`]）。
    pub perf_mode_raw: Option<u8>,
    /// 守护进程保存并用于恢复的模式。
    #[serde(default)]
    pub perf_mode_saved: Option<PerfMode>,
    /// 驱动启用了多少种模式（3 —— 主板在列表中，0 —— 不在）。
    #[serde(default)]
    pub profiles_available: i32,
    /// 若驱动支持充电上限——按上限得到的配置
    /// （[`ChargeProfile::from_limit`]；手动设置上限时为 `None`），
    /// 否则为固件自带的充电配置。
    pub charge_profile: Option<ChargeProfile>,
    /// `None` —— 驱动不支持该型号的充电上限。
    #[serde(default)]
    pub charge_limit: Option<ChargeLimit>,
    #[serde(default)]
    pub fn_lock: Option<bool>,
    /// 风扇，百分比。
    #[serde(default)]
    pub fan1_pct: Option<u8>,
    #[serde(default)]
    pub fan2_pct: Option<u8>,
    /// 风扇全速（`0x0751` 中的位 `0x40`）。
    #[serde(default)]
    pub fan_max: Option<bool>,
    #[serde(default)]
    pub kbd_backlight: Option<KbdBacklight>,
    /// 笔记本关机时 USB 供电。
    #[serde(default)]
    pub usb_powershare: Option<bool>,
    /// 接通电源时自动开机。
    #[serde(default)]
    pub ac_auto_boot: Option<bool>,
    /// 电池循环次数。
    #[serde(default)]
    pub battery_cycles: Option<u16>,
    /// EC 给电池充电的目标电压。
    #[serde(default)]
    pub charge_voltage: Option<ChargeVoltage>,
    /// EC 用于控制风扇的 CPU 温度，°C。
    #[serde(default)]
    pub ec_cpu_temp: Option<u8>,
    /// CPU 封装最近约 2 秒的功耗，瓦特。
    #[serde(default)]
    pub cpu_power_w: Option<f64>,
    pub errors: Vec<String>,
    pub sysinfo: SysInfo,
}

impl Status {
    pub fn perf_mode(&self) -> Option<PerfMode> {
        self.perf_mode_raw.and_then(PerfMode::from_raw)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum Response {
    Ok { status: Status },
    Error { message: String },
}

#[derive(Debug, Clone)]
pub enum IpcError {
    /// 守护进程不可用。
    Connect(String),
    /// 守护进程返回了错误（连接正常）。
    Daemon(String),
}

impl std::fmt::Display for IpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IpcError::Connect(e) | IpcError::Daemon(e) => f.write_str(e),
        }
    }
}

pub fn request(req: &Request) -> Result<Status, IpcError> {
    match send(req)? {
        Response::Ok { status } => Ok(status),
        Response::Error { message } => Err(IpcError::Daemon(message)),
    }
}

fn send(req: &Request) -> Result<Response, IpcError> {
    let path = socket_path();
    let conn = |e: std::io::Error| IpcError::Connect(format!("无法连接到 openrevod 守护进程（{path}）：{e}"));
    let stream = UnixStream::connect(&path).map_err(conn)?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
    let mut writer = stream.try_clone().map_err(conn)?;
    let mut line = serde_json::to_string(req).map_err(|e| IpcError::Daemon(e.to_string()))?;
    line.push('\n');
    writer.write_all(line.as_bytes()).map_err(conn)?;

    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply).map_err(conn)?;
    serde_json::from_str::<Response>(&reply)
        .map_err(|e| IpcError::Connect(format!("无法解析守护进程的响应：{e}: {reply}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_wire_format() {
        let r = Request::SetPerfMode { mode: PerfMode::Turbo };
        assert_eq!(serde_json::to_string(&r).unwrap(), r#"{"cmd":"set_perf_mode","mode":"turbo"}"#);
        let r: Request = serde_json::from_str(r#"{"cmd":"set_charge_profile","profile":"stationary"}"#).unwrap();
        assert!(matches!(r, Request::SetChargeProfile { profile: ChargeProfile::Stationary }));
        let r = Request::SetChargeLimit { percent: 80 };
        assert_eq!(serde_json::to_string(&r).unwrap(), r#"{"cmd":"set_charge_limit","percent":80}"#);
    }

    #[test]
    fn old_status_without_new_fields() {
        let s: Status = serde_json::from_str(
            r#"{"backend":"x","perf_mode_raw":16,"charge_profile":null,"errors":[],"sysinfo":{}}"#,
        )
        .unwrap();
        assert_eq!(s.perf_mode(), Some(PerfMode::Turbo));
    }
}
