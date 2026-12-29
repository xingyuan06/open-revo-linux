//! openrevod —— 系统守护进程（以 root 身份运行）。
//!
//! * 根据客户端通过 Unix 套接字发来的请求切换性能模式、充电配置和充电上限；
//! * 保存选择并在系统启动后（tuxedo_io 加载模块时总是把模式设为“均衡”）以及
//!   从睡眠恢复后恢复这些选择；
//! * 发现通过守护进程之外的方式（按键或固件）更改了模式时，记录新模式；
//! * 通过 RAPL 统计 CPU 功耗（计数器仅 root 可访问）。

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use openrevo_core::backend::{self, fan_percent, Backend, Mock, TuxedoIo};
use openrevo_core::ipc::{Request, Response, Status, DEFAULT_SOCKET};
use openrevo_core::power::EnergyCounter;
use openrevo_core::protocol::{self, ChargeProfile, PerfMode};
use openrevo_core::sysinfo::SysInfo;
use serde::{Deserialize, Serialize};

const DEFAULT_STATE: &str = "/var/lib/openrevo/state.json";
const WATCH_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Debug, Default, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    perf_mode: Option<PerfMode>,
    /// 固件充电配置（`charging_profile`）。如果驱动支持充电上限，
    /// 界面中的配置对应充电上限，而这里保存为 `high_capacity`。
    #[serde(default)]
    charge_profile: Option<ChargeProfile>,
    /// 仅保存用户设置的值：不改动出厂值。
    #[serde(default)]
    charge_limit: Option<u8>,
    /// 键盘背光：tuxedo_keyboard 在启动时会关闭背光。通过 Fn 键设置的亮度
    /// 也会记住。
    #[serde(default)]
    kbd_brightness: Option<u8>,
    #[serde(default)]
    kbd_color: Option<[u8; 3]>,
    #[serde(default)]
    usb_powershare: Option<bool>,
    #[serde(default)]
    ac_auto_boot: Option<bool>,
}

struct Daemon {
    backend: Box<dyn Backend>,
    profiles_available: i32,
    /// 驱动支持充电上限（补丁 0003，主板在列表中）。
    has_limit: bool,
    /// 风扇全速。不保存：守护进程重启或系统重启后恢复自动控制，
    /// 睡眠恢复后会重新开启。
    fan_max: bool,
    saved: Saved,
    state_path: PathBuf,
    sysinfo: SysInfo,
    cpu_power_w: Option<f64>,
    /// 守护进程最后一次在 EC 中看到的模式——用于区分按键更改与自身写入。
    last_mode: Option<PerfMode>,
    /// 背光亮度同理。
    last_kbd: Option<u8>,
}

impl Daemon {
    fn save(&self) {
        if let Some(dir) = self.state_path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let json = serde_json::to_string_pretty(&self.saved).expect("serialize");
        if let Err(e) = fs::write(&self.state_path, json) {
            log(&format!("保存 {} 失败：{e}", self.state_path.display()));
        }
    }

    fn current_mode(&mut self) -> Option<PerfMode> {
        self.backend.perf_mode_raw().ok().and_then(PerfMode::from_raw)
    }

    /// 如果固件中的模式、充电配置或充电上限与保存的不同，则恢复保存的设置。
    fn reapply(&mut self, reason: &str) {
        if let Some(mode) = self.saved.perf_mode {
            if self.current_mode() != Some(mode) {
                match backend::apply_perf_mode(self.backend.as_mut(), mode) {
                    Ok(()) => log(&format!("模式“{}”已恢复（{reason}）", mode.name())),
                    Err(e) => log(&format!("模式“{}”恢复失败（{reason}）：{e}", mode.name())),
                }
            }
        }
        if let Some(p) = self.saved.charge_profile {
            if self.backend.charge_profile().ok() != Some(p) {
                match backend::apply_charge_profile(self.backend.as_mut(), p) {
                    Ok(()) => log(&format!("充电配置“{}”已恢复（{reason}）", p.name())),
                    Err(e) => log(&format!("充电配置“{}”恢复失败（{reason}）：{e}", p.name())),
                }
            }
        }
        if let Some(p) = self.saved.charge_limit.filter(|_| self.has_limit) {
            let ok = self.backend.charge_limit().is_ok_and(|l| {
                l.percent == p && (l.active || p >= protocol::CHARGE_LIMIT_MAX)
            });
            if !ok {
                match backend::apply_charge_limit(self.backend.as_mut(), p) {
                    Ok(()) => log(&format!("充电上限 {p}% 已恢复（{reason}）")),
                    Err(e) => log(&format!("充电上限 {p}% 恢复失败（{reason}）：{e}")),
                }
            }
        }
        let kbd = self.backend.kbd_backlight().ok();
        if let (Some(c), Some(k)) = (self.saved.kbd_color, kbd) {
            if k.color.is_some_and(|now| now != c) {
                if let Err(e) = self.backend.set_kbd_color(c) {
                    log(&format!("背光颜色恢复失败（{reason}）：{e}"));
                }
            }
        }
        if let (Some(b), Some(k)) = (self.saved.kbd_brightness, kbd) {
            if k.brightness != b {
                match self.backend.set_kbd_brightness(b) {
                    Ok(()) => log(&format!("背光亮度 {b}/{} 已恢复（{reason}）", k.max_brightness)),
                    Err(e) => log(&format!("背光亮度恢复失败（{reason}）：{e}")),
                }
            }
        }
        self.last_kbd = self.backend.kbd_backlight().ok().map(|k| k.brightness);
        if let Some(v) = self.saved.usb_powershare {
            if self.backend.usb_powershare().ok() == Some(!v) {
                if let Err(e) = self.backend.set_usb_powershare(v) {
                    log(&format!("关机时 USB 供电恢复失败（{reason}）：{e}"));
                }
            }
        }
        if let Some(v) = self.saved.ac_auto_boot {
            if self.backend.ac_auto_boot().ok() == Some(!v) {
                if let Err(e) = self.backend.set_ac_auto_boot(v) {
                    log(&format!("接通电源时自动开机恢复失败（{reason}）：{e}"));
                }
            }
        }
        if self.fan_max && self.backend.fan_max().ok() == Some(false) {
            match backend::apply_fan_max(self.backend.as_mut(), true) {
                Ok(()) => log(&format!("风扇全速已恢复（{reason}）")),
                Err(e) => log(&format!("风扇全速恢复失败（{reason}）：{e}")),
            }
        }
        self.last_mode = self.current_mode();
    }

    /// 设置充电上限；此时固件充电配置为 `high_capacity`：固件中较温和的
    /// 配置会降低电池视为满充的容量，再加上充电上限，电池会被双重欠充。
    fn set_charge_limit(&mut self, percent: u8) -> backend::Result<()> {
        // 在更改配置前先检查：即使是 `limit off` 也不应重置 `stationary`。
        if !self.has_limit {
            return Err(backend::Error::Unsupported(
                "此机型不支持百分比充电上限。请使用 openrevo charge 选择充电配置".into(),
            ));
        }
        if self.backend.charge_profile().ok() != Some(ChargeProfile::HighCapacity) {
            backend::apply_charge_profile(self.backend.as_mut(), ChargeProfile::HighCapacity)?;
        }
        self.saved.charge_profile = Some(ChargeProfile::HighCapacity);
        backend::apply_charge_limit(self.backend.as_mut(), percent)?;
        self.saved.charge_limit = Some(percent);
        self.save();
        Ok(())
    }

    /// 旧版本的状态：只有配置、没有上限。将其转换为上限；
    /// 返回 `true` 表示状态已更改，需要应用。
    fn migrate_charge_profile(&mut self) -> bool {
        if !self.has_limit || self.saved.charge_limit.is_some() {
            return false;
        }
        match self.saved.charge_profile {
            Some(p) if p != ChargeProfile::HighCapacity => {
                log(&format!("充电配置“{}”现在改为由充电上限 {}% 决定", p.name(), p.limit_percent()));
                self.saved.charge_profile = Some(ChargeProfile::HighCapacity);
                self.saved.charge_limit = Some(p.limit_percent());
                self.save();
                true
            }
            _ => false,
        }
    }

    fn status(&mut self) -> Status {
        fn ok<T>(errors: &mut Vec<String>, r: backend::Result<T>, what: &str) -> Option<T> {
            r.map_err(|e| errors.push(format!("{what}: {e}"))).ok()
        }
        let mut errors = Vec::new();
        let perf_mode_raw = ok(&mut errors, self.backend.perf_mode_raw(), "模式");
        let fw_profile = ok(&mut errors, self.backend.charge_profile(), "充电配置");
        let (charge_profile, charge_limit) = if self.has_limit {
            let limit = ok(&mut errors, self.backend.charge_limit(), "充电上限");
            (limit.and_then(|l| ChargeProfile::from_limit(l.effective_percent())), limit)
        } else {
            (fw_profile, None)
        };
        let fan_max = self.backend.fan_max().ok();
        // 并非所有机型都有——不显示错误。
        let kbd_backlight = self.backend.kbd_backlight().ok();
        let usb_powershare = self.backend.usb_powershare().ok();
        let ac_auto_boot = self.backend.ac_auto_boot().ok();
        let battery_cycles = self.backend.battery_cycles().ok();
        let charge_voltage = self.backend.charge_voltage().ok();
        // 并非所有机型都有——不显示错误。
        let fn_lock = self.backend.fn_lock().ok();
        let fan1_pct = self.backend.fan_raw(0).ok().map(fan_percent);
        let fan2_pct = self.backend.fan_raw(1).ok().map(fan_percent);
        let ec_cpu_temp = self.backend.ec_cpu_temp().ok().filter(|&t| t > 0);
        if self.profiles_available < 3 {
            errors.push(format!(
                "驱动未为主板“{}”启用模式——模式切换不可用",
                self.sysinfo.board
            ));
        }
        Status {
            backend: self.backend.describe(),
            perf_mode_raw,
            perf_mode_saved: self.saved.perf_mode,
            profiles_available: self.profiles_available,
            charge_profile,
            charge_limit,
            fn_lock,
            fan1_pct,
            fan2_pct,
            fan_max,
            kbd_backlight,
            usb_powershare,
            ac_auto_boot,
            battery_cycles,
            charge_voltage,
            ec_cpu_temp,
            cpu_power_w: self.cpu_power_w,
            errors,
            sysinfo: self.sysinfo.clone(),
        }
    }

    fn handle(&mut self, req: Request) -> Response {
        let result = match req {
            Request::Status => Ok(()),
            Request::SetPerfMode { mode } => backend::apply_perf_mode(self.backend.as_mut(), mode).map(|()| {
                log(&format!("模式“{}”", mode.name()));
                self.last_mode = Some(mode);
                self.saved.perf_mode = Some(mode);
                self.save();
            }),
            Request::SetChargeProfile { profile } if self.has_limit => {
                let percent = profile.limit_percent();
                self.set_charge_limit(percent)
                    .map(|()| log(&format!("充电配置“{}”：充电上限 {percent}%", profile.name())))
            }
            Request::SetChargeProfile { profile } => {
                backend::apply_charge_profile(self.backend.as_mut(), profile).map(|()| {
                    log(&format!("充电配置“{}”", profile.name()));
                    self.saved.charge_profile = Some(profile);
                    self.save();
                })
            }
            Request::SetChargeLimit { percent } => {
                self.set_charge_limit(percent).map(|()| log(&format!("充电上限 {percent}%")))
            }
            Request::SetFnLock { enabled } => self.backend.set_fn_lock(enabled),
            Request::SetFanMax { enabled } => backend::apply_fan_max(self.backend.as_mut(), enabled).map(|()| {
                log(&format!("风扇全速：{}", if enabled { "开" } else { "关" }));
                self.fan_max = enabled;
            }),
            Request::SetKbdBrightness { brightness } => {
                self.backend.set_kbd_brightness(brightness).map(|()| {
                    self.last_kbd = Some(brightness);
                    self.saved.kbd_brightness = Some(brightness);
                    self.save();
                })
            }
            Request::SetKbdColor { color } => self.backend.set_kbd_color(color).map(|()| {
                self.saved.kbd_color = Some(color);
                self.save();
            }),
            Request::SetUsbPowershare { enabled } => self.backend.set_usb_powershare(enabled).map(|()| {
                log(&format!("关机时 USB 供电：{}", if enabled { "开" } else { "关" }));
                self.saved.usb_powershare = Some(enabled);
                self.save();
            }),
            Request::SetAcAutoBoot { enabled } => self.backend.set_ac_auto_boot(enabled).map(|()| {
                log(&format!("接通电源时自动开机：{}", if enabled { "开" } else { "关" }));
                self.saved.ac_auto_boot = Some(enabled);
                self.save();
            }),
            Request::Reapply => {
                self.reapply("按请求");
                Ok(())
            }
        };
        match result {
            Ok(()) => Response::Ok { status: self.status() },
            Err(e) => {
                log(&format!("错误：{e}"));
                Response::Error { message: e.to_string() }
            }
        }
    }
}

fn log(msg: &str) {
    // 通过 systemd 启动时，stderr 会进入 journald。
    eprintln!("{msg}");
}

fn usage() -> ! {
    eprintln!(
        "用法：openrevod [--mock] [--socket 路径] [--state 路径]\n\
         \n  --mock     模拟固件（无需笔记本即可开发）\n\
         \x20 --socket   套接字路径（默认 {DEFAULT_SOCKET}）\n\
         \x20 --state    设置文件（默认 {DEFAULT_STATE}）"
    );
    std::process::exit(2)
}

/// `uniwill_wmi` 在模块加载约一秒后才建立接口，在此之前 tuxedo_io 会报
/// “不是 Uniwill”——需要等待。
const DRIVER_WAIT: Duration = Duration::from_secs(15);

fn open_driver() -> backend::Result<TuxedoIo> {
    let start = Instant::now();
    loop {
        match TuxedoIo::open() {
            Ok(b) => return Ok(b),
            Err(e) if start.elapsed() >= DRIVER_WAIT => return Err(e),
            Err(_) => thread::sleep(Duration::from_millis(500)),
        }
    }
}

/// 自启动以来的时间，包含睡眠时间（与不计入睡眠的 `Instant` 不同）。
fn boottime() -> Option<f64> {
    fs::read_to_string("/proc/uptime")
        .ok()?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

/// 监视睡眠、绕过守护进程的模式更改以及 CPU 功耗。
fn watcher(daemon: Arc<Mutex<Daemon>>) {
    let start = Instant::now();
    let base = boottime().unwrap_or(0.0);
    let mut slept = 0.0;
    let counter = EnergyCounter::open();
    let mut energy = counter.as_ref().and_then(EnergyCounter::read);
    loop {
        thread::sleep(WATCH_INTERVAL);

        let now_energy = counter.as_ref().and_then(EnergyCounter::read);
        let cpu_power = match (&counter, energy, now_energy) {
            (Some(c), Some(a), Some(b)) => c.average_w(a, b),
            _ => None,
        };
        energy = now_energy;

        let mut resumed = false;
        if let Some(now) = boottime() {
            let total_sleep = (now - base) - start.elapsed().as_secs_f64();
            resumed = total_sleep - slept > 1.0;
            slept = total_sleep;
        }

        let mut d = daemon.lock().unwrap();
        d.cpu_power_w = cpu_power;
        if resumed {
            d.reapply("睡眠恢复");
            continue;
        }
        let last = d.last_mode;
        if let Some(m) = d.current_mode().filter(|&m| Some(m) != last) {
            log(&format!("检测到模式被绕过守护进程更改：“{}”", m.name()));
            d.last_mode = Some(m);
            d.saved.perf_mode = Some(m);
            d.save();
        }
        // 通过 Fn 键设置的亮度也会在启动后恢复。
        let last_kbd = d.last_kbd;
        if let Some(b) = d.backend.kbd_backlight().ok().map(|k| k.brightness).filter(|&b| Some(b) != last_kbd) {
            d.last_kbd = Some(b);
            if last_kbd.is_some() {
                d.saved.kbd_brightness = Some(b);
                d.save();
            }
        }
    }
}

fn serve(stream: UnixStream, daemon: Arc<Mutex<Daemon>>) {
    let Ok(mut writer) = stream.try_clone() else { return };
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { break };
        let resp = match serde_json::from_str::<Request>(&line) {
            Ok(req) => daemon.lock().unwrap().handle(req),
            Err(e) => Response::Error { message: format!("无效请求：{e}") },
        };
        let mut out = serde_json::to_string(&resp).expect("serialize");
        out.push('\n');
        if writer.write_all(out.as_bytes()).is_err() {
            break;
        }
    }
}

fn main() {
    let mut mock = false;
    let mut socket = DEFAULT_SOCKET.to_string();
    let mut state = DEFAULT_STATE.to_string();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--mock" => mock = true,
            "--socket" => socket = args.next().unwrap_or_else(|| usage()),
            "--state" => state = args.next().unwrap_or_else(|| usage()),
            _ => usage(),
        }
    }

    let (mut backend, profiles_available): (Box<dyn Backend>, i32) = if mock {
        (Box::new(Mock::default()), 3)
    } else {
        let b = open_driver().unwrap_or_else(|e| {
            log(&e.to_string());
            std::process::exit(1);
        });
        let n = b.profiles_available();
        (Box::new(b), n)
    };

    let state_path = PathBuf::from(state);
    let saved: Option<Saved> = fs::read_to_string(&state_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok());
    let first_run = saved.is_none();

    let has_limit = !matches!(backend.charge_limit(), Err(backend::Error::Unsupported(_)));
    let mut daemon = Daemon {
        backend,
        profiles_available,
        has_limit,
        fan_max: false,
        saved: saved.unwrap_or_default(),
        state_path,
        sysinfo: SysInfo::read(),
        cpu_power_w: None,
        last_mode: None,
        last_kbd: None,
    };
    log(&format!("后端：{}", daemon.backend.describe()));
    if !mock && !daemon.sysinfo.is_mechrevo() {
        log(&format!(
            "警告：厂商“{}”——机型不在支持的 MECHREVO 笔记本列表中",
            daemon.sysinfo.vendor
        ));
    }

    if first_run {
        // 首次启动：记住当前设置，而不是重置它们。
        daemon.saved.perf_mode = daemon.current_mode();
        daemon.saved.charge_profile = daemon.backend.charge_profile().ok();
        daemon.save();
        daemon.last_mode = daemon.current_mode();
        log("首次启动：设置已从固件读取");
    }
    if daemon.migrate_charge_profile() || !first_run {
        daemon.reapply("启动");
    }

    let daemon = Arc::new(Mutex::new(daemon));
    {
        let d = daemon.clone();
        thread::spawn(move || watcher(d));
    }

    let _ = fs::remove_file(&socket);
    if let Some(dir) = Path::new(&socket).parent() {
        let _ = fs::create_dir_all(dir);
    }
    let listener = UnixListener::bind(&socket).unwrap_or_else(|e| {
        log(&format!("无法打开套接字 {socket}：{e}"));
        std::process::exit(1);
    });
    // 客户端以普通用户身份运行；可用的命令集合有限。
    let _ = fs::set_permissions(&socket, fs::Permissions::from_mode(0o666));
    log(&format!("正在监听 {socket}"));

    for stream in listener.incoming().flatten() {
        let d = daemon.clone();
        thread::spawn(move || serve(stream, d));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn daemon(has_limit: bool) -> Daemon {
        Daemon {
            backend: Box::new(Mock::default()),
            profiles_available: 3,
            has_limit,
            fan_max: false,
            saved: Saved::default(),
            state_path: PathBuf::from("/dev/null"),
            sysinfo: SysInfo::default(),
            cpu_power_w: None,
            last_mode: None,
            last_kbd: None,
        }
    }

    #[test]
    fn firmware_profiles_survive_unsupported_limit_and_reapply() {
        let mut d = daemon(false);
        for profile in ChargeProfile::ALL {
            let Response::Ok { status } = d.handle(Request::SetChargeProfile { profile }) else {
                panic!("cannot select {profile:?}");
            };
            assert_eq!(status.charge_profile, Some(profile));
            assert!(status.charge_limit.is_none());
            assert!(d.saved.charge_limit.is_none());
            for percent in [70, 100] {
                assert!(matches!(d.handle(Request::SetChargeLimit { percent }), Response::Error { .. }));
                assert_eq!(d.backend.charge_profile().unwrap(), profile);
                assert_eq!(d.saved.charge_profile, Some(profile));
            }
        }
        // 从支持百分比上限的主板迁移过来的状态。
        d.saved.charge_limit = Some(60);
        d.backend.set_charge_profile(ChargeProfile::HighCapacity).unwrap();
        d.reapply("test");
        assert_eq!(d.backend.charge_profile().unwrap(), ChargeProfile::Stationary);
        assert_eq!(d.backend.charge_limit().unwrap().percent, 100);
    }

    #[test]
    fn supported_limits_still_use_high_capacity() {
        let mut d = daemon(true);
        for profile in ChargeProfile::ALL {
            let Response::Ok { status } = d.handle(Request::SetChargeProfile { profile }) else {
                panic!("cannot select {profile:?}");
            };
            assert_eq!(status.charge_profile, Some(profile));
            assert_eq!(status.charge_limit.unwrap().percent, profile.limit_percent());
            assert_eq!(d.backend.charge_profile().unwrap(), ChargeProfile::HighCapacity);
        }
    }
}
