#!/bin/sh
# DKMS、portable 和 scripts/build-driver.sh 共用的构建入口。
set -eu
kdir=$1
out=$2
shift 2
# Ubuntu Mainline 在系统 gcc-13 时可能需要 gcc-15。
# 不要替换 Fedora 的编译器（不带后缀的 gcc）和 Clang。
cc=
if [ -r "$kdir/.config" ]; then
    cc=$(sed -nE 's/^CONFIG_CC_VERSION_TEXT="([a-zA-Z0-9_]+-linux-gnu-)?(gcc-[0-9]+)([ "].*)$/\2/p' "$kdir/.config")
fi
if [ -n "$cc" ]; then
    if ! command -v "$cc" >/dev/null 2>&1; then
        echo "openrevo: $kdir 需要 $cc。请安装 $cc 并重新构建。" >&2
        if command -v apt-get >/dev/null 2>&1; then
            echo "openrevo: 如果该软件包可用，请执行 sudo apt install $cc" >&2
        fi
        exit 1
    fi
    set -- "$@" "CC=$cc"
fi
exec make -C "$kdir" "M=$out" "$@" modules
