use std::os::windows::fs::OpenOptionsExt;
use std::{
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::{HANDLE, HWND, LPARAM, WPARAM},
        UI::WindowsAndMessaging::*,
    },
    core::{BOOL, PCWSTR, Result, w},
};

pub struct Instance {
    _file: File,
}
impl Instance {
    pub fn lock(profile: &Path) -> io::Result<Self> {
        fs::create_dir_all(profile)?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(profile.join("instance.lock"))?;
        Ok(Self { _file: file })
    }
}
pub fn is_busy(error: &io::Error) -> bool {
    matches!(error.raw_os_error(), Some(32 | 33))
}
pub fn profile_path(demo: bool) -> io::Result<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|p| {
            p.join("DynamicBarNativePreview")
                .join(if demo { "demo" } else { "profile" })
        })
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "No se encuentra LocalAppData."))
}
fn property(demo: bool) -> PCWSTR {
    if demo {
        w!("DynamicBar.NativePreview.Instance.demo.v1")
    } else {
        w!("DynamicBar.NativePreview.Instance.profile.v1")
    }
}
pub fn open_message(demo: bool) -> u32 {
    unsafe { RegisterWindowMessageW(property(demo)) }
}
fn marker() -> HANDLE {
    HANDLE(std::ptr::dangling_mut::<u8>().cast())
}
pub fn mark(hwnd: HWND, demo: bool) -> Result<()> {
    unsafe { SetPropW(hwnd, property(demo), Some(marker())) }
}
pub fn unmark(hwnd: HWND, demo: bool) {
    let _ = unsafe { RemovePropW(hwnd, property(demo)) };
}

struct Search {
    property: PCWSTR,
    found: Option<HWND>,
}
unsafe extern "system" fn visit(hwnd: HWND, parameter: LPARAM) -> BOOL {
    let search = unsafe { &mut *(parameter.0 as *mut Search) };
    if unsafe { GetPropW(hwnd, search.property) } == marker() {
        search.found = Some(hwnd);
        BOOL(0)
    } else {
        BOOL(1)
    }
}
fn locate(property: PCWSTR) -> Option<HWND> {
    let mut search = Search {
        property,
        found: None,
    };
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(&mut search as *mut Search as isize)) };
    search.found
}
pub fn show_existing(demo: bool) -> bool {
    let message = open_message(demo);
    if message == 0 {
        return false;
    }
    for _ in 0..10 {
        if let Some(hwnd) = locate(property(demo)) {
            unsafe {
                let mut process = 0;
                GetWindowThreadProcessId(hwnd, Some(&mut process));
                let _ = AllowSetForegroundWindow(process);
                return PostMessageW(Some(hwnd), message, WPARAM(0), LPARAM(0)).is_ok();
            }
        }
        thread::sleep(Duration::from_millis(30));
    }
    false
}
pub fn explain_existing() {
    unsafe {
        MessageBoxW(
            None,
            w!(
                "DynamicBar ya está abierto o iniciándose. Si es una vista previa anterior, sal de ella desde su icono de bandeja y vuelve a abrir este acceso. No se cerró ninguna ventana ni se modificó su contenido."
            ),
            w!("DynamicBar"),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

pub fn explain_failure(error: &io::Error) {
    let text: Vec<_> = format!("No se pudo acceder a los datos de DynamicBar.\n\n{error}")
        .encode_utf16()
        .chain(Some(0))
        .collect();
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            w!("DynamicBar"),
            MB_OK | MB_ICONERROR,
        );
    }
}

pub fn check_marker() -> Result<()> {
    let tag = w!("DynamicBar.NativePreview.Instance.hidden-check");
    unsafe {
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!(""),
            WS_POPUP,
            0,
            0,
            20,
            20,
            None,
            None,
            None,
            None,
        )?;
        let result = (|| {
            SetPropW(hwnd, tag, Some(marker()))?;
            assert_eq!(locate(tag), Some(hwnd));
            Ok(())
        })();
        let _ = RemovePropW(hwnd, tag);
        let _ = DestroyWindow(hwnd);
        result
    }
}
