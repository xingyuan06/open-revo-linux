# 开发

项目如何组织、如何构建、如何在实机上调试，以及如何扩展。
寄存器与测量数据见 [HARDWARE.zh.md](HARDWARE.zh.md)，如何帮助项目见
[CONTRIBUTING.zh.md](../CONTRIBUTING.zh.md)。

## 架构

```
 ┌──────────────┐   ┌──────────────┐
 │ openrevo-gui │   │   openrevo   │   用户
 │  (Qt / QML)  │   │    (CLI)     │
 └──────┬───────┘   └──────┬───────┘
        │  JSON 经 Unix 套接字  │
        └──────────┬───────────┘
            ┌──────┴───────┐
            │  openrevod   │   root
            └──┬────────┬──┘
   /dev/tuxedo_io     /sys/devices/platform/tuxedo_keyboard
   (ioctl: 模式,      (charging_profile, fn_lock)
    风扇)
        │                      │
  tuxedo_io.ko ─ tuxedo_keyboard.ko ─ uniwill_wmi.ko → WMI Uniwill → EC
```

| Crate | 内容 |
|---|---|
| `openrevo-core` | `protocol` —— 性能模式与充电配置、解析 `0x0751`；`backend` —— `TuxedoIo`（ioctl + sysfs）与 `Mock`，写入带校验；`ipc` —— JSON 协议；`ec_window` —— EC 内存窗口（只读：循环次数、充电电压）；`power` —— RAPL 能量计数器；`sysinfo` —— DMI 与已知主板的测量数据；`acpi_events` —— ACPI 事件（netlink）。 |
| `openrevod` | 守护进程：监听套接字、保存设置（`state.json`），每 2 秒计算一次 CPU 功耗，检测从睡眠中唤醒（恢复设置）以及绕过守护进程的模式切换（并记住该模式）。 |
| `openrevo-cli` | 守护进程的客户端和 `probe` —— 通过 `/dev/tuxedo_io` 直接读取。 |
| `openrevo-gui` | QObject `Controller`（cxx-qt）+ QML。电池、频率与温度由它自己从 sysfs 读取 —— 这些不需要 root。 |

为什么需要守护进程：`/dev/tuxedo_io`、驱动程序 sysfs 的写入以及 RAPL 计数器仅 root 可用，
而设置需要在没有用户参与的情况下恢复 —— 启动后（`tuxedo_io` 在启动时总是设为“均衡”）以及睡眠后。

## 构建

```sh
./scripts/setup-toolchain.sh   # 在 .toolchain/ 中安装 Rust 和 Qt 6.8.3
source env.sh                  # 工具链路径；每个新终端都需要执行
cargo build --workspace
cargo test --workspace
```

`env.sh` 设置 `RUSTUP_HOME`、`CARGO_HOME`、`QMAKE`、`LD_LIBRARY_PATH` 和
`RUSTFLAGS=-L .toolchain/linkfix`（其中 `libGL.so` 是符号链接 —— 无需安装系统 `-devel`
包）。如果 `.toolchain/` 中没有 Qt，则使用系统 `qmake6` —— 这样便于开发，但软件包
只能用自带的 Qt 6.8.3 构建。`CXXFLAGS=-Wno-sfinae-incomplete` 用于屏蔽 Qt 头文件中
GCC 16 的警告。

如果 `download.qt.io` 无法访问，可以用 `QT_MIRROR=https://mirror.yandex.ru/mirrors/qt.io/
./scripts/setup-toolchain.sh` 从镜像下载，但 aqtinstall 在没有校验和时会拒绝安装，而镜像
通常不保存校验和。这时请使用系统 Qt（见 README）。

图标是 `scripts/gen-icons.py` 生成的 SVG；修改后运行该脚本并重新构建 GUI
（图标嵌入资源中，列表见 `build.rs`）。

## 在没有 MECHREVO 笔记本的情况下运行

```sh
export OPENREVO_SOCKET=$XDG_RUNTIME_DIR/openrevo-dev.sock
./target/debug/openrevod --mock --socket $OPENREVO_SOCKET --state /tmp/or-state.json &
./target/debug/openrevo status
./target/debug/openrevo-gui
```

`Mock` 的行为与搭载补丁驱动的 WUJIE 15X 一致。模拟不会检查传输层（ioctl 编号、sysfs）——
请在实机上验证对 `backend.rs` 的改动。

为 README 生成截图以及无窗口检查布局：

```sh
QT_QPA_PLATFORM=offscreen ./target/debug/openrevo-gui --page 1 --screenshot out.png
```

`--page N` 为标签页编号（0 性能，1 电池，2 键盘，3 系统，4 关于）。在 offscreen 下出现
“No native SystemTrayIcon”消息属于正常现象。不要在 README 中发布“系统”页面：上面有
序列号。

## 在笔记本上调试

| 任务 | 命令 | root |
|---|---|---|
| 为当前内核构建驱动 | `./scripts/build-driver.sh` → `build/driver/` | 否 |
| 读取驱动状态 | `sudo ./target/debug/openrevo probe` | 是，只读 |
| 调试用守护进程 | `sudo ./scripts/dev-daemon.sh`（不要关闭） | 是 |
| 连接它的客户端 | `OPENREVO_SOCKET=/run/openrevo-dev.sock ./target/debug/openrevo status` | 否 |
| 重新构建后重启守护进程 | `touch build/dev-restart` | 否 |
| 调试守护进程的日志 | `build/daemon.log` | 否 |

如果已安装软件包，请停止其守护进程（`sudo systemctl stop openrevod`），以免两个守护进程
争抢模式。

## IPC

一行 JSON 请求 → 一行 JSON 响应，末尾有 `\n`。默认套接字为
`/run/openrevo.sock`（`$OPENREVO_SOCKET` 可覆盖），权限为 0666 —— 可用命令集有限。

```json
{"cmd": "status"}
{"cmd": "set_perf_mode", "mode": "turbo"}                 // office|balanced|turbo
{"cmd": "set_charge_profile", "profile": "stationary"}   // high_capacity|balanced|stationary
{"cmd": "set_charge_limit", "percent": 70}                // 自定义上限 40–100
{"cmd": "set_fan_max", "enabled": true}
{"cmd": "set_kbd_brightness", "brightness": 2}           // 0 —— 关闭
{"cmd": "set_kbd_color", "color": [0, 0, 255]}
{"cmd": "set_usb_powershare", "enabled": true}
{"cmd": "set_ac_auto_boot", "enabled": false}
{"cmd": "set_fn_lock", "enabled": true}
{"cmd": "reapply"}                                        // 恢复已保存的设置
```

```json
{"result": "ok", "status": {
  "backend": "tuxedo_io (3 种模式)", "perf_mode_raw": 0, "perf_mode_saved": "balanced",
  "profiles_available": 3, "charge_profile": "stationary",
  "charge_limit": {"percent": 60, "active": true}, "fn_lock": false,
  "fan1_pct": 25, "fan2_pct": 0, "fan_max": false,
  "kbd_backlight": {"brightness": 2, "max_brightness": 4, "color": [255, 255, 255]},
  "usb_powershare": false, "ac_auto_boot": false, "battery_cycles": 121,
  "charge_voltage": {"charge_mv": 16800, "full_mv": 17800, "cells": 4},
  "ec_cpu_temp": 43, "cpu_power_w": 3.1, "errors": [],
  "sysinfo": {"vendor": "MECHREVO", "product": "WUJIE15XA", "board": "WUJIE15-GX5HRXG", …}}}
{"result": "error", "message": "模式「turbo」未启用：EC 报告 0x00"}
```

- 当 `charge_limit: null` 时，在 KUANGSHI 上 `set_charge_profile` 会通过 sysfs 选择固件原生
  配置。`set_charge_limit` 返回错误，并保留当前配置。
  在 WUJIE 15X（GX5HRXG）上，各配置分别对应 100%、80% 和 60% 的上限。
- `perf_mode_raw` —— 原始 `0x0751`（未知值不会丢失）。
- `errors` —— 各项功能读取时的错误；此时仍会返回状态。
- 为 `Status` 新增字段时请标注 `#[serde(default)]`，以便旧版客户端与守护进程能够互相理解。

## 驱动

`third_party/tuxedo-drivers` 不是 fork，而是从 TUXEDO 发行版中挑选文件并打上补丁：

- `UPSTREAM` —— tuxedo-drivers 的版本，`SHA256` —— 来自 GitLab 的归档校验和；
- `VERSION` —— DKMS 软件包版本（`openrevo-drivers`）；最后一位数字是我们补丁的修订号；
  只要改动 `src/` 就要修改它；
- `patches/` —— 针对 TUXEDO 源码的补丁（路径形如 `a/src/…`）；
- `src/` —— `scripts/update-driver.sh` 的产物，不要手动修改。

更新 tuxedo-drivers：

```sh
./scripts/update-driver.sh 4.26.0      # 下载并写入 SHA256 —— 请与 GitLab 核对
echo 4.26.0.1 > third_party/tuxedo-drivers/VERSION
./scripts/build-driver.sh              # 能否针对当前内核构建
```

CI 会检查补丁能否干净地应用到源码、`src/` 是否与 `update-driver.sh` 的结果一致，
并针对 Ubuntu generic 内核（包括 DKMS）和 Fedora 44/45 构建驱动。所有格式的 GCC 选择
由 `packaging/common/build-module.sh` 完成。无需 root 的检查 —— `bash scripts/test-driver-build.sh`。

软件包中的安装由 `packaging/common/dkms-setup.sh` 完成：针对所有带内核头文件的内核构建，
从 DKMS 中删除旧版本并重新加载模块（此时 `tuxedo_io` 会重置模式 —— 由守护进程恢复）。

## 如何添加功能

1. 在 tuxedo-drivers（`tuxedo_io_ioctl.h`、sysfs `tuxedo_keyboard`）中找到该功能并在实机上验证。
   把发现记录到 HARDWARE.zh.md。
2. `backend.rs` —— `Backend` trait 中的方法，在 `TuxedoIo` 与 `Mock` 中实现。对于写入操作 ——
   写入后请重新读取该值。
3. `ipc.rs` —— `Status` 字段（`#[serde(default)]`）和/或 `Request` 变体。
4. `openrevod` —— 在 `status()` 中填充字段，在 `handle()` 中处理请求。
5. `openrevo-cli` —— 在 `print_status` 中增加一行 / 添加命令，必要时也在 `probe` 中处理。
6. `openrevo-gui` —— 在 `controller.rs` 中添加 `#[qproperty]`（`foo_bar` 这个名字在 QML 中会变成 `fooBar`；
   `#[qinvokable]` 不能与属性的 setter `set_*` 同名），然后修改 QML。
7. 在 `Mock` 上测试；在实机上验证。

## 如何添加机型

- 从 `probe` 报告、DMI、EC 版本和 BIOS 开始。逐项验证每项功能。
  启用 `uniwill_profile_v1` 也会改变风扇初始化。
  单独检查模式的示例是补丁 0005。修改补丁后执行
  `./scripts/update-driver.sh`，核对 diff 并更新 `VERSION`。
- 功率数据（`SysInfo::mode_limits`）只能根据该主板上的真实测量添加，
  并且只对该主板显示。

## 发布

发布由 CI（`.github/workflows/release.yml`）根据 `v*` 标签构建：

1. 更新 `Cargo.toml`（`workspace.package.version`）和 `Cargo.lock` 中的版本、`CHANGELOG.md` 与
   `CHANGELOG.zh.md` 的相应章节以及 `packaging/rpm/openrevo.spec` 中的 `%changelog`，然后提交。
2. 在笔记本上验证：`./scripts/make-rpm.sh`（或 `make-deb.sh`）、安装软件包、
   `openrevo status`。
3. `git tag vX.Y.Z && git push origin main vX.Y.Z`。

之后 CI 会自动完成：便携版构建和 Ubuntu 24.04 上的 `.deb`（glibc 2.39 —— 也能在比 Fedora
更旧的发行版上运行），基于同一构建在 `fedora:45` 容器中生成 RPM，通过
`GITHUB_TOKEN` 发布到 GitHub，包含 `openrevo-portable.tar.xz`、`openrevo-X.Y.Z-1.x86_64.rpm`
和 `openrevo_X.Y.Z_amd64.deb` —— 不需要单独的令牌。发布说明取自
CHANGELOG.zh.md 的 `## X.Y.Z` 章节。若标签与 `Cargo.toml` 中的版本不一致，构建会停止。

软件包文件：通用部分（systemd 单元、`dkms.conf`、`dkms-setup.sh`、桌面快捷方式、GUI 包装脚本）——
`packaging/common/`，spec 文件 —— `packaging/rpm/`，`control` 与安装脚本 —— `packaging/deb/`。
`.deb` 中的 `Depends` 列表是手动维护的：新增 Qt 依赖时，请在
`ubuntu:24.04` 容器中检查 `.deb`（`apt install ./dist/openrevo_*.deb`，然后对
`/opt/openrevo/bin/openrevo-gui` 运行 `ldd`）。

## 已知问题与技术债

- `status` 会通过权限为 0666 的套接字返回笔记本序列号 —— 任何本地用户都能读取。
- 电池供电下的模式尚未验证：固件可能不允许在未接电源时使用“极速”。
- 如果有模式切换键，守护进程只能通过轮询 EC 得知（每 2 秒一次）。
- `run.sh` 启动 GUI；只能通过托盘菜单退出。没有托盘时（环境不支持
  StatusNotifierItem），关闭窗口会结束程序。
