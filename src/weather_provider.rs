use dynamicbar_native_preview::weather::{Config, Reading};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{Foundation::*, Networking::WinHttp::*, System::WinRT::*, UI::WindowsAndMessaging::*},
    core::{HSTRING, PCWSTR, Result, w},
};
pub const CHANGED: u32 = WM_APP + 90;
pub const CONFIG_CHANGED: u32 = WM_APP + 91;

struct Internet(*mut std::ffi::c_void);
impl Internet {
    fn new(handle: *mut std::ffi::c_void) -> Result<Self> {
        if handle.is_null() {
            Err(windows::core::Error::from_thread())
        } else {
            Ok(Self(handle))
        }
    }
}
impl Drop for Internet {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}
fn failure() -> windows::core::Error {
    windows::core::Error::from_hresult(E_FAIL)
}
fn fetch(config: &Config) -> Result<Reading> {
    unsafe {
        let session = Internet::new(WinHttpOpen(
            w!("Nunvi-Weather/1"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            None,
            None,
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 3000, 3000, 3000, 3000)?;
        let connection =
            Internet::new(WinHttpConnect(session.0, w!("api.open-meteo.com"), 443, 0))?;
        let path: Vec<_> = config.path().encode_utf16().chain(Some(0)).collect();
        let request = Internet::new(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            PCWSTR(path.as_ptr()),
            None,
            None,
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        WinHttpSetOption(
            Some(request.0),
            WINHTTP_OPTION_REDIRECT_POLICY,
            Some(&WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_le_bytes()),
        )?;
        WinHttpSetOption(
            Some(request.0),
            WINHTTP_OPTION_DISABLE_FEATURE,
            Some(&WINHTTP_DISABLE_COOKIES.to_le_bytes()),
        )?;
        let headers: Vec<_> = "Accept: application/json\r\n".encode_utf16().collect();
        WinHttpSendRequest(request.0, Some(&headers), None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
        let (mut status, mut length) = (0u32, 4u32);
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            None,
            Some((&mut status as *mut u32).cast()),
            &mut length,
            std::ptr::null_mut(),
        )?;
        if status != 200 {
            return Err(failure());
        }
        let mut bytes = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(12);
        loop {
            if Instant::now() > deadline {
                return Err(failure());
            }
            let (mut chunk, mut read) = ([0u8; 4096], 0);
            WinHttpReadData(
                request.0,
                chunk.as_mut_ptr().cast(),
                chunk.len() as u32,
                &mut read,
            )?;
            if read == 0 {
                break;
            }
            if bytes.len() + read as usize > 65536 {
                return Err(failure());
            }
            bytes.extend_from_slice(&chunk[..read as usize]);
        }
        parse(std::str::from_utf8(&bytes).map_err(|_| failure())?)
    }
}
fn parse(json: &str) -> Result<Reading> {
    let object = crate::json::parse(json)?;
    let units = object.GetNamedObject(&HSTRING::from("current_units"))?;
    if units
        .GetNamedString(&HSTRING::from("temperature_2m"))?
        .to_string_lossy()
        != "°C"
    {
        return Err(failure());
    }
    let current = object.GetNamedObject(&HSTRING::from("current"))?;
    let number = |name: &str| current.GetNamedNumber(&HSTRING::from(name));
    Reading::new(
        number("temperature_2m")?,
        number("weather_code")?,
        number("is_day")?,
        number("time")?,
        dynamicbar_native_preview::reminders::unix_now(),
    )
    .ok_or_else(failure)
}
struct Pending {
    reply: Arc<Mutex<Option<Result<Reading>>>>,
    stopped: Arc<AtomicBool>,
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
    }
}
pub struct Client {
    directory: PathBuf,
    config: Option<Config>,
    pending: Option<Pending>,
    reading: Option<Reading>,
    next: Instant,
}
impl Client {
    pub fn new(directory: &Path) -> Self {
        Self {
            directory: directory.into(),
            config: None,
            pending: None,
            reading: None,
            next: Instant::now(),
        }
    }
    pub fn reload(&mut self) {
        let next = Config::load(&self.directory)
            .ok()
            .flatten()
            .filter(|c| c.enabled);
        if next != self.config {
            self.pending = None;
            self.reading = None;
            self.config = next;
            self.next = Instant::now();
        }
    }
    pub fn city(&self) -> Option<&str> {
        self.config.as_ref().map(|config| config.city.as_str())
    }
    pub fn enabled(&self) -> bool {
        self.config.is_some()
    }
    pub fn displayed(&self) -> Option<Reading> {
        self.reading
            .filter(|r| r.fresh(dynamicbar_native_preview::reminders::unix_now()))
    }
    pub fn tick(&mut self, hwnd: HWND) {
        let reply = self
            .pending
            .as_ref()
            .and_then(|p| p.reply.lock().ok()?.take());
        if let Some(reply) = reply {
            self.next =
                Instant::now() + Duration::from_secs(if reply.is_ok() { 1200 } else { 300 });
            if let Ok(reading) = reply {
                self.reading = Some(reading);
            }
            self.pending = None;
        }
        if self.pending.is_some() || Instant::now() < self.next {
            return;
        }
        let Some(config) = self.config.clone() else {
            return;
        };
        let reply = Arc::new(Mutex::new(None));
        let stopped = Arc::new(AtomicBool::new(false));
        let (output, stop, handle) = (reply.clone(), stopped.clone(), hwnd.0 as usize);
        match std::thread::Builder::new()
            .name("weather".into())
            .spawn(move || {
                let apartment = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
                let result = if apartment {
                    fetch(&config)
                } else {
                    Err(failure())
                };
                if !stop.load(Ordering::Acquire) {
                    *output.lock().unwrap() = Some(result);
                    let _ = unsafe {
                        PostMessageW(Some(HWND(handle as *mut _)), CHANGED, WPARAM(0), LPARAM(0))
                    };
                }
                if apartment {
                    unsafe {
                        RoUninitialize();
                    }
                }
            }) {
            Ok(_) => self.pending = Some(Pending { reply, stopped }),
            Err(_) => self.next = Instant::now() + Duration::from_secs(300),
        }
    }
}

pub fn configure(owner: HWND, profile: &Path) -> std::io::Result<()> {
    use std::{fs::OpenOptions, io::Write, os::windows::process::CommandExt};
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let folder = std::env::temp_dir().join(format!("nunvi-weather-{}-{nonce}", std::process::id()));
    std::fs::create_dir(&folder)?;
    for (name, content) in [
        ("weather.ps1", include_str!("../scripts/weather.ps1")),
        ("window.ps1", include_str!("../scripts/window.ps1")),
    ] {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(folder.join(name))?;
        file.write_all(b"\xef\xbb\xbf")?;
        file.write_all(content.trim_start_matches('\u{feff}').as_bytes())?;
    }
    let root = unsafe { GetAncestor(owner, GA_ROOTOWNER) };
    let powershell = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:/Windows"))
        .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let child = std::process::Command::new(powershell)
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(folder.join("weather.ps1"))
        .arg("-Profile")
        .arg(profile)
        .arg("-OwnerHandle")
        .arg((owner.0 as isize).to_string())
        .arg("-RootHandle")
        .arg((root.0 as isize).to_string())
        .creation_flags(0x08000000)
        .spawn()?;
    let _ = unsafe { AllowSetForegroundWindow(child.id()) };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn response_requires_celsius_valid_values_and_a_current_timestamp() {
        let _serial = crate::json::TEST_APARTMENTS.lock().unwrap();
        let apartment = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
        let now = dynamicbar_native_preview::reminders::unix_now();
        let valid = format!(
            r#"{{"current_units":{{"temperature_2m":"°C"}},"current":{{"time":{now},"temperature_2m":18.4,"weather_code":3,"is_day":1}}}}"#
        );
        assert_eq!(parse(&valid).unwrap().label(), "18°");
        assert!(parse(&valid.replace("°C", "°F")).is_err());
        assert!(parse(&valid.replace("18.4", "null")).is_err());
        assert!(parse(&valid.replace(&now.to_string(), "1")).is_err());
        assert!(parse("{}").is_err());
        if apartment {
            unsafe {
                RoUninitialize();
            }
        }
    }
    #[test]
    #[ignore = "Explicit public weather probe for Temuco; no IP lookup or profile changes"]
    fn public_temuco_weather() {
        let _serial = crate::json::TEST_APARTMENTS.lock().unwrap();
        let apartment = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
        let config = Config::parse("NUNVIWEATHER1\n1\nTemuco\n-38.74\n-72.59").unwrap();
        assert!(
            fetch(&config)
                .unwrap()
                .fresh(dynamicbar_native_preview::reminders::unix_now())
        );
        if apartment {
            unsafe {
                RoUninitialize();
            }
        }
    }
}
