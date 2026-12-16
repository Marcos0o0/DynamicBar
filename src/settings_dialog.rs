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
const TBM_GETPOS: u32 = WM_USER;
const SIZE_SLIDER: i32 = 914;
const SIZE_VALUE: i32 = 915;
const SIZE_RESET: i32 = 944;
const HOVER: i32 = 921;
const SHOW_GLOW: i32 = 922;
const REDUCE: i32 = 923;
const ACCENT: i32 = 924;
const PC_CONTROLS: i32 = 925;
const LYRICS: i32 = 926;
const CAPTURE: i32 = 928;
const CORNERS: i32 = 929;
const CORNER_PREVIEW: i32 = 930;
const AUTO_HIDE: i32 = 931;
const NOTICE_PRIVACY: i32 = 932;
const WEATHER: i32 = 933;
const WEATHER_TOGGLE: i32 = 938;
const COLOR_SPREAD: i32 = 939;
const CATEGORIES: [i32; 4] = [940, 941, 942, 943];
const PAGES: [&[i32]; 4] = [
    &[
        917,
        SIZE_SLIDER,
        SIZE_VALUE,
        SIZE_RESET,
        CORNER_PREVIEW,
        CORNERS,
        ACCENT,
        COLOR_SPREAD,
        SHOW_GLOW,
        GLOW,
        REDUCE,
    ],
    &[
        AUTO_HIDE,
        HOVER,
        WHEEL,
        HIDE,
        CONCENTRATION,
        CAPTURE,
        LYRICS,
        NOTICE_PRIVACY,
        927,
    ],
    &[910, UPDATES, INSTALL, STARTUP, PC_CONTROLS, POSITION],
    &[WEATHER, WEATHER_TOGGLE, 934, 935, 936, 937],
];
fn category(hwnd: HWND, selected: usize) {
    for (index, ids) in PAGES.iter().enumerate() {
        unsafe {
            set_check(hwnd, CATEGORIES[index], index == selected);
            for id in *ids {
                if let Ok(control) = GetDlgItem(Some(hwnd), *id) {
                    let _ = ShowWindow(
                        control,
                        if index == selected {
                            SW_SHOWNA
                        } else {
                            SW_HIDE
                        },
                    );
                }
            }
        }
    }
    if selected == 3 {
        refresh_weather(hwnd);
    }
}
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
pub fn refresh_weather(hwnd: HWND) {
    unsafe {
        let context = GetWindowLongPtrW(hwnd, USER) as *const Context;
        let Some(context) = context.as_ref() else {
            return;
        };
        let config = dynamicbar_native_preview::weather::Config::load(&context.directory)
            .ok()
            .flatten();
        let known = config.as_ref().is_some_and(|c| c.city != "Sin configurar");
        let active = config.as_ref().is_some_and(|c| c.enabled);
        if let Ok(control) = GetDlgItem(Some(hwnd), WEATHER) {
            let mut size = RECT {
                left: 0,
                top: 0,
                right: if known { 230 } else { 358 },
                bottom: 24,
            };
            let _ = MapDialogRect(hwnd, &mut size);
            let _ = SetWindowPos(
                control,
                None,
                0,
                0,
                size.right,
                size.bottom,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        for (id, value) in [
            (
                936,
                config.as_ref().filter(|_| known).map_or_else(
                    || "Sin zona configurada".into(),
                    |c| {
                        format!(
                            "{} · {}",
                            if active { "Activo" } else { "Desactivado" },
                            c.city
                        )
                    },
                ),
            ),
            (
                WEATHER,
                if known {
                    "Cambiar zona…".into()
                } else {
                    "Activar clima automáticamente…".into()
                },
            ),
            (
                WEATHER_TOGGLE,
                if active {
                    "Desactivar clima".into()
                } else {
                    "Activar clima".into()
                },
            ),
        ] {
            let text: Vec<_> = value.encode_utf16().chain(Some(0)).collect();
            let _ = SetDlgItemTextW(hwnd, id, PCWSTR(text.as_ptr()));
        }
        if let Ok(control) = GetDlgItem(Some(hwnd), WEATHER_TOGGLE) {
            let _ = ShowWindow(
                control,
                if known && checked(hwnd, CATEGORIES[3]) {
                    SW_SHOWNA
                } else {
                    SW_HIDE
                },
            );
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(
                control,
                known && !context.demo,
            );
        }
    }
}

fn spread_label(hwnd: HWND, spread: u8) {
    let name = match spread {
        1 => "Discreta",
        2 => "Amplia",
        3 => "Toda la barra",
        _ => "Equilibrada",
    };
    let text: Vec<_> = format!("Extensión del color: {name} ▾")
        .encode_utf16()
        .chain(Some(0))
        .collect();
    unsafe {
        let _ = SetDlgItemTextW(hwnd, COLOR_SPREAD, PCWSTR(text.as_ptr()));
    }
}
fn choose_spread(hwnd: HWND, current: u8) -> Option<u8> {
    unsafe {
        let control = GetDlgItem(Some(hwnd), COLOR_SPREAD).ok()?;
        let mut rect = RECT::default();
        GetWindowRect(control, &mut rect).ok()?;
        let menu = CreatePopupMenu().ok()?;
        let values = [
            (1, "Discreta"),
            (0, "Equilibrada"),
            (2, "Amplia"),
            (3, "Toda la barra"),
        ];
        for (index, (value, label)) in values.iter().enumerate() {
            let text: Vec<_> = label.encode_utf16().chain(Some(0)).collect();
            let _ = AppendMenuW(
                menu,
                MF_STRING
                    | if *value == current {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    },
                index + 1,
                PCWSTR(text.as_ptr()),
            );
        }
        let selected = crate::popup_menu::track(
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
        selected
            .checked_sub(1)
            .and_then(|index| values.get(index as usize).map(|(value, _)| *value))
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
fn size_label(hwnd: HWND) {
    unsafe {
        if let Ok(slider) = GetDlgItem(Some(hwnd), SIZE_SLIDER) {
            let step = (SendMessageW(slider, TBM_GETPOS, None, None).0 as u8).saturating_sub(1);
            let label = match step {
                0 => "Tamaño mínimo",
                2 => "Predeterminado",
                8 => "Tamaño máximo",
                _ => "Personalizado",
            };
            let text: Vec<_> = label.encode_utf16().chain(Some(0)).collect();
            if let Ok(value) = GetDlgItem(Some(hwnd), SIZE_VALUE) {
                crate::controls::set_caption(value, PCWSTR(text.as_ptr()));
            }
            if let Ok(reset) = GetDlgItem(Some(hwnd), SIZE_RESET) {
                let _ = windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(
                    reset,
                    step != CompactSize::Medium.step(),
                );
            }
            if let Ok(preview) = GetDlgItem(Some(hwnd), CORNER_PREVIEW) {
                let _ = InvalidateRect(Some(preview), None, false);
            }
        }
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
                let available = (item.rcItem.right - item.rcItem.left) as f32;
                let step = GetDlgItem(Some(hwnd), SIZE_SLIDER)
                    .map(|slider| {
                        SendMessageW(slider, TBM_GETPOS, None, None)
                            .0
                            .saturating_sub(1) as u8
                    })
                    .unwrap_or((*ctx).initial.compact_size.step());
                let compact_width = CompactSize::from_step(step).width(true) as f32;
                let width =
                    available * compact_width / CompactSize::from_step(8).width(true) as f32;
                let left = item.rcItem.left + ((available - width) / 2.0).round() as i32;
                let height = (item.rcItem.bottom - item.rcItem.top) as f32;
                let points: Vec<_> = dynamicbar_native_preview::visual::bar_outline_rounded(
                    compact_width,
                    40.0,
                    (*ctx).initial.corner_rounding,
                )
                .into_iter()
                .map(|(x, y)| POINT {
                    x: left + (x * width / compact_width).round() as i32,
                    y: item.rcItem.top + (y * height / 40.0).round() as i32,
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
    if message == WM_NOTIFY && l.0 != 0 {
        let header = unsafe { &*(l.0 as *const NMHDR) };
        if header.idFrom == SIZE_SLIDER as usize
            && header.code == NM_CUSTOMDRAW
            && !crate::dialog_theme::high_contrast()
        {
            let result = crate::controls::draw_slider_on(
                unsafe { &*(l.0 as *const NMCUSTOMDRAW) },
                Some(0x1c1d22),
            )
            .0;
            unsafe {
                SetWindowLongPtrW(hwnd, WINDOW_LONG_PTR_INDEX(DWLP_MSGRESULT as i32), result);
            }
            return 1;
        }
    }
    if message == WM_HSCROLL
        && l.0 != 0
        && unsafe { GetDlgCtrlID(HWND(l.0 as *mut _)) } == SIZE_SLIDER
    {
        size_label(hwnd);
        return 1;
    }
    if let Some(result) = crate::dialog_theme::message(hwnd, message, w, l) {
        return result;
    }
    unsafe {
        if message == WM_INITDIALOG && l.0 != 0 {
            crate::dialog_theme::apply(hwnd, IDOK.0);
            let root = GetAncestor(hwnd, GA_ROOTOWNER);
            let _ = SetPropW(
                root,
                windows::core::w!("Nunvi.Settings.Dialog.v1"),
                Some(HANDLE(hwnd.0)),
            );
            SetWindowLongPtrW(hwnd, USER, l.0);
            let context = &*(l.0 as *const Context);
            corner_label(hwnd, context.initial.corner_rounding);
            refresh_weather(hwnd);
            if context.demo {
                for id in [UPDATES, INSTALL, STARTUP, WEATHER, WEATHER_TOGGLE] {
                    if let Ok(control) = GetDlgItem(Some(hwnd), id) {
                        let _ = windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(
                            control, false,
                        );
                    }
                }
            }
            for (id, value) in [
                (HIDE, context.initial.hide_fullscreen),
                (AUTO_HIDE, context.initial.auto_hide),
                (WHEEL, context.initial.volume_wheel),
                (GLOW, context.initial.glow_motion),
                (CONCENTRATION, context.initial.concentration),
                (HOVER, context.initial.hover_preview),
                (SHOW_GLOW, context.initial.glow_visible),
                (REDUCE, context.initial.reduce_motion),
                (LYRICS, context.initial.lyrics_enabled),
                (NOTICE_PRIVACY, context.initial.notifications_private),
            ] {
                set_check(hwnd, id, value);
            }
            let slider = GetDlgItem(Some(hwnd), SIZE_SLIDER).unwrap();
            SendMessageW(
                slider,
                TBM_SETRANGE,
                Some(WPARAM(1)),
                Some(LPARAM((9 << 16) | 1)),
            );
            SendMessageW(slider, TBM_SETLINESIZE, None, Some(LPARAM(1)));
            SendMessageW(slider, TBM_SETPAGESIZE, None, Some(LPARAM(1)));
            SendMessageW(
                slider,
                TBM_SETPOS,
                Some(WPARAM(1)),
                Some(LPARAM(context.initial.compact_size.step() as isize + 1)),
            );
            size_label(hwnd);
            let _ = crate::dialog_theme::accessible_name(hwnd, SIZE_SLIDER, "Tamaño de la barra");
            accent_label(hwnd, context.initial.accent);
            spread_label(hwnd, context.initial.color_spread);
            sync_options(hwnd);
            category(hwnd, 0);
            status(
                hwnd,
                if context.warning {
                    "No se pudieron leer los ajustes. Guardar reemplazará el archivo con las opciones mostradas."
                } else if context.demo {
                    "Perfil de demostración. Sus ajustes se guardan por separado."
                } else {
                    ""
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
        if message == crate::weather_provider::CONFIG_CHANGED {
            refresh_weather(hwnd);
            return 1;
        }
        if message == WM_DESTROY {
            let root = GetAncestor(hwnd, GA_ROOTOWNER);
            if GetPropW(root, windows::core::w!("Nunvi.Settings.Dialog.v1")).0 == hwnd.0 {
                let _ = RemovePropW(root, windows::core::w!("Nunvi.Settings.Dialog.v1"));
            }
        }
        let context = GetWindowLongPtrW(hwnd, USER) as *mut Context;
        if context.is_null() {
            return 0;
        }
        if message == WM_COMMAND && w.0 & 0xffff == SIZE_RESET as usize {
            if let Ok(slider) = GetDlgItem(Some(hwnd), SIZE_SLIDER) {
                SendMessageW(
                    slider,
                    TBM_SETPOS,
                    Some(WPARAM(1)),
                    Some(LPARAM(isize::from(CompactSize::Medium.step()) + 1)),
                );
                size_label(hwnd);
            }
            return 1;
        }
        if message == WM_COMMAND
            && let Some(index) = CATEGORIES
                .iter()
                .position(|id| *id as usize == w.0 & 0xffff)
        {
            category(hwnd, index);
            return 1;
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
                auto_hide: checked(hwnd, AUTO_HIDE),
                concentration: checked(hwnd, CONCENTRATION),
                compact_size: CompactSize::from_step(
                    SendMessageW(
                        GetDlgItem(Some(hwnd), SIZE_SLIDER).unwrap(),
                        TBM_GETPOS,
                        None,
                        None,
                    )
                    .0
                    .saturating_sub(1) as u8,
                ),
                volume_wheel: checked(hwnd, WHEEL),
                glow_motion: checked(hwnd, GLOW),
                hover_preview: checked(hwnd, HOVER),
                glow_visible: checked(hwnd, SHOW_GLOW),
                reduce_motion: checked(hwnd, REDUCE),
                lyrics_enabled: checked(hwnd, LYRICS),
                notifications_private: checked(hwnd, NOTICE_PRIVACY),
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
        if message == WM_COMMAND && w.0 & 0xffff == COLOR_SPREAD as usize {
            if let Some(value) = choose_spread(hwnd, (*context).initial.color_spread) {
                (*context).initial.color_spread = value;
                spread_label(hwnd, value);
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
        if message == WM_COMMAND && w.0 & 0xffff == WEATHER_TOGGLE as usize {
            if !(*context).demo
                && let Ok(Some(mut config)) =
                    dynamicbar_native_preview::weather::Config::load(&(*context).directory)
            {
                config.enabled = !config.enabled;
                if config.save(&(*context).directory).is_ok() {
                    let _ = PostMessageW(
                        Some(GetAncestor(hwnd, GA_ROOTOWNER)),
                        crate::weather_provider::CONFIG_CHANGED,
                        WPARAM(0),
                        LPARAM(0),
                    );
                    refresh_weather(hwnd);
                } else {
                    status(
                        hwnd,
                        "No se pudo cambiar el clima. Se conserva la opción anterior.",
                    );
                }
            }
            return 1;
        }
        if message == WM_COMMAND && w.0 & 0xffff == WEATHER as usize {
            if !(*context).demo
                && crate::weather_provider::configure(hwnd, &(*context).directory).is_err()
            {
                status(hwnd, "No se pudo abrir la configuración del clima.");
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
                        "El actualizador busca automáticamente. Actualizar reinicia Nunvi y descarta cambios sin guardar.",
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
        (
            CATEGORIES[0],
            "BUTTON",
            WS_TABSTOP.0 | BS_AUTORADIOBUTTON as u32 | WS_GROUP.0,
            [12, 12, 87, 22],
            "Apariencia",
        ),
        (
            CATEGORIES[1],
            "BUTTON",
            WS_TABSTOP.0 | BS_AUTORADIOBUTTON as u32,
            [105, 12, 87, 22],
            "Uso",
        ),
        (
            CATEGORIES[2],
            "BUTTON",
            WS_TABSTOP.0 | BS_AUTORADIOBUTTON as u32,
            [198, 12, 87, 22],
            "Sistema",
        ),
        (
            CATEGORIES[3],
            "BUTTON",
            WS_TABSTOP.0 | BS_AUTORADIOBUTTON as u32,
            [291, 12, 87, 22],
            "Clima",
        ),
        (917, "STATIC", 0, [16, 49, 240, 12], "Tamaño de la barra"),
        (
            SIZE_SLIDER,
            "msctls_trackbar32",
            WS_TABSTOP.0 | TBS_AUTOTICKS,
            [16, 66, 240, 28],
            "Tamaño de la barra",
        ),
        (SIZE_VALUE, "STATIC", 0, [16, 95, 240, 12], "Predeterminado"),
        (
            SIZE_RESET,
            "BUTTON",
            WS_TABSTOP.0,
            [266, 68, 108, 22],
            "Tamaño predeterminado",
        ),
        (
            CORNER_PREVIEW,
            "STATIC",
            SS_OWNERDRAW.0,
            [16, 112, 72, 20],
            "Vista previa del tamaño y las esquinas",
        ),
        (
            CORNERS,
            "BUTTON",
            WS_TABSTOP.0,
            [98, 112, 130, 20],
            "Esquinas: Suaves ▾",
        ),
        (
            ACCENT,
            "BUTTON",
            WS_TABSTOP.0,
            [238, 112, 136, 20],
            "Acento: Carátula ▾",
        ),
        (
            COLOR_SPREAD,
            "BUTTON",
            WS_TABSTOP.0,
            [16, 137, 358, 22],
            "Extensión del color: Equilibrada ▾",
        ),
        (
            SHOW_GLOW,
            "BUTTON",
            WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
            [16, 172, 350, 20],
            "Mostrar glow",
        ),
        (
            GLOW,
            "BUTTON",
            WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
            [16, 201, 350, 20],
            "Glow reactivo con música",
        ),
        (
            REDUCE,
            "BUTTON",
            WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
            [16, 230, 350, 20],
            "Reducir movimiento",
        ),
        (
            WEATHER,
            "BUTTON",
            WS_TABSTOP.0,
            [16, 132, 230, 24],
            "Activar clima automáticamente…",
        ),
        (934, "STATIC", 0, [16, 49, 358, 14], "Clima junto a la hora"),
        (
            935,
            "STATIC",
            0,
            [16, 70, 358, 14],
            "Aparece cuando no hay música.",
        ),
        (936, "STATIC", 0, [16, 94, 358, 28], "Sin zona configurada"),
        (
            WEATHER_TOGGLE,
            "BUTTON",
            WS_TABSTOP.0,
            [256, 132, 118, 24],
            "Desactivar clima",
        ),
        (
            937,
            "STATIC",
            0,
            [16, 175, 358, 36],
            "La zona se detecta automáticamente. Confírmala una vez; puedes corregirla.",
        ),
        (
            AUTO_HIDE,
            "BUTTON",
            WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
            [16, 49, 350, 20],
            "Ocultar hasta acercar el cursor al borde",
        ),
        (
            HOVER,
            "BUTTON",
            WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
            [16, 78, 350, 20],
            "Abrir al pasar el cursor",
        ),
        (
            WHEEL,
            "BUTTON",
            WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
            [16, 107, 350, 20],
            "Ajustar volumen con la rueda",
        ),
        (
            HIDE,
            "BUTTON",
            WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
            [16, 136, 350, 20],
            "Ocultar en pantalla completa",
        ),
        (
            CONCENTRATION,
            "BUTTON",
            WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
            [16, 165, 350, 20],
            "Concentración: sin avisos emergentes",
        ),
        (
            CAPTURE,
            "BUTTON",
            WS_TABSTOP.0,
            [16, 196, 174, 22],
            "Copias y notificaciones…",
        ),
        (
            LYRICS,
            "BUTTON",
            WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
            [200, 196, 174, 22],
            "Letras sincronizadas",
        ),
        (
            NOTICE_PRIVACY,
            "BUTTON",
            WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
            [16, 225, 174, 20],
            "Ocultar contenido de avisos",
        ),
        (
            927,
            "STATIC",
            0,
            [200, 222, 174, 22],
            "LRCLIB recibe canción, artista y duración.",
        ),
        (
            910,
            "STATIC",
            0,
            [16, 49, 350, 14],
            concat!("Nunvi · Beta ", env!("CARGO_PKG_VERSION")),
        ),
        (
            UPDATES,
            "BUTTON",
            WS_TABSTOP.0,
            [16, 78, 174, 24],
            "Buscar actualizaciones…",
        ),
        (
            INSTALL,
            "BUTTON",
            WS_TABSTOP.0,
            [200, 78, 174, 24],
            "Instalar en este equipo…",
        ),
        (
            STARTUP,
            "BUTTON",
            WS_TABSTOP.0,
            [16, 116, 174, 24],
            "Inicio con Windows…",
        ),
        (
            POSITION,
            "BUTTON",
            WS_TABSTOP.0,
            [200, 116, 174, 24],
            "Posición de la barra…",
        ),
        (
            PC_CONTROLS,
            "BUTTON",
            WS_TABSTOP.0,
            [16, 154, 174, 24],
            "Controles del PC…",
        ),
        (STATUS, "STATIC", 0, [16, 252, 358, 22], ""),
        (
            IDOK.0,
            "BUTTON",
            WS_TABSTOP.0 | BS_DEFPUSHBUTTON as u32,
            [218, 282, 74, 22],
            "Guardar",
        ),
        (
            IDCANCEL.0,
            "BUTTON",
            WS_TABSTOP.0,
            [300, 282, 74, 22],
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
    out.extend([items.len() as u16, 0, 0, 390, 316, 0, 0]);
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
            assert_eq!(
                GetPropW(
                    GetAncestor(hwnd, GA_ROOTOWNER),
                    windows::core::w!("Nunvi.Settings.Dialog.v1")
                )
                .0,
                hwnd.0
            );
            assert!(checked(hwnd, WHEEL) && checked(hwnd, GLOW) && !checked(hwnd, HIDE));
            assert_eq!(
                SendMessageW(GetDlgItem(Some(hwnd), SIZE_SLIDER)?, TBM_GETPOS, None, None).0,
                3
            );
            assert!(!checked(hwnd, CONCENTRATION));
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
            let slider = GetDlgItem(Some(hwnd), SIZE_SLIDER)?;
            crate::dialog_theme::check_accessible_name(hwnd, SIZE_SLIDER, "Tamaño de la barra")?;
            if !crate::dialog_theme::high_contrast() {
                let mut client = RECT::default();
                GetClientRect(slider, &mut client)?;
                let surface = crate::draw::Surface::new(client.right, client.bottom)?;
                let custom = NMCUSTOMDRAW {
                    hdr: NMHDR {
                        hwndFrom: slider,
                        idFrom: SIZE_SLIDER as usize,
                        code: NM_CUSTOMDRAW,
                    },
                    dwDrawStage: CDDS_PREPAINT,
                    hdc: surface.dc,
                    rc: client,
                    ..Default::default()
                };
                let result = SendMessageW(
                    hwnd,
                    WM_NOTIFY,
                    Some(WPARAM(SIZE_SLIDER as usize)),
                    Some(LPARAM(&custom as *const NMCUSTOMDRAW as isize)),
                );
                assert_eq!(
                    result.0, CDRF_SKIPDEFAULT as isize,
                    "The dialog must skip the native trackbar paint; otherwise a second slider appears"
                );
            }
            let mut thumb = RECT::default();
            let mut channel = RECT::default();
            SendMessageW(
                slider,
                TBM_GETTHUMBRECT,
                None,
                Some(LPARAM(&mut thumb as *mut RECT as isize)),
            );
            SendMessageW(
                slider,
                TBM_GETCHANNELRECT,
                None,
                Some(LPARAM(&mut channel as *mut RECT as isize)),
            );
            let point = |x: i32, y: i32| {
                LPARAM((((y as u32 & 0xffff) << 16) | (x as u32 & 0xffff)) as isize)
            };
            let y = (thumb.top + thumb.bottom) / 2;
            SendMessageW(
                slider,
                WM_LBUTTONDOWN,
                Some(WPARAM(1)),
                Some(point((thumb.left + thumb.right) / 2, y)),
            );
            SendMessageW(
                slider,
                WM_MOUSEMOVE,
                Some(WPARAM(1)),
                Some(point(channel.right, y)),
            );
            SendMessageW(slider, WM_LBUTTONUP, None, Some(point(channel.right, y)));
            assert_eq!(
                SendMessageW(slider, TBM_GETPOS, None, None).0,
                9,
                "Dragging the painted knob must change the real size control"
            );
            assert_eq!(SendMessageW(slider, TBM_GETRANGEMIN, None, None).0, 1);
            assert_eq!(SendMessageW(slider, TBM_GETRANGEMAX, None, None).0, 9);
            assert_eq!(SendMessageW(slider, TBM_GETPAGESIZE, None, None).0, 1);
            SendMessageW(slider, WM_KEYDOWN, Some(WPARAM(0x23)), None);
            assert_eq!(SendMessageW(slider, TBM_GETPOS, None, None).0, 9);
            SendMessageW(slider, WM_KEYDOWN, Some(WPARAM(0x25)), None);
            assert_eq!(SendMessageW(slider, TBM_GETPOS, None, None).0, 8);
            SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(SIZE_RESET as usize)), None);
            assert_eq!(
                SendMessageW(slider, TBM_GETPOS, None, None).0,
                3,
                "Normal must restore the default size without touching other choices"
            );
            assert_eq!(context.initial.accent, Accent::Sand);
            assert_eq!(context.initial.corner_rounding, 3);
            assert!(
                !root.join("preferences.db").exists(),
                "Size preview must not save early"
            );
            SendMessageW(slider, TBM_SETPOS, Some(WPARAM(1)), Some(LPARAM(6)));
            size_label(hwnd);
            SendMessageW(GetDlgItem(Some(hwnd), CONCENTRATION)?, BM_CLICK, None, None);
            assert!(checked(hwnd, CONCENTRATION));
            assert_eq!(
                GetWindowLongPtrW(GetDlgItem(Some(hwnd), HIDE)?, GWL_STYLE) as u32 & 0xf,
                BS_AUTOCHECKBOX as u32
            );
            SendMessageW(GetDlgItem(Some(hwnd), HIDE)?, BM_CLICK, None, None);
            assert!(checked(hwnd, HIDE));
            context.initial.color_spread = 3;
            spread_label(hwnd, 3);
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
            assert_eq!(saved.color_spread, 3);
            assert_eq!(saved.compact_size, CompactSize::from_step(5));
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
                GetDlgItem(Some(cancelled), SIZE_SLIDER)?,
                TBM_SETPOS,
                Some(WPARAM(1)),
                Some(LPARAM(8)),
            );
            SendMessageW(
                cancelled,
                WM_COMMAND,
                Some(WPARAM(SIZE_RESET as usize)),
                None,
            );
            assert_eq!(
                SendMessageW(
                    GetDlgItem(Some(cancelled), SIZE_SLIDER)?,
                    TBM_GETPOS,
                    None,
                    None
                )
                .0,
                3
            );
            assert_eq!(Preferences::load(&root)?, saved);
            SendMessageW(
                cancelled,
                WM_COMMAND,
                Some(WPARAM(IDCANCEL.0 as usize)),
                None,
            );
            assert_eq!(context.result, None);
            assert_eq!(Preferences::load(&root)?, saved);
            let _ = DestroyWindow(cancelled);
            let weather = dynamicbar_native_preview::weather::Config::parse(
                "NUNVIWEATHER1\n1\nTemuco\n-38.74\n-72.59",
            )
            .unwrap();
            weather.save(&root)?;
            context.demo = false;
            let climate = CreateDialogIndirectParamW(
                Some(HINSTANCE(GetModuleHandleW(None)?.0)),
                template.as_ptr().cast(),
                None,
                Some(procedure),
                LPARAM(&mut context as *mut Context as isize),
            )?;
            category(climate, 3);
            for enabled in [false, true] {
                SendMessageW(
                    climate,
                    WM_COMMAND,
                    Some(WPARAM(WEATHER_TOGGLE as usize)),
                    None,
                );
                let actual = dynamicbar_native_preview::weather::Config::load(&root)?.unwrap();
                assert_eq!(actual.enabled, enabled);
                assert_eq!(actual.city, "Temuco");
            }
            assert!(!IsWindowVisible(climate).as_bool());
            let mut message = MSG::default();
            while PeekMessageW(
                &mut message,
                Some(climate),
                crate::weather_provider::CONFIG_CHANGED,
                crate::weather_provider::CONFIG_CHANGED,
                PM_REMOVE,
            )
            .as_bool()
            {}
            let _ = DestroyWindow(climate);
            Ok(())
        })();
        let _ = DestroyWindow(hwnd);
        assert_eq!(root.parent(), Some(std::env::temp_dir().as_path()));
        let _ = std::fs::remove_file(root.join("preferences.db"));
        let _ = std::fs::remove_file(root.join("weather.db"));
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
                for (index, name) in ["appearance", "usage", "system", "weather"]
                    .iter()
                    .enumerate()
                {
                    category(hwnd, index);
                    for (page, ids) in PAGES.iter().enumerate() {
                        for id in *ids {
                            let control = GetDlgItem(Some(hwnd), *id)?;
                            assert_eq!(
                                GetWindowLongW(control, GWL_STYLE) as u32 & WS_VISIBLE.0 != 0,
                                page == index
                                    && (*id != WEATHER_TOGGLE
                                        || dynamicbar_native_preview::weather::Config::load(
                                            &context.directory
                                        )
                                        .ok()
                                        .flatten()
                                        .is_some_and(|c| c.city != "Sin configurar"))
                            );
                        }
                    }
                    crate::dialog_theme::export(
                        hwnd,
                        &path.with_file_name(format!("settings-{name}.bmp")),
                    )?;
                }
                category(hwnd, 0);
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
