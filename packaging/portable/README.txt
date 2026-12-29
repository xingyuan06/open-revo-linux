Open Revo — 便携版
==================

MECHREVO（Uniwill / TongFang）笔记本的性能模式与充电配置，无需安装到系统。
内置 Qt 6。

1. 针对自己的内核构建驱动（每次更新内核后执行一次）。
   需要内核头文件和编译器：
     Fedora:  sudo dnf install kernel-devel gcc make
     Ubuntu:  sudo apt install linux-headers-$(uname -r) build-essential

     ./build-driver.sh

   如果要求使用 gcc-15，请安装该编译器并重新构建。
   无需更换系统的 GCC。

2. 检查驱动是否识别到笔记本（只读）：

     ./run.sh probe

   3 表示驱动允许选择模式。0 表示无法选择。
   在 MECHREVO WUJIE 15X（WUJIE15-GX5HRXG）和 15X PRO（WUJIE Series-X5SP4NAG）上，
   无论 BIOS 和 EC 版本如何，三种模式都可用。15X PRO 的交流与电池功耗数据
   是在 BIOS N.1.10MRO07、EC 1.3 上测得的。
   在 KUANGSHI（X6xx57TW，BIOS N.1.15MRO07）上，三种模式以及
   固件充电配置 high_capacity、balanced 和 stationary 均可用。
   15X PRO 与 KUANGSHI 不支持按百分比设置充电上限。

3. 启动：守护进程以 root（sudo）运行 + 窗口；退出请使用托盘菜单。

     ./run.sh

   没有 MECHREVO 笔记本时——使用模拟，无需 root：

     ./run.sh --mock

启用 Secure Boot 时，自行编译的模块无法加载（「Key was rejected
by service」）：请安装软件包（.rpm/.deb——DKMS 会为模块签名）或
用你自己的 MOK 密钥为它们签名。

如果系统中已安装未打 MECHREVO 补丁的 tuxedo-drivers 驱动，
请先删除：run.sh 会加载它，而不是这里构建的驱动。

守护进程日志：state/daemon.log。网站：https://github.com/AbyssMoon/open-revo-linux
