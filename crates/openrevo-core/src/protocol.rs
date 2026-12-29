//! 固件取值：性能模式与充电配置。
//!
//! 模式位于 EC 寄存器 `0x0751`。tuxedo_io 通过
//! `uw_set_performance_profile_v1` 写入：清除 `0xb0` 位，并设置 `0xa0`、
//! `0x00` 或 `0x10`。充电配置是寄存器 `0x07A6` 的第 4–5 位，由
//! tuxedo_keyboard 在 sysfs 中提供（`charging_profile`）。见 docs/HARDWARE.md。

use serde::{Deserialize, Serialize};

/// `0x0751` 中的模式位；其他位（例如 `0x40`——“风扇全速”）
/// 与模式无关。
pub const PERF_MODE_MASK: u8 = 0xb0;

/// `0x0751` 中的“风扇全速”：EC 将两个风扇都转到 200/200，且不
/// 看温度。切换模式不会改动该位，加载 tuxedo_io 会清零整个寄存器。
pub const FAN_MAX_BIT: u8 = 0x40;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PerfMode {
    /// ControlCenter 中的“办公”：WUJIE 15X 上 PL1 25 W。
    Office,
    /// “均衡”：45 W。
    Balanced,
    /// “极速”：65 W。
    Turbo,
}

impl PerfMode {
    pub const ALL: [PerfMode; 3] = [PerfMode::Office, PerfMode::Balanced, PerfMode::Turbo];

    /// `W_UW_PERF_PROF` 的参数（`enum uw_perf_profiles_v1`）。
    pub fn ioctl_value(self) -> i32 {
        match self {
            PerfMode::Office => 1,
            PerfMode::Balanced => 2,
            PerfMode::Turbo => 3,
        }
    }

    /// tuxedo_io 设置的 `0x0751` 值（仅模式位）。
    pub fn ec_bits(self) -> u8 {
        match self {
            PerfMode::Office => 0xa0,
            PerfMode::Balanced => 0x00,
            PerfMode::Turbo => 0x10,
        }
    }

    /// 由原始 `0x0751`（`R_UW_MODE`）得到模式。
    pub fn from_raw(raw: u8) -> Option<Self> {
        let bits = raw & PERF_MODE_MASK;
        Self::ALL.into_iter().find(|m| m.ec_bits() == bits)
    }

    pub fn name(self) -> &'static str {
        match self {
            PerfMode::Office => "office",
            PerfMode::Balanced => "balanced",
            PerfMode::Turbo => "turbo",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "office" | "quiet" | "silent" => Some(PerfMode::Office),
            "balanced" | "balance" => Some(PerfMode::Balanced),
            "turbo" | "performance" => Some(PerfMode::Turbo),
            _ => None,
        }
    }
}

/// 用 tuxedo_keyboard 术语表示的充电配置。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChargeProfile {
    /// 充满。
    #[default]
    HighCapacity,
    Balanced,
    /// 笔记本几乎一直插着电源。
    Stationary,
}

impl ChargeProfile {
    pub const ALL: [ChargeProfile; 3] =
        [ChargeProfile::HighCapacity, ChargeProfile::Balanced, ChargeProfile::Stationary];

    /// `charging_profile`（sysfs）中的字符串。
    pub fn name(self) -> &'static str {
        match self {
            ChargeProfile::HighCapacity => "high_capacity",
            ChargeProfile::Balanced => "balanced",
            ChargeProfile::Stationary => "stationary",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "high_capacity" | "full" | "off" => Some(ChargeProfile::HighCapacity),
            "balanced" => Some(ChargeProfile::Balanced),
            "stationary" => Some(ChargeProfile::Stationary),
            _ => None,
        }
    }

    /// 若驱动支持充电上限，则充电到百分之多少：此时
    /// 配置即为上限，固件配置保持 `high_capacity`。
    pub fn limit_percent(self) -> u8 {
        match self {
            ChargeProfile::HighCapacity => CHARGE_LIMIT_MAX,
            ChargeProfile::Balanced => 80,
            ChargeProfile::Stationary => 60,
        }
    }

    /// 由上限反推配置；`None` 表示上限为手动设置（`openrevo limit`）。
    pub fn from_limit(percent: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.limit_percent() == percent)
    }
}

/// 充电上限，%（`0x07B9`）。100 表示无上限。
pub const CHARGE_LIMIT_MIN: u8 = 40;
pub const CHARGE_LIMIT_MAX: u8 = 100;

/// 充电上限以及 EC 是否遵守它（`0x0742` 第 2 位）。没有补丁 0003 的
/// 绕过时，无论向 `0x07B9` 写多少次，EC 都不遵守上限。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChargeLimit {
    pub percent: u8,
    pub active: bool,
}

impl ChargeLimit {
    /// 上限是否真正限制充电。
    pub fn effective(self) -> bool {
        self.active && self.percent < CHARGE_LIMIT_MAX
    }

    /// 电池实际能充到百分之多少：若 EC 不遵守上限或未设置（出厂为 0），
    /// 则为 100。
    pub fn effective_percent(self) -> u8 {
        if self.effective() && self.percent > 0 {
            self.percent
        } else {
            CHARGE_LIMIT_MAX
        }
    }
}

/// EC 将电池充到的电压。EC 按“衰减”以每节 50–250 mV 的
/// 步长降低它（见 docs/RESEARCH.md）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChargeVoltage {
    /// EC 目标电压，mV。
    pub charge_mv: u16,
    /// 电池请求的满电电压，mV。
    pub full_mv: u16,
    pub cells: u8,
}

impl ChargeVoltage {
    /// 每节衰减量，mV。
    pub fn derating_per_cell(self) -> u16 {
        (self.full_mv - self.charge_mv) / u16::from(self.cells.max(1))
    }
}

/// 键盘背光（`/sys/class/leds/*:kbd_backlight`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KbdBacklight {
    /// 0 表示关闭。
    pub brightness: u8,
    pub max_brightness: u8,
    /// RGB 背光时的颜色；`None` 表示单色。
    pub color: Option<[u8; 3]>,
}

/// 预设背光颜色：名称与 RGB。
pub const KBD_COLORS: [(&str, [u8; 3]); 8] = [
    ("white", [255, 255, 255]),
    ("red", [255, 0, 0]),
    ("orange", [255, 96, 0]),
    ("yellow", [255, 200, 0]),
    ("green", [0, 255, 0]),
    ("cyan", [0, 255, 255]),
    ("blue", [0, 0, 255]),
    ("purple", [160, 0, 255]),
];

/// 按 [`KBD_COLORS`] 中的名称或 `RRGGBB` / `#RRGGBB` 解析颜色。
pub fn parse_kbd_color(s: &str) -> Option<[u8; 3]> {
    if let Some((_, c)) = KBD_COLORS.iter().find(|(n, _)| *n == s) {
        return Some(*c);
    }
    let hex = s.strip_prefix('#').unwrap_or(s);
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let ch = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([ch(0)?, ch(2)?, ch(4)?])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perf_mode_from_ec() {
        assert_eq!(PerfMode::from_raw(0x00), Some(PerfMode::Balanced));
        assert_eq!(PerfMode::from_raw(0xa0), Some(PerfMode::Office));
        assert_eq!(PerfMode::from_raw(0x10), Some(PerfMode::Turbo));
        // “风扇全速”不改变模式。
        assert_eq!(PerfMode::from_raw(0x50), Some(PerfMode::Turbo));
        // 0x80 位在没有 0x20 时 tuxedo_io 不会设置。
        assert_eq!(PerfMode::from_raw(0x80), None);
    }

    #[test]
    fn names_round_trip() {
        for m in PerfMode::ALL {
            assert_eq!(PerfMode::from_name(m.name()), Some(m));
        }
        for p in ChargeProfile::ALL {
            assert_eq!(ChargeProfile::from_name(p.name()), Some(p));
            assert_eq!(ChargeProfile::from_limit(p.limit_percent()), Some(p));
        }
    }

    #[test]
    fn charge_voltage_derating() {
        let v = ChargeVoltage { charge_mv: 16800, full_mv: 17800, cells: 4 };
        assert_eq!(v.derating_per_cell(), 250);
    }

    #[test]
    fn kbd_colors() {
        assert_eq!(parse_kbd_color("red"), Some([255, 0, 0]));
        assert_eq!(parse_kbd_color("#00ff80"), Some([0, 255, 128]));
        assert_eq!(parse_kbd_color("00FF80"), Some([0, 255, 128]));
        assert_eq!(parse_kbd_color("12345"), None);
        assert_eq!(parse_kbd_color("zz0000"), None);
    }

    #[test]
    fn effective_limit() {
        // 出厂：0x07B9 = 0，EC 不遵守上限。
        assert_eq!(ChargeLimit { percent: 0, active: false }.effective_percent(), 100);
        assert_eq!(ChargeLimit { percent: 60, active: false }.effective_percent(), 100);
        assert_eq!(ChargeLimit { percent: 60, active: true }.effective_percent(), 60);
        assert_eq!(ChargeProfile::from_limit(70), None);
    }
}
