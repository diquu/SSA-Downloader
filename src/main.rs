#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod catalog;
mod discord;
mod glass;
mod icons;
mod lupa;
mod net;
mod notify;
mod santa;
mod scripts;
mod theme;
mod ui;
mod updates;

use eframe::egui;

fn main() -> eframe::Result<()> {
    elevate::ensure();

    if std::env::args().any(|a| a == "--benchintro") {
        let mut b = lupa::Lupa::new();
        println!("geometry pass: {:.3} ms/frame", b.bench(142, 41, 400));
        return Ok(());
    }
    if std::env::args().any(|a| a == "--selftest") {
        selftest();
        return Ok(());
    }

    fatal::install_panic_hook();
    let mut failures = Vec::new();
    for renderer in [eframe::Renderer::Wgpu, eframe::Renderer::Glow] {
        match run(renderer) {
            Ok(()) => return Ok(()),
            Err(e) => failures.push(format!("{renderer}: {e}")),
        }
    }
    //ver el log completo (acordarme de sacarlo despues)
    fatal::report(&format!(
        "SSA Downloader could not open its window.\n\n{}\n\nIf this is a virtual machine, enable 3D acceleration or update the graphics driver.",
        failures.join("\n")
    ));
    std::process::exit(1);
}

fn run(renderer: eframe::Renderer) -> eframe::Result<()> {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1240.0, 820.0])
            .with_min_inner_size([900.0, 600.0])
            .with_title("SSA Downloader")
            .with_icon(icon()),
        renderer,
        wgpu_options: eframe::egui_wgpu::WgpuConfiguration {
            supported_backends: eframe::wgpu::Backends::DX12
                | eframe::wgpu::Backends::VULKAN
                | eframe::wgpu::Backends::METAL
                | eframe::wgpu::Backends::GL,
            power_preference: eframe::wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        },
        ..Default::default()
    };
    eframe::run_native(
        "SSA Downloader",
        opts,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(ui::App::new(&cc.egui_ctx)))
        }),
    )
}

mod fatal {
    pub fn install_panic_hook() {
        let default = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            report(&format!("SSA Downloader crashed.\n\n{info}"));
            default(info);
        }));
    }

    pub fn report(message: &str) {
        let log = log_path();
        if let Some(dir) = log.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log)
            .and_then(|mut f| {
                use std::io::Write;
                writeln!(f, "[{stamp}] {message}\n")
            });
        eprintln!("{message}");
        show(&format!("{message}\n\nLog: {}", log.display()));
    }

    fn log_path() -> std::path::PathBuf {
        std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("SSA-Downloader")
            .join("error.log")
    }

    #[cfg(windows)]
    fn show(message: &str) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let text = wide(message);
        let title = wide("SSA Downloader");
        unsafe {
            MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR);
        }
    }

    #[cfg(not(windows))]
    fn show(_message: &str) {}
}

fn icon() -> egui::IconData {
    match image::load_from_memory(include_bytes!("../assets/icon64.png")) {
        Ok(img) => {
            let img = img.to_rgba8();
            let (width, height) = (img.width(), img.height());
            egui::IconData { rgba: img.into_raw(), width, height }
        }
        Err(_) => egui::IconData { rgba: vec![0; 4], width: 1, height: 1 },
    }
}

mod elevate {
    pub fn ensure() {
        #[cfg(windows)]
        {
            if is_elevated() || std::env::args().any(|a| a == "--elevated") {
                return;
            }
            if relaunch() {
                std::process::exit(0);
            }
        }
    }

    #[cfg(windows)]
    fn is_elevated() -> bool {
        use std::ffi::c_void;
        #[link(name = "advapi32")]
        extern "system" {
            fn OpenProcessToken(p: *mut c_void, access: u32, tok: *mut *mut c_void) -> i32;
            fn GetTokenInformation(
                tok: *mut c_void,
                class: u32,
                info: *mut c_void,
                len: u32,
                ret: *mut u32,
            ) -> i32;
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentProcess() -> *mut c_void;
            fn CloseHandle(h: *mut c_void) -> i32;
        }
        const TOKEN_QUERY: u32 = 0x0008;
        const TOKEN_ELEVATION: u32 = 20;
        unsafe {
            let mut tok: *mut c_void = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok) == 0 {
                return false;
            }
            let mut elevated: u32 = 0;
            let mut ret: u32 = 0;
            let ok = GetTokenInformation(
                tok,
                TOKEN_ELEVATION,
                &mut elevated as *mut u32 as *mut c_void,
                4,
                &mut ret,
            );
            CloseHandle(tok);
            ok != 0 && elevated != 0
        }
    }

    #[cfg(windows)]
    fn relaunch() -> bool {
        use std::os::windows::process::CommandExt;
        let Ok(exe) = std::env::current_exe() else { return false };
        let path = exe.to_string_lossy().replace('\'', "''");
        let cmd = format!(
            "try {{ Start-Process -FilePath '{path}' -ArgumentList '--elevated' -Verb RunAs }} \
             catch {{ exit 1 }}"
        );
        std::process::Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &cmd])
            .creation_flags(0x0800_0000)
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
}

fn selftest() {
    use net::{Phase, Task};
    let root = std::env::temp_dir().join("ssa_selftest");
    let _ = std::fs::remove_dir_all(&root);
    let cats = catalog::categories();
    let eng = net::Engine::new();

    let wanted = [
        ("SSA", "MFTParser"),
        ("MeowTonynoh", "MeowModAnalyzer"),
        ("OrbDiff", "BAMReveal"),
        ("Sysinternals", "Strings"),
    ];
    let mut n = 0;
    for (cn, tn) in wanted {
        let Some(c) = cats.iter().find(|c| c.name == cn) else { continue };
        let Some(t) = c.tools.iter().find(|t| t.name == tn) else { continue };
        eng.push(Task {
            key: format!("{cn}/{tn}"),
            name: t.name.into(),
            src: t.src,
            dest: if matches!(t.src, catalog::Src::Raw(_) | catalog::Src::GhDir(..) | catalog::Src::Bundled(..)) {
                root.join(c.folder)
            } else {
                root.join(c.folder).join(t.name)
            },
            run_after: false,
            fd: false,
            known: None,
        });
        n += 1;
    }

    let mut left = n;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while left > 0 && std::time::Instant::now() < deadline {
        match eng.rx.recv_timeout(std::time::Duration::from_millis(500)) {
            Ok(net::Msg::Phase(k, p, note)) => {
                if matches!(p, Phase::Done | Phase::Failed) {
                    let mark = if p == Phase::Done { "OK  " } else { "FAIL" };
                    println!("{mark} {k}: {note}");
                    left -= 1;
                }
            }
            Ok(_) => {}
            Err(_) => eng.pump(),
        }
    }
    println!("--- files under {} ---", root.display());
    walk(&root, 0);

    println!("\n--- discovered scripts ---");
    let rx = scripts::spawn();
    match rx.recv_timeout(std::time::Duration::from_secs(120)) {
        Ok(scripts::State::Ready(v)) => {
            println!("{} scripts", v.len());
            if std::env::args().any(|a| a == "--dump") {
                for s in &v {
                    println!("      {}", s.url);
                }
            }
            for s in &v {
                println!("  [{}] {:<34} {}", s.label, s.name, s.desc);
            }
        }
        Ok(scripts::State::Failed(e)) => println!("FAILED: {e}"),
        Ok(_) => println!("still loading"),
        Err(e) => println!("timed out: {e}"),
    }
}

fn walk(d: &std::path::Path, depth: usize) {
    let Ok(rd) = std::fs::read_dir(d) else { return };
    let mut v: Vec<_> = rd.filter_map(|e| e.ok()).collect();
    v.sort_by_key(|e| e.file_name());
    for e in v {
        let p = e.path();
        let pad = "  ".repeat(depth);
        if p.is_dir() {
            println!("{pad}{}/", e.file_name().to_string_lossy());
            walk(&p, depth + 1);
        } else {
            let sz = e.metadata().map(|m| m.len()).unwrap_or(0);
            println!("{pad}{}  ({})", e.file_name().to_string_lossy(), net::human(sz));
        }
    }
}
