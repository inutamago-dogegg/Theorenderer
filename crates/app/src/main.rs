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
        .ok_or("時刻には有限の秒数を指定してください")?;
    let project =
        theo_core::storage::open(Path::new(root)).map_err(|e| format!("作品を開けません。{e}"))?;
    let png = render::png(&project, time).map_err(|e| format!("描画できません。{e}"))?;
    let mut file = File::create_new(out).map_err(|e| format!("出力先を作成できません。{e}"))?;
    file.write_all(&png)
        .and_then(|_| file.sync_all())
        .map_err(|e| format!("PNG を書き込めません。{e}"))?;
    Ok(())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("{reason}");
            ExitCode::FAILURE
        }
    }
}
