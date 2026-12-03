use windows::{
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Controls::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, Result},
};
const INPUT: i32 = 995;
const ERROR: i32 = 996;
const USER: WINDOW_LONG_PTR_INDEX = WINDOW_LONG_PTR_INDEX(2 * std::mem::size_of::<isize>() as i32);
#[derive(Default)]
struct Context {
    seconds: Option<u64>,
    reminder: bool,
}

pub fn show(owner: HWND) -> Result<Option<u64>> {
    choose(owner, false)
}
pub fn show_reminder(owner: HWND) -> Result<Option<u64>> {
    choose(owner, true)
}
fn choose(owner: HWND, reminder: bool) -> Result<Option<u64>> {
    let mut context = Context {
        reminder,
        ..Context::default()
    };
    let template = template();
    let result = unsafe {
        DialogBoxIndirectParamW(
            Some(HINSTANCE(GetModuleHandleW(None)?.0)),
            template.as_ptr().cast(),
            Some(owner),
            Some(procedure),
            LPARAM(&mut context as *mut Context as isize),
        )
    };
    if result == -1 {
        Err(windows::core::Error::from_thread())
    } else {
        Ok(context.seconds)
    }
}
unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> isize {
    if let Some(result) = crate::dialog_theme::message(hwnd, message, w, l) {
        return result;
    }
    unsafe {
        if message == WM_INITDIALOG {
            crate::dialog_theme::apply(hwnd, IDOK.0);
            SetWindowLongPtrW(hwnd, USER, l.0);
            if (*(l.0 as *const Context)).reminder {
                let _ = SetWindowTextW(hwnd, windows::core::w!("DynamicBar · Recordar en…"));
                let _ = SetDlgItemTextW(
                    hwnd,
                    997,
                    windows::core::w!("¿Dentro de cuánto quieres volver a este contenido?"),
                );
                let _ = SetDlgItemTextW(hwnd, IDOK.0, windows::core::w!("Programar"));
            }
            if let Ok(input) = GetDlgItem(Some(hwnd), INPUT) {
                SendMessageW(input, EM_SETLIMITTEXT, Some(WPARAM(12)), None);
                SendMessageW(input, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            }
            return 1;
        }
        let context = GetWindowLongPtrW(hwnd, USER) as *mut Context;
        if context.is_null() {
            return 0;
        }
        if message == WM_CLOSE || message == WM_COMMAND && w.0 & 0xffff == IDCANCEL.0 as usize {
            let _ = EndDialog(hwnd, 0);
            return 1;
        }
        if message == WM_COMMAND && w.0 & 0xffff == IDOK.0 as usize {
            let mut value = [0u16; 32];
            let len = GetDlgItem(Some(hwnd), INPUT)
                .map(|input| GetWindowTextW(input, &mut value))
                .unwrap_or(0);
            let value = String::from_utf16_lossy(&value[..len.max(0) as usize]);
            if let Some(seconds) = dynamicbar_native_preview::countdown::parse_duration(&value) {
                (*context).seconds = Some(seconds);
                let _ = EndDialog(hwnd, 1);
            } else if let Ok(error) = GetDlgItem(Some(hwnd), ERROR) {
                let value: Vec<_> = "Usa minutos o m:ss, de 0:01 a 1440 minutos."
                    .encode_utf16()
                    .chain(Some(0))
                    .collect();
                let _ = SetWindowTextW(error, PCWSTR(value.as_ptr()));
            }
            return 1;
        }
        0
    }
}
fn template() -> Vec<u32> {
    fn dword(out: &mut Vec<u16>, v: u32) {
        out.extend([v as u16, (v >> 16) as u16]);
    }
    fn text(out: &mut Vec<u16>, v: &str) {
        out.extend(v.encode_utf16().chain(Some(0)));
    }
    let items = [
        (
            997,
            "STATIC",
            0,
            [12, 12, 256, 24],
            "¿Cuánto tiempo necesitas?",
        ),
        (
            INPUT,
            "EDIT",
            WS_TABSTOP.0 | WS_BORDER.0 | ES_AUTOHSCROLL as u32,
            [12, 42, 256, 22],
            "10:00",
        ),
        (
            ERROR,
            "STATIC",
            0,
            [12, 74, 256, 30],
            "Minutos o minutos:segundos · por ejemplo 7:30. Máximo 24 horas.",
        ),
        (
            IDOK.0,
            "BUTTON",
            WS_TABSTOP.0 | BS_DEFPUSHBUTTON as u32,
            [106, 116, 78, 20],
            "Iniciar",
        ),
        (
            IDCANCEL.0,
            "BUTTON",
            WS_TABSTOP.0,
            [192, 116, 76, 20],
            "Cancelar",
        ),
    ];
    let mut out = vec![];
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
    out.extend([items.len() as u16, 0, 0, 280, 148, 0, 0]);
    text(&mut out, "DynamicBar · Duración");
    out.push(10);
    text(&mut out, "Segoe UI");
    for (id, class, style, rect, caption) in items {
        if !out.len().is_multiple_of(2) {
            out.push(0);
        }
        dword(&mut out, style | WS_CHILD.0 | WS_VISIBLE.0);
        dword(&mut out, 0);
        out.extend(rect);
        out.push(id as u16);
        text(&mut out, class);
        text(&mut out, caption);
        out.push(0);
    }
    if !out.len().is_multiple_of(2) {
        out.push(0);
    }
    out.chunks_exact(2)
        .map(|v| v[0] as u32 | ((v[1] as u32) << 16))
        .collect()
}
pub fn check() -> Result<()> {
    check_mode(false)?;
    check_mode(true)
}
fn check_mode(reminder: bool) -> Result<()> {
    let template = template();
    let mut context = Context {
        reminder,
        ..Context::default()
    };
    unsafe {
        let hwnd = CreateDialogIndirectParamW(
            Some(HINSTANCE(GetModuleHandleW(None)?.0)),
            template.as_ptr().cast(),
            None,
            Some(procedure),
            LPARAM(&mut context as *mut Context as isize),
        )?;
        assert!(!IsWindowVisible(hwnd).as_bool());
        let mut label = [0u16; 80];
        let len = GetWindowTextW(GetDlgItem(Some(hwnd), IDOK.0)?, &mut label) as usize;
        assert_eq!(
            String::from_utf16_lossy(&label[..len]),
            if reminder { "Programar" } else { "Iniciar" }
        );
        assert_eq!(
            GetWindowLongPtrW(GetDlgItem(Some(hwnd), IDOK.0)?, GWL_STYLE) as u32 & 0xf,
            BS_DEFPUSHBUTTON as u32
        );
        let input = GetDlgItem(Some(hwnd), INPUT)?;
        SetWindowTextW(input, windows::core::w!("0"))?;
        SendMessageW(GetDlgItem(Some(hwnd), IDOK.0)?, BM_CLICK, None, None);
        assert_eq!(context.seconds, None);
        SetWindowTextW(input, windows::core::w!("7:30"))?;
        SendMessageW(GetDlgItem(Some(hwnd), IDOK.0)?, BM_CLICK, None, None);
        assert_eq!(context.seconds, Some(450));
        let _ = DestroyWindow(hwnd);
    }
    Ok(())
}

pub fn render(path: &std::path::Path, reminder: bool) -> Result<()> {
    let mut context = Context {
        reminder,
        ..Context::default()
    };
    let template = template();
    let hwnd = unsafe {
        CreateDialogIndirectParamW(
            Some(HINSTANCE(GetModuleHandleW(None)?.0)),
            template.as_ptr().cast(),
            None,
            Some(procedure),
            LPARAM(&mut context as *mut Context as isize),
        )?
    };
    let result = crate::dialog_theme::export(hwnd, path);
    let _ = unsafe { DestroyWindow(hwnd) };
    result
}
