//! 在 Linux 下通过带 MECHREVO 补丁的 tuxedo-drivers 驱动
//! 管理 MECHREVO 笔记本（Uniwill / TongFang 平台）。

pub mod acpi_events;
pub mod backend;
pub mod ec_window;
pub mod ipc;
pub mod power;
pub mod protocol;
pub mod sysinfo;
