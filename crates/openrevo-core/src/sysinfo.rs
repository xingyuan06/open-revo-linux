//! 来自 DMI 的系统信息。

use std::fs;

use serde::{Deserialize, Serialize};

use crate::protocol::PerfMode;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SysInfo {
    pub vendor: String,
    pub product: String,
    pub board: String,
    pub sku: String,
    pub bios_version: String,
    pub bios_date: String,
    pub ec_version: String,
    /// 只能从 root 读取，因此由守护进程填充。
    pub serial: String,
}

/// 该模式下实测的 CPU 功耗：（长时、短时），W。
pub type ModeLimits = (u32, u32);

fn dmi(name: &str) -> String {
    fs::read_to_string(format!("/sys/class/dmi/id/{name}"))
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

/// MECHREVO WUJIE 15X（Ryzen 7 8845HS）主板——与 TUXEDO
/// InfinityBook Pro Gen9 AMD（`GXxHRXx`）是同一平台。
pub const BOARD_WUJIE15X: &str = "WUJIE15-GX5HRXG";

impl SysInfo {
    pub fn read() -> Self {
        Self {
            vendor: dmi("sys_vendor"),
            product: dmi("product_name"),
            board: dmi("board_name"),
            sku: dmi("product_sku"),
            bios_version: dmi("bios_version"),
            bios_date: dmi("bios_date"),
            ec_version: dmi("ec_firmware_release"),
            serial: dmi("product_serial"),
        }
    }

    pub fn is_mechrevo(&self) -> bool {
        self.vendor.to_lowercase().contains("mechrevo")
    }

    pub fn is_wujie15x(&self) -> bool {
        self.board == BOARD_WUJIE15X
    }

    pub fn is_wujie15x_pro(&self) -> bool {
        self.vendor == "MECHREVO" && self.board == "WUJIE Series-X5SP4NAG"
    }

    /// 来自 USB-C PD 100 W 的 stress-ng 实测（docs/HARDWARE.md）。
    pub fn mode_limits(&self, mode: PerfMode) -> Option<ModeLimits> {
        if !self.is_wujie15x() && !self.is_wujie15x_pro() {
            return None;
        }
        Some(match mode {
            PerfMode::Office => (25, 30),
            PerfMode::Balanced => (45, 50),
            PerfMode::Turbo => (65, 70),
        })
    }

    /// 使用电池时，即使模式位相同，固件也可能改变功率。
    pub fn battery_mode_limits(&self, mode: PerfMode) -> Option<ModeLimits> {
        if !self.is_wujie15x_pro() {
            return None;
        }
        Some(match mode {
            PerfMode::Office => (25, 30),
            PerfMode::Balanced => (35, 40),
            PerfMode::Turbo => (54, 60),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(name: &str) -> SysInfo {
        SysInfo { vendor: "MECHREVO".into(), board: name.into(), ..SysInfo::default() }
    }

    #[test]
    fn wujie_modes_do_not_depend_on_firmware_versions() {
        for (bios, ec) in [
            ("N.1.10MRO07", "1.3"),
            ("N.1.20MRO17", "1.20"),
            ("N.1.14MRO50", "2.12"),
            ("unknown", "9.99"),
            ("", ""),
        ] {
            for name in [BOARD_WUJIE15X, "WUJIE Series-X5SP4NAG"] {
                let info = SysInfo {
                    bios_version: bios.into(),
                    ec_version: ec.into(),
                    ..board(name)
                };
                assert_eq!(info.mode_limits(PerfMode::Office), Some((25, 30)));
                assert_eq!(info.mode_limits(PerfMode::Balanced), Some((45, 50)));
                assert_eq!(info.mode_limits(PerfMode::Turbo), Some((65, 70)));
                if name == BOARD_WUJIE15X {
                    for mode in PerfMode::ALL {
                        assert_eq!(info.battery_mode_limits(mode), None);
                    }
                } else {
                    assert_eq!(info.battery_mode_limits(PerfMode::Office), Some((25, 30)));
                    assert_eq!(info.battery_mode_limits(PerfMode::Balanced), Some((35, 40)));
                    assert_eq!(info.battery_mode_limits(PerfMode::Turbo), Some((54, 60)));
                }
            }
        }
    }

    #[test]
    fn unrelated_boards_have_no_wujie_measurements() {
        for other in [
            board("WUJIE15-GX5HRXGX"),
            board("WUJIE Series-X5SP4NAGX"),
            board("KUANGSHI-JIGUANG Series-X6xx57TW"),
            SysInfo { vendor: "OTHER".into(), ..board("WUJIE Series-X5SP4NAG") },
        ] {
            for mode in PerfMode::ALL {
                assert_eq!(other.mode_limits(mode), None);
                assert_eq!(other.battery_mode_limits(mode), None);
            }
        }
    }
}
