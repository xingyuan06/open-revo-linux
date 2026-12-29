#!/bin/bash
# 在当前内核下构建驱动模块到 build/driver（无需 root）：
# 用于验证打过补丁的 tuxedo-drivers 能否编译通过。需要内核头文件
# （kernel-devel / linux-headers-$(uname -r)）、gcc 和 make。
#
#   ./scripts/build-driver.sh [内核版本]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
KVER="${1:-$(uname -r)}"
KDIR="/lib/modules/$KVER/build"
# 在没有内核本身的容器里只有 kernel-devel。
[ -d "$KDIR" ] || KDIR="/usr/src/kernels/$KVER"
OUT="$ROOT/build/driver"

[ -d "$KDIR" ] || { echo "缺少内核头文件 $KVER（$KDIR）" >&2; exit 1; }
rm -rf "$OUT"
mkdir -p "$OUT"
cp -r "$ROOT"/third_party/tuxedo-drivers/src/. "$OUT/"
sh "$ROOT/packaging/common/build-module.sh" "$KDIR" "$OUT" -j"$(nproc)"
echo
echo "完成："
find "$OUT" -name '*.ko' -printf '  %P\n' | sort
