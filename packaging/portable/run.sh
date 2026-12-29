#!/bin/bash
# 直接从本目录启动 Open Revo，无需安装到系统。
#
#   ./run.sh           — 真实模式：守护进程以 root（sudo）运行 + 界面
#   ./run.sh --mock    — 固件模拟，无需 root（用于检查界面）
#   ./run.sh probe     — 只读取驱动状态（sudo，不写入）
#
# 关闭窗口后守护进程会停止，且如果模块是由本脚本加载的，
# 也会被卸载。
set -uo pipefail

HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
SOCK=/run/openrevo-test.sock
LOG="$HERE/state/daemon.log"
mkdir -p "$HERE/state"

export LD_LIBRARY_PATH="$HERE/lib"
export QT_PLUGIN_PATH="$HERE/plugins"
export QML_IMPORT_PATH="$HERE/qml"
export QML2_IMPORT_PATH="$HERE/qml"

# 加载顺序；卸载时相反。
MODULES=(tuxedo_compatibility_check tuxedo_keyboard uniwill_wmi tuxedo_io)
LOADED_MODULES=""
DPID=""

cleanup() {
    trap - EXIT HUP INT TERM
    if [ -n "$DPID" ]; then
        # 发给 sudo 进程的信号不会传到守护进程——因此直接停止守护进程本身。
        sudo pkill -TERM -f -- "bin/openrevod.* --socket $SOCK" 2>/dev/null
        wait "$DPID" 2>/dev/null
        sudo rm -f "$SOCK"
    fi
    if [ "$LOADED_MODULES" = 1 ]; then
        for ((i = ${#MODULES[@]} - 1; i >= 0; i--)); do
            sudo rmmod "${MODULES[$i]}" 2>/dev/null
        done
        echo "驱动模块已卸载。"
    fi
}

ensure_driver() {
    [ -e /dev/tuxedo_io ] && return 0
    # 系统中已经有驱动（软件包）——直接加载。
    if modinfo tuxedo_io >/dev/null 2>&1; then
        sudo modprobe -a tuxedo_keyboard uniwill_wmi tuxedo_io && sleep 1 && return 0
    fi
    # 在本目录中构建的模块（./build-driver.sh）。
    local b="$HERE/driver/build"
    if [ -f "$b/tuxedo_io/tuxedo_io.ko" ]; then
        sudo modprobe -a led_class_multicolor sparse_keymap 2>/dev/null
        sudo insmod "$b/tuxedo_compatibility_check/tuxedo_compatibility_check.ko" &&
            sudo insmod "$b/tuxedo_keyboard.ko" &&
            sudo insmod "$b/uniwill_wmi.ko" &&
            sudo insmod "$b/tuxedo_io/tuxedo_io.ko" &&
            LOADED_MODULES=1 && sleep 1 && return 0
    fi
    echo "没有 /dev/tuxedo_io：未找到驱动。" >&2
    echo "请在本目录中构建：./build-driver.sh（见 README.txt）" >&2
    echo "或使用模拟检查界面：./run.sh --mock" >&2
    return 1
}

start_daemon() {
    # $@ — 守护进程命令；在后台启动。
    "$@" --socket "$SOCK" --state "$HERE/state/state.json" </dev/null >"$LOG" 2>&1 &
    DPID=$!
    for _ in $(seq 50); do
        [ -S "$SOCK" ] && return 0
        if [ ! -d "/proc/$DPID" ]; then
            echo "守护进程因错误退出：" >&2
            cat "$LOG" >&2
            DPID=""
            return 1
        fi
        sleep 0.1
    done
    echo "守护进程在 5 秒内未打开套接字，日志：$LOG" >&2
    return 1
}

MODE="${1:-}"
[ $# -gt 0 ] && shift

case "$MODE" in
    --mock)
        SOCK="${XDG_RUNTIME_DIR:-/tmp}/openrevo-mock.sock"
        trap cleanup EXIT HUP INT TERM
        # 模拟模式无需 root——将 sudo 替换为直接运行。
        sudo() { "$@"; }
        start_daemon "$HERE/bin/openrevod" --mock || exit 1
        ;;
    probe)
        sudo -v || exit 1
        trap cleanup EXIT HUP INT TERM
        ensure_driver || exit 1
        sudo "$HERE/bin/openrevo" probe
        exit
        ;;
    "")
        echo "守护进程需要 root 权限。"
        sudo -v || exit 1
        trap cleanup EXIT HUP INT TERM
        ensure_driver || exit 1
        start_daemon sudo "$HERE/bin/openrevod" || exit 1
        echo "守护进程已启动，日志：$LOG"
        ;;
    *)
        sed -n '2,9p' "$0"
        exit 2
        ;;
esac

# 其余参数会传给界面（例如 --page N）。
OPENREVO_SOCKET="$SOCK" "$HERE/bin/openrevo-gui" "$@"
