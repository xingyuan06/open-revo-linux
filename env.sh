# source env.sh — 项目本地工具链（不会安装到系统）
_OR_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export RUSTUP_HOME="$_OR_ROOT/.toolchain/rustup"
export CARGO_HOME="$_OR_ROOT/.toolchain/cargo"
export QT_DIR="$(ls -d "$_OR_ROOT"/.toolchain/qt/6.*/gcc_64 2>/dev/null | head -1)"
if [ -n "$QT_DIR" ]; then
    export QMAKE="$QT_DIR/bin/qmake"
    export PATH="$CARGO_HOME/bin:$QT_DIR/bin:$PATH"
    export LD_LIBRARY_PATH="$QT_DIR/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
    # libGL.so（开发用符号链接）只供链接器使用；库本身来自系统。
    export RUSTFLAGS="-L native=$_OR_ROOT/.toolchain/linkfix${RUSTFLAGS:+ $RUSTFLAGS}"
else
    # 使用系统 Qt（qt6-qtdeclarative-devel / qt6-declarative-dev）——仅用于
    # 开发；便携版和软件包必须使用项目自带的 Qt 构建。
    export QMAKE="$(command -v qmake6 || command -v qmake)"
    export PATH="$CARGO_HOME/bin:$PATH"
fi
export CXXFLAGS="-Wno-sfinae-incomplete${CXXFLAGS:+ $CXXFLAGS}"
