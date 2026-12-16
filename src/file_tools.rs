use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

pub const ZIP: u32 = 970;
pub const PNG: u32 = 971;
pub const JPEG: u32 = 972;

pub fn supported(path: &Path, action: u32) -> bool {
    if !path.is_file() {
        return false;
    }
    match action {
        ZIP => true,
        PNG | JPEG => path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                ["png", "jpg", "jpeg"]
                    .iter()
                    .any(|v| ext.eq_ignore_ascii_case(v))
            }),
        _ => false,
    }
}
pub fn launch(path: &Path, action: u32) -> io::Result<()> {
    if !path.is_absolute() || !supported(path, action) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Archivo no compatible o no disponible",
        ));
    }
    let format = match action {
        ZIP => "Zip",
        PNG => "Png",
        JPEG => "Jpeg",
        _ => unreachable!(),
    };
    let root = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LocalAppData no disponible"))?
        .join("DynamicBarNativePreview/file-tools");
    fs::create_dir_all(&root)?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    let helper = root.join(format!("file-helper-{}-{nonce}", std::process::id()));
    fs::create_dir(&helper)?;
    let result = (|| {
        for (name, content) in [
            ("core.ps1", include_str!("../file-tools/core.ps1")),
            ("ui.ps1", include_str!("../file-tools/ui.ps1")),
        ] {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(helper.join(name))?;
            file.write_all(b"\xef\xbb\xbf")?;
            file.write_all(content.trim_start_matches('\u{feff}').as_bytes())?;
            file.sync_all()?;
        }
        let powershell = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Windows no disponible"))?
            .join("System32/WindowsPowerShell/v1.0/powershell.exe");
        Command::new(powershell)
            .args([
                "-NoProfile",
                "-STA",
                "-ExecutionPolicy",
                "Bypass",
                "-WindowStyle",
                "Hidden",
                "-File",
            ])
            .arg(helper.join("ui.ps1"))
            .arg("-Source")
            .arg(path)
            .arg("-Format")
            .arg(format)
            .creation_flags(0x08000000)
            .spawn()?;
        Ok(())
    })();
    if result.is_err() {
        for name in ["core.ps1", "ui.ps1"] {
            let _ = fs::remove_file(helper.join(name));
        }
        let _ = fs::remove_dir(helper);
    }
    result
}
