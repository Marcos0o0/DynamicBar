use dynamicbar_native_preview::preferences::{Accent, CompactSize, Preferences};
use std::path::{Path, PathBuf};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        System::SystemServices::SS_OWNERDRAW,
        UI::{Controls::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, Result},
};

const HIDE: i32 = 901;
const WHEEL: i32 = 902;
const GLOW: i32 = 903;
const STATUS: i32 = 904;
const UPDATES: i32 = 908;
const INSTALL: i32 = 909;
const STARTUP: i32 = 911;
const POSITION: i32 = 912;
const CONCENTRATION: i32 = 913;
const SIZE_SMALL: i32 = 914;
const SIZE_MEDIUM: i32 = 915;
const SIZE_LARGE: i32 = 916;
const HOVER: i32 = 921;
const SHOW_GLOW: i32 = 922;
const REDUCE: i32 = 923;
const ACCENT: i32 = 924;
const PC_CONTROLS: i32 = 925;
const LYRICS: i32 = 926;
const CAPTURE: i32 = 928;
const CORNERS: i32 = 929;
const CORNER_PREVIEW: i32 = 930;
const USER: WINDOW_LONG_PTR_INDEX = WINDOW_LONG_PTR_INDEX(2 * std::mem::size_of::<isize>() as i32);
struct Context {
    initial: Preferences,
    directory: PathBuf,
    warning: bool,
    demo: bool,
    result: Option<Preferences>,
}

pub fn show(
    owner: HWND,
    initial: Preferences,
    directory: &Path,
    warning: bool,
    demo: bool,
) -> Result<Option<Preferences>> {
    let mut context = Context {
        initial,
        directory: directory.into(),
        warning,
        demo,
        result: None,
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
        return Err(windows::core::Error::from_thread());
    }
    Ok(context.result)
}

unsafe fn checked(hwnd: HWND, id: i32) -> bool {
    unsafe {
        GetDlgItem(Some(hwnd), id).ok().is_some_and(|control| {
            SendMessageW(control, BM_GETCHECK, None, None).0 == BST_CHECKED.0 as isize
        })
    }
}
unsafe fn set_check(hwnd: HWND, id: i32, value: bool) {
    unsafe {
        if let Ok(control) = GetDlgItem(Some(hwnd), id) {
            SendMessageW(
                control,
                BM_SETCHECK,
                Some(WPARAM(if value {
                    BST_CHECKED.0
                } else {
                    BST_UNCHECKED.0
                } as usize)),
                None,
            );
        }
    }
}
unsafe fn status(hwnd: HWND, value: &str) {
    let value: Vec<_> = value.encode_utf16().chain(Some(0)).collect();
    unsafe {
        if let Ok(control) = GetDlgItem(Some(hwnd), STATUS) {
            let _ = SetWindowTextW(control, PCWSTR(value.as_ptr()));
        }
    }
}
fn accent_label(hwnd: HWND, accent: Accent) {
    let value: Vec<_> = format!("Acento: {} ▾", accent.label())
        .encode_utf16()
        .chain(Some(0))
        .collect();
    unsafe {
        let _ = SetDlgItemTextW(hwnd, ACCENT, PCWSTR(value.as_ptr()));
    }
}
fn corner_label(hwnd: HWND, value: u8) {
    let caption = format!(
        "Esquinas: {} ▾",
        ["Suaves", "Rectas", "Redondas", "Muy redondas"][value.min(3) as usize]
    );
    let text: Vec<_> = caption.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let _ = SetDlgItemTextW(hwnd, CORNERS, PCWSTR(text.as_ptr()));
        if let Ok(preview) = GetDlgItem(Some(hwnd), CORNER_PREVIEW) {
            let _ = InvalidateRect(Some(preview), None, false);
        }
    }
}
fn choose_accent(hwnd: HWND, current: Accent) -> Option<Accent> {
    unsafe {
        let control = GetDlgItem(Some(hwnd), ACCENT).ok()?;
        let mut rect = RECT::default();
        GetWindowRect(control, &mut rect).ok()?;
        let menu = CreatePopupMenu().ok()?;
        let values = [
            Accent::Automatic,
            Accent::Ocean,
            Accent::Sand,
            Accent::Neutral,
        ];
        for (index, accent) in values.iter().enumerate() {
            let text: Vec<_> = accent.label().encode_utf16().chain(Some(0)).collect();
            let _ = AppendMenuW(
                menu,
                MF_STRING
                    | if *accent == current {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    },
                index + 1,
                PCWSTR(text.as_ptr()),
            );
        }
        let choice = crate::popup_menu::track(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY,
            rect.left,
            rect.bottom,
            None,
            hwnd,
            None,
        )
        .0;
        let _ = DestroyMenu(menu);
        choice
            .checked_sub(1)
            .and_then(|index| values.get(index as usize).copied())
    }
}
fn sync_options(hwnd: HWND) {
    unsafe {
        let concentration = checked(hwnd, CONCENTRATION);
        let show = checked(hwnd, SHOW_GLOW);
        let animated = show && !checked(hwnd, REDUCE) && !concentration;
        for (id, enabled) in [(GLOW, animated), (HOVER, !concentration)] {
            if let Ok(control) = GetDlgItem(Some(hwnd), id) {
                let _ = windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(control, enabled);
            }
        }
        let text = if !show {
            "Activa Mostrar glow para animar."
        } else if !animated {
            "Se conserva el brillo estático."
        } else {
            "Solo durante reproducción."
        };
        let text: Vec<_> = text.encode_utf16().chain(Some(0)).collect();
        let _ = SetDlgItemTextW(hwnd, 907, PCWSTR(text.as_ptr()));
    }
}
unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> isize {
    if message == WM_MEASUREITEM && l.0 != 0 {
        let item = unsafe { &mut *(l.0 as *mut MEASUREITEMSTRUCT) };
        if item.CtlType == ODT_MENU {
            return unsafe { crate::popup_menu::measure(item).0 };
        }
    }
    if message == WM_DRAWITEM && l.0 != 0 {
        let item = unsafe { &*(l.0 as *const DRAWITEMSTRUCT) };
        if item.CtlID == CORNER_PREVIEW as u32 {
            unsafe {
                let ctx = GetWindowLongPtrW(hwnd, USER) as *const Context;
                if ctx.is_null() {
                    return 1;
                }
                let dc = item.hDC;
                let saved = SaveDC(dc);
                let _ = SetDCBrushColor(dc, crate::controls::rgb(0x1c1d22));
                FillRect(dc, &item.rcItem, HBRUSH(GetStockObject(DC_BRUSH).0));
                let width = (item.rcItem.right - item.rcItem.left) as f32;
                let height = (item.rcItem.bottom - item.rcItem.top) as f32;
                let points: Vec<_> = dynamicbar_native_preview::visual::bar_outline_rounded(
                    100.0,
                    50.0,
                    (*ctx).initial.corner_rounding,
                )
                .into_iter()
                .map(|(x, y)| POINT {
                    x: item.rcItem.left + (x * width / 100.0).round() as i32,
                    y: item.rcItem.top + (y * height / 50.0).round() as i32,
                })
                .collect();
                SelectObject(dc, GetStockObject(DC_BRUSH));
                SelectObject(dc, GetStockObject(NULL_PEN));
                SetDCBrushColor(dc, crate::controls::rgb(0xbfc9d8));
                let _ = Polygon(dc, &points);
                let _ = RestoreDC(dc, saved);
            }
            return 1;
        }
        if item.CtlType == ODT_MENU {
            return unsafe { crate::popup_menu::draw(item).0 };
        }
    }
    if message == WM_MENUCHAR {
        return unsafe {
            crate::popup_menu::menu_char((w.0 & 0xffff) as u16, HMENU(l.0 as *mut _)).0
        };
    }
    if let Some(result) = crate::dialog_theme::message(hwnd, message, w, l) {
        return result;
    }
    unsafe {
        if message == WM_INITDIALOG && l.0 != 0 {
            crate::dialog_theme::apply(hwnd, IDOK.0);
            SetWindowLongPtrW(hwnd, USER, l.0);
            let context = &*(l.0 as *const Context);
            corner_label(hwnd, context.initial.corner_rounding);
            if context.demo {
                for id in [UPDATES, INSTALL, STARTUP] {
                    if let Ok(control) = GetDlgItem(Some(hwnd), id) {
                        let _ = windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(
                            control, false,
                        );
                    }
                }
            }
            for (id, value) in [
                (HIDE, context.initial.hide_fullscreen),
                (WHEEL, context.initial.volume_wheel),
                (GLOW, context.initial.glow_motion),
                (CONCENTRATION, context.initial.concentration),
                (HOVER, context.initial.hover_preview),
                (SHOW_GLOW, context.initial.glow_visible),
                (REDUCE, context.initial.reduce_motion),
                (LYRICS, context.initial.lyrics_enabled),
                (
                    SIZE_SMALL,
                    context.initial.compact_size == CompactSize::Small,
                ),
                (
                    SIZE_MEDIUM,
                    context.initial.compact_size == CompactSize::Medium,
                ),
                (
                    SIZE_LARGE,
                    context.initial.compact_size == CompactSize::Large,
                ),
            ] {
                set_check(hwnd, id, value);
            }
            accent_label(hwnd, context.initial.accent);
            sync_options(hwnd);
            status(
                hwnd,
                if context.warning {
                    "No se pudieron leer los ajustes. Guardar reemplazará el archivo con las opciones mostradas."
                } else if context.demo {
                    "Perfil de demostración. Sus ajustes se guardan por separado."
                } else {
                    "Guardar aplica estas opciones. La posición se aplica al elegirla."
                },
            );
            if !context.demo
                && let Some(version) = crate::updates::available_version()
            {
                if !context.warning {
                    status(
                        hwnd,
                        &format!(
                            "Nunvi {version} está disponible. Pulsa Revisar actualización para descargar e instalar."
                        ),
                    );
                }
                let _ = SetDlgItemTextW(hwnd, UPDATES, windows::core::w!("Revisar actualización…"));
            }
            return 1;
        }
        let context = GetWindowLongPtrW(hwnd, USER) as *mut Context;
        if context.is_null() {
            return 0;
        }
        if message == WM_COMMAND
            && [CONCENTRATION as usize, SHOW_GLOW as usize, REDUCE as usize]
                .contains(&(w.0 & 0xffff))
        {
            sync_options(hwnd);
            return 1;
        }
        if message == WM_CLOSE || message == WM_COMMAND && w.0 & 0xffff == IDCANCEL.0 as usize {
            let _ = EndDialog(hwnd, 0);
            return 1;
        }
        if message == WM_COMMAND && w.0 & 0xffff == IDOK.0 as usize {
            let next = Preferences {
                hide_fullscreen: checked(hwnd, HIDE),
                concentration: checked(hwnd, CONCENTRATION),
                compact_size: if checked(hwnd, SIZE_SMALL) {
                    CompactSize::Small
                } else if checked(hwnd, SIZE_LARGE) {
                    CompactSize::Large
                } else {
                    CompactSize::Medium
                },
                volume_wheel: checked(hwnd, WHEEL),
                glow_motion: checked(hwnd, GLOW),
                hover_preview: checked(hwnd, HOVER),
                glow_visible: checked(hwnd, SHOW_GLOW),
                reduce_motion: checked(hwnd, REDUCE),
                lyrics_enabled: checked(hwnd, LYRICS),
                ..(*context).initial
            };
            if next.save(&(*context).directory).is_err() {
                status(
                    hwnd,
                    "No se pudieron guardar los ajustes. No se han aplicado los cambios; puedes reintentar o cancelar.",
                );
            } else {
                (*context).result = Some(next);
                let _ = EndDialog(hwnd, 1);
            }
            return 1;
        }
        if message == WM_COMMAND && w.0 & 0xffff == ACCENT as usize {
            if let Some(accent) = choose_accent(hwnd, (*context).initial.accent) {
                (*context).initial.accent = accent;
                accent_label(hwnd, accent);
                status(
                    hwnd,
                    "Acento elegido. Guardar lo aplica; Cancelar conserva la apariencia anterior.",
                );
            }
            return 1;
        }
        if message == WM_COMMAND && w.0 & 0xffff == CORNERS as usize {
            if let Ok(menu) = CreatePopupMenu() {
                for (index, title) in ["Suaves (actual)", "Rectas", "Redondas", "Muy redondas"]
                    .iter()
                    .enumerate()
                {
                    let text: Vec<_> = title.encode_utf16().chain(Some(0)).collect();
                    let _ = AppendMenuW(
                        menu,
                        MF_STRING
                            | if (*context).initial.corner_rounding as usize == index {
                                MF_CHECKED
                            } else {
                                MF_UNCHECKED
                            },
                        index + 1,
                        PCWSTR(text.as_ptr()),
                    );
                }
                let mut area = RECT::default();
                if let Ok(button) = GetDlgItem(Some(hwnd), CORNERS) {
                    let _ = GetWindowRect(button, &mut area);
                }
                let selected = crate::popup_menu::track(
                    menu,
                    TPM_RETURNCMD | TPM_NONOTIFY,
                    area.left,
                    area.bottom,
                    None,
                    hwnd,
                    None,
                )
                .0;
                let _ = DestroyMenu(menu);
                if (1..=4).contains(&selected) {
                    (*context).initial.corner_rounding = selected as u8 - 1;
                    corner_label(hwnd, (*context).initial.corner_rounding);
                    status(
                        hwnd,
                        "Vista previa de esquinas. Guardar aplica; Cancelar conserva el contorno anterior.",
                    );
                }
            }
            return 1;
        }
        if message == WM_COMMAND && w.0 & 0xffff == CAPTURE as usize {
            if let Ok(menu) = CreatePopupMenu() {
                for (id, title, on) in [
                    (
                        1,
                        "Capturar copias automáticamente",
                        (*context).initial.clipboard_enabled,
                    ),
                    (
                        2,
                        "Recibir notificaciones automáticamente",
                        (*context).initial.notifications_enabled,
                    ),
                ] {
                    let title: Vec<_> = title.encode_utf16().chain(Some(0)).collect();
                    let _ = AppendMenuW(
                        menu,
                        MF_STRING | if on { MF_CHECKED } else { MF_UNCHECKED },
                        id,
                        PCWSTR(title.as_ptr()),
                    );
                }
                let mut rect = RECT::default();
                if let Ok(button) = GetDlgItem(Some(hwnd), CAPTURE) {
                    let _ = GetWindowRect(button, &mut rect);
                }
                let choice = crate::popup_menu::track(
                    menu,
                    TPM_RETURNCMD | TPM_NONOTIFY,
                    rect.left,
                    rect.bottom,
                    None,
                    hwnd,
                    None,
                )
                .0;
                let _ = DestroyMenu(menu);
                if choice == 1 {
                    (*context).initial.clipboard_enabled = !(*context).initial.clipboard_enabled;
                }
                if choice == 2 {
                    (*context).initial.notifications_enabled =
                        !(*context).initial.notifications_enabled;
                }
                status(
                    hwnd,
                    "Guardar aplica la captura automática; Cancelar conserva tus ajustes.",
                );
            }
            return 1;
        }
        if message == WM_COMMAND && w.0 & 0xffff == POSITION as usize {
            crate::window::choose_position(hwnd);
            return 1;
        }
        if message == WM_COMMAND && w.0 & 0xffff == PC_CONTROLS as usize {
            status(
                hwnd,
                if crate::window::settings_pc_controls(hwnd).is_ok() {
                    "Controles · ajustes de la barra conservados"
                } else {
                    "No se pudo completar la acción"
                },
            );
            return 1;
        }
        if message == WM_COMMAND && w.0 & 0xffff == STARTUP as usize {
            if !(*context).demo {
                status(
                    hwnd,
                    if crate::pc_tools::launch(true, hwnd).is_ok() {
                        "Se abrió Inicio con Windows. Los cambios se aplican allí."
                    } else {
                        "No se pudo abrir Inicio con Windows. Inténtalo otra vez."
                    },
                );
            }
            return 1;
        }
        if message == WM_COMMAND && [UPDATES as usize, INSTALL as usize].contains(&(w.0 & 0xffff)) {
            if !(*context).demo {
                match crate::updates::launch_owned(w.0 & 0xffff == INSTALL as usize, hwnd) {
                    Ok(()) => status(
                        hwnd,
                        "Se abrió la ventana de actualizaciones. Cierra estos ajustes antes de instalar.",
                    ),
                    Err(_) => status(
                        hwnd,
                        "No se pudo abrir el actualizador. Inténtalo otra vez.",
                    ),
                }
            }
            return 1;
        }
        0
    }
}

fn template() -> Vec<u32> {
    fn dword(out: &mut Vec<u16>, value: u32) {
        out.extend([value as u16, (value >> 16) as u16]);
    }
    fn text(out: &mut Vec<u16>, value: &str) {
        out.extend(value.encode_utf16().chain(Some(0)));
    }
    let items = [
        (917, "STATIC", 0, [12, 12, 174, 12], "Barra y apariencia"),
        (
            SIZE_SMALL,
            "BUTTON",
            WS_TABSTOP.0 | WS_GROUP.0 | BS_AUTORADIOBUTTON as u32,
            [12, 30, 52, 20],
            "S",
        ),
        (
            SIZE_MEDIUM,
            "BUTTON",
            BS_AUTORADIOBUTTON as u32,
            [72, 30, 52, 20],
            "M",
        ),
        (
            SIZE_LARGE,
            "BUTTON",
            BS_AUTORADIOBUTTON as u32,
            [132, 30, 54, 20],
            "L",
        ),
        (
            CORNER_PREVIEW,
            "STATIC",
            SS_OWNERDRAW.0,
            [12, 55, 42, 16],
            "Vista previa de esquinas",
        ),
        (
            CORNERS,
            "BUTTON",
            WS_TABSTOP.0,
            [60, 55, 126, 16],
            "Esquinas: Suaves ▾",
        ),
        (
            SHOW_GLOW,
            "BUTTON",
            WS_TABSTOP.0 | WS_GROUP.0 | BS_AUTOCHECKBOX as u32,
            [12, 74, 174, 16],
            "Mostrar glow inferior",
        ),
        (
            CONCENTRATION,
            "BUTTON",
            WS_TABSTOP.0 | WS_GROUP.0 | BS_AUTOCHECKBOX as u32,
            [12, 98, 174, 16],
            "Modo concentración",
        ),
        (
            919,
            "STATIC",
            0,
            [24, 120, 162, 24],
            "Silencia vistas previas y avisos breves.",
        ),
        (
            CAPTURE,
            "BUTTON",
            WS_TABSTOP.0,
            [12, 148, 174, 18],
            "Copias y notificaciones…",
        ),
        (900, "STATIC", 0, [12, 170, 174, 12], "Pantalla completa"),
        (
            HIDE,
            "BUTTON",
            WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
            [12, 192, 174, 16],
            "Ocultar en pantalla completa",
        ),
        (
            905,
            "STATIC",
            0,
            [24, 214, 162, 30],
            "Sobre juegos y vídeos. Solo se comprueba la pantalla de la barra.",
        ),
        (
            POSITION,
            "BUTTON",
            WS_TABSTOP.0,
            [12, 249, 174, 20],
            "Posición de la barra…",
        ),
        (
            906,
            "STATIC",
            0,
            [204, 12, 174, 12],
            "Interacción y efectos",
        ),
        (
            WHEEL,
            "BUTTON",
            WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
            [204, 34, 174, 16],
            "Volumen con la rueda",
        ),
        (
            920,
            "STATIC",
            0,
            [216, 56, 162, 26],
            "Al pasar la rueda sobre la barra cerrada.",
        ),
        (
            GLOW,
            "BUTTON",
            WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
            [204, 90, 174, 16],
            "Animar el glow",
        ),
        (
            907,
            "STATIC",
            0,
            [216, 112, 162, 16],
            "Solo durante reproducción.",
        ),
        (
            REDUCE,
            "BUTTON",
            WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
            [204, 132, 174, 16],
            "Reducir movimiento",
        ),
        (
            HOVER,
            "BUTTON",
            WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
            [204, 154, 174, 16],
            "Vista previa al pasar el cursor",
        ),
        (
            910,
            "STATIC",
            0,
            [204, 180, 174, 12],
            concat!("Nunvi · Beta ", env!("CARGO_PKG_VERSION")),
        ),
        (
            UPDATES,
            "BUTTON",
            WS_TABSTOP.0,
            [204, 197, 174, 20],
            "Buscar actualizaciones…",
        ),
        (
            INSTALL,
            "BUTTON",
            WS_TABSTOP.0,
            [204, 223, 174, 20],
            "Instalar en este equipo…",
        ),
        (
            STARTUP,
            "BUTTON",
            WS_TABSTOP.0,
            [204, 249, 174, 20],
            "Inicio con Windows…",
        ),
        (
            PC_CONTROLS,
            "BUTTON",
            WS_TABSTOP.0,
            [204, 276, 174, 20],
            "Controles del PC…",
        ),
        (
            LYRICS,
            "BUTTON",
            WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
            [12, 276, 174, 20],
            "Consultar letras en LRCLIB",
        ),
        (
            927,
            "STATIC",
            0,
            [12, 300, 366, 18],
            "Envía título, artista y duración a LRCLIB para buscar la letra.",
        ),
        (STATUS, "STATIC", 0, [12, 324, 366, 24], ""),
        (
            ACCENT,
            "BUTTON",
            WS_TABSTOP.0,
            [12, 358, 174, 18],
            "Acento: Carátula ▾",
        ),
        (
            IDOK.0,
            "BUTTON",
            WS_TABSTOP.0 | BS_DEFPUSHBUTTON as u32,
            [230, 358, 70, 18],
            "Guardar",
        ),
        (
            IDCANCEL.0,
            "BUTTON",
            WS_TABSTOP.0,
            [308, 358, 70, 18],
            "Cancelar",
        ),
    ];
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
    out.extend([items.len() as u16, 0, 0, 390, 386, 0, 0]);
    text(&mut out, "Nunvi · Ajustes");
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
    let root = std::env::temp_dir().join(format!(
        "dynamicbar-settings-dialog-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut context = Context {
        initial: Preferences::default(),
        directory: root.clone(),
        warning: false,
        demo: true,
        result: None,
    };
    let template = template();
    unsafe {
        let hwnd = CreateDialogIndirectParamW(
            Some(HINSTANCE(GetModuleHandleW(None)?.0)),
            template.as_ptr().cast(),
            None,
            Some(procedure),
            LPARAM(&mut context as *mut Context as isize),
        )?;
        let result = (|| -> Result<()> {
            assert!(!IsWindowVisible(hwnd).as_bool());
            assert!(checked(hwnd, WHEEL) && checked(hwnd, GLOW) && !checked(hwnd, HIDE));
            assert!(checked(hwnd, SIZE_MEDIUM) && !checked(hwnd, CONCENTRATION));
            assert!(checked(hwnd, HOVER));
            assert!(checked(hwnd, SHOW_GLOW) && !checked(hwnd, REDUCE));
            assert!(checked(hwnd, LYRICS));
            let glow = GetDlgItem(Some(hwnd), GLOW)?;
            let hover = GetDlgItem(Some(hwnd), HOVER)?;
            SendMessageW(GetDlgItem(Some(hwnd), SHOW_GLOW)?, BM_CLICK, None, None);
            assert!(
                !windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(glow).as_bool(),
                "Hidden glow must disable its animation option"
            );
            assert!(
                checked(hwnd, GLOW),
                "Dependent controls must preserve the chosen preference"
            );
            SendMessageW(GetDlgItem(Some(hwnd), SHOW_GLOW)?, BM_CLICK, None, None);
            assert!(windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(glow).as_bool());
            SendMessageW(GetDlgItem(Some(hwnd), REDUCE)?, BM_CLICK, None, None);
            assert!(!windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(glow).as_bool());
            SendMessageW(GetDlgItem(Some(hwnd), REDUCE)?, BM_CLICK, None, None);
            SendMessageW(GetDlgItem(Some(hwnd), CONCENTRATION)?, BM_CLICK, None, None);
            assert!(!windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(hover).as_bool());
            assert!(checked(hwnd, HOVER));
            SendMessageW(GetDlgItem(Some(hwnd), CONCENTRATION)?, BM_CLICK, None, None);
            assert!(windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(hover).as_bool());
            SendMessageW(GetDlgItem(Some(hwnd), SHOW_GLOW)?, BM_CLICK, None, None);
            SendMessageW(GetDlgItem(Some(hwnd), REDUCE)?, BM_CLICK, None, None);
            context.initial.corner_rounding = 3;
            corner_label(hwnd, 3);
            context.initial.accent = Accent::Sand;
            accent_label(hwnd, Accent::Sand);
            SendMessageW(GetDlgItem(Some(hwnd), HOVER)?, BM_CLICK, None, None);
            assert_eq!(
                GetWindowLongPtrW(GetDlgItem(Some(hwnd), SIZE_SMALL)?, GWL_STYLE) as u32 & 0xf,
                BS_AUTORADIOBUTTON as u32
            );
            SendMessageW(GetDlgItem(Some(hwnd), SIZE_LARGE)?, BM_CLICK, None, None);
            assert!(
                checked(hwnd, SIZE_LARGE)
                    && !checked(hwnd, SIZE_MEDIUM)
                    && !checked(hwnd, SIZE_SMALL)
            );
            SendMessageW(GetDlgItem(Some(hwnd), SIZE_SMALL)?, BM_CLICK, None, None);
            assert!(
                checked(hwnd, SIZE_SMALL)
                    && !checked(hwnd, SIZE_MEDIUM)
                    && !checked(hwnd, SIZE_LARGE)
            );
            SendMessageW(GetDlgItem(Some(hwnd), CONCENTRATION)?, BM_CLICK, None, None);
            assert!(checked(hwnd, CONCENTRATION));
            assert_eq!(
                GetWindowLongPtrW(GetDlgItem(Some(hwnd), HIDE)?, GWL_STYLE) as u32 & 0xf,
                BS_AUTOCHECKBOX as u32
            );
            SendMessageW(GetDlgItem(Some(hwnd), HIDE)?, BM_CLICK, None, None);
            assert!(checked(hwnd, HIDE));
            set_check(hwnd, GLOW, false);
            set_check(hwnd, LYRICS, false);
            SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(IDOK.0 as usize)), None);
            let saved = Preferences::load(&root)?;
            assert_eq!(context.result, Some(saved));
            assert!(saved.hide_fullscreen && saved.volume_wheel && !saved.glow_motion);
            assert!(saved.concentration);
            assert!(!saved.lyrics_enabled);
            assert!(!saved.hover_preview);
            assert!(!saved.glow_visible && saved.reduce_motion);
            assert_eq!(saved.corner_rounding, 3);
            assert_eq!(saved.accent, Accent::Sand);
            assert_eq!(saved.compact_size, CompactSize::Small);
            context.initial = saved;
            context.result = None;
            let cancelled = CreateDialogIndirectParamW(
                Some(HINSTANCE(GetModuleHandleW(None)?.0)),
                template.as_ptr().cast(),
                None,
                Some(procedure),
                LPARAM(&mut context as *mut Context as isize),
            )?;
            set_check(cancelled, WHEEL, false);
            set_check(cancelled, CONCENTRATION, false);
            set_check(cancelled, SHOW_GLOW, true);
            set_check(cancelled, REDUCE, false);
            set_check(cancelled, LYRICS, true);
            context.initial.accent = Accent::Ocean;
            accent_label(cancelled, Accent::Ocean);
            SendMessageW(
                GetDlgItem(Some(cancelled), SIZE_LARGE)?,
                BM_CLICK,
                None,
                None,
            );
            SendMessageW(
                cancelled,
                WM_COMMAND,
                Some(WPARAM(IDCANCEL.0 as usize)),
                None,
            );
            assert_eq!(context.result, None);
            assert_eq!(Preferences::load(&root)?, saved);
            let _ = DestroyWindow(cancelled);
            Ok(())
        })();
        let _ = DestroyWindow(hwnd);
        assert_eq!(root.parent(), Some(std::env::temp_dir().as_path()));
        let _ = std::fs::remove_file(root.join("preferences.db"));
        let _ = std::fs::remove_dir(root);
        result
    }
}

pub fn render(path: &Path) -> Result<()> {
    use windows::Win32::Graphics::Gdi::*;
    let mut context = Context {
        initial: Preferences::default(),
        directory: std::env::temp_dir(),
        warning: false,
        demo: true,
        result: None,
    };
    let template = template();
    unsafe {
        let hwnd = CreateDialogIndirectParamW(
            Some(HINSTANCE(GetModuleHandleW(None)?.0)),
            template.as_ptr().cast(),
            None,
            Some(procedure),
            LPARAM(&mut context as *mut Context as isize),
        )?;
        let result = (|| -> Result<()> {
            let mut rect = RECT::default();
            GetWindowRect(hwnd, &mut rect)?;
            let surface =
                crate::draw::Surface::new(rect.right - rect.left, rect.bottom - rect.top)?;
            rect = RECT {
                left: 0,
                top: 0,
                right: surface.width,
                bottom: surface.height,
            };
            FillRect(surface.dc, &rect, GetSysColorBrush(COLOR_BTNFACE));
            let font = SendMessageW(hwnd, WM_GETFONT, None, None);
            if font.0 != 0 {
                SelectObject(surface.dc, HGDIOBJ(font.0 as *mut _));
            }
            SendMessageW(
                hwnd,
                WM_PRINT,
                Some(WPARAM(surface.dc.0 as usize)),
                Some(LPARAM(
                    (PRF_NONCLIENT | PRF_CLIENT | PRF_ERASEBKGND | PRF_CHILDREN) as isize,
                )),
            );
            assert!(!IsWindowVisible(hwnd).as_bool());
            surface.save_bmp(path)?;
            if path.file_name() == Some(std::ffi::OsStr::new("settings.bmp")) {
                for value in 0..=3 {
                    context.initial.corner_rounding = value;
                    corner_label(hwnd, value);
                    crate::dialog_theme::export(
                        hwnd,
                        &path.with_file_name(format!("settings-corners-{value}.bmp")),
                    )?;
                }
                context.initial.corner_rounding = 0;
                corner_label(hwnd, 0);
            }
            if path.file_name() == Some(std::ffi::OsStr::new("settings.bmp")) {
                SendMessageW(GetDlgItem(Some(hwnd), REDUCE)?, BM_CLICK, None, None);
                SendMessageW(GetDlgItem(Some(hwnd), CONCENTRATION)?, BM_CLICK, None, None);
                crate::dialog_theme::export(hwnd, &path.with_file_name("settings-reduced.bmp"))?;
            }
            Ok(())
        })();
        let _ = DestroyWindow(hwnd);
        result
    }
}
