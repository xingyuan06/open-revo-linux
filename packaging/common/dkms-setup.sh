#!/bin/sh
# 软件包安装的公共部分（RPM %post 与 deb postinst）：
#   dkms-setup.sh install 版本  — 为所有带内核头文件的内核构建驱动，
#                                 移除旧版本，重新加载模块；
#   dkms-setup.sh remove 版本   — 卸载模块并从 DKMS 中删除驱动。
# 位于 /opt/openrevo/libexec，使 spec 与 deb 保持一致。
NAME=openrevo-drivers
ACTION="$1"
VER="$2"
MODULES="tuxedo_io uniwill_wmi clevo_wmi clevo_acpi tuxedo_keyboard tuxedo_compatibility_check"

unload() {
    for m in $MODULES; do
        modprobe -r "$m" 2>/dev/null || true
    done
}

case "$ACTION" in
    install)
        # 先构建。失败时不要删除旧模块，也不要操作守护进程。
        if ! dkms status -m "$NAME" -v "$VER" | grep -q .; then
            dkms add -m "$NAME" -v "$VER" || exit 1
        fi
        running=$(uname -r)
        ready=
        failed=
        for k in /lib/modules/*; do
            [ -e "$k/build" ] || continue
            kernel=${k##*/}
            # 强制重建：同一驱动版本下源码/补丁变化时，DKMS 可能复用旧模块。
            if dkms build -m "$NAME" -v "$VER" -k "$kernel" --force; then
                ready="$ready $kernel"
            else
                echo "openrevo: $kernel 构建失败。请检查编译器和 DKMS 日志：" >&2
                for log in /var/lib/dkms/"$NAME"/"$VER"/build/make.log /var/lib/dkms/"$NAME"/"$VER"/"$kernel"/*/log/make.log; do
                    [ -f "$log" ] || continue
                    echo "$log" >&2
                    tail -n 25 "$log" >&2
                done
                failed=1
            fi
        done
        if [ -z "$ready" ]; then
            echo "openrevo: 没有成功构建的模块。请检查内核头文件和上面的错误。" >&2
            exit 1
        fi
        for kernel in $ready; do
            dkms install -m "$NAME" -v "$VER" -k "$kernel" --force || exit 1
        done
        case " $ready " in
            *" $running "*) ;;
            *) echo "openrevo: 当前内核 $running 未安装驱动。请检查 /lib/modules/$running/build 和构建日志。" >&2
               exit 1 ;;
        esac
        if [ -z "$failed" ]; then
            for v in $(dkms status -m "$NAME" 2>/dev/null | sed -n "s|^$NAME/\([^,:]*\)[,:].*|\1|p" | sort -u); do
                [ "$v" = "$VER" ] || dkms remove -m "$NAME" -v "$v" --all || true
            done
        fi
        # 已加载的模块可能来自旧版本。守护进程持有 /dev/tuxedo_io 打开，
        # tuxedo_io 无法卸载——因此在此期间停止守护进程。uniwill_wmi 在系统启动时
        # 会通过 WMI 设备由 udev 自动加载，但卸载后不会，所以显式加载它。
        daemon_was_active=
        if systemctl is-active -q openrevod.service 2>/dev/null; then
            daemon_was_active=1
            systemctl stop openrevod.service || true
        fi
        unload
        for m in tuxedo_keyboard uniwill_wmi tuxedo_io; do
            modprobe "$m" 2>/dev/null || true
        done
        [ -z "$daemon_was_active" ] || systemctl start openrevod.service || true
        ;;
    remove)
        unload
        dkms remove -m "$NAME" -v "$VER" --all >/dev/null 2>&1 || true
        ;;
    *)
        echo "用法：$0 install|remove 版本" >&2
        exit 2
        ;;
esac
