use dynamicbar_native_preview::{
    calendar::{date_after, local_due, local_from_unix},
    reminders::unix_now,
};
use windows::{
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetLocalTime},
        UI::{Controls::*, WindowsAndMessaging::*},
    },
    core::w,
};

const DATE: i32 = 602;
const TIME: i32 = 604;
const STATUS: i32 = 605;
const TODAY: i32 = 606;
const TOMORROW: i32 = 607;
const WEEK: i32 = 608;
const DIALOG_USER: WINDOW_LONG_PTR_INDEX =
    WINDOW_LONG_PTR_INDEX(2 * std::mem::size_of::<isize>() as i32);
struct Context {
    initial: SYSTEMTIME,
    result: Option<u64>,
}

pub fn choose(owner: HWND, previous: Option<u64>) -> std::io::Result<Option<u64>> {
    let mut initial = local_from_unix(previous.unwrap_or_else(|| unix_now() + 3600))
        .unwrap_or_else(|_| unsafe { GetLocalTime() });
    initial.wSecond = 0;
    initial.wMilliseconds = 0;
    let mut context = Context {
        initial,
        result: None,
    };
    let template = template();
    unsafe {
        InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_DATE_CLASSES,
        })
        .ok()
        .map_err(std::io::Error::from)?;
        let module = GetModuleHandleW(None).map_err(std::io::Error::from)?;
        let result = DialogBoxIndirectParamW(
            Some(HINSTANCE(module.0)),
            template.as_ptr().cast(),
            Some(owner),
            Some(dialog_proc),
            LPARAM(&mut context as *mut Context as isize),
        );
        if result == -1 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(context.result)
}

pub fn render(path: &std::path::Path, invalid: bool) -> windows::core::Result<()> {
    let mut context = Context {
        initial: local_from_unix(if invalid { 946_728_000 } else { 2_000_000_000 })
            .map_err(|_| windows::core::Error::from_thread())?,
        result: None,
    };
    let template = template();
    unsafe {
        InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_DATE_CLASSES,
        })
        .ok()?;
        let hwnd = CreateDialogIndirectParamW(
            Some(HINSTANCE(GetModuleHandleW(None)?.0)),
            template.as_ptr().cast(),
            None,
            Some(dialog_proc),
            LPARAM(&mut context as *mut Context as isize),
        )?;
        if invalid {
            SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(IDOK.0 as usize)), None);
            assert!(context.result.is_none());
        }
        let result = crate::dialog_theme::export(hwnd, path);
        let _ = DestroyWindow(hwnd);
        result
    }
}

pub fn check_template() -> windows::core::Result<()> {
    // Validate actual native controls without showing a window or entering a modal loop.
    let mut context = Context {
        initial: local_from_unix(2_000_000_000).map_err(|_| windows::core::Error::from_thread())?,
        result: None,
    };
    let template = template();
    unsafe {
        InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_DATE_CLASSES,
        })
        .ok()?;
        let module = GetModuleHandleW(None)?;
        let hwnd = CreateDialogIndirectParamW(
            Some(HINSTANCE(module.0)),
            template.as_ptr().cast(),
            None,
            Some(dialog_proc),
            LPARAM(&mut context as *mut Context as isize),
        )?;
        let result = (|| {
            assert!(!IsWindowVisible(hwnd).as_bool());
            for id in [DATE, TIME] {
                let control = GetDlgItem(Some(hwnd), id)?;
                let mut read = SYSTEMTIME::default();
                assert_eq!(
                    SendMessageW(
                        control,
                        DTM_GETSYSTEMTIME,
                        None,
                        Some(LPARAM(&mut read as *mut SYSTEMTIME as isize))
                    )
                    .0,
                    GDT_VALID.0 as isize
                );
                assert_eq!(
                    (read.wYear, read.wMonth, read.wDay, read.wHour, read.wMinute),
                    (
                        context.initial.wYear,
                        context.initial.wMonth,
                        context.initial.wDay,
                        context.initial.wHour,
                        context.initial.wMinute
                    )
                );
            }
            let button = GetDlgItem(Some(hwnd), IDOK.0)?;
            assert_eq!(
                GetWindowLongPtrW(button, GWL_STYLE) as u32 & 0xf,
                BS_DEFPUSHBUTTON as u32
            );
            let date = GetDlgItem(Some(hwnd), DATE)?;
            let past =
                local_from_unix(946_728_000).map_err(|_| windows::core::Error::from_thread())?;
            SendMessageW(
                date,
                DTM_SETSYSTEMTIME,
                Some(WPARAM(GDT_VALID.0 as usize)),
                Some(LPARAM(&past as *const SYSTEMTIME as isize)),
            );
            SendMessageW(button, BM_CLICK, None, None);
            assert!(context.result.is_none());
            let mut status = [0u16; 200];
            let len = GetWindowTextW(GetDlgItem(Some(hwnd), STATUS)?, &mut status) as usize;
            assert_eq!(
                String::from_utf16_lossy(&status[..len]),
                "Elige una fecha y hora futuras."
            );
            for (command, days) in [(TODAY, 0), (TOMORROW, 1), (WEEK, 7)] {
                let before = GetLocalTime();
                SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(command as usize)), None);
                let after = GetLocalTime();
                let mut date = SYSTEMTIME::default();
                let mut time = SYSTEMTIME::default();
                SendMessageW(
                    GetDlgItem(Some(hwnd), DATE)?,
                    DTM_GETSYSTEMTIME,
                    None,
                    Some(LPARAM(&mut date as *mut SYSTEMTIME as isize)),
                );
                SendMessageW(
                    GetDlgItem(Some(hwnd), TIME)?,
                    DTM_GETSYSTEMTIME,
                    None,
                    Some(LPARAM(&mut time as *mut SYSTEMTIME as isize)),
                );
                let date_key = |date: SYSTEMTIME| (date.wYear, date.wMonth, date.wDay);
                assert!(
                    [
                        date_after(before, days).unwrap(),
                        date_after(after, days).unwrap()
                    ]
                    .iter()
                    .any(|expected| date_key(*expected) == date_key(date))
                );
                assert_eq!(
                    (time.wHour, time.wMinute),
                    (context.initial.wHour, context.initial.wMinute)
                );
                assert!(context.result.is_none());
            }
            Ok(())
        })();
        let _ = DestroyWindow(hwnd);
        result
    }
}

unsafe extern "system" fn dialog_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> isize {
    if let Some(result) = crate::dialog_theme::message(hwnd, message, w, l) {
        return result;
    }
    unsafe {
        if message == WM_INITDIALOG {
            SetWindowLongPtrW(hwnd, DIALOG_USER, l.0);
            let context = &*(l.0 as *const Context);
            for id in [DATE, TIME] {
                if let Ok(control) = GetDlgItem(Some(hwnd), id) {
                    SendMessageW(
                        control,
                        DTM_SETSYSTEMTIME,
                        Some(WPARAM(GDT_VALID.0 as usize)),
                        Some(LPARAM(&context.initial as *const SYSTEMTIME as isize)),
                    );
                }
            }
            if let Ok(control) = GetDlgItem(Some(hwnd), TIME) {
                SendMessageW(
                    control,
                    DTM_SETFORMATW,
                    None,
                    Some(LPARAM(w!("HH:mm").0 as isize)),
                );
            }
            crate::dialog_theme::apply(hwnd, IDOK.0);
            return 1;
        }
        let pointer = GetWindowLongPtrW(hwnd, DIALOG_USER) as *mut Context;
        if pointer.is_null() {
            return 0;
        }
        if message == WM_CLOSE || (message == WM_COMMAND && w.0 & 0xffff == IDCANCEL.0 as usize) {
            let _ = EndDialog(hwnd, 0);
            return 1;
        }
        if message == WM_COMMAND && matches!((w.0 & 0xffff) as i32, TODAY | TOMORROW | WEEK) {
            let days = match (w.0 & 0xffff) as i32 {
                TOMORROW => 1,
                WEEK => 7,
                _ => 0,
            };
            match date_after(GetLocalTime(), days) {
                Ok(date) => {
                    if let Ok(control) = GetDlgItem(Some(hwnd), DATE) {
                        SendMessageW(
                            control,
                            DTM_SETSYSTEMTIME,
                            Some(WPARAM(GDT_VALID.0 as usize)),
                            Some(LPARAM(&date as *const SYSTEMTIME as isize)),
                        );
                    }
                    let _ = SetDlgItemTextW(
                        hwnd,
                        STATUS,
                        w!(
                            "Fecha cambiada · se conserva la hora elegida. Pulsa Programar para guardar."
                        ),
                    );
                }
                Err(error) => {
                    let text: Vec<_> = error.to_string().encode_utf16().chain(Some(0)).collect();
                    let _ = SetDlgItemTextW(hwnd, STATUS, windows::core::PCWSTR(text.as_ptr()));
                }
            }
            return 1;
        }
        if message == WM_COMMAND && w.0 & 0xffff == IDOK.0 as usize {
            let mut date = SYSTEMTIME::default();
            let mut time = SYSTEMTIME::default();
            let get = |id, value: *mut SYSTEMTIME| {
                GetDlgItem(Some(hwnd), id).ok().is_some_and(|control| {
                    SendMessageW(
                        control,
                        DTM_GETSYSTEMTIME,
                        None,
                        Some(LPARAM(value as isize)),
                    )
                    .0 == GDT_VALID.0 as isize
                })
            };
            if !get(DATE, &mut date) || !get(TIME, &mut time) {
                return 1;
            }
            date.wHour = time.wHour;
            date.wMinute = time.wMinute;
            date.wSecond = 0;
            date.wMilliseconds = 0;
            match local_due(date, unix_now()) {
                Ok(due) => {
                    (*pointer).result = Some(due);
                    let _ = EndDialog(hwnd, 1);
                }
                Err(error) => {
                    let text: Vec<_> = error.to_string().encode_utf16().chain(Some(0)).collect();
                    let _ = SetDlgItemTextW(hwnd, STATUS, windows::core::PCWSTR(text.as_ptr()));
                }
            }
            return 1;
        }
        0
    }
}

fn template() -> Vec<u32> {
    // Win32 standard dialog template; each item is DWORD-aligned and strings are UTF-16.
    fn dword(out: &mut Vec<u16>, v: u32) {
        out.extend([v as u16, (v >> 16) as u16]);
    }
    fn text(out: &mut Vec<u16>, v: &str) {
        out.extend(v.encode_utf16().chain(Some(0)));
    }
    fn item(out: &mut Vec<u16>, style: u32, id: u16, rect: [u16; 4], class: &str, title: &str) {
        if !out.len().is_multiple_of(2) {
            out.push(0);
        }
        dword(out, style | WS_CHILD.0 | WS_VISIBLE.0);
        dword(out, 0);
        out.extend(rect);
        out.push(id);
        text(out, class);
        text(out, title);
        out.push(0);
    }
    let mut out = Vec::new();
    dword(
        &mut out,
        WS_POPUP.0
            | WS_CAPTION.0
            | WS_SYSMENU.0
            | DS_MODALFRAME as u32
            | DS_SETFONT as u32
            | DS_CENTER as u32,
    );
    dword(&mut out, 0);
    out.extend([11, 0, 0, 300, 212, 0, 0]);
    text(&mut out, "Programar recordatorio");
    out.push(10);
    text(&mut out, "Segoe UI");
    item(
        &mut out,
        0,
        600,
        [12, 12, 276, 22],
        "STATIC",
        "Elige cuándo quieres volver a este contenido.",
    );
    item(&mut out, 0, 601, [12, 42, 166, 12], "STATIC", "Fecha");
    item(
        &mut out,
        WS_TABSTOP.0,
        DATE as u16,
        [12, 58, 166, 22],
        "SysDateTimePick32",
        "",
    );
    item(&mut out, 0, 603, [190, 42, 98, 12], "STATIC", "Hora · 24 h");
    item(
        &mut out,
        WS_TABSTOP.0 | DTS_TIMEFORMAT,
        TIME as u16,
        [190, 58, 98, 22],
        "SysDateTimePick32",
        "",
    );
    item(
        &mut out,
        WS_TABSTOP.0,
        TODAY as u16,
        [12, 92, 84, 20],
        "BUTTON",
        "Hoy",
    );
    item(
        &mut out,
        WS_TABSTOP.0,
        TOMORROW as u16,
        [104, 92, 88, 20],
        "BUTTON",
        "Mañana",
    );
    item(
        &mut out,
        WS_TABSTOP.0,
        WEEK as u16,
        [200, 92, 88, 20],
        "BUTTON",
        "En 1 semana",
    );
    item(
        &mut out,
        0,
        STATUS as u16,
        [12, 128, 276, 36],
        "STATIC",
        "Usa la hora local de Windows. Completar el recordatorio conserva el contenido en Guardados.",
    );
    item(
        &mut out,
        WS_TABSTOP.0 | BS_DEFPUSHBUTTON as u32,
        IDOK.0 as u16,
        [112, 178, 88, 22],
        "BUTTON",
        "Programar",
    );
    item(
        &mut out,
        WS_TABSTOP.0,
        IDCANCEL.0 as u16,
        [208, 178, 80, 22],
        "BUTTON",
        "Cancelar",
    );
    if !out.len().is_multiple_of(2) {
        out.push(0);
    }
    out.chunks_exact(2)
        .map(|p| p[0] as u32 | ((p[1] as u32) << 16))
        .collect()
}
