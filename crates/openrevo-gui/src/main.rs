//! openrevo-gui——图形界面（Qt 6 / QML）。

mod controller;
mod single_instance;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QUrl};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    // 调试用的窗口截图不影响已经运行的界面。
    if !has("--screenshot") {
        if let single_instance::Instance::Secondary = single_instance::acquire(!has("--tray")) {
            return;
        }
    }

    // 界面基于 Fusion 设计；其他样式不会打进便携版。
    if std::env::var_os("QT_QUICK_CONTROLS_STYLE").is_none() {
        std::env::set_var("QT_QUICK_CONTROLS_STYLE", "Fusion");
    }
    // KDE 主题（KDEPlasmaPlatformTheme）会通过 KStatusNotifierItem 创建托盘图标，
    // 而它会创建 QMenu——没有 QApplication 就会 abort。
    // 如果使用系统 Qt（开发构建），该主题会被加载，通过 portal 主题也能加载：
    // 后者会把桌面主题作为基础。内置的 `generic` 主题不加载插件，其托盘使用
    // Qt 自带的 QDBusTrayIcon（同一个 StatusNotifierItem 协议），不需要 Qt Widgets。
    std::env::set_var("QT_QPA_PLATFORMTHEME", "generic");

    let mut app = QGuiApplication::new();
    let mut engine = QQmlApplicationEngine::new();

    if let Some(engine) = engine.as_mut() {
        engine.load(&QUrl::from("qrc:/qt/qml/org/openrevo/qml/Main.qml"));
    }

    if let Some(app) = app.as_mut() {
        app.exec();
    }
    single_instance::release();
}
