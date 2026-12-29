#!/bin/bash
# 在当前内核下构建驱动到 driver/build（无需 root）。
# 需要内核头文件（kernel-devel / linux-headers-$(uname -r)）、gcc 和 make。
set -euo pipefail
HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
KDIR="/lib/modules/$(uname -r)/build"
OUT="$HERE/driver/build"

[ -d "$KDIR" ] || { echo "缺少内核头文件：请安装 kernel-devel 或 linux-headers-$(uname -r)" >&2; exit 1; }
rm -rf "$OUT"
cp -r "$HERE/driver/src" "$OUT"
sh "$HERE/driver/build-module.sh" "$KDIR" "$OUT" -j"$(nproc)"
echo
echo "完成：内核 $(uname -r) 的模块位于 $OUT"
