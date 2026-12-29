# 更新记录

## 未发布

- MECHREVO KUANGSHI：不再检查 BIOS 版本，按厂商和主板名启用三种模式；已在 BIOS `N.1.21MRO16`（EC 1.26）上验证三种模式切换。
- DKMS 安装现在总是强制重新编译驱动，避免同一驱动版本下修改补丁后仍复用旧模块。

## 0.4.3

- [MECHREVO WUJIE 15X PRO](https://github.com/AbyssMoon/open-revo-linux/blob/v0.4.3/README.md#15x-pro)（`WUJIE Series-X5SP4NAG`）现在无论 BIOS 和 EC 版本如何，均可使用“办公”“均衡”和“极速”模式。普通 WUJIE 15X（`WUJIE15-GX5HRXG`）此前就已经不再受固件版本限制。
- 为 15X PRO 新增了 BIOS `N.1.10MRO07`、EC 1.3 下的[CPU 功耗测量](https://github.com/AbyssMoon/open-revo-linux/blob/v0.4.3/docs/HARDWARE.md#15x-pro)。长时间负载下，交流供电为 25、45 和 65 W，电池供电为 25、35 和 54 W。窗口中显示当前供电源下的测量值，`openrevo status` 中则同时显示两组数据。其他固件上的功耗可能不同。
- 升级后请重启以加载驱动 4.25.0.7。两种机型上，`openrevo status` 都应显示“3 种模式”。

## 0.4.2

- [MECHREVO KUANGSHI Series](https://github.com/AbyssMoon/open-revo-linux/blob/v0.4.2/README.md#kuangshi)（X6xx57TW，BIOS N.1.15MRO07）默认提供“办公”“均衡”和“极速”模式。升级后请重启以加载驱动 4.25.0.5。
- KUANGSHI 上可使用固件自带的充电配置 `high_capacity`、`balanced` 和 `stationary`，具体充电阈值由固件决定。
- 修复了在尝试设置不受支持的百分比充电上限时切换到“充满”的问题。现在在此类主板上，`openrevo limit` 会返回错误并保留已选配置。
- [English README](https://github.com/AbyssMoon/open-revo-linux/blob/v0.4.2/README.en.md)（含安装说明、机型支持与 CLI 示例）。

## 0.4.1

- 默认支持 [MECHREVO WUJIE 15X PRO](https://github.com/AbyssMoon/open-revo-linux/blob/v0.4.1/README.md#15x-pro)（X5SP4NAG，BIOS N.1.20MRO17），提供“办公”“均衡”和“极速”模式。
- 机主确认了“办公”与“均衡”之间的切换、RGB 和遥测。尚未测试“极速”、负载和睡眠。百分比充电上限已关闭。
- 升级后请重启以加载驱动 4.25.0.4。如果启用过 0.4.0 的试验选项，请在重启前从 modprobe 配置中删除添加的 `options tuxedo_io experimental_x5sp4nag=1` 一行。

## 0.4.0

- MECHREVO WUJIE 15X PRO（X5SP4NAG，BIOS N.1.20MRO17）——按需提供[试验性模式](https://github.com/AbyssMoon/open-revo-linux/blob/v0.4.0/README.md#15x-pro)。RGB 无需试验选项即可使用。PRO 的百分比充电上限已关闭。
- 驱动 4.25.0.3 在读取 EC 出错时停止切换模式，并向应用返回错误。
- DKMS、便携版构建和开发脚本会按内核配置选择带版本号的 GCC。DKMS 失败时显示诊断信息。安装程序会先构建新模块，再删除旧模块。
- Fedora x86_64 统一 RPM。在 Fedora 45 上构建 RPM，在 Fedora 44、45 和 Ubuntu 上检查驱动。

## 0.3.0

- “电池”页：电池循环次数，以及 EC 给电池充电的目标电压
  （“EC 充电至 16.8 V（满充 17.8 V）”）。固件会为“损耗”降低充电电压；由于
  WUJIE 15X 上的固件缺陷，每节电芯会被扣掉最大 250 mV，因此电池“健康度”
  偏低。详见 [docs/RESEARCH.zh.md](docs/RESEARCH.zh.md#充电电压与电池损耗)。
- `openrevo status` 与 `openrevo probe` 中也提供同样信息。
- 守护进程读取 EC 内存窗口（`0xFED50000`，只读）——仅限 MECHREVO。

## 0.2.0

- 充电配置现在会把充电停在指定百分比：“充满”为 100%，
  “均衡”为 80%，“始终接电源”为 60%。自定义 40–100% 上限使用 `openrevo limit`。
  MECHREVO 固件出厂时不遵守该上限；守护进程按 WUJIE 14XA 上的研究结果绕过此问题
  （[gist w568w](https://gist.github.com/w568w/957976b59906e0ce5d6c13ad342e1593)）。
  已在 WUJIE 15X 上验证。升级时，保存的 `balanced` / `stationary` 配置会
  变为 80 / 60% 上限。
- “风扇全速”位于“性能”页、托盘菜单和
  `openrevo fanmax on|off|toggle`。重启后恢复自动控制。
- 键盘背光：开关、1–4 级亮度和颜色（“键盘”页、托盘菜单、
  `openrevo kbd`）。驱动加载时会关闭背光，守护进程会恢复亮度和颜色，
  包括通过 Fn 键设置的值。
- “系统”页的“电源”：关机时 USB 供电（`openrevo usbcharge`），以及
  接通电源时自动开机（`openrevo acboot`）。
- 风扇转速条不再在每次刷新时从零增长。
- 软件包：升级时，守护进程会在驱动模块重新加载期间停止，
  此前旧的 `tuxedo_io` 会一直保持加载。
- 驱动：补丁 `0003-mechrevo-charge-limit.patch`（`tuxedo_io` 新增 ioctl），版本 4.25.0.2。

## 0.1.0

- 首个 MECHREVO WUJIE 15X 版本：“办公”“均衡”“极速”模式（交流供电下 25 / 45 / 65 W）、
  电池充电配置、Fn Lock、CPU、风扇和电池监控、
  托盘图标和 `openrevo` 命令。
- 驱动为带有 MECHREVO 补丁的 tuxedo-drivers 4.25.0，通过 DKMS 安装。
- 支持 Fedora 44+、Ubuntu 24.04+ / Debian 13+ 的软件包，以及便携版构建。
