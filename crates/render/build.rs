fn main() {
    println!("cargo:rustc-check-cfg=cfg(has_dxc)");
    let tool = if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        "x64/dxc.exe"
    } else {
        "dxc"
    };
    let path = format!("../../target/dxc/bin/{tool}");
    println!("cargo:rerun-if-changed={path}");
    if std::path::Path::new(&path).is_file() {
        println!("cargo:rustc-cfg=has_dxc");
    }
}
