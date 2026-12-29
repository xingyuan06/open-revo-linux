# 如何帮助项目

## 检查自己的机型

项目最需要的是来自其他 MECHREVO 和 TongFang 笔记本的数据。检查只会读取状态，不做任何更改——相关命令见 README 的[检查并反馈机型](README.md#检查并反馈机型)一节。

如果模块无法加载（`Key was rejected by service` / `Required key not available`），说明你启用了 Secure Boot：请用你自己的 MOK 密钥为它们签名，或在关闭 Secure Boot 的情况下进行检查。

请提交标题为“机型：…”的 issue，并附上：

- `sudo openrevo probe` 的输出；
- `cat /sys/class/dmi/id/{sys_vendor,product_name,board_name,bios_version,ec_firmware_release}`；
- 厂商 ControlCenter 中有哪些模式、各模式的功率是多少（如果了解），以及 `./run.sh` 中哪些功能可用。

各模式的测量数据非常有帮助：在每个模式下运行 `stress-ng --cpu $(nproc) --timeout 120s`，并在负载一分钟后读取程序窗口中显示的 CPU 功率——分别测试接通电源和使用电池的情况。

## 报告问题

请注明机型和主板（`cat /sys/class/dmi/id/{product_name,board_name}`）、发行版、内核（`uname -r`）、桌面环境，以及守护进程日志（`journalctl -u openrevod`；便携版中的 `state/daemon.log`，或调试版守护进程的 `build/daemon.log`）。

## 代码

- 如何构建、在没有硬件的情况下运行，以及在笔记本上调试——[docs/DEVELOPMENT.zh.md](docs/DEVELOPMENT.zh.md)；寄存器与测量数据——[docs/HARDWARE.zh.md](docs/HARDWARE.zh.md)。
- 注释以及命令行和守护进程消息使用中文；界面可切换俄文、英文和中文。注释应解释*为什么*（固件或驱动的特殊之处），而不是复述代码。
- 每个固件取值都要注明来源：tuxedo-drivers 源码、在硬件上的调用，或测量结果。未在硬件上验证过的内容请在 docs/HARDWARE.zh.md 中标注。
- 提交前运行：`cargo build --workspace && cargo test --workspace`；对 `backend.rs`、守护进程和驱动的改动请在笔记本上验证——模拟无法覆盖这些内容。
- 仅在某款机型上取得的数值和测量结果，请只针对该机型展示（通过 `SysInfo` 区分）。
- 不要手动修改 `third_party/tuxedo-drivers/src`：请将补丁放入 `patches/`，然后运行 `scripts/update-driver.sh`。

## 许可证

提交更改即表示你同意以 GNU GPL v3 或更高版本分发这些更改（驱动补丁则以 GNU GPL v2 分发，与 tuxedo-drivers 本身相同）。
