#!/bin/bash
# 从 TUXEDO 源码更新 third_party/tuxedo-drivers/src：
# 下载 UPSTREAM 版本的压缩包，校验 SHA256，应用 patches/*.patch，
# 只保留 Open Revo 需要的模块。
#
#   ./scripts/update-driver.sh            — 用当前的 UPSTREAM/SHA256 重建 src
#   ./scripts/update-driver.sh 4.26.0     — 切换到新版本（SHA256 会自动写入
#                                           ——请手动与 GitLab 核对）
#
# 更新后请修改 VERSION（DKMS 中的模块版本）并验证构建：
#   ./scripts/build-driver.sh
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TD="$ROOT/third_party/tuxedo-drivers"
UPSTREAM="${1:-$(cat "$TD/UPSTREAM")}"
URL="https://gitlab.com/tuxedocomputers/development/packages/tuxedo-drivers/-/archive/v$UPSTREAM/tuxedo-drivers-v$UPSTREAM.tar.gz"
WORK="$ROOT/build/driver-update"

rm -rf "$WORK"
mkdir -p "$WORK"
curl -sSfL -o "$WORK/src.tar.gz" "$URL"

if [ $# -eq 0 ]; then
    echo "$(cat "$TD/SHA256")  $WORK/src.tar.gz" | sha256sum -c --quiet
else
    echo "$UPSTREAM" > "$TD/UPSTREAM"
    sha256sum "$WORK/src.tar.gz" | cut -d' ' -f1 > "$TD/SHA256"
    echo "新版本 $UPSTREAM，SHA256 $(cat "$TD/SHA256")"
fi

tar -C "$WORK" -xzf "$WORK/src.tar.gz"
UP="$WORK/tuxedo-drivers-v$UPSTREAM"
for p in "$TD"/patches/*.patch; do
    patch -d "$UP" -Np1 --no-backup-if-mismatch -i "$p"
done

rm -rf "$TD/src"
mkdir -p "$TD/src"
S="$UP/src"
cp "$S"/clevo_acpi.c "$S"/clevo_wmi.c "$S"/clevo_interfaces.h "$S"/clevo_keyboard.h "$S"/clevo_leds.h \
   "$S"/tuxedo_keyboard.c "$S"/tuxedo_keyboard_common.h \
   "$S"/uniwill_wmi.c "$S"/uniwill_interfaces.h "$S"/uniwill_keyboard.h "$S"/uniwill_leds.h \
   "$TD/src/"
cp -r "$S"/tuxedo_io "$S"/tuxedo_compatibility_check "$TD/src/"
# 只保留我们的模块：其余的（nb04、nb05、ite……）要么已在内核中，要么不需要，
# 而且来自 DKMS 的副本会替换内核模块。
cat > "$TD/src/Kbuild" <<'EOF'
obj-m += clevo_acpi.o
obj-m += clevo_wmi.o
obj-m += tuxedo_keyboard.o
obj-m += uniwill_wmi.o

obj-y += tuxedo_compatibility_check/
obj-y += tuxedo_io/
EOF
cp "$UP/LICENSE" "$TD/LICENSE"
cp "$UP/files/usr/lib/modprobe.d/tuxedo-drivers-backlist-upstream-conflicts.conf" "$TD/blacklist.conf"

echo "完成：$TD/src（tuxedo-drivers $UPSTREAM + $(ls "$TD"/patches/*.patch | wc -l) 个补丁）"
