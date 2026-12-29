#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod launch;
mod ui;
use std::{env, fs::File, io::Write, path::Path, process::ExitCode};

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.is_empty() {
        ui::run()?;
        return Ok(());
    }
    let usage = "使い方: theorenderer render <作品フォルダ> --time <秒> --out <png>";
    let [cmd, root, t, seconds, o, out] = args.as_slice() else {
        return Err(usage.into());
    };
    if cmd != "render" || t != "--time" || o != "--out" {
        return Err(usage.into());
    }
    let time = seconds
        .to_str()
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|s| s.is_finite())
        .ok_or("時刻には 0 や 1.5 などの秒数を指定してください。")?;
    let project = theo_core::storage::resume(Path::new(root)).map_err(|e| {
        format!(
            "作品を開けません。{} を確認してください。{e}",
            Path::new(root).display()
        )
    })?;
    if let Some(notice) = project.notice {
        eprintln!("{notice}")
    }
    let project = project.project;
    let png = render::png(&project, time).map_err(|e| {
        format!(
            "「{}」を描画できません。{e} 描画環境を確認してください。",
            project.name
        )
    })?;
    let mut file = File::create_new(out).map_err(|e| {
        format!(
            "{} を作成できません。別のファイル名か保存先を指定してください。{e}",
            Path::new(out).display()
        )
    })?;
    file.write_all(&png)
        .and_then(|_| file.sync_all())
        .map_err(|e| {
            format!("PNG を書き込めません。空き容量と書き込み権限を確認してください。{e}")
        })?;
    Ok(())
}
fn main() -> ExitCode {
    // 画面を開かない書き出しでも同じ輪郭と埋め込み画像を描く。
    std::sync::LazyLock::force(&ui::REG);
    #[cfg(all(windows, not(debug_assertions)))]
    if std::env::args_os().len() > 1 {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn AttachConsole(pid: u32) -> i32;
            fn GetStdHandle(id: u32) -> *mut std::ffi::c_void;
            fn GetFileType(handle: *mut std::ffi::c_void) -> u32;
        }
        // Respect redirected stderr. GUI processes do not inherit a console by default.
        unsafe {
            if GetFileType(GetStdHandle(-12i32 as u32)) == 0 {
                AttachConsole(u32::MAX);
            }
        }
    }
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.first().is_some_and(|s| s == "cli" || s == "mcp") {
        return ExitCode::from(ui::outside::command(args) as u8);
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("{reason}");
            ExitCode::FAILURE
        }
    }
}
