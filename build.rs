fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.manifest");
    if std::env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }
    // Building on Windows with the Microsoft toolchain: embed the manifest with the linker.
    if std::env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc" {
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{dir}\\app.manifest");
        return;
    }
    let out = format!("{}/app_res.o", std::env::var("OUT_DIR").unwrap());
    let ok = std::process::Command::new("x86_64-w64-mingw32-windres")
        .args(["app.rc", "-O", "coff", "-o", &out])
        .status()
        .expect("windres not found")
        .success();
    assert!(ok, "windres failed");
    println!("cargo:rustc-link-arg-bins={out}");
}
