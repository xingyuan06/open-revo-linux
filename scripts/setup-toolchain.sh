#!/bin/bash
# 将全部构建所需组件安装到项目内的 .toolchain/（不安装到系统）：
# 通过 rustup 安装 Rust，通过 aqtinstall 安装 Qt 6.8.3。
# 需要：curl、python3、gcc/g++、make 和系统 libGL（mesa）。
#
# 如果 download.qt.io 不可访问，请指定镜像，例如：
#   QT_MIRROR=https://mirror.yandex.ru/mirrors/qt.io/ ./scripts/setup-toolchain.sh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TC="$ROOT/.toolchain"
QT_VERSION=6.8.3
mkdir -p "$TC"

export RUSTUP_HOME="$TC/rustup" CARGO_HOME="$TC/cargo"
if [ ! -x "$CARGO_HOME/bin/cargo" ]; then
    curl -sSf https://sh.rustup.rs -o "$TC/rustup-init.sh"
    sh "$TC/rustup-init.sh" -y --no-modify-path --profile minimal
fi

if [ ! -d "$TC/qt/$QT_VERSION/gcc_64" ]; then
    python3 -m venv "$TC/venv"
    "$TC/venv/bin/pip" install --quiet aqtinstall
    AQT_CFG=() AQT_BASE=()
    if [ -n "${QT_MIRROR:-}" ]; then
        # aqt 默认从 download.qt.io 获取校验和——如果该站点不可用，
        # 安装会卡住。此时镜像也是校验和的来源。
        printf '[aqt]\nbaseurl: %s\n\n[mirrors]\ntrusted_mirrors:\n    %s\nfallbacks:\n    %s\n' \
            "$QT_MIRROR" "$QT_MIRROR" "$QT_MIRROR" > "$TC/aqt-settings.ini"
        AQT_CFG=(-c "$TC/aqt-settings.ini")
        AQT_BASE=(--base "$QT_MIRROR")
    fi
    "$TC/venv/bin/aqt" "${AQT_CFG[@]}" install-qt "${AQT_BASE[@]}" \
        linux desktop "$QT_VERSION" linux_gcc_64 -O "$TC/qt"
fi

# 链接器需要 libGL.so（开发用符号链接），而系统中通常只有 libGL.so.1。
mkdir -p "$TC/linkfix"
GL="$(/sbin/ldconfig -p | awk '/libGL\.so\.1 .*x86-64/ {print $NF; exit}')"
[ -n "$GL" ] || { echo "未找到 libGL.so.1（软件包 mesa-libGL / libgl1）" >&2; exit 1; }
ln -sf "$GL" "$TC/linkfix/libGL.so"

echo "完成。接下来：source env.sh && cargo build --workspace"
