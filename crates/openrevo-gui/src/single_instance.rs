//! 每个用户只运行一个界面实例。
//!
//! 第一个实例在 `$XDG_RUNTIME_DIR` 中监听套接字；再次启动时（例如界面已在托盘中，
//! 又从菜单启动），新实例会请求它显示窗口，然后退出。

use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::Mutex;

/// 第一个实例的监听套接字，直到被 `listen` 接管。
static LISTENER: Mutex<Option<UnixListener>> = Mutex::new(None);
/// 如果套接字属于本实例，则保存其路径（退出时删除）。
static OWNED: Mutex<Option<PathBuf>> = Mutex::new(None);

pub enum Instance {
    /// 这是第一个实例——继续启动。
    Primary,
    /// 另一个实例已在运行；如果要求显示窗口，已向它发送 `show`。
    Secondary,
}

/// `show`——请求已运行的实例显示窗口。
pub fn acquire(show: bool) -> Instance {
    // 没有 $XDG_RUNTIME_DIR（非图形会话）时不启用单实例保护。
    let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") else { return Instance::Primary };
    let path = PathBuf::from(dir).join("openrevo-gui.sock");
    for _ in 0..2 {
        match UnixListener::bind(&path) {
            Ok(l) => {
                *LISTENER.lock().unwrap() = Some(l);
                *OWNED.lock().unwrap() = Some(path);
                return Instance::Primary;
            }
            Err(e) if e.kind() == ErrorKind::AddrInUse => match UnixStream::connect(&path) {
                Ok(mut s) => {
                    if show {
                        let _ = s.write_all(b"show\n");
                    }
                    return Instance::Secondary;
                }
                // 套接字是崩溃实例遗留下来的。
                Err(_) => {
                    let _ = std::fs::remove_file(&path);
                }
            },
            Err(_) => return Instance::Primary,
        }
    }
    Instance::Primary
}

/// 等待其他启动实例发来的请求；`on_show` 在后台线程中调用。
pub fn listen(on_show: impl Fn() + Send + 'static) {
    let Some(listener) = LISTENER.lock().unwrap().take() else { return };
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut buf = String::new();
            let _ = stream.read_to_string(&mut buf);
            if buf.trim() == "show" {
                on_show();
            }
        }
    });
}

/// 退出时删除本实例的套接字。
pub fn release() {
    if let Some(path) = OWNED.lock().unwrap().take() {
        let _ = std::fs::remove_file(path);
    }
}
