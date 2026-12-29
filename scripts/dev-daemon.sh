#!/bin/bash
# 在笔记本上调试运行：sudo ./scripts/dev-daemon.sh
# 启动 target/debug/openrevod，套接字为 /run/openrevo-dev.sock，设置存放在
# build/dev-state，日志为 build/daemon.log。按 Ctrl+C 停止。
# 驱动必须已加载（安装软件包，或执行 ./scripts/build-driver.sh 后再 insmod）。
# 在它运行期间，客户端无需 root：
#   OPENREVO_SOCKET=/run/openrevo-dev.sock ./target/debug/openrevo status
#   OPENREVO_SOCKET=/run/openrevo-dev.sock ./target/debug/openrevo-gui
# 重新构建后重启：touch build/dev-restart
set -uo pipefail
ROOT="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
SOCK=/run/openrevo-dev.sock
[ "$(id -u)" = 0 ] || { echo "需要 root：sudo $0" >&2; exit 1; }
[ -e /dev/tuxedo_io ] || { echo "没有 /dev/tuxedo_io：请加载驱动（modprobe tuxedo_io）" >&2; exit 1; }

pkill -f "openrevod --socket $SOCK" && sleep 0.5
mkdir -p "$ROOT/build/dev-state"
PID=""
cleanup() {
    [ -n "$PID" ] && kill "$PID" 2>/dev/null && wait "$PID" 2>/dev/null
    rm -f "$SOCK"
    chown -R "${SUDO_UID:-0}:${SUDO_GID:-0}" "$ROOT/build/dev-state" "$ROOT/build/daemon.log" 2>/dev/null
}
trap cleanup EXIT

while true; do
    # 不用管道：$! 必须是守护进程本身的 PID。
    "$ROOT/target/debug/openrevod" --socket "$SOCK" \
        --state "$ROOT/build/dev-state/state.json" >>"$ROOT/build/daemon.log" 2>&1 &
    PID=$!
    echo "守护进程已启动；日志：$ROOT/build/daemon.log"
    while kill -0 "$PID" 2>/dev/null && [ ! -e "$ROOT/build/dev-restart" ]; do sleep 0.5; done
    kill "$PID" 2>/dev/null
    wait "$PID" 2>/dev/null
    PID=""
    if [ -e "$ROOT/build/dev-restart" ]; then
        rm -f "$ROOT/build/dev-restart"
        echo "--- 重新构建后重启"
        continue
    fi
    break
done
