//! 固件访问：`/dev/tuxedo_io`（ioctl）与 sysfs tuxedo_keyboard，
//! 或无笔记本时的开发用模拟。

use std::fs::{self, File, OpenOptions};
use std::os::fd::AsRawFd;

use crate::ec_window::EcWindow;
use crate::protocol::{ChargeLimit, ChargeProfile, ChargeVoltage, KbdBacklight, PerfMode, CHARGE_LIMIT_MAX, CHARGE_LIMIT_MIN, FAN_MAX_BIT};

pub const TUXEDO_IO: &str = "/dev/tuxedo_io";
const PLATFORM: &str = "/sys/devices/platform/tuxedo_keyboard";

#[derive(Debug, Clone)]
pub enum Error {
    /// 无驱动、无文件，ioctl 失败。
    Io(String),
    /// 驱动存在，但未为当前型号启用该功能。
    Unsupported(String),
    /// 固件接受了写入，但值未改变。
    NotApplied(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) | Error::Unsupported(e) | Error::NotApplied(e) => f.write_str(e),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub trait Backend: Send {
    fn describe(&self) -> String;
    /// 原始 `0x0751`。
    fn perf_mode_raw(&mut self) -> Result<u8>;
    fn set_perf_mode(&mut self, mode: PerfMode) -> Result<()>;
    fn charge_profile(&mut self) -> Result<ChargeProfile>;
    fn set_charge_profile(&mut self, profile: ChargeProfile) -> Result<()>;
    fn fn_lock(&mut self) -> Result<bool>;
    fn set_fn_lock(&mut self, enabled: bool) -> Result<()>;
    /// EC 的 0 或 1 号风扇转速，0–200。
    fn fan_raw(&mut self, fan: u8) -> Result<u8>;
    /// EC 据此调节风扇的 CPU 温度，°C。
    fn ec_cpu_temp(&mut self) -> Result<u8>;
    fn charge_limit(&mut self) -> Result<ChargeLimit>;
    /// 写入 `0x07B9`；EC 仅会在 [`Backend::unlock_charge_limit`] 之后开始遵守它。
    fn set_charge_limit(&mut self, percent: u8) -> Result<()>;
    /// 绕过 MECHREVO 出厂缺陷（补丁 0003）：EC 才会启用上限。
    /// 约需 2 秒。
    fn unlock_charge_limit(&mut self) -> Result<()>;
    /// “风扇全速”（`0x0751` 的 `0x40` 位）。
    fn fan_max(&mut self) -> Result<bool>;
    fn set_fan_max(&mut self, enabled: bool) -> Result<()>;
    fn kbd_backlight(&mut self) -> Result<KbdBacklight>;
    fn set_kbd_brightness(&mut self, brightness: u8) -> Result<()>;
    fn set_kbd_color(&mut self, color: [u8; 3]) -> Result<()>;
    /// 关机状态下的 USB 供电。
    fn usb_powershare(&mut self) -> Result<bool>;
    fn set_usb_powershare(&mut self, enabled: bool) -> Result<()>;
    /// 接通电源时自动开机。
    fn ac_auto_boot(&mut self) -> Result<bool>;
    fn set_ac_auto_boot(&mut self, enabled: bool) -> Result<()>;
    /// 电池循环次数（EC 从电池控制器读取；sysfs 为 0）。
    fn battery_cycles(&mut self) -> Result<u16>;
    /// EC 充到的电压以及电池请求的电压。
    fn charge_voltage(&mut self) -> Result<ChargeVoltage>;
}

// --- tuxedo_io ---------------------------------------------------------------

// tuxedo_io_ioctl.h：参数声明为 `int32_t*`，因此 ioctl 编号中
// 编入的是指针大小（8 字节），而不是 int32。
const IOCTL_MAGIC: u64 = 0xEC;
const MAGIC_READ_UW: u64 = IOCTL_MAGIC + 3;
const MAGIC_WRITE_UW: u64 = IOCTL_MAGIC + 4;
const PTR_SIZE: u64 = std::mem::size_of::<*const i32>() as u64;

const fn ior(ty: u64, nr: u64) -> u64 {
    (2 << 30) | (PTR_SIZE << 16) | (ty << 8) | nr
}
const fn iow(ty: u64, nr: u64) -> u64 {
    (1 << 30) | (PTR_SIZE << 16) | (ty << 8) | nr
}

const R_HWCHECK_UW: u64 = ior(IOCTL_MAGIC, 0x06);
const R_UW_FANSPEED: u64 = ior(MAGIC_READ_UW, 0x10);
const R_UW_FANSPEED2: u64 = ior(MAGIC_READ_UW, 0x11);
const R_UW_FAN_TEMP: u64 = ior(MAGIC_READ_UW, 0x12);
const R_UW_MODE: u64 = ior(MAGIC_READ_UW, 0x14);
const R_UW_PROFS_AVAILABLE: u64 = ior(MAGIC_READ_UW, 0x21);
const W_UW_MODE: u64 = iow(MAGIC_WRITE_UW, 0x12);
const W_UW_PERF_PROF: u64 = iow(MAGIC_WRITE_UW, 0x18);
// 补丁 0003。
const R_UW_CHARGE_LIMIT: u64 = ior(MAGIC_READ_UW, 0x40);
const R_UW_CHARGE_LIMIT_ACTIVE: u64 = ior(MAGIC_READ_UW, 0x41);
const W_UW_CHARGE_LIMIT: u64 = iow(MAGIC_WRITE_UW, 0x40);
// _IO：无参数，编号中大小为 0。
const W_UW_CHARGE_LIMIT_UNLOCK: u64 = (MAGIC_WRITE_UW << 8) | 0x41;

pub struct TuxedoIo {
    dev: File,
    profiles: i32,
    /// EC 内存窗口，只读；仅 MECHREVO 可用。
    ec: Option<EcWindow>,
}

impl TuxedoIo {
    pub fn open() -> Result<Self> {
        let dev = OpenOptions::new().read(true).write(true).open(TUXEDO_IO).map_err(|e| {
            Error::Io(format!(
                "未找到 {TUXEDO_IO}（{e}）：tuxedo_io 模块未加载或驱动未针对此内核编译"
            ))
        })?;
        // EC 窗口地址仅 MECHREVO 固件已知。
        let ec = if crate::sysinfo::SysInfo::read().is_mechrevo() { EcWindow::open().ok() } else { None };
        let mut b = TuxedoIo { dev, profiles: 0, ec };
        if b.read(R_HWCHECK_UW)? != 1 {
            return Err(Error::Io("tuxedo_io 未找到 Uniwill 接口：这不是 Uniwill 平台的笔记本".into()));
        }
        b.profiles = b.read(R_UW_PROFS_AVAILABLE)?;
        Ok(b)
    }

    /// 该主板驱动已启用的模式数量（0 表示主板不在列表中）。
    pub fn profiles_available(&self) -> i32 {
        self.profiles
    }

    fn ec_window(&self) -> Result<&EcWindow> {
        self.ec.as_ref().ok_or_else(|| Error::Unsupported("EC 内存窗口不可用".into()))
    }

    fn read(&mut self, req: u64) -> Result<i32> {
        let mut v: i32 = 0;
        // 安全：驱动向参数写入一个 int32（copy_to_user sizeof(result)）。
        let rc = unsafe { libc::ioctl(self.dev.as_raw_fd(), req as _, &mut v as *mut i32) };
        if rc < 0 {
            return Err(ioctl_error(req));
        }
        Ok(v)
    }

    fn write(&mut self, req: u64, v: i32) -> Result<()> {
        // 安全：驱动从参数读取一个 int32（copy_from_user）。
        let rc = unsafe { libc::ioctl(self.dev.as_raw_fd(), req as _, &v as *const i32) };
        if rc < 0 {
            return Err(ioctl_error(req));
        }
        Ok(())
    }
}

fn ioctl_error(req: u64) -> Error {
    let e = std::io::Error::last_os_error();
    match e.raw_os_error() {
        // 未打补丁 0003 的驱动（ENOTTY）或主板不在其列表中（EOPNOTSUPP）。
        Some(libc::ENOTTY) | Some(libc::EOPNOTSUPP) => {
            Error::Unsupported(format!("ioctl {req:#x}: 驱动不支持此型号的该功能（{e}）"))
        }
        _ => Error::Io(format!("ioctl {req:#x}: {e}")),
    }
}

fn sysfs_read(path: &str) -> Result<String> {
    fs::read_to_string(path)
        .map(|s| s.trim().to_string())
        .map_err(|e| Error::Io(format!("{path}: {e}")))
}

fn sysfs_write(path: &str, value: &str) -> Result<()> {
    fs::write(path, value).map_err(|e| Error::Io(format!("{path}: {e}")))
}

fn charging_profile_path() -> String {
    format!("{PLATFORM}/charging_profile/charging_profile")
}

/// 键盘背光：`rgb:kbd_backlight` 或 `white:kbd_backlight`。
fn kbd_led_dir() -> Result<String> {
    let none = || Error::Unsupported("在 /sys/class/leds 中未找到键盘背光".into());
    let mut dirs: Vec<String> = fs::read_dir("/sys/class/leds")
        .map_err(|_| none())?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(":kbd_backlight"))
        .collect();
    dirs.sort();
    dirs.first().map(|n| format!("/sys/class/leds/{n}")).ok_or_else(none)
}

fn sysfs_bool(path: &str) -> Result<bool> {
    let s = sysfs_read(path).map_err(|_| Error::Unsupported(format!("缺少 {path}")))?;
    Ok(s == "1")
}

fn fn_lock_path() -> String {
    format!("{PLATFORM}/fn_lock")
}

impl Backend for TuxedoIo {
    fn describe(&self) -> String {
        format!("tuxedo_io ({} 种模式)", self.profiles)
    }

    fn perf_mode_raw(&mut self) -> Result<u8> {
        Ok(self.read(R_UW_MODE)? as u8)
    }

    fn set_perf_mode(&mut self, mode: PerfMode) -> Result<()> {
        // 若主板不在驱动列表中，驱动会静默忽略写入。
        if self.profiles < 3 {
            return Err(Error::Unsupported(
                "驱动未为此主板启用模式（需要带其名称的补丁，见 docs/HARDWARE.md）".into(),
            ));
        }
        self.write(W_UW_PERF_PROF, mode.ioctl_value())
    }

    fn charge_profile(&mut self) -> Result<ChargeProfile> {
        let path = charging_profile_path();
        let s = sysfs_read(&path).map_err(|_| Error::Unsupported("驱动不支持此型号的充电配置".into()))?;
        ChargeProfile::from_name(&s).ok_or_else(|| Error::Io(format!("未知的充电配置「{s}」")))
    }

    fn set_charge_profile(&mut self, profile: ChargeProfile) -> Result<()> {
        sysfs_write(&charging_profile_path(), profile.name())
    }

    fn fn_lock(&mut self) -> Result<bool> {
        Ok(sysfs_read(&fn_lock_path())? == "1")
    }

    fn set_fn_lock(&mut self, enabled: bool) -> Result<()> {
        sysfs_write(&fn_lock_path(), if enabled { "1" } else { "0" })
    }

    fn fan_raw(&mut self, fan: u8) -> Result<u8> {
        let req = if fan == 0 { R_UW_FANSPEED } else { R_UW_FANSPEED2 };
        Ok(self.read(req)?.clamp(0, 255) as u8)
    }

    fn ec_cpu_temp(&mut self) -> Result<u8> {
        Ok(self.read(R_UW_FAN_TEMP)?.clamp(0, 255) as u8)
    }

    fn charge_limit(&mut self) -> Result<ChargeLimit> {
        Ok(ChargeLimit {
            percent: self.read(R_UW_CHARGE_LIMIT)?.clamp(0, 127) as u8,
            active: self.read(R_UW_CHARGE_LIMIT_ACTIVE)? != 0,
        })
    }

    fn set_charge_limit(&mut self, percent: u8) -> Result<()> {
        self.write(W_UW_CHARGE_LIMIT, percent as i32)
    }

    fn unlock_charge_limit(&mut self) -> Result<()> {
        // 安全：_IO 无参数。
        let rc = unsafe { libc::ioctl(self.dev.as_raw_fd(), W_UW_CHARGE_LIMIT_UNLOCK as _) };
        if rc < 0 {
            return Err(ioctl_error(W_UW_CHARGE_LIMIT_UNLOCK));
        }
        Ok(())
    }

    fn fan_max(&mut self) -> Result<bool> {
        Ok(self.perf_mode_raw()? & FAN_MAX_BIT != 0)
    }

    fn kbd_backlight(&mut self) -> Result<KbdBacklight> {
        let dir = kbd_led_dir()?;
        let num = |f: &str| -> Result<u8> {
            let s = sysfs_read(&format!("{dir}/{f}"))?;
            s.parse().map_err(|_| Error::Io(format!("{dir}/{f}: «{s}»")))
        };
        // multi_intensity 仅 RGB 才有：「R G B」。
        let color = sysfs_read(&format!("{dir}/multi_intensity")).ok().and_then(|s| {
            let v: Vec<u8> = s.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            <[u8; 3]>::try_from(v).ok()
        });
        Ok(KbdBacklight { brightness: num("brightness")?, max_brightness: num("max_brightness")?, color })
    }

    fn set_kbd_brightness(&mut self, brightness: u8) -> Result<()> {
        sysfs_write(&format!("{}/brightness", kbd_led_dir()?), &brightness.to_string())
    }

    fn set_kbd_color(&mut self, [r, g, b]: [u8; 3]) -> Result<()> {
        let path = format!("{}/multi_intensity", kbd_led_dir()?);
        if fs::metadata(&path).is_err() {
            return Err(Error::Unsupported("背光为单色".into()));
        }
        // led-class-multicolor 立即以当前亮度应用颜色。
        sysfs_write(&path, &format!("{r} {g} {b}"))
    }

    fn usb_powershare(&mut self) -> Result<bool> {
        sysfs_bool(&format!("{PLATFORM}/usb_powershare/usb_powershare"))
    }

    fn set_usb_powershare(&mut self, enabled: bool) -> Result<()> {
        sysfs_write(&format!("{PLATFORM}/usb_powershare/usb_powershare"), if enabled { "1" } else { "0" })
    }

    fn ac_auto_boot(&mut self) -> Result<bool> {
        sysfs_bool(&format!("{PLATFORM}/ac_auto_boot/ac_auto_boot"))
    }

    fn set_ac_auto_boot(&mut self, enabled: bool) -> Result<()> {
        sysfs_write(&format!("{PLATFORM}/ac_auto_boot/ac_auto_boot"), if enabled { "1" } else { "0" })
    }

    fn battery_cycles(&mut self) -> Result<u16> {
        self.ec_window()?.battery_cycles().ok_or_else(|| Error::Io("EC 未返回循环次数".into()))
    }

    fn charge_voltage(&mut self) -> Result<ChargeVoltage> {
        self.ec_window()?
            .charge_voltage()
            .ok_or_else(|| Error::Io("EC 返回的充电电压不合理".into()))
    }

    fn set_fan_max(&mut self, enabled: bool) -> Result<()> {
        // W_UW_MODE 写入整个 0x0751：模式位取当前值。
        let raw = self.perf_mode_raw()?;
        let next = if enabled { raw | FAN_MAX_BIT } else { raw & !FAN_MAX_BIT };
        self.write(W_UW_MODE, next as i32)
    }
}

// --- 模拟 ----------------------------------------------------------------

/// 行为与刷了补丁驱动的 WUJIE 15X 一致。
pub struct Mock {
    mode_raw: u8,
    charge: ChargeProfile,
    fn_lock: bool,
    /// 出厂状态：0x07B9 可写入，但 EC 不遵守。
    limit: ChargeLimit,
    kbd: KbdBacklight,
    usb_powershare: bool,
    ac_auto_boot: bool,
    tick: u32,
}

impl Default for Mock {
    fn default() -> Self {
        // tuxedo_io 加载时设为“均衡”。
        Mock {
            mode_raw: 0x00,
            charge: ChargeProfile::HighCapacity,
            fn_lock: false,
            limit: ChargeLimit { percent: 100, active: false },
            // tuxedo_keyboard 加载时关闭背光。
            kbd: KbdBacklight { brightness: 0, max_brightness: 4, color: Some([255, 255, 255]) },
            usb_powershare: false,
            ac_auto_boot: false,
            tick: 0,
        }
    }
}

impl Backend for Mock {
    fn describe(&self) -> String {
        "mock (模拟 WUJIE 15X)".into()
    }

    fn perf_mode_raw(&mut self) -> Result<u8> {
        Ok(self.mode_raw)
    }

    fn set_perf_mode(&mut self, mode: PerfMode) -> Result<()> {
        self.mode_raw = (self.mode_raw & !crate::protocol::PERF_MODE_MASK) | mode.ec_bits();
        Ok(())
    }

    fn charge_profile(&mut self) -> Result<ChargeProfile> {
        Ok(self.charge)
    }

    fn set_charge_profile(&mut self, profile: ChargeProfile) -> Result<()> {
        self.charge = profile;
        Ok(())
    }

    fn fn_lock(&mut self) -> Result<bool> {
        Ok(self.fn_lock)
    }

    fn set_fn_lock(&mut self, enabled: bool) -> Result<()> {
        self.fn_lock = enabled;
        Ok(())
    }

    fn fan_raw(&mut self, fan: u8) -> Result<u8> {
        self.tick = self.tick.wrapping_add(1);
        if self.mode_raw & FAN_MAX_BIT != 0 {
            return Ok(200);
        }
        let base = match PerfMode::from_raw(self.mode_raw) {
            Some(PerfMode::Office) => 40,
            Some(PerfMode::Turbo) => 140,
            _ => 80,
        };
        Ok(base + (self.tick % 10) as u8 + fan * 5)
    }

    fn ec_cpu_temp(&mut self) -> Result<u8> {
        Ok(48)
    }

    fn charge_limit(&mut self) -> Result<ChargeLimit> {
        Ok(self.limit)
    }

    fn set_charge_limit(&mut self, percent: u8) -> Result<()> {
        if !(1..=100).contains(&percent) {
            return Err(Error::Io("ioctl: Invalid argument".into()));
        }
        self.limit.percent = percent;
        Ok(())
    }

    fn unlock_charge_limit(&mut self) -> Result<()> {
        self.limit.active = true;
        Ok(())
    }

    fn fan_max(&mut self) -> Result<bool> {
        Ok(self.mode_raw & FAN_MAX_BIT != 0)
    }

    fn set_fan_max(&mut self, enabled: bool) -> Result<()> {
        self.mode_raw = if enabled { self.mode_raw | FAN_MAX_BIT } else { self.mode_raw & !FAN_MAX_BIT };
        Ok(())
    }

    fn kbd_backlight(&mut self) -> Result<KbdBacklight> {
        Ok(self.kbd)
    }

    fn set_kbd_brightness(&mut self, brightness: u8) -> Result<()> {
        if brightness > self.kbd.max_brightness {
            return Err(Error::Io("brightness: Invalid argument".into()));
        }
        self.kbd.brightness = brightness;
        Ok(())
    }

    fn set_kbd_color(&mut self, color: [u8; 3]) -> Result<()> {
        self.kbd.color = Some(color);
        Ok(())
    }

    fn usb_powershare(&mut self) -> Result<bool> {
        Ok(self.usb_powershare)
    }

    fn set_usb_powershare(&mut self, enabled: bool) -> Result<()> {
        self.usb_powershare = enabled;
        Ok(())
    }

    fn ac_auto_boot(&mut self) -> Result<bool> {
        Ok(self.ac_auto_boot)
    }

    fn battery_cycles(&mut self) -> Result<u16> {
        Ok(121)
    }

    fn charge_voltage(&mut self) -> Result<ChargeVoltage> {
        // 与 WUJIE 15X 相同：固件缺陷会移除每节最大 250 mV。
        Ok(ChargeVoltage { charge_mv: 16800, full_mv: 17800, cells: 4 })
    }

    fn set_ac_auto_boot(&mut self, enabled: bool) -> Result<()> {
        self.ac_auto_boot = enabled;
        Ok(())
    }
}

/// 写入模式并确认 EC 已接受。
pub fn apply_perf_mode(b: &mut dyn Backend, mode: PerfMode) -> Result<()> {
    b.set_perf_mode(mode)?;
    let raw = b.perf_mode_raw()?;
    if PerfMode::from_raw(raw) != Some(mode) {
        return Err(Error::NotApplied(format!(
            "模式「{}」未启用：EC 报告 0x{raw:02x}",
            mode.name()
        )));
    }
    Ok(())
}

pub fn apply_charge_profile(b: &mut dyn Backend, profile: ChargeProfile) -> Result<()> {
    b.set_charge_profile(profile)?;
    let now = b.charge_profile()?;
    if now != profile {
        return Err(Error::NotApplied(format!(
            "充电配置「{}」未启用：当前为「{}」",
            profile.name(),
            now.name()
        )));
    }
    Ok(())
}

/// 设置充电上限，若 EC 尚未遵守则通过绕过启用。
/// 100 表示无上限：无需绕过。
pub fn apply_charge_limit(b: &mut dyn Backend, percent: u8) -> Result<()> {
    if !(CHARGE_LIMIT_MIN..=CHARGE_LIMIT_MAX).contains(&percent) {
        return Err(Error::Io(format!(
            "充电上限 {percent}%：允许范围为 {CHARGE_LIMIT_MIN} 到 {CHARGE_LIMIT_MAX}"
        )));
    }
    b.set_charge_limit(percent)?;
    if percent < CHARGE_LIMIT_MAX && !b.charge_limit()?.active {
        b.unlock_charge_limit()?;
    }
    let now = b.charge_limit()?;
    if now.percent != percent {
        return Err(Error::NotApplied(format!(
            "充电上限 {percent}% 未写入：EC 报告 {}%",
            now.percent
        )));
    }
    if percent < CHARGE_LIMIT_MAX && !now.active {
        return Err(Error::NotApplied(format!(
            "充电上限 {percent}% 已写入，但 EC 未启用它（0x0742 第 2 位 = 0）"
        )));
    }
    Ok(())
}

pub fn apply_fan_max(b: &mut dyn Backend, enabled: bool) -> Result<()> {
    b.set_fan_max(enabled)?;
    if b.fan_max()? != enabled {
        return Err(Error::NotApplied(format!(
            "风扇全速：EC 未{}",
            if enabled { "开启" } else { "关闭" }
        )));
    }
    Ok(())
}

/// 风扇转速百分比（EC 计为 0 到 200）。
pub fn fan_percent(raw: u8) -> u8 {
    ((raw as u32 * 100 + 100) / 200).min(100) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ioctl_numbers_match_python_probe() {
        // 已与笔记本上的 Python 调用核对（见 docs/HARDWARE.md）。
        assert_eq!(R_UW_MODE, 0x8008_ef14);
        assert_eq!(W_UW_PERF_PROF, 0x4008_f018);
        // _IOR(0xef, 0x40, int32_t*), _IO(0xf0, 0x41).
        assert_eq!(R_UW_CHARGE_LIMIT, 0x8008_ef40);
        assert_eq!(W_UW_CHARGE_LIMIT_UNLOCK, 0x0000_f041);
        assert_eq!(W_UW_MODE, 0x4008_f012);
    }

    #[test]
    fn fan_max_keeps_mode() {
        let mut m = Mock::default();
        apply_perf_mode(&mut m, PerfMode::Turbo).unwrap();
        apply_fan_max(&mut m, true).unwrap();
        // 切换模式不会清除风扇位，反之亦然。
        apply_perf_mode(&mut m, PerfMode::Office).unwrap();
        assert!(m.fan_max().unwrap());
        apply_fan_max(&mut m, false).unwrap();
        assert_eq!(PerfMode::from_raw(m.perf_mode_raw().unwrap()), Some(PerfMode::Office));
    }

    #[test]
    fn charge_limit_unlocks_once() {
        let mut m = Mock::default();
        apply_charge_limit(&mut m, 80).unwrap();
        assert_eq!(m.charge_limit().unwrap(), ChargeLimit { percent: 80, active: true });
        apply_charge_limit(&mut m, 100).unwrap();
        assert!(!m.charge_limit().unwrap().effective());
        assert!(apply_charge_limit(&mut m, 10).is_err());
    }

    #[test]
    fn mock_round_trip() {
        let mut m = Mock::default();
        for mode in PerfMode::ALL {
            apply_perf_mode(&mut m, mode).unwrap();
        }
        apply_charge_profile(&mut m, ChargeProfile::Stationary).unwrap();
        assert_eq!(m.charge_profile().unwrap(), ChargeProfile::Stationary);
    }

    #[test]
    fn fan_percent_range() {
        assert_eq!(fan_percent(0), 0);
        assert_eq!(fan_percent(100), 50);
        assert_eq!(fan_percent(200), 100);
        assert_eq!(fan_percent(255), 100);
    }
}
