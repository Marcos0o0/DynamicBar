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
const STARTUP: &str = include_str!("../pc-tools/core.ps1");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
static AVAILABLE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
pub fn available_version() -> Option<String> {
    AVAILABLE.lock().ok().and_then(|v| v.clone())
}
pub fn set_available(version: Option<&str>) {
    if let Ok(mut value) = AVAILABLE.lock() {
        *value = version.map(str::to_owned);
    }
}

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
    file.write_all(contents.trim_start_matches('\u{feff}').as_bytes())?;
    file.sync_all()
}

pub fn launch(install: bool) -> io::Result<()> {
    launch_owned(install, windows::Win32::Foundation::HWND::default())
}

pub fn launch_owned(install: bool, owner: windows::Win32::Foundation::HWND) -> io::Result<()> {
    launch_mode(if install { "Install" } else { "Check" }, owner)
}

pub fn migrate_shortcut() -> io::Result<()> {
    use windows::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_Programs, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
    };
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        return Ok(());
    };
    let installed = PathBuf::from(local).join("Programs/DynamicBarNative/DynamicBar.exe");
    if !std::env::current_exe()?
        .as_os_str()
        .eq_ignore_ascii_case(installed.as_os_str())
    {
        return Ok(());
    }
    let raw = unsafe { SHGetKnownFolderPath(&FOLDERID_Programs, KF_FLAG_DEFAULT, None) }
        .map_err(io::Error::other)?;
    let programs = unsafe { raw.to_string() }.map_err(io::Error::other);
    unsafe { CoTaskMemFree(Some(raw.0.cast())) };
    if !PathBuf::from(programs?).join("Nunvi.lnk").exists() {
        // The 0.3 updater creates its old shortcut. Migrate once on the installed app's first run.
        launch_mode("Shortcut", windows::Win32::Foundation::HWND::default())?;
    }
    Ok(())
}

fn launch_mode(mode: &str, owner: windows::Win32::Foundation::HWND) -> io::Result<()> {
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
        write_script(&helper.join("startup.ps1"), STARTUP)?;
        write_script(&helper.join("ui.ps1"), UI)?;
        write_script(
            &helper.join("window.ps1"),
            include_str!("../scripts/window.ps1"),
        )?;
        let powershell = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Windows no disponible"))?
            .join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let child = Command::new(powershell)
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
            .arg(mode)
            .arg("-Source")
            .arg(std::env::current_exe()?)
            .arg("-CurrentVersion")
            .arg(VERSION)
            .arg("-OwnerHandle")
            .arg((owner.0 as isize).to_string())
            .creation_flags(0x08000000) // CREATE_NO_WINDOW: the updater has its own dialog.
            .spawn()?;
        let _ = unsafe {
            windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(child.id())
        };
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(helper.join("ui.ps1"));
        let _ = fs::remove_file(helper.join("window.ps1"));
        let _ = fs::remove_file(helper.join("core.ps1"));
        let _ = fs::remove_file(helper.join("startup.ps1"));
        let _ = fs::remove_dir(helper);
    }
    result
}

#[cfg(test)]
mod script_encoding_tests {
    use super::*;
    #[test]
    fn extracted_helpers_have_exactly_one_utf8_marker_even_when_embedded_sources_have_one() {
        let root = std::env::temp_dir().join(format!(
            "nunvi-script-encoding-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let result = (|| -> io::Result<()> {
            for (name, source) in [
                ("core.ps1", CORE),
                ("ui.ps1", UI),
                ("startup.ps1", STARTUP),
                ("window.ps1", include_str!("../scripts/window.ps1")),
                (
                    "prefixed.ps1",
                    "\u{feff}\u{feff}Set-StrictMode -Version Latest",
                ),
            ] {
                let path = root.join(name);
                write_script(&path, source)?;
                let bytes = fs::read(path)?;
                assert!(bytes.starts_with(b"\xef\xbb\xbf"));
                assert!(
                    !bytes[3..].starts_with(b"\xef\xbb\xbf"),
                    "{name} must not have duplicate UTF-8 markers: Windows PowerShell treats the second as part of the command"
                );
                assert_eq!(
                    std::str::from_utf8(&bytes[3..]).unwrap(),
                    source.trim_start_matches('\u{feff}')
                );
            }
            Ok(())
        })();
        for entry in fs::read_dir(&root).unwrap() {
            fs::remove_file(entry.unwrap().path()).unwrap();
        }
        fs::remove_dir(root).unwrap();
        result.unwrap();
    }
}
