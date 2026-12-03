use windows::{
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Controls::*, Input::KeyboardAndMouse::SetFocus, WindowsAndMessaging::*},
    },
    core::{PCWSTR, Result},
};

const CONTENT: i32 = 701;
const STATUS: i32 = 702;
const COPY: usize = 703;
const USER: WINDOW_LONG_PTR_INDEX = WINDOW_LONG_PTR_INDEX(2 * std::mem::size_of::<isize>() as i32);

struct Context {
    title: String,
    value: String,
    status: String,
}

impl Context {
    fn new(value: &str, reminder: Option<u64>) -> Self {
        Self {
            title: "Contenido guardado".into(),
            value: value.to_owned(),
            status: reminder.map_or_else(
                || "Contenido de solo lectura · copiar no modifica lo guardado".into(),
                |due| {
                    format!(
                        "Recordatorio: {} · hora local",
                        dynamicbar_native_preview::calendar::describe_due(due)
                    )
                },
            ),
        }
    }
}

pub fn show(owner: HWND, value: &str, reminder: Option<u64>) -> Result<()> {
    let mut context = Context::new(value, reminder);
    show_context(owner, &mut context)
}
pub fn show_guide(owner: HWND, value: &str) -> Result<()> {
    let mut context = Context::new(value, None);
    context.title = "DynamicBar · Gestos y atajos".into();
    context.status =
        "Los atajos globales son opcionales; se activan desde el icono del sistema.".into();
    show_context(owner, &mut context)
}
fn show_context(owner: HWND, context: &mut Context) -> Result<()> {
    let template = template();
    let result = unsafe {
        DialogBoxIndirectParamW(
            Some(HINSTANCE(GetModuleHandleW(None)?.0)),
            template.as_ptr().cast(),
            Some(owner),
            Some(dialog_proc),
            LPARAM(context as *mut Context as isize),
        )
    };
    if result == -1 {
        return Err(windows::core::Error::from_thread());
    }
    Ok(())
}

fn display_text(value: &str) -> String {
    value
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\r\n")
}

fn set_text(hwnd: HWND, text: &str) {
    let text: Vec<_> = text.encode_utf16().chain(Some(0)).collect();
    let _ = unsafe { SetWindowTextW(hwnd, PCWSTR(text.as_ptr())) };
}

unsafe extern "system" fn dialog_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> isize {
    if let Some(result) = crate::dialog_theme::message(hwnd, message, w, l) {
        return result;
    }
    unsafe {
        if message == WM_INITDIALOG {
            SetWindowLongPtrW(hwnd, USER, l.0);
            let context = &*(l.0 as *const Context);
            set_text(hwnd, &context.title);
            if context.title != "Contenido guardado"
                && let Ok(header) = GetDlgItem(Some(hwnd), 700)
            {
                set_text(header, "Gestos y atajos");
            }
            if let Ok(edit) = GetDlgItem(Some(hwnd), CONTENT) {
                set_text(edit, &display_text(&context.value));
            }
            if let Ok(status) = GetDlgItem(Some(hwnd), STATUS) {
                set_text(status, &context.status);
            }
            crate::dialog_theme::apply(hwnd, COPY as i32);
            if let Ok(close) = GetDlgItem(Some(hwnd), IDCANCEL.0) {
                let _ = SetFocus(Some(close));
                return 0;
            }
            return 1;
        }
        let context = GetWindowLongPtrW(hwnd, USER) as *const Context;
        if context.is_null() {
            return 0;
        }
        if message == WM_CLOSE || (message == WM_COMMAND && w.0 & 0xffff == IDCANCEL.0 as usize) {
            let _ = EndDialog(hwnd, 0);
            return 1;
        }
        if message == WM_COMMAND && w.0 & 0xffff == COPY {
            let result = crate::shelf_ui::copy_text(hwnd, &(*context).value);
            if let Ok(status) = GetDlgItem(Some(hwnd), STATUS) {
                set_text(
                    status,
                    if result.is_ok() {
                        "Contenido completo copiado"
                    } else {
                        "No se pudo copiar · vuelve a intentarlo"
                    },
                );
            }
            return 1;
        }
        0
    }
}

fn template() -> Vec<u32> {
    fn word(out: &mut Vec<u16>, value: u32) {
        out.extend([value as u16, (value >> 16) as u16]);
    }
    fn text(out: &mut Vec<u16>, value: &str) {
        out.extend(value.encode_utf16().chain(Some(0)));
    }
    fn item(out: &mut Vec<u16>, style: u32, id: u16, rect: [u16; 4], class: &str, caption: &str) {
        if !out.len().is_multiple_of(2) {
            out.push(0);
        }
        word(out, style | WS_CHILD.0 | WS_VISIBLE.0);
        word(out, 0);
        out.extend(rect);
        out.push(id);
        text(out, class);
        text(out, caption);
        out.push(0);
    }
    let mut out = Vec::new();
    word(
        &mut out,
        WS_POPUP.0
            | WS_CAPTION.0
            | WS_SYSMENU.0
            | DS_MODALFRAME as u32
            | DS_SETFONT as u32
            | DS_CENTER as u32,
    );
    word(&mut out, 0);
    out.extend([5, 0, 0, 380, 286, 0, 0]);
    text(&mut out, "Contenido guardado");
    out.push(10);
    text(&mut out, "Segoe UI");
    item(
        &mut out,
        0,
        700,
        [12, 12, 356, 12],
        "STATIC",
        "Contenido completo",
    );
    item(
        &mut out,
        WS_TABSTOP.0
            | WS_VSCROLL.0
            | WS_BORDER.0
            | (ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY) as u32,
        CONTENT as u16,
        [12, 34, 356, 176],
        "EDIT",
        "",
    );
    item(&mut out, 0, STATUS as u16, [12, 220, 356, 22], "STATIC", "");
    item(
        &mut out,
        WS_TABSTOP.0,
        COPY as u16,
        [194, 252, 86, 22],
        "BUTTON",
        "Copiar todo",
    );
    item(
        &mut out,
        WS_TABSTOP.0 | BS_DEFPUSHBUTTON as u32,
        IDCANCEL.0 as u16,
        [288, 252, 80, 22],
        "BUTTON",
        "Cerrar",
    );
    if !out.len().is_multiple_of(2) {
        out.push(0);
    }
    out.chunks_exact(2)
        .map(|pair| pair[0] as u32 | ((pair[1] as u32) << 16))
        .collect()
}

pub fn render(path: &std::path::Path) -> Result<()> {
    let mut context = Context::new(
        "Ideas para el proyecto\n\nRevisar la propuesta de diseño y conservar las referencias para la siguiente sesión.\n\nEl contenido completo se puede seleccionar y copiar sin modificar lo guardado.",
        Some(2_000_000_000),
    );
    let template = template();
    let hwnd = unsafe {
        CreateDialogIndirectParamW(
            Some(HINSTANCE(GetModuleHandleW(None)?.0)),
            template.as_ptr().cast(),
            None,
            Some(dialog_proc),
            LPARAM(&mut context as *mut Context as isize),
        )?
    };
    let result = crate::dialog_theme::export(hwnd, path);
    let _ = unsafe { DestroyWindow(hwnd) };
    result
}

pub fn render_guide(path: &std::path::Path, value: &str) -> Result<()> {
    let mut context = Context::new(value, None);
    context.title = "DynamicBar · Gestos y atajos".into();
    context.status = "Atajos globales opcionales · activación desde el icono del sistema".into();
    let template = template();
    let hwnd = unsafe {
        CreateDialogIndirectParamW(
            Some(HINSTANCE(GetModuleHandleW(None)?.0)),
            template.as_ptr().cast(),
            None,
            Some(dialog_proc),
            LPARAM(&mut context as *mut _ as isize),
        )?
    };
    let result = crate::dialog_theme::export(hwnd, path);
    let _ = unsafe { DestroyWindow(hwnd) };
    result
}

pub fn check_template() -> Result<()> {
    let value = "Línea áñ 🎵\r\n".repeat(3000);
    let mut context = Context::new(&value, Some(2_000_000_000));
    let template = template();
    unsafe {
        let hwnd = CreateDialogIndirectParamW(
            Some(HINSTANCE(GetModuleHandleW(None)?.0)),
            template.as_ptr().cast(),
            None,
            Some(dialog_proc),
            LPARAM(&mut context as *mut Context as isize),
        )?;
        let checked = (|| {
            assert!(!IsWindowVisible(hwnd).as_bool());
            let edit = GetDlgItem(Some(hwnd), CONTENT)?;
            let style = GetWindowLongPtrW(edit, GWL_STYLE) as u32;
            assert_ne!(style & ES_READONLY as u32, 0);
            assert_ne!(style & WS_VSCROLL.0, 0);
            let mut buffer = vec![0; value.encode_utf16().count() + 1];
            let len = GetWindowTextW(edit, &mut buffer) as usize;
            assert_eq!(String::from_utf16_lossy(&buffer[..len]), value);
            assert!(SendMessageW(edit, EM_GETLINECOUNT, None, None).0 >= 3000);
            SendMessageW(edit, EM_LINESCROLL, Some(WPARAM(0)), Some(LPARAM(500)));
            assert!(SendMessageW(edit, EM_GETFIRSTVISIBLELINE, None, None).0 > 0);
            SendMessageW(edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(0)));
            SendMessageW(edit, WM_CHAR, Some(WPARAM(1)), None);
            let mut start = 0u32;
            let mut end = 0u32;
            SendMessageW(
                edit,
                EM_GETSEL,
                Some(WPARAM(&mut start as *mut u32 as usize)),
                Some(LPARAM(&mut end as *mut u32 as isize)),
            );
            assert_eq!(start, 0);
            assert_eq!(end as usize, value.encode_utf16().count());
            let len = GetWindowTextW(edit, &mut buffer) as usize;
            assert_eq!(String::from_utf16_lossy(&buffer[..len]), value);
            Ok(())
        })();
        let _ = DestroyWindow(hwnd);
        checked
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn display_normalizes_line_endings_without_changing_copy_source() {
        let value = "Uno\nDos\r\nTres\r🎵";
        let context = Context::new(value, None);
        assert_eq!(display_text(&context.value), "Uno\r\nDos\r\nTres\r\n🎵");
        assert_eq!(context.value, value);
    }
}
