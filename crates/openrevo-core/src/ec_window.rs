//! EC 内存窗口（H2RAM）——只读。
//!
//! 主机可在物理地址 `0xFED50000` 处看到 EC 内存的前 4 KiB
//! （DSDT 中为 `ECMG`，`/proc/iomem` 中为 `INOU0000`）；Windows 下的
//! ControlCenter 也是这样读取的。tuxedo_io 没有的数据从这里获取：
//! 电池循环次数，以及 EC 给电池充电的目标电压。映射为只读
//! （`PROT_READ`），无法通过它写入。地址来自对 EC 2.12
//! 固件的分析（ec_reverse），见 docs/RESEARCH.md。

use std::fs::OpenOptions;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;

use crate::protocol::ChargeVoltage;

const BASE: libc::off_t = 0xFED5_0000;
const SIZE: usize = 0x1000;

/// 电池充电基准电压，mV，big-endian。
const FULL_VOLTAGE: usize = 0x030E;
/// EC 在按“损耗”下调后的目标值，mV，little-endian。
const CHARGE_VOLTAGE: usize = 0x0522;
/// 第 7:6 位——电芯串数。
const CELLS: usize = 0x0491;
/// 电池控制器给出的循环次数，little-endian。
const CYCLES: usize = 0x04A6;
/// 额定容量，mA·h，little-endian——用于校验窗口是否正确。
const DESIGN_CAPACITY: usize = 0x0402;

pub struct EcWindow {
    ptr: *const u8,
}

// 安全：只读映射，通过逐字节 volatile 读取访问。
unsafe impl Send for EcWindow {}

impl EcWindow {
    pub fn open() -> Result<Self, String> {
        let f = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_SYNC)
            .open("/dev/mem")
            .map_err(|e| format!("/dev/mem: {e}"))?;
        // 安全：新建映射，长度与偏移均按页对齐。
        let ptr = unsafe {
            libc::mmap(std::ptr::null_mut(), SIZE, libc::PROT_READ, libc::MAP_SHARED, f.as_raw_fd(), BASE)
        };
        if ptr == libc::MAP_FAILED {
            return Err(format!("EC 窗口 {BASE:#x}：{}", std::io::Error::last_os_error()));
        }
        let w = EcWindow { ptr: ptr as *const u8 };
        // 已关闭或他人的窗口读出来是 0xFF。
        let design = w.le(DESIGN_CAPACITY);
        if design == 0 || design == 0xFFFF {
            return Err(format!("EC 窗口 {BASE:#x} 不像 MECHREVO（额定容量 {design:#x}）"));
        }
        Ok(w)
    }

    fn byte(&self, addr: usize) -> u8 {
        assert!(addr < SIZE);
        // 安全：addr 位于映射内；MMIO —— 使用 volatile 读取。
        unsafe { self.ptr.add(addr).read_volatile() }
    }

    fn le(&self, addr: usize) -> u16 {
        u16::from(self.byte(addr)) | u16::from(self.byte(addr + 1)) << 8
    }

    fn be(&self, addr: usize) -> u16 {
        u16::from(self.byte(addr)) << 8 | u16::from(self.byte(addr + 1))
    }

    pub fn battery_cycles(&self) -> Option<u16> {
        Some(self.le(CYCLES)).filter(|&c| c < 10_000)
    }

    /// 若数值不可信（没有电池、其他固件），返回 `None`。
    pub fn charge_voltage(&self) -> Option<ChargeVoltage> {
        let cells = match self.byte(CELLS) >> 6 {
            0b11 => 4,
            0b10 => 3,
            _ => return None,
        };
        let full_mv = self.be(FULL_VOLTAGE);
        let charge_mv = self.le(CHARGE_VOLTAGE);
        // 每个电芯 3–4.6 V；目标不高于基准。
        let per_cell = |mv: u16| (3000..=4600).contains(&(u32::from(mv) / cells));
        (per_cell(full_mv) && per_cell(charge_mv) && charge_mv <= full_mv)
            .then_some(ChargeVoltage { charge_mv, full_mv, cells: cells as u8 })
    }
}

impl Drop for EcWindow {
    fn drop(&mut self) {
        // 安全：与 open() 中的映射相同。
        unsafe { libc::munmap(self.ptr as *mut libc::c_void, SIZE) };
    }
}
