fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    println!("cargo:rerun-if-changed=src/av.m");
    let out = std::env::var("OUT_DIR").unwrap();
    let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "aarch64" => "arm64",
        _ => "x86_64",
    };
    assert!(
        std::process::Command::new("xcrun")
            .args([
                "clang",
                "-arch",
                arch,
                "-fobjc-arc",
                "-fblocks",
                "-c",
                "src/av.m",
                "-o",
                &format!("{out}/av.o")
            ])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        std::process::Command::new("xcrun")
            .args([
                "ar",
                "rcs",
                &format!("{out}/libtheoav.a"),
                &format!("{out}/av.o")
            ])
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-search=native={out}");
    println!("cargo:rustc-link-lib=static=theoav");
    for framework in ["Foundation", "AVFoundation", "CoreMedia", "CoreVideo"] {
        println!("cargo:rustc-link-lib=framework={framework}")
    }
    println!("cargo:rustc-link-lib=objc");
}
