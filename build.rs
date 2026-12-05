fn main() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let root = std::env::var("CARGO_MANIFEST_DIR").expect("missing Cargo manifest path");
        println!("cargo:rerun-if-changed=app.manifest");
        println!("cargo:rustc-link-arg-bin=dynamicbar-native-preview=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bin=dynamicbar-native-preview=/MANIFESTUAC:NO");
        println!(
            "cargo:rustc-link-arg-bin=dynamicbar-native-preview=/MANIFESTINPUT:{root}/app.manifest"
        );
        let version = std::env::var("CARGO_PKG_VERSION").unwrap();
        let numeric = format!("{},0", version.replace('.', ","));
        let output = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        let resource = output.join("version.rc");
        let compiled = output.join("version.res");
        std::fs::write(
            &resource,
            format!(
                r#"
1 VERSIONINFO
FILEVERSION {numeric}
PRODUCTVERSION {numeric}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0
FILEOS 0x40004L
FILETYPE 0x1L
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904b0"
  BEGIN
   VALUE "CompanyName", "Marcos0o0\0"
   VALUE "FileDescription", "DynamicBar Beta\0"
   VALUE "FileVersion", "{version}\0"
   VALUE "InternalName", "DynamicBar\0"
   VALUE "OriginalFilename", "DynamicBar.exe\0"
   VALUE "ProductName", "DynamicBar\0"
   VALUE "ProductVersion", "{version}\0"
   VALUE "LegalCopyright", "Copyright (C) 2026 Marcos0o0. GPL-3.0-only.\0"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x0409, 1200
 END
END
"#
            ),
        )
        .unwrap();
        let sdk = std::path::PathBuf::from(
            std::env::var_os("ProgramFiles(x86)").expect("Windows SDK required"),
        )
        .join("Windows Kits/10/bin");
        let mut tools: Vec<_> = std::fs::read_dir(sdk)
            .expect("Windows SDK required")
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let version: Option<Vec<u32>> = entry
                    .file_name()
                    .to_str()?
                    .split('.')
                    .map(|v| v.parse().ok())
                    .collect();
                let rc = entry.path().join("x64/rc.exe");
                rc.is_file().then_some((version?, rc))
            })
            .collect();
        tools.sort_by(|a, b| a.0.cmp(&b.0));
        let rc = &tools.last().expect("rc.exe from Windows SDK required").1;
        let status = std::process::Command::new(rc)
            .arg("/nologo")
            .arg("/fo")
            .arg(&compiled)
            .arg(&resource)
            .status()
            .expect("Cannot run rc.exe");
        assert!(status.success(), "Cannot compile Windows version metadata");
        println!(
            "cargo:rustc-link-arg-bin=dynamicbar-native-preview={}",
            compiled.display()
        );
    }
}
