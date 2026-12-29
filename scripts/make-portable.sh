#!/bin/bash
# 构建便携目录 dist/openrevo-portable：复制到笔记本，
# 运行 ./run.sh——不在系统中安装任何东西。
#
#   --no-archive   不打包为 tar.xz（scripts/make-rpm.sh 会这样调用）
set -euo pipefail

ARCHIVE=1
[ "${1:-}" = --no-archive ] && ARCHIVE=0

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck source=../env.sh
source "$ROOT/env.sh"

OUT="$ROOT/dist/openrevo-portable"
if [ -n "$QT_DIR" ]; then
    QT_LIB="$QT_DIR/lib" QT_QML="$QT_DIR/qml" QT_PLUGINS="$QT_DIR/plugins"
    # 从自带的 Qt 中复制其 lib/ 下的全部内容（包括 ICU）。
    LIB_RE='.'
else
    # 系统 Qt：这种构建只能在相同发行版上运行
    # （适合在本机笔记本上验证打包）。只复制 Qt 本身。
    QT_LIB="$($QMAKE -query QT_INSTALL_LIBS)"
    QT_QML="$($QMAKE -query QT_INSTALL_QML)"
    QT_PLUGINS="$($QMAKE -query QT_INSTALL_PLUGINS)"
    LIB_RE='^libQt6'
    echo "警告：使用系统 Qt（$QT_LIB）——该构建仅适用于本发行版" >&2
fi

# qmlcachegen 针对当前 .qml 编译 AOT 代码。如果 C++ 缓存来自
# 上一个界面版本，资源与 AOT 会不一致，窗口会崩溃。
# 打包时始终从头构建 GUI。
cargo clean -p openrevo-gui --release --manifest-path "$ROOT/Cargo.toml" >/dev/null
cargo build --release --workspace --manifest-path "$ROOT/Cargo.toml"

rm -rf "$OUT"
mkdir -p "$OUT"/{bin,lib,plugins,qml,state}

cp "$ROOT"/target/release/{openrevod,openrevo,openrevo-gui} "$OUT/bin/"

# 界面使用的 QML 模块。
cp -a "$QT_QML/QtQuick" "$QT_QML/QtQml" "$OUT/qml/"
rm -rf "$OUT/qml/QtQuick/"{Particles,Dialogs,LocalStorage,Effects,VectorImage,Shapes,tooling}
# 只需要 Fusion 样式（它依赖 Basic 和 impl）。
rm -rf "$OUT/qml/QtQuick/Controls/"{Imagine,Material,Universal,FluentWinUI3,designer}
# 托盘图标及其菜单（Qt.labs.platform）。
mkdir -p "$OUT/qml/Qt/labs"
cp -a "$QT_QML/Qt/labs/platform" "$OUT/qml/Qt/labs/"

# 插件：X11 与 Wayland、图片格式、输入法。
for d in platforms wayland-decoration-client wayland-graphics-integration-client \
         wayland-shell-integration xcbglintegrations imageformats iconengines \
         platforminputcontexts; do
    [ -d "$QT_PLUGINS/$d" ] && cp -a "$QT_PLUGINS/$d" "$OUT/plugins/"
done
# 不需要没有图形界面的平台（eglfs、linuxfb、vnc）。
rm -f "$OUT"/plugins/platforms/lib{qeglfs,qlinuxfb,qvnc,qminimalegl,qvkkhrdisplay}.so
mkdir -p "$OUT/plugins/platformthemes"
cp "$QT_PLUGINS"/platformthemes/libqxdgdesktopportal.so "$OUT/plugins/platformthemes/" 2>/dev/null || true

# Qt 库：所有二进制文件和插件的依赖闭包，
# 只复制位于 Qt 目录中的库（不复制系统库）。
mapfile -t objs < <(find "$OUT/bin/openrevo-gui" "$OUT/plugins" "$OUT/qml" -name '*.so*' -o -name openrevo-gui)
declare -A seen=()
queue=("${objs[@]}")
while [ ${#queue[@]} -gt 0 ]; do
    f="${queue[0]}"
    queue=("${queue[@]:1}")
    while read -r lib; do
        name="$(basename "$lib")"
        [ -n "${seen[$name]:-}" ] && continue
        [[ "$name" =~ $LIB_RE ]] || continue
        seen[$name]=1
        cp -L "$lib" "$OUT/lib/$name"
        queue+=("$QT_LIB/$name")
    done < <(LD_LIBRARY_PATH="$QT_LIB" ldd "$f" 2>/dev/null | awk -v q="$QT_LIB/" 'index($3, q) == 1 { print $3 }')
done

# 驱动源码——按笔记本内核编译（./build-driver.sh）。
mkdir -p "$OUT/driver"
cp "$ROOT/packaging/common/build-module.sh" "$OUT/driver/"
cp -r "$ROOT"/third_party/tuxedo-drivers/src "$OUT/driver/"
cp "$ROOT"/third_party/tuxedo-drivers/{LICENSE,VERSION} "$OUT/driver/"

cp "$ROOT"/packaging/portable/{run.sh,build-driver.sh,README.txt} "$OUT/"
chmod +x "$OUT"/{run.sh,build-driver.sh}

echo
echo "完成：$OUT ($(du -sh "$OUT" | cut -f1))"
echo "所需 glibc 最高版本："
objdump -T "$OUT"/bin/* "$OUT"/lib/* 2>/dev/null | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1

[ "$ARCHIVE" = 1 ] || exit 0

# 发布用压缩包。
rm -f "$ROOT"/dist/openrevo-portable.tar.{gz,xz}
tar -C "$ROOT/dist" -cf - openrevo-portable | xz -9e -T0 > "$ROOT/dist/openrevo-portable.tar.xz"
echo "压缩包：$ROOT/dist/openrevo-portable.tar.xz ($(du -h "$ROOT/dist/openrevo-portable.tar.xz" | cut -f1))"
