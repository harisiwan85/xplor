fn main() {
    println!("cargo:rerun-if-changed=assets/xplor.rc");
    println!("cargo:rerun-if-changed=assets/xplor.manifest");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".to_string());
    let obj = format!("{}\\assets\\xplor.res.o", manifest_dir);
    println!("cargo:rustc-link-arg-bins={}", obj);
}
