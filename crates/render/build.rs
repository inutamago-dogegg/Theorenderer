fn main() {
    println!("cargo:rustc-check-cfg=cfg(has_dxc)");
    let path = "../../target/dxc/bin/x64/dxc.exe";
    println!("cargo:rerun-if-changed={path}");
    if std::path::Path::new(path).is_file() {
        println!("cargo:rustc-cfg=has_dxc");
    }
}
