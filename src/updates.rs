use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

const CORE: &str = include_str!("../updates/core.ps1");
const UI: &str = include_str!("../updates/ui.ps1");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn exit_message() -> u32 {
    static MESSAGE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe {
        windows::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW(windows::core::w!(
            "DynamicBar.NativePreview.UpdateExit.v1"
        ))
    })
}

fn write_script(path: &Path, contents: &str) -> io::Result<()> {
    let mut file = OpenOptions::new().create_new(true).write(true).open(path)?;
    // Windows PowerShell 5.1 needs a BOM for UTF-8 scripts.
    file.write_all(b"\xef\xbb\xbf")?;
    file.write_all(contents.as_bytes())?;
    file.sync_all()
}

pub fn launch(install: bool) -> io::Result<()> {
    let root = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LocalAppData no disponible"))?
        .join("DynamicBarNativePreview/updates");
    let suffix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    let helper = root.join(format!("helper-{}-{suffix}", std::process::id()));
    fs::create_dir_all(&root)?;
    fs::create_dir(&helper)?;
    let result = (|| {
        write_script(&helper.join("core.ps1"), CORE)?;
        write_script(&helper.join("ui.ps1"), UI)?;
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
            .arg("-Mode")
            .arg(if install { "Install" } else { "Check" })
            .arg("-Source")
            .arg(std::env::current_exe()?)
            .arg("-CurrentVersion")
            .arg(VERSION)
            .creation_flags(0x08000000) // CREATE_NO_WINDOW: the updater has its own dialog.
            .spawn()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(helper.join("ui.ps1"));
        let _ = fs::remove_file(helper.join("core.ps1"));
        let _ = fs::remove_dir(helper);
    }
    result
}
