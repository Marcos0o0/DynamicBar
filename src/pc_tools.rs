use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

pub fn launch(startup: bool, owner: windows::Win32::Foundation::HWND) -> io::Result<()> {
    let root = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LocalAppData no disponible"))?
        .join("DynamicBarNativePreview/pc-tools");
    fs::create_dir_all(&root)?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    let helper = root.join(format!("pc-helper-{}-{nonce}", std::process::id()));
    fs::create_dir(&helper)?;
    let result = (|| {
        for (name, content) in [
            ("window.ps1", include_str!("../scripts/window.ps1")),
            ("core.ps1", include_str!("../pc-tools/core.ps1")),
            ("ui.ps1", include_str!("../pc-tools/ui.ps1")),
        ] {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(helper.join(name))?;
            file.write_all(b"\xef\xbb\xbf")?;
            file.write_all(content.trim_start_matches('\u{feff}').as_bytes())?;
            file.sync_all()?;
        }
        let executable = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Windows no disponible"))?
            .join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let child = Command::new(executable)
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
            .arg("-Mode")
            .arg(if startup { "Startup" } else { "Brightness" })
            .arg("-OwnerHandle")
            .arg((owner.0 as isize).to_string())
            .creation_flags(0x08000000)
            .spawn()?;
        let _ = unsafe {
            windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(child.id())
        };
        Ok(())
    })();
    if result.is_err() {
        for name in ["core.ps1", "ui.ps1", "window.ps1"] {
            let _ = fs::remove_file(helper.join(name));
        }
        let _ = fs::remove_dir(helper);
    }
    result
}
