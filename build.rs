fn main() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let root = std::env::var("CARGO_MANIFEST_DIR").expect("missing Cargo manifest path");
        println!("cargo:rerun-if-changed=app.manifest");
        println!("cargo:rustc-link-arg-bin=dynamicbar-native-preview=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bin=dynamicbar-native-preview=/MANIFESTUAC:NO");
        println!(
            "cargo:rustc-link-arg-bin=dynamicbar-native-preview=/MANIFESTINPUT:{root}/app.manifest"
        );
    }
}
