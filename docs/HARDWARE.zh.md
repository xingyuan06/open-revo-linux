# 硬件与固件

本手册说明 Open Revo 如何控制笔记本：驱动、EC 寄存器与实测数据。
除另有说明外，本文所记录的一切都在 MECHREVO WUJIE 15X 上验证过。

## 已验证型号

| | |
|---|---|
| 型号 | MECHREVO WUJIE15XA（“无界15X”，Ryzen 7 8845HS，Radeon 780M） |
| 主板（DMI `board_name`） | `WUJIE15-GX5HRXG` |
| BIOS / EC | N.1.14MRO50 (13.11.2025) / 2.12 |
| 平台 | TongFang GXxHRXx — 与 TUXEDO InfinityBook Pro Gen9 AMD 相同 |
| WMI | Uniwill：`ABBC0F6A…` — `ABBC0F72-8EA1-11D1-00A0-C90629100000` |
| 内核 | Fedora 44，7.2.12 |

在 WUJIE 15X 上，性能模式和充电上限仅根据主板 `WUJIE15-GX5HRXG` 判定，不检查 BIOS 和 EC 版本。
表中列出的是测试样机的固件。

## 驱动

内核自带的 `uniwill-laptop`（自 7.x 起集成到内核）支持 Fn Lock、充电配置和
风扇，但只在 DMI 表中记录的厂商为 `TUXEDO` 时才加载；其中没有性能模式。
参数 `force=1` 会启用除充电上限之外的*所有*功能，并在加载时写入 NVIDIA cTGP
和灯带的寄存器，而这块主板上并没有这些硬件——因此我们不使用它。

我们使用 [tuxedo-drivers](https://gitlab.com/tuxedocomputers/development/packages/tuxedo-drivers)
（`third_party/tuxedo-drivers`，版本记录在 `UPSTREAM` 中），并应用七个补丁：

1. `0001-mechrevo-vendor.patch`——让 MECHREVO 通过
   `tuxedo_compatibility_check`（来自 AUR 的 `mechrevo-drivers-dkms`）。
2. `0002-wujie15x-board.patch`——在驱动检查 `GXxHRXx` 的所有位置添加主板名称
   `WUJIE15-GX5HRXG`：`uniwill_profile_v1_three_profs`、
   `uniwill_custom_profile_mode_needed`、USB powershare / 接通电源自动开机。
   `dmi_match()` 会比较整行，因此没有该补丁时驱动仍会加载，但
   `R_UW_PROFS_AVAILABLE` 返回 0，Open Revo 会禁止选择模式。
3. `0003-mechrevo-charge-limit.patch`——用于充电上限的 ioctl（见下文）。仅在
   `uw_has_mechrevo_charge_limit()` 列表中的主板上有效，其余主板返回
   `EOPNOTSUPP`。
4. `0004-profile-errors.patch`——在写入模式前检查读取结果，
   并通过 ioctl 返回 EC 错误和参数复制错误。
5. `0005-x5sp4nag-modes.patch`——为使用 BIOS N.1.20MRO17 的 15X PRO 启用三种模式。
6. `0006-kuangshi-x6xx57tw-modes.patch`——按厂商和主板名在 KUANGSHI 上启用三种模式，不检查 BIOS。
7. `0007-x5sp4nag-board.patch`——移除 0005 对 15X PRO 的 BIOS 限制。

软件包中仅包含 `tuxedo_keyboard`、`uniwill_wmi`、`clevo_wmi`、`clevo_acpi`、
`tuxedo_io` 和 `tuxedo_compatibility_check`。`tuxedo_nb04_*` 模块已在内核中；
DKMS 构建的副本会覆盖它们。`uniwill_laptop` 已被列入黑名单
（与 tuxedo-drivers 相同）：它操作的是同一套 WMI。

## 15X PRO

从驱动 4.25.0.7 开始，三种模式只需 DMI `sys_vendor=MECHREVO` 和
`board_name=WUJIE Series-X5SP4NAG` 精确匹配即可。
不检查 BIOS 和 EC 版本。下文列出的是实际验证过的固件。
初始化方式与 0.3.0 相同。对 PRO，我们不启用将风扇曲线复制到
`0x0743–0x0747`、切换 `0x0727` 的第 6 位、PowerShare
以及接通电源自动开机。在这些固件上，EC 2.12 的百分比充电上限
寄存器映射尚未验证。固件自带的充电配置与其无关。

### N.1.20MRO17, EC 1.20

在 0.4.1 版本中，驱动 4.25.0.4 首次无需模块参数就为该 BIOS
启用了三种模式。

机主在 KDE neon / Ubuntu 24.04、内核 7.1.2-070102-generic 上，
使用 EC 1.20 验证了这一配置。在官方 0.4.0 中启用该参数、
使用原装电源适配器且空载时，EC 寄存器 `0x0751` 从 `0x00`（均衡）变为 `0xA0`
（办公），随后又变回。每次切换后，该值至少保持 30 秒。
GUI 和 CLI 显示的是同一个模式。RGB 已在关闭该参数的情况下单独验证。
机主确认了白色、红色、蓝色以及关闭背光。

极速模式可用，但尚未验证。目前还没有负载下的功耗与散热、
电池供电以及睡眠恢复方面的数据。普通 15X
的测量结果不适用于 PRO。

### N.1.10MRO07, EC 1.3

DMI 为 `WUJIE Series`，BIOS 日期为 20.03.2025，AMD Ryzen AI 9 H 365 搭配 Radeon 880M，
Fedora 45 KDE，内核 `7.3.9-300.fc45.x86_64`。发现了全部六个所需的 GUID
Uniwill WMI。已测试由项目源码构建的模块。使用驱动 4.25.0.5 时，
`openrevo probe` 显示 0 个模式；使用 4.25.0.6 时显示 3 个。在 4.25.0.7 中，同一个
`R_UW_PROFS_AVAILABLE` 分支覆盖该主板上的所有固件版本。

在驱动 4.25.0.6 上，每种模式都分别在交流供电（USB-C PD 20 V × 5 A）和电池供电下进行了测试。
在全部六次测试中，`amd-pmf` 配置始终保持 `balanced`。命令
`stress-ng --cpu 20 --cpu-method matrixprod --timeout 120s` 在每种模式下均
无错误完成。功耗为各时间段 RAPL `package-0`
的中位数，温度和风扇读数为整轮测试的最大值。每 2 秒采样一次。

| 供电 | 模式 | EC `0x0751` | 4–10 秒 | 60–120 秒 | Tctl | 风扇 |
|---|---|---|---|---|---|---|
| 交流 | 办公 | `0xA0` | 30 W | 25 W | 56.8 °C | 32% / 27% |
| 交流 | 均衡 | `0x00` | 50 W | 45 W | 72.1 °C | 50% / 45% |
| 交流 | 极速 | `0x10` | 70 W | 65 W | 82.9 °C | 73% / 68% |
| 电池 | 办公 | `0xA0` | 30 W | 25 W | 56.8 °C | 32% / 27% |
| 电池 | 均衡 | `0x00` | 40 W | 35 W | 64.5 °C | 39% / 34% |
| 电池 | 极速 | `0x10` | 60 W | 54 W | 75.0 °C | 55% / 50% |

功耗在 10–16 秒后趋于稳定。在三次电池供电测试期间，
电量从 80% 降至 74%。界面按供电来源选择对应的测量数据，
CLI 则输出两种供电下的结果。对于 15X PRO，这些数值
在所有固件版本中都可作为参考。驱动不会将测得的功耗值写入 EC。

- 在“办公”模式下执行 `fanmax on`，将 `0x0751` 从 `0xA0` 变为 `0xE0`，4 秒后两个
  风扇均显示 100%。执行 `fanmax off` 后，恢复为 `0xA0` 和自动控制。
- 通过 CLI 和回读验证了 Fn Lock、亮度 0–4 以及 RGB
  通道（红、蓝、绿、白）。未实际检查键盘本身显示的颜色以及按键的功能。
- 固件自带的 `high_capacity`、`balanced` 和 `stationary` 可以写入并回读。
  电量为 75% 时，于 `stationary` 下等待 12 秒，充电仍未停止。确切的阈值
  未知。`limit 80` 和 `limit off` 返回错误，并保留了 `stationary`。
  验证开始时，通过 EC 窗口读取到 5 次循环，以及 17.8 V 中的 17.0 V 目标电压。
- 经过 37 秒带 RTC 唤醒的 `s2idle` 睡眠后，检查了“办公”、充电配置
  `balanced` 和蓝色背光 2/4。唤醒时日志中有 `atkbd` 警告
  和 ACPI `PEP._DSM` 错误，这些在测试之前就已经出现。
- 卸载并重新加载模块后，初始状态为“均衡”、`high_capacity`
  和亮度为 0 的白色背光。使用已保存设置启动守护进程后，
  恢复了“办公”、`balanced` 和蓝色背光 2/4。

#### 安装 RPM 并重启

在同一台笔记本上安装了本地 RPM `0.4.2-3.wujie.fc45`。DKMS 为当前内核
构建并安装了驱动 4.25.0.7 的六个模块。重启后，
已加载的 `tuxedo_io` 的 `srcversion` 与 DKMS 构建的模块一致。检查
`rpm -V openrevo` 通过，无错误。

`openrevod` 服务自动启动。根据 EC 和 sysfs 的读数，
验证了“办公”模式、充电配置 `balanced` 和蓝色背光 2/4 的恢复。
登录 KDE 时，`openrevo-gui --tray` 随之启动。机主检查了
托盘中的控制操作。随后通过 CLI 依次切换“均衡” → “办公” → “极速” → “均衡”，
并在每次切换后读取 EC 寄存器。得到 `0x00` → `0xA0` →
`0x10` → `0x00`。服务和应用程序继续运行，无需重启。

## KUANGSHI

当前驱动在 `sys_vendor` 为 `MECHREVO`、`board_name` 为
`KUANGSHI-JIGUANG Series-X6xx57TW` 时，查询 `R_UW_PROFS_AVAILABLE` 会返回 3，
不再检查 BIOS 和 EC 版本。0.4.2 中曾要求 BIOS `N.1.15MRO07`。

在一台配有 EC 1.11、Core i9-14900HX 和 GeForce RTX 5070 Ti Laptop 的笔记本上，
机主在 Pop!_OS 26.04、内核 7.2.15-76070215-generic 上验证了本地构建的 0.4.0。
[验证报告](https://github.com/AbyssMoon/open-revo-linux/pull/4)
中给出了 EC `0x0751` 的值，以及 `stress-ng --cpu 8 --timeout 60s`
进行到大约第 40 秒时的读数。

| 模式 | EC `0x0751` | CPU Package | EC 温度 | 风扇 | CPU 功耗 |
|---|---|---|---|---|---|
| 办公 | `0xA0` | 61 °C | 63 °C | 37% / 37% | 44.8 W |
| 均衡 | `0x00` | — | — | — | — |
| 极速 | `0x10` | 92 °C | 94 °C | 100% / 100% | 122.9 W |

这些是单独的测量。目前还没有足够数据来制作长时间与短时间功耗限制表。
在本地构建中，`uniwill_profile_v1_three_profs` 标志
也会启用将风扇曲线复制到 `0x0743–0x0747`。补丁 0006
只改变 `tuxedo_io` 中关于模式可用性的返回值。已在 BIOS `N.1.21MRO16`
（EC 1.26）上验证该补丁的模式切换；该固件上的功耗和散热尚未测量。

机主还确认了背光、Fn Lock 以及 `high_capacity`、`balanced`、
`stationary` 配置。驱动通过 `0x078E` 的第 3 位判断是否支持这些配置，
并通过 sysfs 提供 `charging_profile`。守护进程写入所选配置，
并通过读取进行校验。这些配置的百分比阈值未知。
百分比充电上限已禁用（`EOPNOTSUPP`）。根据[型号报告](https://github.com/AbyssMoon/open-revo-linux/issues/2)，
用于读取循环次数和电压的 EC 内存窗口不可用。

## 接口

| 项目 | 位置 | 取值 |
|---|---|---|
| 模式，写入 | ioctl `W_UW_PERF_PROF`（`0x4008f018`），作用于 `/dev/tuxedo_io` | 1 办公，2 均衡，3 极速 |
| 模式，读取 | ioctl `R_UW_MODE`（`0x8008ef14`）— EC `0x0751` | 位 `0xb0`：`0xa0` 办公，`0x00` 均衡，`0x10` 极速 |
| 已启用的模式数 | ioctl `R_UW_PROFS_AVAILABLE`（`0x8008ef21`） | 3——主板在列表中，0——不在 |
| Uniwill 检查 | ioctl `R_HWCHECK_UW`（`0x8008ec06`） | 1 |
| 充电配置 | `/sys/devices/platform/tuxedo_keyboard/charging_profile/charging_profile` — EC `0x07A6`，位 4–5 | `high_capacity`、`balanced`、`stationary` |
| 充电上限 | ioctl `R_UW_CHARGE_LIMIT`（`0x8008ef40`） / `W_UW_CHARGE_LIMIT`（`0x4008f040`） — EC `0x07B9`，位 0–6 | 1–100 % |
| 上限生效 | ioctl `R_UW_CHARGE_LIMIT_ACTIVE`（`0x8008ef41`） — EC `0x0742`，第 2 位 | 0 / 1 |
| 启用上限（绕过） | ioctl `W_UW_CHARGE_LIMIT_UNLOCK`（`0xf041`，无参数，约 2 秒） — EC `0x07C3` | — |
| Fn Lock | `/sys/devices/platform/tuxedo_keyboard/fn_lock` | 0 / 1 |
| 键盘背光 | `/sys/class/leds/rgb:kbd_backlight` — `brightness` 0–4，`multi_intensity` “R G B” | 单区 RGB（EC：`FEATURES_1`，1-zone RGB 位） |
| 笔记本关机时的 USB | `/sys/devices/platform/tuxedo_keyboard/usb_powershare/usb_powershare` | 0 / 1 |
| 接通电源开机 | `/sys/devices/platform/tuxedo_keyboard/ac_auto_boot/ac_auto_boot` | 0 / 1 |
| 电池循环次数 | EC 窗口 `0xFED50000` + `0x04A6`（LE），`/dev/mem`，只读 | sysfs 中 `cycle_count` = 0 |
| 充电电压 | EC 窗口：`0x030E`（BE）— 电池请求值，`0x0522`（LE）— EC 目标值，`0x0491` 位 7:6 — 电芯 | mV，见 RESEARCH.zh.md |
| 风扇最大转速 | ioctl `R_UW_MODE` / `W_UW_MODE`（`0x4008f012`） — EC `0x0751`，位 `0x40` | 0 / 1 |
| 风扇 | ioctl `R_UW_FANSPEED` / `R_UW_FANSPEED2` — EC `0x1804` / `0x1809` | 0–200 |
| 风扇温度 | ioctl `R_UW_FAN_TEMP` — EC `0x043E` | °C |
| CPU 功耗 | `/sys/class/powercap/intel-rapl:0/energy_uj`（`package-0` 域，仅 root） | μJ |

ioctl 编号：在 `tuxedo_io_ioctl.h` 中，参数被声明为 `int32_t*`，因此
编号中编码的是指针大小（8），而不是 `int32`。值通过指针以 `int32` 传递。

`0x0751` 中的 `0x40` 位是“风扇最大转速”，与模式无关。已在
15X 上验证：约 2 秒后两个风扇为 200/200，清除该位后恢复自动控制。切换模式
（`uw_set_performance_profile_v1`）不会改动该位，加载 `tuxedo_io` 会将整个
寄存器清零。`W_UW_MODE` 会写入整个 `0x0751`，因此守护进程先读取它，再只修改该位。

`tuxedo_io` 在模块加载时会向 `0x0751` 写入 0（均衡），而重新加载模块后
`charging_profile` 又会读回 `high_capacity`
（已验证：`stationary` → `modprobe -r` / `modprobe` → `high_capacity`）。因此
守护进程会在启动时和唤醒后恢复保存的模式与充电配置。

`uniwill_wmi` 在模块加载约一秒后才启用接口；
在此之前 `R_HWCHECK_UW` 返回 0——守护进程最多等待 15 秒。系统启动时，
`uniwill_wmi` 会由 udev 根据 WMI 设备自动加载，但手动卸载模块后
需要显式加载它。

`tuxedo_keyboard` 在加载时会关闭背光（亮度 0，颜色白色）；由 Fn
键设置的亮度会由 EC 通过事件告知驱动，并可在 `brightness` 中看到。守护进程会保存亮度和颜色，
并在启动时和唤醒后恢复它们。得益于补丁 0002，驱动为这块主板
启用了 `usb_powershare` 和 `ac_auto_boot`；写入可以回读，
但它们在笔记本关机时的实际效果尚未验证。

## 模式实测

`stress-ng --cpu 16 --cpu-method matrixprod`，交流供电（USB-C PD 100 W），
按 RAPL 统计的封装功耗：

| 模式 | 前约 50 秒 | 之后 | Tctl |
|---|---|---|---|
| 办公 | 30 W | 25 W | ~59 °C |
| 均衡 | 50 W | 45 W | ~78–86 °C |
| 极速 | 70 W | 65 W（约 80 秒起） | 最高 96 °C |

这与 OpenRevo for Windows 在该主板上读取到的出厂表一致
（[issue #34](https://github.com/faintonce/open-revo/issues/34)）：PL1
办公 25 / 均衡 45 / 极速 65 W，PL4 70 W。

**未验证：** 电池供电以及低于 100 W 的电源适配器。根据同一个
issue，厂商程序在 Windows 上使用 65 W 电源和电池供电时仅提供
办公与均衡。

## 充电配置

固件不会在某个百分比停止充电。根据在 Windows
（ControlCenter）中的观察，切换配置时，电池上报的满容量会变化，
但指示灯仍会达到 100%。

在 Linux 中，电池充满后切换配置不会改变 `charge_full`
（4.9 A·h，标称 6.4 A·h——电池已老化）。**配置在充电周期中的实际作用
尚未验证：** 需要将电量放电至 60–70%，设置为
`stationary`，接上充电器，然后观察 `charge_full` / `charge_now`。

## 充电上限

在 WUJIE 14XA（TongFang GX4HRXL，使用相同的
BIOS N.1.14MRO50 / EC 2.12）上分析得出——[w568w 的 gist](https://gist.github.com/w568w/957976b59906e0ce5d6c13ad342e1593)、
[mech-forza-control](https://github.com/minortex/mech-forza-control)、
[ec_reverse](https://github.com/minortex/ec_reverse)。

| EC | 说明 |
|---|---|
| `0x07B9` | 上限，%（位 0–6；保留第 7 位）— 由主机写入 |
| `0x0742` 第 2 位 | EC 是否遵守上限 |
| `0x087F` | 上限的保存副本；主机无法访问（H2RAM 窗口 `0x800–0xBFF` 已关闭） |
| `0x07C3`、`0x0770` | 状态；若其中之一为 4 或 5，EC 会从 `0x07B9` 读取上限 |

EC 每秒检查一次：如果 `0x07C3` 或 `0x0770` 为 4 或 5——就启用
`0x07B9` 中的上限并将其复制到 `0x087F`。否则查看 `0x087F`，
若其中为 0 或大于
100——则关闭上限，且不读取 `0x07B9`。MECHREVO 会让 `0x087F` 保持不正确，
而 14XA 上的状态是 `0x07` 和 `0xFF`，因此写入 `0x07B9` 不会产生任何效果。

绕过方法（`W_UW_CHARGE_LIMIT_UNLOCK`）：写入 `0x07C3 = 4`，等待 2 秒，然后恢复
原值（前提是 EC 在此期间没有自行修改它）。EC 会在这段时间内启用上限并
将 `0x07B9` 保存到 `0x087F`；此后 `0x07B9` 直接生效。守护进程仅在
上限小于 100% 且 `0x0742` 的第 2 位未置位时执行此操作，并在启动时和唤醒后、
如果 EC 再次不遵守上限，则重复执行。

同一主板上的 SlimBook 固件（BIOS N1.1.14GOS07 + EC 2.12）允许
在 BIOS 菜单中设置上限——这也能解决该问题。

**已在 15X 上验证**（交流供电，`charging_profile` = `high_capacity`）：

- 出厂时 `0x07B9` = 0，第 2 位 = 0——EC 不遵守上限；
- 电量 74% 时执行 `limit 60`：绕过约 3.7 秒，第 2 位 = 1，充电立即停止
  （`Not charging`，电流 0）；高于上限的电量不会被放电到上限；
- `limit 76`：开始充电并自行停在 76%；`limit off`——重新开始充电；
- 上限和第 2 位在模块重载和系统重启后仍然保留——EC 自行保存它们。

未验证：睡眠后、未接充电器完全关机后，以及与固件中较温和的配置
（`0x07A6`）一起使用时的行为。因此，守护进程在设置上限时会同时设置固件配置
`high_capacity`，而界面中的“配置”实际是上限：100 / 80 / 60%。

## 未决问题

- 固件充电配置（`0x07A6`）如何工作，以及它们如何与上限配合。
- 睡眠后和完全关机后的充电上限。
- 键盘上是否有切换模式的按键，以及它是否会发送 WMI 事件
  （守护进程每 2 秒轮询一次 EC，以发现绕过自身进行的模式切换）。
- 第二个风扇（`0x1809`）在空闲和负载下的表现。
- 电池供电下的模式。
