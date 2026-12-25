use std::{env, path::PathBuf, process::Command};
fn main() {
    let dxc = "../../target/dxc/bin/x64/dxc.exe";
    println!("cargo:rerun-if-changed=src/blend.hlsl");
    println!("cargo:rerun-if-changed={dxc}");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("blend.dxil");
    let status = Command::new(dxc)
        .args(["-T", "cs_6_0", "-E", "blend", "src/blend.hlsl", "-Fo"])
        .arg(out)
        .status()
        .expect("リポジトリ直下で node tests/dxc.mjs を実行してください");
    assert!(status.success(), "合成シェーダーのコンパイルに失敗しました");
}
