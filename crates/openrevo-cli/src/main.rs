//! openrevo —— 守护进程的命令行客户端与驱动检查工具。

use openrevo_core::backend::{fan_percent, Backend, Mock, TuxedoIo};
use openrevo_core::ipc::{self, Request, Status};
use openrevo_core::protocol::{
    parse_kbd_color, ChargeLimit, ChargeProfile, ChargeVoltage, PerfMode, CHARGE_LIMIT_MAX, CHARGE_LIMIT_MIN, KBD_COLORS,
};
use openrevo_core::sysinfo::SysInfo;

const USAGE: &str = "\
用法：openrevo 命令

通过守护进程 openrevod：
  status                                  当前状态
  perf office|balanced|turbo              性能模式（办公/均衡/极速）
  charge high_capacity|balanced|stationary
                                          充电配置（充满/均衡/始终接电源；仅 WUJIE15-GX5HRXG 支持 100/80/60%）
  limit 40..100|off                       充电上限百分比，仅 WUJIE15-GX5HRXG 支持（off = 100）
  fanmax on|off|toggle                    风扇全速
  fnlock on|off|toggle                    Fn Lock
  kbd off|on|toggle|0..N                  键盘背光（N 为最大亮度）
  kbd color 名称|RRGGBB                   背光颜色：white、red、orange、yellow、
                                          green、cyan、blue、purple 或自定义颜色
  usbcharge on|off                        关机时 USB 供电
  acboot on|off                           接通电源时自动开机
  reapply                                 重新应用已保存的设置

直接通过 /dev/tuxedo_io（需要 root，不需要守护进程，只读）：
  probe [--mock]                          检查驱动并读取寄存器

环境变量 OPENREVO_SOCKET 指定守护进程套接字路径";

fn die(msg: impl std::fmt::Display) -> ! {
    eprintln!("错误：{msg}");
    std::process::exit(1)
}

fn onoff(v: Option<bool>) -> &'static str {
    match v {
        Some(true) => "开",
        Some(false) => "关",
        None => "—",
    }
}

fn mode_line(raw: Option<u8>) -> String {
    match raw {
        Some(v) => match PerfMode::from_raw(v) {
            Some(m) => format!("{} (EC 0x{v:02x})", m.name()),
            None => format!("未知（EC 0x{v:02x}）"),
        },
        None => "—".into(),
    }
}

fn limit_line(l: ChargeLimit) -> String {
    if l.effective() {
        format!("{}%", l.percent)
    } else if l.percent > 0 && l.percent < CHARGE_LIMIT_MAX {
        format!("无（EC 中为 {}%，但 EC 未执行）", l.percent)
    } else {
        "无".into()
    }
}

fn voltage_line(v: ChargeVoltage) -> String {
    let d = v.derating_per_cell();
    let note = if d > 0 { format!("，EC 每电芯降低 {d} mV") } else { String::new() };
    format!("{:.2} / {:.2} V ({}S{note})", f64::from(v.charge_mv) / 1000.0, f64::from(v.full_mv) / 1000.0, v.cells)
}

fn print_status(s: &Status) {
    let i = &s.sysinfo;
    println!("后端:            {}", s.backend);
    println!("设备:            {} {} (主板 {})", i.vendor, i.product, i.board);
    println!("BIOS / EC:       {} ({}) / {}", i.bios_version, i.bios_date, i.ec_version);
    println!("模式:            {}", mode_line(s.perf_mode_raw));
    if let Some(m) = s.perf_mode() {
        if let Some((pl1, pl2)) = i.mode_limits(m) {
            println!("                 AC 供电实测: {pl1} W，短时 {pl2} W");
        }
        if let Some((pl1, pl2)) = i.battery_mode_limits(m) {
            println!("                 电池供电实测: {pl1} W，短时 {pl2} W");
        }
    }
    let charge = match (s.charge_profile, s.charge_limit) {
        (Some(p), _) => p.name(),
        (None, Some(_)) => "自定义上限",
        (None, None) => "—",
    };
    println!("充电配置:        {charge}");
    if let Some(l) = s.charge_limit {
        println!("充电上限:        {}", limit_line(l));
    }
    println!("Fn Lock:         {}", onoff(s.fn_lock));
    if let Some(k) = s.kbd_backlight {
        let color = k.color.map_or(String::new(), |[r, g, b]| format!("，颜色 #{r:02x}{g:02x}{b:02x}"));
        let level = if k.brightness == 0 { "关".to_string() } else { format!("{}/{}", k.brightness, k.max_brightness) };
        println!("键盘背光:        {level}{color}");
    }
    if s.usb_powershare.is_some() {
        println!("关机时 USB 供电:  {}", onoff(s.usb_powershare));
    }
    if s.ac_auto_boot.is_some() {
        println!("接通电源开机:    {}", onoff(s.ac_auto_boot));
    }
    if let Some(c) = s.battery_cycles {
        println!("电池循环:        {c}");
    }
    if let Some(v) = s.charge_voltage {
        println!("充电电压:        {}", voltage_line(v));
    }
    let pct = |v: Option<u8>| v.map_or("—".to_string(), |v| format!("{v}%"));
    let max = if s.fan_max == Some(true) { " (全速)" } else { "" };
    println!("风扇:            {} / {}{max}", pct(s.fan1_pct), pct(s.fan2_pct));
    if let Some(t) = s.ec_cpu_temp {
        println!("EC 温度:         {t} °C");
    }
    if let Some(p) = s.cpu_power_w {
        println!("CPU 功耗:        {p:.1} W");
    }
    for e in &s.errors {
        println!("! {e}");
    }
}

fn probe(mock: bool) {
    let i = SysInfo::read();
    println!("DMI: {} {} / 主板 {} / BIOS {} ({}) / EC {}", i.vendor, i.product, i.board, i.bios_version, i.bios_date, i.ec_version);
    let (mut b, profiles): (Box<dyn Backend>, i32) = if mock {
        (Box::new(Mock::default()), 3)
    } else {
        match TuxedoIo::open() {
            Ok(b) => {
                let n = b.profiles_available();
                (Box::new(b), n)
            }
            Err(e) => die(e),
        }
    };
    println!("后端: {}", b.describe());
    println!("驱动中的模式数: {profiles}{}", if profiles < 3 { " —— 主板不在驱动列表中，模式不可用" } else { "" });
    match b.perf_mode_raw() {
        Ok(v) => println!("0x0751 (模式): {}", mode_line(Some(v))),
        Err(e) => println!("0x0751 (模式): 错误: {e}"),
    }
    match b.charge_profile() {
        Ok(p) => println!("充电配置: {}", p.name()),
        Err(e) => println!("充电配置: {e}"),
    }
    match b.charge_limit() {
        Ok(l) => println!(
            "充电上限: 0x07B9 = {}%, 0x0742 位 2 = {} — {}",
            l.percent,
            l.active as u8,
            limit_line(l)
        ),
        Err(e) => println!("充电上限: {e}"),
    }
    match b.battery_cycles() {
        Ok(c) => println!("电池循环: {c}"),
        Err(e) => println!("电池循环: {e}"),
    }
    match b.charge_voltage() {
        Ok(v) => println!("充电电压: {}", voltage_line(v)),
        Err(e) => println!("充电电压: {e}"),
    }
    match b.fn_lock() {
        Ok(v) => println!("fn_lock: {}", onoff(Some(v))),
        Err(e) => println!("fn_lock: {e}"),
    }
    for fan in 0..2 {
        match b.fan_raw(fan) {
            Ok(v) => println!("风扇 {}: {v}/200 ({}%)", fan + 1, fan_percent(v)),
            Err(e) => println!("风扇 {}: {e}", fan + 1),
        }
    }
    match b.ec_cpu_temp() {
        Ok(v) => println!("EC CPU 温度: {v} °C"),
        Err(e) => println!("EC CPU 温度: {e}"),
    }
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        println!("{USAGE}");
        return;
    }
    let mock = match args.iter().position(|a| a == "--mock") {
        Some(i) => {
            args.remove(i);
            true
        }
        None => false,
    };
    let cmd = args.remove(0);
    let arg = |i: usize| args.get(i).map(String::as_str);

    let req = match cmd.as_str() {
        "status" => Request::Status,
        "perf" => {
            let s = arg(0).unwrap_or_else(|| die(USAGE));
            Request::SetPerfMode {
                mode: PerfMode::from_name(s).unwrap_or_else(|| die(format!("未知模式：{s}"))),
            }
        }
        "charge" => {
            let s = arg(0).unwrap_or_else(|| die(USAGE));
            Request::SetChargeProfile {
                profile: ChargeProfile::from_name(s).unwrap_or_else(|| die(format!("未知充电配置：{s}"))),
            }
        }
        "limit" => {
            let s = arg(0).unwrap_or_else(|| die(USAGE));
            let percent = match s {
                "off" | "none" => CHARGE_LIMIT_MAX,
                _ => s
                    .trim_end_matches('%')
                    .parse()
                    .ok()
                    .filter(|p| (CHARGE_LIMIT_MIN..=CHARGE_LIMIT_MAX).contains(p))
                    .unwrap_or_else(|| die(format!("充电上限须在 {CHARGE_LIMIT_MIN}–{CHARGE_LIMIT_MAX} 之间，或使用 off"))),
            };
            Request::SetChargeLimit { percent }
        }
        "fnlock" => Request::SetFnLock {
            enabled: match arg(0) {
                Some("on") => true,
                Some("off") => false,
                Some("toggle") => match ipc::request(&Request::Status) {
                    Ok(s) => !s.fn_lock.unwrap_or_else(|| die("不支持 Fn Lock")),
                    Err(e) => die(e),
                },
                _ => die(USAGE),
            },
        },
        "fanmax" => Request::SetFanMax {
            enabled: match arg(0) {
                Some("on") => true,
                Some("off") => false,
                Some("toggle") => match ipc::request(&Request::Status) {
                    Ok(s) => !s.fan_max.unwrap_or_else(|| die("无法与 EC 通信")),
                    Err(e) => die(e),
                },
                _ => die(USAGE),
            },
        },
        "kbd" => {
            let status = || ipc::request(&Request::Status).unwrap_or_else(|e| die(e));
            let kbd = || status().kbd_backlight.unwrap_or_else(|| die("未找到键盘背光"));
            match arg(0) {
                Some("color") => {
                    let s = arg(1).unwrap_or_else(|| die(USAGE));
                    let color = parse_kbd_color(s).unwrap_or_else(|| {
                        let names: Vec<&str> = KBD_COLORS.iter().map(|(n, _)| *n).collect();
                        die(format!("颜色须为 {} 或 RRGGBB", names.join(", ")))
                    });
                    Request::SetKbdColor { color }
                }
                Some("off") => Request::SetKbdBrightness { brightness: 0 },
                // `on` 表示开启——使用一半亮度。
                Some("on") => Request::SetKbdBrightness { brightness: kbd().max_brightness.div_ceil(2) },
                Some("toggle") => {
                    let k = kbd();
                    let brightness = if k.brightness > 0 { 0 } else { k.max_brightness.div_ceil(2) };
                    Request::SetKbdBrightness { brightness }
                }
                Some(n) => {
                    let max = kbd().max_brightness;
                    let brightness = n
                        .parse()
                        .ok()
                        .filter(|b| *b <= max)
                        .unwrap_or_else(|| die(format!("亮度须为 0 到 {max}，或 off、on、toggle")));
                    Request::SetKbdBrightness { brightness }
                }
                None => die(USAGE),
            }
        }
        "usbcharge" | "acboot" => {
            let enabled = match arg(0) {
                Some("on") => true,
                Some("off") => false,
                _ => die(USAGE),
            };
            if cmd == "usbcharge" {
                Request::SetUsbPowershare { enabled }
            } else {
                Request::SetAcAutoBoot { enabled }
            }
        }
        "reapply" => Request::Reapply,
        "probe" => {
            probe(mock);
            return;
        }
        "-h" | "--help" | "help" => {
            println!("{USAGE}");
            return;
        }
        other => die(format!("未知命令：{other}\n\n{USAGE}")),
    };

    match ipc::request(&req) {
        Ok(status) => print_status(&status),
        Err(e) => die(e),
    }
}
