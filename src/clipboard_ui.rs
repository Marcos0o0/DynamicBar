#[path = "clipboard_image.rs"]
mod image;
use dynamicbar_native_preview::{
    clips::{Filter, History, Image, ImageFormat, MAX_IMAGE_BYTES, MAX_UNITS},
    shelf::Item,
};
use std::cell::RefCell;
use std::sync::Arc;
use windows::{
    Win32::{
        Foundation::*,
        System::{DataExchange::*, LibraryLoader::GetModuleHandleW, Memory::*},
        UI::{Controls::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, Result, w},
};

thread_local! {
    static HISTORY: RefCell<History> = RefCell::new(History::default());
    static VIEW: RefCell<Option<HWND>> = const { RefCell::new(None) };
}
const SEARCH: i32 = 950;
const LIST: i32 = 951;
const CONTENT: i32 = 952;
const TOGGLE: i32 = 953;
const COPY: i32 = 954;
const PIN: i32 = 955;
const REMOVE: i32 = 956;
const CLEAR: i32 = 957;
const ALL: i32 = 958;
const STATUS: i32 = 959;
const SAVE: i32 = 961;
const PREVIEW: i32 = 962;
const DIMENSIONS: i32 = 963;
const FILTER: i32 = 964;
const CLEANUP: i32 = 965;
const UNDO: i32 = 966;
const VISIBLE: i32 = 967;
const MORE: i32 = 969;
const BACK: i32 = 970;
const OPEN_DETAIL: i32 = 971;
const DETAIL_TYPE: i32 = 972;
const RESET_FILTERS: i32 = 973;
const USER: WINDOW_LONG_PTR_INDEX = WINDOW_LONG_PTR_INDEX(2 * std::mem::size_of::<isize>() as i32);
pub const EMBED_SAVE_MESSAGE: u32 = WM_APP + 70;
pub const EMBED_CLOSE_MESSAGE: u32 = WM_APP + 72;
pub const CAPTURE_CHANGED_MESSAGE: u32 = WM_APP + 74;
struct Context {
    owner: HWND,
    demo: bool,
    embedded: bool,
    dpi: u32,
    ids: Vec<u64>,
    saved: Option<Item>,
    filter: Filter,
    reading: bool,
}

pub struct Embedded {
    hwnd: HWND,
    context: Box<Context>,
}

pub fn embedded(owner: HWND, demo: bool) -> Result<Embedded> {
    let mut context = Box::new(Context {
        owner,
        demo,
        embedded: true,
        dpi: 96,
        ids: vec![],
        saved: None,
        filter: Filter::All,
        reading: false,
    });
    let mut template = template();
    template[0] =
        WS_CHILD.0 | WS_CLIPCHILDREN.0 | WS_CLIPSIBLINGS.0 | DS_CONTROL as u32 | DS_SETFONT as u32;
    template[1] = WS_EX_CONTROLPARENT.0;
    let hwnd = unsafe {
        CreateDialogIndirectParamW(
            Some(HINSTANCE(GetModuleHandleW(None)?.0)),
            template.as_ptr().cast(),
            Some(owner),
            Some(procedure),
            LPARAM(context.as_mut() as *mut Context as isize),
        )?
    };
    let mut view = Embedded { hwnd, context };
    crate::dialog_theme::reading_surface(hwnd, CONTENT)?;
    crate::controls::buffer_embedded(hwnd)?;
    let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(owner) }.max(96);
    view.layout(
        crate::controls::scale(584, dpi),
        crate::controls::scale(352, dpi),
        dpi,
    )?;
    Ok(view)
}

impl Embedded {
    /// Width and height are the parent client size in physical pixels.
    pub fn layout(&mut self, width: i32, height: i32, dpi: u32) -> Result<()> {
        let s = |value| crate::controls::scale(value, dpi.max(96));
        let width = (width - s(64)).max(1);
        let height = (height - s(84)).max(1);
        unsafe {
            SetWindowPos(
                self.hwnd,
                None,
                s(32),
                s(64),
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )?;
            for id in [960, 968, IDCANCEL.0] {
                let _ = ShowWindow(GetDlgItem(Some(self.hwnd), id)?, SW_HIDE);
            }
        }
        self.context.dpi = dpi;
        unsafe {
            if let Ok(source) = GetDlgItem(
                Some(self.context.owner),
                crate::controls::SOURCE_SELECT as i32,
            ) {
                let font = SendMessageW(source, WM_GETFONT, None, None);
                if font.0 != 0 {
                    SendMessageW(
                        GetDlgItem(Some(self.hwnd), CONTENT)?,
                        WM_SETFONT,
                        Some(WPARAM(font.0 as usize)),
                        None,
                    );
                }
            }

            SendMessageW(
                GetDlgItem(Some(self.hwnd), LIST)?,
                LB_SETITEMHEIGHT,
                Some(WPARAM(0)),
                Some(LPARAM(s(64) as isize)),
            );
        }
        arrange(self.hwnd, &self.context)?;
        Ok(())
    }

    pub fn show(&self, visible: bool) {
        unsafe {
            if visible && !VIEW.with(|view| *view.borrow() == Some(self.hwnd)) {
                VIEW.set(Some(self.hwnd));
                // Refresh through the procedure, which owns the mutable context during messages.
                SendMessageW(self.hwnd, WM_APP + 31, None, None);
            } else if !visible {
                clear_view(self.hwnd);
            }
            crate::controls::visibility(self.hwnd, visible);
        }
    }

    pub fn focus_search(&self) {
        unsafe {
            if let Ok(search) = GetDlgItem(Some(self.hwnd), SEARCH) {
                let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(search));
                SendMessageW(search, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            }
        }
    }

    pub fn clear_search(&self) -> bool {
        if read(self.hwnd, SEARCH).is_empty() {
            false
        } else {
            text(self.hwnd, SEARCH, "");
            true
        }
    }

    pub fn take_saved(&mut self) -> Option<Item> {
        self.context.saved.take()
    }
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }
}

impl Drop for Embedded {
    fn drop(&mut self) {
        unsafe {
            // The parent may already have destroyed its children.
            if GetWindowLongPtrW(self.hwnd, USER) == self.context.as_mut() as *mut Context as isize
            {
                let _ = DestroyWindow(self.hwnd);
            }
        }
        clear_view(self.hwnd);
    }
}

fn clear_view(hwnd: HWND) {
    VIEW.with(|view| {
        if *view.borrow() == Some(hwnd) {
            view.replace(None);
        }
    });
}

fn text(hwnd: HWND, id: i32, value: &str) {
    let value: Vec<_> = value.encode_utf16().chain(Some(0)).collect();
    unsafe {
        if let Ok(control) = GetDlgItem(Some(hwnd), id) {
            crate::controls::set_caption(control, PCWSTR(value.as_ptr()));
        }
    }
}
fn read(hwnd: HWND, id: i32) -> String {
    unsafe {
        let Ok(control) = GetDlgItem(Some(hwnd), id) else {
            return String::new();
        };
        let mut value = vec![0; GetWindowTextLengthW(control).max(0) as usize + 1];
        let count = GetWindowTextW(control, &mut value);
        String::from_utf16_lossy(&value[..count.max(0) as usize])
    }
}
fn selected(hwnd: HWND, context: &Context) -> Option<u64> {
    unsafe {
        let list = GetDlgItem(Some(hwnd), LIST).ok()?;
        let index = SendMessageW(list, LB_GETCURSEL, None, None).0;
        if index < 0 {
            None
        } else {
            context.ids.get(index as usize).copied()
        }
    }
}
fn selected_entry(
    hwnd: HWND,
    context: &Context,
) -> Option<dynamicbar_native_preview::clips::Entry> {
    let id = selected(hwnd, context);
    HISTORY.with(|h| {
        h.borrow()
            .entries
            .iter()
            .find(|e| Some(e.id) == id)
            .cloned()
    })
}
fn entry_kind(entry: &dynamicbar_native_preview::clips::Entry) -> &'static str {
    if entry.image.is_some() {
        "Imagen"
    } else if dynamicbar_native_preview::shelf::is_web_link(&entry.text) {
        "Enlace"
    } else {
        "Texto"
    }
}
fn selection(hwnd: HWND, context: &Context) {
    let entry = selected_entry(hwnd, context);
    let picture = entry.as_ref().and_then(|e| e.image.as_ref());
    if !context.embedded {
        unsafe {
            if let Ok(control) = GetDlgItem(Some(hwnd), CONTENT) {
                let _ = ShowWindow(control, if picture.is_some() { SW_HIDE } else { SW_SHOW });
            }
            if let Ok(control) = GetDlgItem(Some(hwnd), PREVIEW) {
                let _ = ShowWindow(control, if picture.is_some() { SW_SHOW } else { SW_HIDE });
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(control), None, true);
            }
        }
    }
    if context.embedded {
        text(
            hwnd,
            DETAIL_TYPE,
            &entry.as_ref().map_or_else(String::new, |e| {
                format!(
                    "{}{}",
                    entry_kind(e),
                    if e.pinned {
                        " · Fijado en esta sesión"
                    } else {
                        ""
                    }
                )
            }),
        );
    }
    text(
        hwnd,
        DIMENSIONS,
        &picture.map_or(String::new(), |i| {
            format!(
                "{} × {} px · {:.1} MiB",
                i.width,
                i.height,
                i.pixels.len() as f64 / 1048576.0
            )
        }),
    );
    text(
        hwnd,
        SAVE,
        if picture.is_some() {
            "Guardar imagen PNG…"
        } else {
            "Guardar para después"
        },
    );
    let content = entry.as_ref().map_or_else(
        || {
            HISTORY.with(|h| {
                let h = h.borrow();
                if !context.ids.is_empty() {
                    "Selecciona una copia para ver su contenido."
                } else if h.entries.is_empty() {
                    if context.demo {
                        "Aquí aparecerá lo que copies automáticamente. Para conservar algo al cerrar Nunvi, guárdalo en Guardados. Esta demostración no captura tu portapapeles."
                    } else if h.enabled {
                        "Copia texto, un enlace o una imagen y aparecerá aquí. Guarda lo importante en Guardados para conservarlo al cerrar Nunvi."
                    } else {
                        "La captura está desactivada. Puedes activarla en Ajustes → Uso."
                    }
                } else if context.embedded {
                    "Prueba otra búsqueda o pulsa Ver todo para quitar los filtros."
                } else {
                    "Sin coincidencias. Cambia la búsqueda o el filtro. Esc limpia solo la búsqueda."
                }.into()
            })
        },
        |e| {
            e.text
                .replace("\r\n", "\n")
                .replace('\r', "\n")
                .replace('\n', "\r\n")
        },
    );
    if read(hwnd, CONTENT) != content {
        text(hwnd, CONTENT, &content);
    }
    text(
        hwnd,
        PIN,
        if entry.as_ref().is_some_and(|e| e.pinned) {
            "Desfijar"
        } else {
            "Fijar"
        },
    );
    unsafe {
        for id in [COPY, PIN, REMOVE, SAVE] {
            if let Ok(control) = GetDlgItem(Some(hwnd), id) {
                let _ = windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(
                    control,
                    entry.is_some(),
                );
            }
        }
    }
    let _ = arrange(hwnd, context);
}
fn arrange(hwnd: HWND, context: &Context) -> Result<()> {
    if !context.embedded {
        if let Ok(control) = unsafe { GetDlgItem(Some(hwnd), MORE) } {
            crate::controls::visibility(control, false);
        }
        return Ok(());
    }
    let s = |v| crate::controls::scale(v, context.dpi.max(96));
    unsafe {
        let mut bounds = RECT::default();
        GetClientRect(hwnd, &mut bounds)?;
        let (width, height) = (bounds.right, bounds.bottom);
        let empty = context.ids.is_empty();
        let entry = selected_entry(hwnd, context);
        let reading = context.reading && entry.is_some();
        let picture = entry.as_ref().is_some_and(|e| e.image.is_some());
        let (full, paused) = HISTORY.with(|h| {
            let h = h.borrow();
            (
                h.entries.len() == dynamicbar_native_preview::clips::LIMIT
                    && h.entries.iter().all(|e| e.pinned),
                !h.enabled,
            )
        });
        let status = reading || (!context.demo && !empty && (full || paused));
        for id in [
            FILTER, PIN, REMOVE, SAVE, UNDO, CLEANUP, 968, IDCANCEL.0, TOGGLE,
        ] {
            crate::controls::visibility(GetDlgItem(Some(hwnd), id)?, false);
        }
        for (id, show) in [
            (960, empty),
            (SEARCH, !reading),
            (LIST, !empty && !reading),
            (CONTENT, empty || (reading && !picture)),
            (PREVIEW, reading && picture),
            (DIMENSIONS, reading && picture),
            (COPY, reading),
            (BACK, reading),
            (DETAIL_TYPE, reading && !picture),
            (STATUS, status),
        ] {
            crate::controls::visibility(GetDlgItem(Some(hwnd), id)?, show);
        }
        text(
            hwnd,
            960,
            if HISTORY.with(|h| h.borrow().entries.is_empty()) {
                "Lo que copies, a mano"
            } else {
                "Sin coincidencias"
            },
        );
        let filtered = !read(hwnd, SEARCH).trim().is_empty() || context.filter != Filter::All;
        crate::controls::visibility(GetDlgItem(Some(hwnd), RESET_FILTERS)?, empty && filtered);
        text(
            hwnd,
            MORE,
            if reading {
                "Acciones ▾"
            } else {
                match context.filter {
                    Filter::All => "Más ▾",
                    Filter::Text => "Texto ▾",
                    Filter::Links => "Enlaces ▾",
                    Filter::Images => "Imágenes ▾",
                    Filter::Pinned => "Fijados ▾",
                }
            },
        );
        let available = (height - s(52) - if status { s(28) } else { 0 }).max(1);
        let body = if available >= s(64) {
            available / s(64) * s(64)
        } else {
            available
        };
        for (id, x, y, w, h) in [
            (SEARCH, 0, s(10), width - s(100), s(30)),
            (MORE, width - s(92), s(10), s(92), s(30)),
            (BACK, 0, s(10), s(94), s(30)),
            (RESET_FILTERS, s(8), height - s(32), s(132), s(30)),
            (LIST, 0, s(52), width, body),
            (960, s(8), s(77), width - s(16), s(28)),
            (DETAIL_TYPE, s(8), s(54), width - s(16), s(26)),
            (
                CONTENT,
                s(8),
                if empty { s(112) } else { s(88) },
                width - s(16),
                if empty {
                    s(96)
                } else {
                    (height - s(130)).max(1)
                },
            ),
            (PREVIEW, 0, s(52), width, (height - s(106)).max(1)),
            (DIMENSIONS, s(8), height - s(50), width - s(128), s(20)),
            (COPY, width - s(100), height - s(30), s(100), s(30)),
            (
                STATUS,
                0,
                height - s(24),
                if reading { width - s(110) } else { width },
                s(24),
            ),
        ] {
            SetWindowPos(
                GetDlgItem(Some(hwnd), id)?,
                None,
                x,
                y,
                w.max(1),
                h.max(1),
                SWP_NOZORDER | SWP_NOACTIVATE,
            )?;
        }
        let content = GetDlgItem(Some(hwnd), CONTENT)?;
        let old_style = GetWindowLongPtrW(content, GWL_STYLE) as u32;
        let style = old_style & !WS_BORDER.0;
        let style = if empty {
            style & !WS_TABSTOP.0
        } else {
            style | WS_TABSTOP.0
        };
        if old_style != style {
            SetWindowLongPtrW(content, GWL_STYLE, style as isize);
        }
        let lines = SendMessageW(content, EM_GETLINECOUNT, None, None).0;
        let visible_lines = if empty {
            5
        } else {
            ((height - s(130)) / s(18)).max(1)
        };
        let _ = ShowScrollBar(content, SB_VERT, lines > visible_lines as isize);
    }
    Ok(())
}

fn refresh(hwnd: HWND, context: &mut Context) {
    let previous = selected(hwnd, context);
    let first = crate::dialog_theme::first_visible(hwnd, LIST, &context.ids);
    let query = read(hwnd, SEARCH);
    let (entries, enabled, total, pinned, undo) = HISTORY.with(|h| {
        let h = h.borrow();
        (
            h.filtered(&query, context.filter)
                .into_iter()
                .cloned()
                .collect::<Vec<_>>(),
            h.enabled,
            h.entries.len(),
            h.entries.iter().filter(|e| e.pinned).count(),
            h.can_undo_remove(),
        )
    });
    context.ids = entries.iter().map(|e| e.id).collect();
    text(
        hwnd,
        FILTER,
        match context.filter {
            Filter::All => "Todo ▾",
            Filter::Text => "Texto ▾",
            Filter::Links => "Enlaces ▾",
            Filter::Images => "Imágenes ▾",
            Filter::Pinned => "Fijados ▾",
        },
    );
    unsafe {
        if let Ok(list) = GetDlgItem(Some(hwnd), LIST) {
            SendMessageW(list, WM_SETREDRAW, Some(WPARAM(0)), None);
            SendMessageW(list, LB_RESETCONTENT, None, None);
            for e in &entries {
                let label = format!(
                    "{}{}",
                    if e.pinned { "Fijado · " } else { "" },
                    e.text
                        .chars()
                        .take(100)
                        .map(|c| if c.is_control() { ' ' } else { c })
                        .collect::<String>()
                );
                let label: Vec<_> = label.encode_utf16().chain(Some(0)).collect();
                SendMessageW(
                    list,
                    LB_ADDSTRING,
                    None,
                    Some(LPARAM(label.as_ptr() as isize)),
                );
            }
            if !entries.is_empty() {
                let index = previous
                    .and_then(|id| context.ids.iter().position(|x| *x == id))
                    .unwrap_or(0);
                SendMessageW(list, LB_SETCURSEL, Some(WPARAM(index)), None);
                if previous == context.ids.get(index).copied()
                    && let Some(top) =
                        first.and_then(|id| context.ids.iter().position(|key| *key == id))
                {
                    SendMessageW(list, LB_SETTOPINDEX, Some(WPARAM(top)), None);
                }
            }
            SendMessageW(list, WM_SETREDRAW, Some(WPARAM(1)), None);
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(list), None, true);
        }
    }
    text(
        hwnd,
        TOGGLE,
        if enabled {
            "Pausar captura"
        } else {
            "Activar captura"
        },
    );
    if context.embedded {
        text(
            hwnd,
            STATUS,
            &if context.demo {
                String::new()
            } else if total == dynamicbar_native_preview::clips::LIMIT && pinned == total {
                "Historial lleno · desfija una copia".to_owned()
            } else if enabled {
                String::new()
            } else {
                "Captura pausada".to_owned()
            },
        );
    } else {
        text(
            hwnd,
            STATUS,
            &format!(
                "{} · {} visibles · {total}/50 en sesión.\n{}",
                if context.demo {
                    "Demo · captura deshabilitada"
                } else if enabled {
                    "Capturando"
                } else {
                    "Captura pausada"
                },
                context.ids.len(),
                if undo {
                    "Deshacer disponible hasta la próxima captura aceptada."
                } else if total == dynamicbar_native_preview::clips::LIMIT && pinned == total {
                    "Historial lleno: desfija una copia para capturar más."
                } else {
                    "Imágenes: hasta 32 MiB; historial: 64 MiB. Guarda para conservar."
                },
            ),
        );
    }
    unsafe {
        for (id, enabled) in [(UNDO, undo), (CLEANUP, total > 0 || undo)] {
            if let Ok(control) = GetDlgItem(Some(hwnd), id) {
                let _ = windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(control, enabled);
            }
        }
    }
    context.reading &= previous.is_some() && previous == selected(hwnd, context);
    selection(hwnd, context);
}

fn choose_more(hwnd: HWND, context: &Context) -> Option<i32> {
    let entry = if !context.embedded || context.reading {
        selected_entry(hwnd, context)
    } else {
        None
    };
    let (_enabled, undo, any) = HISTORY.with(|h| {
        let h = h.borrow();
        (h.enabled, h.can_undo_remove(), !h.entries.is_empty())
    });
    unsafe {
        let mut bounds = RECT::default();
        GetWindowRect(GetDlgItem(Some(hwnd), MORE).ok()?, &mut bounds).ok()?;
        let menu = CreatePopupMenu().ok()?;
        for (id, label, available) in [
            (
                SAVE,
                if entry.as_ref().is_some_and(|e| e.image.is_some()) {
                    "Guardar imagen PNG…"
                } else {
                    "Guardar para después"
                },
                entry.is_some(),
            ),
            (
                PIN,
                if entry.as_ref().is_some_and(|e| e.pinned) {
                    "Desfijar copia"
                } else {
                    "Fijar copia en esta sesión"
                },
                entry.is_some(),
            ),
            (REMOVE, "Retirar copia", entry.is_some()),
            (UNDO, "Deshacer retirada", undo),
            (FILTER, "Filtrar copias…", true),
            (CLEANUP, "Limpiar historial…", any || undo),
        ] {
            if id == FILTER {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            }
            let wide: Vec<_> = label.encode_utf16().chain(Some(0)).collect();
            let _ = AppendMenuW(
                menu,
                MF_STRING | if available { MF_ENABLED } else { MF_GRAYED },
                id as usize,
                PCWSTR(wide.as_ptr()),
            );
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(
            menu,
            MF_STRING | MF_GRAYED,
            0,
            w!("Solo esta sesión · guarda para conservar"),
        );
        let choice = crate::popup_menu::track(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY,
            bounds.left,
            bounds.bottom,
            None,
            hwnd,
            None,
        )
        .0 as i32;
        let _ = DestroyMenu(menu);
        if [PIN, REMOVE, SAVE].contains(&choice)
            && entry.as_ref().map(|e| (e.id, e.revision))
                != selected_entry(hwnd, context)
                    .as_ref()
                    .map(|e| (e.id, e.revision))
        {
            return None;
        }
        [SAVE, PIN, REMOVE, UNDO, FILTER, TOGGLE, CLEANUP]
            .contains(&choice)
            .then_some(choice)
    }
}

fn choose_filter(hwnd: HWND, current: Filter) -> Option<Filter> {
    unsafe {
        let control = GetDlgItem(Some(hwnd), FILTER).ok()?;
        let mut bounds = RECT::default();
        GetWindowRect(control, &mut bounds).ok()?;
        let menu = CreatePopupMenu().ok()?;
        let choices = [
            (Filter::All, w!("Todo")),
            (Filter::Text, w!("Texto")),
            (Filter::Links, w!("Enlaces")),
            (Filter::Images, w!("Imágenes")),
            (Filter::Pinned, w!("Solo fijados")),
        ];
        for (index, (filter, label)) in choices.iter().enumerate() {
            let _ = AppendMenuW(
                menu,
                MF_STRING
                    | if *filter == current {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    },
                index + 1,
                *label,
            );
        }
        let choice = crate::popup_menu::track(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY,
            bounds.left,
            bounds.bottom,
            None,
            hwnd,
            None,
        )
        .0;
        let _ = DestroyMenu(menu);
        choice
            .checked_sub(1)
            .and_then(|index| choices.get(index as usize).map(|(filter, _)| *filter))
    }
}

fn choose_cleanup(hwnd: HWND, context: &Context) -> Option<(i32, Vec<(u64, u64)>)> {
    let query = read(hwnd, SEARCH);
    let (ids, recent, any) = HISTORY.with(|h| {
        let h = h.borrow();
        (
            h.filtered(&query, context.filter)
                .into_iter()
                .filter(|entry| !entry.pinned)
                .map(|entry| (entry.id, entry.revision))
                .collect::<Vec<_>>(),
            h.entries.iter().any(|entry| !entry.pinned) || h.can_undo_remove(),
            !h.entries.is_empty() || h.can_undo_remove(),
        )
    });
    unsafe {
        let control = GetDlgItem(Some(hwnd), CLEANUP).ok()?;
        let mut rect = RECT::default();
        GetWindowRect(control, &mut rect).ok()?;
        let menu = CreatePopupMenu().ok()?;
        for (id, label, enabled) in [
            (VISIBLE, w!("Retirar visibles sin fijar…"), !ids.is_empty()),
            (CLEAR, w!("Limpiar todos los no fijados"), recent),
            (ALL, w!("Vaciar todo, incluidos fijados…"), any),
        ] {
            let _ = AppendMenuW(
                menu,
                MF_STRING | if enabled { MF_ENABLED } else { MF_GRAYED },
                id as usize,
                label,
            );
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(
            menu,
            MF_STRING | MF_GRAYED,
            0,
            w!("La limpieza descarta la retirada recuperable"),
        );
        let choice = crate::popup_menu::track(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY,
            rect.left,
            rect.bottom,
            None,
            hwnd,
            None,
        )
        .0 as i32;
        let _ = DestroyMenu(menu);
        [VISIBLE, CLEAR, ALL]
            .contains(&choice)
            .then_some((choice, ids))
    }
}

pub fn configure_capture(owner: HWND, enabled: bool) -> Result<()> {
    if enabled == capture_enabled() {
        return Ok(());
    }
    unsafe {
        if enabled {
            AddClipboardFormatListener(owner)?;
        } else {
            RemoveClipboardFormatListener(owner)?;
        }
    }
    HISTORY.with(|h| h.borrow_mut().enabled = enabled);
    Ok(())
}

pub fn capture_enabled() -> bool {
    HISTORY.with(|h| h.borrow().enabled)
}

pub fn on_change(owner: HWND) -> Option<dynamicbar_native_preview::feedback::CopyKind> {
    if !capture_enabled() {
        return None;
    }
    let value = unsafe { read_clipboard(owner) }?;
    let kind = match &value {
        Captured::Text(text) if text.trim().is_empty() => return None,
        Captured::Text(_) => dynamicbar_native_preview::feedback::CopyKind::Text,
        Captured::Image(_) => dynamicbar_native_preview::feedback::CopyKind::Image,
    };
    let accepted = HISTORY.with(|h| match value {
        Captured::Text(value) => h.borrow_mut().capture(&value),
        Captured::Image(value) => h.borrow_mut().capture_image(value),
    });
    VIEW.with(|view| {
        if let Some(hwnd) = *view.borrow() {
            let _ = unsafe {
                PostMessageW(
                    Some(hwnd),
                    WM_APP + 31,
                    WPARAM(usize::from(!accepted)),
                    LPARAM(0),
                )
            };
        }
    });
    // The copy succeeded even if the bounded history has no room to retain it.
    Some(kind)
}
enum Captured {
    Text(String),
    Image(Arc<Image>),
}
unsafe fn read_clipboard(owner: HWND) -> Option<Captured> {
    unsafe {
        if OpenClipboard(Some(owner)).is_err() {
            return None;
        }
        let result = (|| {
            for (index, name) in [
                w!("ExcludeClipboardContentFromMonitorProcessing"),
                w!("CanIncludeInClipboardHistory"),
                w!("CanUploadToCloudClipboard"),
            ]
            .into_iter()
            .enumerate()
            {
                let format = RegisterClipboardFormatW(name);
                if format == 0 {
                    return None;
                }
                if IsClipboardFormatAvailable(format).is_ok() {
                    if index == 0 {
                        return None;
                    }
                    let data = GetClipboardData(format).ok()?;
                    let memory = HGLOBAL(data.0);
                    if GlobalSize(memory) < 4 {
                        return None;
                    }
                    let ptr = GlobalLock(memory).cast::<u32>();
                    if ptr.is_null() {
                        return None;
                    }
                    let permitted = ptr.read_unaligned() != 0;
                    let _ = GlobalUnlock(memory);
                    if !permitted {
                        return None;
                    }
                }
            }
            for (format, kind) in [
                (RegisterClipboardFormatW(w!("PNG")), ImageFormat::Png),
                (17, ImageFormat::DibV5),
                (8, ImageFormat::Dib),
            ] {
                if format == 0 || IsClipboardFormatAvailable(format).is_err() {
                    continue;
                }
                let Some(bytes) = clipboard_bytes(format) else {
                    continue;
                };
                if let Ok(value) = image::decode(bytes, kind) {
                    return Some(Captured::Image(value));
                }
            }
            let data = GetClipboardData(13).ok()?;
            let memory = HGLOBAL(data.0);
            let bytes = GlobalSize(memory);
            if !(2..=(MAX_UNITS + 1) * 2).contains(&bytes) || !bytes.is_multiple_of(2) {
                return None;
            }
            let ptr = GlobalLock(memory).cast::<u16>();
            if ptr.is_null() {
                return None;
            }
            let units = std::slice::from_raw_parts(ptr, bytes / 2);
            let value = units
                .iter()
                .position(|u| *u == 0)
                .and_then(|len| String::from_utf16(&units[..len]).ok());
            let _ = GlobalUnlock(memory);
            value.map(Captured::Text)
        })();
        let _ = CloseClipboard();
        result
    }
}

unsafe fn clipboard_bytes(format: u32) -> Option<Vec<u8>> {
    unsafe {
        let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
        let size = GlobalSize(memory);
        if size == 0 || size > MAX_IMAGE_BYTES {
            return None;
        }
        let ptr = GlobalLock(memory).cast::<u8>();
        if ptr.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(ptr, size).to_vec();
        let _ = GlobalUnlock(memory);
        Some(bytes)
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> isize {
    if message == WM_DRAWITEM && l.0 != 0 {
        let item = unsafe { &*(l.0 as *const DRAWITEMSTRUCT) };
        let ptr = unsafe { GetWindowLongPtrW(hwnd, USER) as *const Context };
        if let Some(context) = unsafe { ptr.as_ref() } {
            if item.CtlID == DETAIL_TYPE as u32 || (item.CtlID == 960 && context.embedded) {
                crate::controls::paint_backdrop(item.hwndItem, item.hDC, &item.rcItem);
                let value = read(hwnd, item.CtlID as i32);
                crate::draw::paint_active_lyric_text(
                    item.hDC,
                    item.rcItem,
                    &value,
                    crate::controls::scale(17, context.dpi),
                    crate::draw::INK,
                );
                return 1;
            }
            if item.CtlID == LIST as u32 && context.embedded {
                crate::controls::paint_backdrop(item.hwndItem, item.hDC, &item.rcItem);
                let entry = context.ids.get(item.itemID as usize).and_then(|id| {
                    HISTORY.with(|h| h.borrow().entries.iter().find(|e| e.id == *id).cloned())
                });
                if let Some(entry) = entry {
                    let s = |v| crate::controls::scale(v, context.dpi.max(96));
                    let mut area = item.rcItem;
                    area.top += s(2);
                    area.bottom -= s(3);
                    area.right -= s(3);
                    crate::draw::paint_control_alpha(
                        item.hDC,
                        area,
                        crate::draw::ControlStyle {
                            kind: crate::draw::ControlKind::NotificationRow,
                            fill: Some(0xffffff),
                            ink: crate::draw::INK,
                            focused: item.itemState.0 & ODS_FOCUS.0 != 0,
                            playing: false,
                        },
                        if item.itemState.0 & ODS_SELECTED.0 != 0 {
                            24
                        } else {
                            7
                        },
                    );
                    let icon = RECT {
                        left: item.rcItem.left + s(9),
                        top: item.rcItem.top + s(16),
                        right: item.rcItem.left + s(41),
                        bottom: item.rcItem.top + s(48),
                    };
                    crate::draw::paint_control(
                        item.hDC,
                        icon,
                        crate::draw::ControlStyle {
                            kind: if entry.image.is_some() {
                                crate::draw::ControlKind::File
                            } else if dynamicbar_native_preview::shelf::is_web_link(&entry.text) {
                                crate::draw::ControlKind::Link
                            } else {
                                crate::draw::ControlKind::Text
                            },
                            fill: None,
                            ink: crate::draw::INK,
                            focused: false,
                            playing: false,
                        },
                    );
                    let rect = |top, bottom| RECT {
                        left: item.rcItem.left + s(56),
                        top: item.rcItem.top + s(top),
                        right: item.rcItem.right - s(10),
                        bottom: item.rcItem.top + s(bottom),
                    };
                    let mut label = rect(6, 22);
                    if entry.pinned {
                        label.right -= s(58);
                    }
                    crate::draw::paint_text(
                        item.hDC,
                        label,
                        entry_kind(&entry),
                        s(11),
                        crate::draw::MUTED,
                        false,
                    );
                    let first = if let Some(image) = &entry.image {
                        format!("{} × {} px", image.width, image.height)
                    } else {
                        entry.text.lines().next().unwrap_or("").to_owned()
                    };
                    crate::draw::paint_text(
                        item.hDC,
                        rect(23, 43),
                        &first,
                        s(14),
                        crate::draw::INK,
                        false,
                    );
                    if entry.image.is_none() {
                        crate::draw::paint_text(
                            item.hDC,
                            rect(43, 60),
                            entry.text.lines().nth(1).unwrap_or(""),
                            s(12),
                            crate::draw::MUTED,
                            false,
                        );
                    }
                    if entry.pinned {
                        let mut mark = rect(6, 22);
                        mark.left = mark.right - s(58);
                        crate::draw::paint_text(
                            item.hDC,
                            mark,
                            "Fijado",
                            s(11),
                            crate::draw::MUTED,
                            true,
                        );
                    }
                }
                return 1;
            }
        }
        if item.CtlID == PREVIEW as u32 {
            let ptr = unsafe { GetWindowLongPtrW(hwnd, USER) as *const Context };
            let entry = if ptr.is_null() {
                None
            } else {
                selected_entry(hwnd, unsafe { &*ptr })
            };
            let picture = entry.as_ref().and_then(|e| e.image.as_deref());
            image::paint(item, picture);
            if !ptr.is_null() && unsafe { (*ptr).embedded } {
                // Keep the image painter, but blend its outer margin into the bar.
                use windows::Win32::Graphics::Gdi::*;
                unsafe {
                    let dc = item.hDC;
                    let saved = SaveDC(dc);
                    let rect = item.rcItem;
                    if let Some(picture) = picture {
                        let scale = ((rect.right - rect.left - 16).max(1) as f64
                            / picture.width as f64)
                            .min(
                                (rect.bottom - rect.top - 16).max(1) as f64 / picture.height as f64,
                            );
                        let width = (picture.width as f64 * scale).round().max(1.0) as i32;
                        let height = (picture.height as f64 * scale).round().max(1.0) as i32;
                        let x = rect.left + (rect.right - rect.left - width) / 2;
                        let y = rect.top + (rect.bottom - rect.top - height) / 2;
                        ExcludeClipRect(dc, x, y, x + width, y + height);
                    }
                    crate::controls::paint_backdrop(item.hwndItem, dc, &rect);
                    let _ = RestoreDC(dc, saved);
                }
            }
            return 1;
        }
    }
    if let Some(result) = crate::dialog_theme::message(hwnd, message, w, l) {
        let ptr = unsafe { GetWindowLongPtrW(hwnd, USER) as *const Context };
        if !ptr.is_null() && unsafe { (*ptr).embedded } {
            use windows::Win32::Graphics::Gdi::*;
            unsafe {
                if message == WM_ERASEBKGND {
                    let mut rect = RECT::default();
                    let _ = GetClientRect(hwnd, &mut rect);
                    crate::controls::paint_backdrop(hwnd, HDC(w.0 as *mut _), &rect);
                    return 1;
                }
                if message == WM_CTLCOLORSTATIC {
                    return crate::controls::embedded_text_background(
                        HWND(l.0 as *mut _),
                        HDC(w.0 as *mut _),
                    )
                    .0;
                }
                if message == WM_CTLCOLORLISTBOX {
                    return GetStockObject(HOLLOW_BRUSH).0 as isize;
                }
                if message == WM_CTLCOLORDLG {
                    SetDCBrushColor(HDC(w.0 as *mut _), crate::controls::rgb(crate::draw::BACK));
                }
            }
        }
        return result;
    }
    unsafe {
        if message == WM_INITDIALOG {
            crate::dialog_theme::apply(hwnd, COPY);
            let _ = crate::dialog_theme::accessible_name(hwnd, LIST, "Copias de esta sesión");
            let _ = crate::dialog_theme::accessible_name(
                hwnd,
                CONTENT,
                "Contenido de la copia seleccionada",
            );
            let _ = crate::dialog_theme::search_shortcuts(hwnd, SEARCH);
            SetWindowLongPtrW(hwnd, USER, l.0);
            let embedded = (*(l.0 as *const Context)).embedded;
            for id in [BACK, DETAIL_TYPE, RESET_FILTERS] {
                let _ = ShowWindow(GetDlgItem(Some(hwnd), id).unwrap_or_default(), SW_HIDE);
            }
            if embedded && let Ok(list) = GetDlgItem(Some(hwnd), LIST) {
                let style = GetWindowLongPtrW(list, GWL_STYLE) as u32;
                SetWindowLongPtrW(list, GWL_STYLE, (style & !WS_BORDER.0) as isize);
                let _ = windows::Win32::UI::Shell::SetWindowSubclass(
                    list,
                    Some(crate::controls::reader_list_input),
                    0xdb97,
                    OPEN_DETAIL as usize,
                );
                SendMessageW(
                    list,
                    LB_SETITEMHEIGHT,
                    Some(WPARAM(0)),
                    Some(LPARAM(
                        crate::controls::scale(64, (*(l.0 as *const Context)).dpi) as isize,
                    )),
                );
            }
            if !embedded {
                VIEW.set(Some(hwnd));
            }
            if let Ok(search) = GetDlgItem(Some(hwnd), SEARCH) {
                SendMessageW(search, EM_SETLIMITTEXT, Some(WPARAM(200)), None);
                SendMessageW(
                    search,
                    EM_SETCUEBANNER,
                    Some(WPARAM(1)),
                    Some(LPARAM(w!("Buscar en tus copias…").0 as isize)),
                );
            }
            refresh(hwnd, &mut *(l.0 as *mut Context));
            if (*(l.0 as *const Context)).demo
                && let Ok(control) = GetDlgItem(Some(hwnd), TOGGLE)
            {
                let _ = windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(control, false);
            }
            return 1;
        }
        let ptr = GetWindowLongPtrW(hwnd, USER) as *mut Context;
        if ptr.is_null() {
            return 0;
        }
        let context = &mut *ptr;
        if context.embedded && matches!(message, WM_ENTERMENULOOP | WM_EXITMENULOOP) {
            let _ = PostMessageW(Some(context.owner), message, w, l);
        }
        if message == WM_NCDESTROY {
            clear_view(hwnd);
            SetWindowLongPtrW(hwnd, USER, 0);
            return 0;
        }
        if context.embedded
            && context.reading
            && message == WM_COMMAND
            && [BACK as usize, IDCANCEL.0 as usize].contains(&(w.0 & 0xffff))
        {
            context.reading = false;
            selection(hwnd, context);
            if let Ok(list) = GetDlgItem(Some(hwnd), LIST) {
                let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(list));
            }
            return 1;
        }
        if context.embedded && message == WM_COMMAND && w.0 & 0xffff == OPEN_DETAIL as usize {
            context.reading = selected(hwnd, context).is_some();
            selection(hwnd, context);
            if context.reading
                && let Ok(control) = GetDlgItem(
                    Some(hwnd),
                    if selected_entry(hwnd, context).is_some_and(|e| e.image.is_some()) {
                        COPY
                    } else {
                        CONTENT
                    },
                )
            {
                let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(control));
            }
            return 1;
        }
        if message == WM_CLOSE || message == WM_COMMAND && w.0 & 0xffff == IDCANCEL.0 as usize {
            clear_view(hwnd);
            if context.embedded {
                let _ = ShowWindow(hwnd, SW_HIDE);
                let _ = PostMessageW(
                    Some(context.owner),
                    EMBED_CLOSE_MESSAGE,
                    WPARAM(0),
                    LPARAM(0),
                );
            } else {
                let _ = EndDialog(hwnd, 0);
            }
            return 1;
        }
        if message == WM_APP + 31 {
            refresh(hwnd, context);
            if w.0 != 0 {
                text(
                    hwnd,
                    STATUS,
                    "Copia omitida: límite de 50 copias o 64 MiB. Desfija o retira una copia.",
                );
            }
            return 1;
        }
        if message != WM_COMMAND {
            return 0;
        }
        let id = (w.0 & 0xffff) as i32;
        let notification = (w.0 >> 16) & 0xffff;
        if id == SEARCH && notification == EN_CHANGE as usize {
            context.reading = false;
            refresh(hwnd, context);
            return 1;
        }
        if id == LIST && notification == LBN_SELCHANGE as usize {
            selection(hwnd, context);
            return 1;
        }
        if notification != BN_CLICKED as usize {
            return 0;
        }
        let id = if id == MORE {
            let Some(choice) = choose_more(hwnd, context) else {
                return 1;
            };
            choice
        } else {
            id
        };
        let (id, visible) = if id == CLEANUP {
            let Some(choice) = choose_cleanup(hwnd, context) else {
                return 1;
            };
            choice
        } else {
            (id, vec![])
        };
        let current = selected(hwnd, context);
        match id {
            RESET_FILTERS => {
                context.filter = Filter::All;
                context.reading = false;
                text(hwnd, SEARCH, "");
                refresh(hwnd, context);
                if IsWindowVisible(hwnd).as_bool()
                    && GetForegroundWindow() == GetAncestor(hwnd, GA_ROOT)
                    && let Ok(search) = GetDlgItem(Some(hwnd), SEARCH)
                {
                    let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(search));
                }
                return 1;
            }
            UNDO => {
                if let Some(id) = HISTORY.with(|h| h.borrow_mut().undo_remove()) {
                    context.filter = Filter::All;
                    if !read(hwnd, SEARCH).is_empty() {
                        text(hwnd, SEARCH, "");
                    }
                    refresh(hwnd, context);
                    if let Some(index) = context.ids.iter().position(|value| *value == id)
                        && let Ok(list) = GetDlgItem(Some(hwnd), LIST)
                    {
                        SendMessageW(list, LB_SETCURSEL, Some(WPARAM(index)), None);
                    }
                    selection(hwnd, context);
                    text(
                        hwnd,
                        STATUS,
                        "Copia restaurada · contenido y estado fijado conservados.",
                    );
                    return 1;
                }
            }
            FILTER => {
                if let Some(filter) = choose_filter(hwnd, context.filter) {
                    context.filter = filter;
                }
            }
            SAVE => {
                if let Some(entry) = selected_entry(hwnd, context) {
                    context.saved = if let Some(picture) = entry.image {
                        if context.demo {
                            text(hwnd, STATUS, "Demo: no se guardan archivos.");
                            return 1;
                        }
                        match image::pick_save(hwnd) {
                            Ok(Some(path)) => match Item::file(path.clone())
                                .and_then(|item| image::save_new(&path, &picture).map(|_| item))
                            {
                                Ok(item) => Some(item),
                                Err(error) => {
                                    text(hwnd, STATUS, &format!("No se guardó: {error}"));
                                    None
                                }
                            },
                            Ok(None) => None,
                            Err(error) => {
                                text(hwnd, STATUS, &error.to_string());
                                None
                            }
                        }
                    } else {
                        match Item::text(&entry.text) {
                            Ok(item) => Some(item),
                            Err(error) => {
                                text(hwnd, STATUS, &format!("No se guardó: {error}"));
                                None
                            }
                        }
                    };
                }
                if context.saved.is_some() {
                    if context.embedded {
                        let _ = PostMessageW(
                            Some(context.owner),
                            EMBED_SAVE_MESSAGE,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    } else {
                        clear_view(hwnd);
                        let _ = EndDialog(hwnd, 1);
                    }
                }
                return 1;
            }
            TOGGLE if !context.demo => {
                let enabled = HISTORY.with(|h| h.borrow().enabled);
                let result = if enabled {
                    RemoveClipboardFormatListener(context.owner)
                } else {
                    AddClipboardFormatListener(context.owner)
                };
                if result.is_err() {
                    text(
                        hwnd,
                        STATUS,
                        "No se pudo cambiar la captura. Inténtalo otra vez.",
                    );
                    return 1;
                }
                HISTORY.with(|h| h.borrow_mut().enabled = !enabled);
                let _ = PostMessageW(
                    Some(context.owner),
                    CAPTURE_CHANGED_MESSAGE,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
            COPY => {
                if context.demo {
                    text(hwnd, STATUS, "Demo: no se modifica el portapapeles.");
                    return 1;
                }
                if let Some(entry) = selected_entry(hwnd, context) {
                    let result = if let Some(picture) = entry.image {
                        image::copy(hwnd, &picture)
                    } else {
                        crate::shelf_ui::copy_text(hwnd, &entry.text)
                    };
                    text(
                        hwnd,
                        STATUS,
                        if result.is_ok() {
                            "Copiado. Pega en la aplicación que quieras."
                        } else {
                            "No se pudo copiar. Inténtalo otra vez."
                        },
                    );
                }
                return 1;
            }
            PIN => {
                if let Some(id) = current {
                    HISTORY.with(|h| h.borrow_mut().pin(id));
                }
            }
            REMOVE => {
                if let Some(id) = current {
                    HISTORY.with(|h| h.borrow_mut().remove(id));
                }
            }
            CLEAR => HISTORY.with(|h| h.borrow_mut().clear_recent()),
            VISIBLE if !visible.is_empty() => {
                let prompt:Vec<_>=format!("¿Retirar estas {} copias visibles sin fijar?\n\nConserva las fijadas, las ocultas por filtros y las capturas posteriores. Esta limpieza no se puede deshacer.",visible.len()).encode_utf16().chain(Some(0)).collect();
                if MessageBoxW(
                    Some(hwnd),
                    PCWSTR(prompt.as_ptr()),
                    w!("Limpiar coincidencias"),
                    MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
                ) == IDYES
                {
                    let count = HISTORY.with(|h| h.borrow_mut().clear_unpinned(&visible));
                    refresh(hwnd, context);
                    text(
                        hwnd,
                        STATUS,
                        &format!("Retiradas {count} copias sin fijar · las demás se conservan."),
                    );
                    return 1;
                }
            }
            ALL => {
                if MessageBoxW(
                    Some(hwnd),
                    w!(
                        "¿Borrar todas las copias, incluidos los fijados y la retirada recuperable? No se puede deshacer. No cambia el portapapeles de Windows ni la Guardados."
                    ),
                    w!("Vaciar Copias"),
                    MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
                ) == IDYES
                {
                    HISTORY.with(|h| h.borrow_mut().clear_all());
                }
            }
            _ => return 0,
        }
        refresh(hwnd, context);
        1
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
            RESET_FILTERS,
            "BUTTON",
            WS_TABSTOP.0,
            [12, 244, 100, 20],
            "Ver todo",
        ),
        (BACK, "BUTTON", WS_TABSTOP.0, [12, 10, 90, 20], "Volver"),
        (
            DETAIL_TYPE,
            "STATIC",
            windows::Win32::System::SystemServices::SS_OWNERDRAW.0,
            [12, 40, 350, 24],
            "",
        ),
        (
            960,
            "STATIC",
            windows::Win32::System::SystemServices::SS_OWNERDRAW.0,
            [12, 10, 360, 22],
            "Copias de esta sesión · texto, enlaces e imágenes",
        ),
        (968, "STATIC", 0, [12, 38, 34, 12], "Buscar"),
        (
            SEARCH,
            "EDIT",
            WS_TABSTOP.0 | WS_BORDER.0 | ES_AUTOHSCROLL as u32 | ES_MULTILINE as u32,
            [48, 34, 212, 20],
            "",
        ),
        (FILTER, "BUTTON", WS_TABSTOP.0, [268, 34, 100, 20], "Todo ▾"),
        (MORE, "BUTTON", WS_TABSTOP.0, [268, 34, 100, 20], "Más ▾"),
        (
            LIST,
            "LISTBOX",
            WS_TABSTOP.0
                | WS_BORDER.0
                | WS_VSCROLL.0
                | LBS_NOTIFY as u32
                | LBS_NOINTEGRALHEIGHT as u32
                | LBS_OWNERDRAWFIXED as u32
                | LBS_HASSTRINGS as u32,
            [12, 64, 170, 110],
            "",
        ),
        (
            CONTENT,
            "EDIT",
            WS_TABSTOP.0
                | WS_BORDER.0
                | WS_VSCROLL.0
                | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32,
            [194, 64, 174, 110],
            "",
        ),
        (
            PREVIEW,
            "STATIC",
            windows::Win32::System::SystemServices::SS_OWNERDRAW.0,
            [194, 64, 174, 92],
            "Vista previa de imagen",
        ),
        (DIMENSIONS, "STATIC", 0, [194, 158, 174, 16], ""),
        (COPY, "BUTTON", WS_TABSTOP.0, [12, 184, 52, 20], "Copiar"),
        (PIN, "BUTTON", WS_TABSTOP.0, [70, 184, 52, 20], "Fijar"),
        (
            REMOVE,
            "BUTTON",
            WS_TABSTOP.0,
            [128, 184, 54, 20],
            "Retirar",
        ),
        (
            TOGGLE,
            "BUTTON",
            WS_TABSTOP.0,
            [12, 216, 112, 20],
            "Activar captura",
        ),
        (
            SAVE,
            "BUTTON",
            WS_TABSTOP.0,
            [194, 184, 174, 20],
            "Guardar para después",
        ),
        (
            UNDO,
            "BUTTON",
            WS_TABSTOP.0,
            [132, 216, 112, 20],
            "Deshacer retirada",
        ),
        (
            CLEANUP,
            "BUTTON",
            WS_TABSTOP.0,
            [252, 216, 116, 20],
            "Limpiar ▾",
        ),
        (STATUS, "STATIC", 0, [12, 244, 270, 30], ""),
        (
            IDCANCEL.0,
            "BUTTON",
            WS_TABSTOP.0,
            [288, 248, 80, 20],
            "Cerrar",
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
    out.extend([items.len() as u16, 0, 0, 380, 286, 0, 0]);
    text(&mut out, "Nunvi · Copias");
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
    assert!(!capture_enabled());
    // Paused capture must return before attempting to open the real clipboard.
    assert_eq!(on_change(HWND::default()), None);
    check_embedded()?;
    let _keyboard = crate::dialog_theme::check_keyboard();
    let template = template();
    let mut context = Context {
        owner: HWND::default(),
        demo: true,
        embedded: false,
        dpi: 96,
        ids: vec![],
        saved: None,
        filter: Filter::All,
        reading: false,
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
        crate::dialog_theme::check_accessible_name(hwnd, LIST, "Copias de esta sesión")?;
        crate::dialog_theme::check_accessible_name(
            hwnd,
            CONTENT,
            "Contenido de la copia seleccionada",
        )?;
        assert!(read(hwnd, CONTENT).contains("demostración"));
        assert!(!read(hwnd, CONTENT).contains("Activa la captura"));
        context.demo = false;
        refresh(hwnd, &mut context);
        assert!(
            read(hwnd, CONTENT).contains("desactivada")
                && read(hwnd, CONTENT).contains("Ajustes → Uso")
        );
        HISTORY.with(|h| h.borrow_mut().enabled = true);
        refresh(hwnd, &mut context);
        assert!(
            read(hwnd, CONTENT).contains("Copia texto")
                && read(hwnd, CONTENT).contains("Guardados")
        );
        HISTORY.with(|h| h.borrow_mut().enabled = false);
        context.demo = true;
        assert_ne!(
            GetWindowLongPtrW(GetDlgItem(Some(hwnd), CONTENT)?, GWL_STYLE) as u32
                & ES_READONLY as u32,
            0
        );
        HISTORY.with(|h| {
            let mut h = h.borrow_mut();
            h.enabled = true;
            h.capture("Texto de prueba 🎵");
            h.enabled = false;
        });
        refresh(hwnd, &mut context);
        assert_eq!(context.ids.len(), 1);
        let content = GetDlgItem(Some(hwnd), CONTENT)?;
        SendMessageW(content, EM_SETSEL, Some(WPARAM(2)), Some(LPARAM(8)));
        refresh(hwnd, &mut context);
        let mut selection_start = 0u32;
        let mut selection_end = 0u32;
        SendMessageW(
            content,
            EM_GETSEL,
            Some(WPARAM(&mut selection_start as *mut u32 as usize)),
            Some(LPARAM(&mut selection_end as *mut u32 as isize)),
        );
        assert_eq!((selection_start, selection_end), (2, 8));
        text(hwnd, SEARCH, "no coincide");
        assert!(context.ids.is_empty());
        assert!(read(hwnd, CONTENT).contains("Esc limpia solo la búsqueda"));
        assert_eq!(HISTORY.with(|h| h.borrow().entries.len()), 1);
        let search = GetDlgItem(Some(hwnd), SEARCH)?;
        assert_ne!(
            SendMessageW(search, WM_GETDLGCODE, Some(WPARAM(0x1b)), None).0
                & DLGC_WANTMESSAGE as isize,
            0
        );
        SendMessageW(search, WM_KEYDOWN, Some(WPARAM(0x1b)), None);
        assert_eq!(read(hwnd, SEARCH), "");
        assert_eq!(context.ids.len(), 1);
        assert!(IsWindow(Some(hwnd)).as_bool());
        assert_eq!(
            SendMessageW(search, WM_GETDLGCODE, Some(WPARAM(0x1b)), None).0
                & DLGC_WANTMESSAGE as isize,
            0
        );
        text(hwnd, SEARCH, "no coincide");
        SendMessageW(search, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(0)));
        SendMessageW(search, WM_CHAR, Some(WPARAM(1)), None);
        let mut end = 0u32;
        SendMessageW(
            search,
            EM_GETSEL,
            None,
            Some(LPARAM(&mut end as *mut u32 as isize)),
        );
        assert_eq!(end as usize, "no coincide".len());
        assert_eq!(read(hwnd, SEARCH), "no coincide");
        text(hwnd, SEARCH, "");
        assert_eq!(context.ids.len(), 1);
        SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(PIN as usize)), None);
        assert!(HISTORY.with(|h| h.borrow().entries[0].pinned));
        SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(CLEAR as usize)), None);
        assert_eq!(context.ids.len(), 1);
        SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(REMOVE as usize)), None);
        assert!(context.ids.is_empty());
        assert!(
            windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(GetDlgItem(
                Some(hwnd),
                UNDO
            )?)
            .as_bool()
        );
        assert!(
            windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(GetDlgItem(
                Some(hwnd),
                CLEANUP
            )?)
            .as_bool()
        );
        context.filter = Filter::Images;
        text(hwnd, SEARCH, "oculta");
        SendMessageW(GetDlgItem(Some(hwnd), UNDO)?, BM_CLICK, None, None);
        assert_eq!(context.filter, Filter::All);
        assert_eq!(read(hwnd, SEARCH), "");
        assert_eq!(context.ids.len(), 1);
        assert!(read(hwnd, CONTENT).contains("Texto de prueba"));
        assert!(HISTORY.with(|h| h.borrow().entries[0].pinned));
        assert!(
            !windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(GetDlgItem(
                Some(hwnd),
                UNDO
            )?)
            .as_bool()
        );
        SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(REMOVE as usize)), None);
        assert!(context.ids.is_empty());
        HISTORY.with(|h| {
            let mut h = h.borrow_mut();
            h.enabled = true;
            h.capture("Uno\rDos\r\nTres\nCuatro");
            h.enabled = false;
        });
        refresh(hwnd, &mut context);
        assert_eq!(read(hwnd, CONTENT), "Uno\r\nDos\r\nTres\r\nCuatro");
        HISTORY.with(|h| {
            let mut h = h.borrow_mut();
            h.enabled = true;
            h.capture_image(synthetic_image());
            h.enabled = false;
        });
        // Select the image explicitly: refresh preserves a user's existing text selection.
        refresh(hwnd, &mut context);
        let image_id = HISTORY.with(|h| {
            h.borrow()
                .entries
                .iter()
                .find(|e| e.image.is_some())
                .unwrap()
                .id
        });
        let index = context.ids.iter().position(|id| *id == image_id).unwrap();
        SendMessageW(
            GetDlgItem(Some(hwnd), LIST)?,
            LB_SETCURSEL,
            Some(WPARAM(index)),
            None,
        );
        selection(hwnd, &context);
        assert!(read(hwnd, DIMENSIONS).contains("160 × 90 px"));
        assert_eq!(read(hwnd, SAVE), "Guardar imagen PNG…");
        assert_eq!(
            GetWindowLongPtrW(GetDlgItem(Some(hwnd), CONTENT)?, GWL_STYLE) as u32 & WS_VISIBLE.0,
            0
        );
        assert_ne!(
            GetWindowLongPtrW(GetDlgItem(Some(hwnd), PREVIEW)?, GWL_STYLE) as u32 & WS_VISIBLE.0,
            0
        );
        SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(COPY as usize)), None);
        assert!(read(hwnd, STATUS).contains("Demo:"));
        SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(SAVE as usize)), None);
        assert!(context.saved.is_none());

        context.filter = Filter::Images;
        refresh(hwnd, &mut context);
        assert_eq!(context.ids, vec![image_id]);
        assert_eq!(selected(hwnd, &context), Some(image_id));
        text(hwnd, SEARCH, "no coincide");
        assert!(context.ids.is_empty());
        assert!(read(hwnd, CONTENT).contains("Sin coincidencias"));
        assert!(
            !windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(GetDlgItem(
                Some(hwnd),
                SAVE
            )?)
            .as_bool()
        );
        assert_eq!(HISTORY.with(|h| h.borrow().entries.len()), 2);
        context.filter = Filter::All;
        refresh(hwnd, &mut context);
        assert_eq!(read(hwnd, SEARCH), "no coincide");
        text(hwnd, SEARCH, "");
        context.filter = Filter::Pinned;
        refresh(hwnd, &mut context);
        assert!(context.ids.is_empty());
        HISTORY.with(|h| h.borrow_mut().pin(image_id));
        refresh(hwnd, &mut context);
        assert_eq!(context.ids, vec![image_id]);
        context.filter = Filter::Text;
        refresh(hwnd, &mut context);
        assert_eq!(context.ids.len(), 1);
        assert!(read(hwnd, CONTENT).contains("Uno\r\nDos"));
        HISTORY.with(|h| {
            let mut h = h.borrow_mut();
            h.enabled = true;
            h.capture("https://example.test/uno");
            h.enabled = false;
        });
        context.filter = Filter::Links;
        refresh(hwnd, &mut context);
        assert_eq!(context.ids.len(), 1);
        assert_eq!(read(hwnd, CONTENT), "https://example.test/uno");
        assert_eq!(HISTORY.with(|h| h.borrow().entries.len()), 3);
        context.filter = Filter::All;

        HISTORY.with(|h| {
            let mut h = h.borrow_mut();
            h.enabled = true;
            h.capture(&format!("https://unicode.example/{}", "界".repeat(22000)));
            h.enabled = false;
        });
        text(hwnd, SEARCH, "unicode.example");
        assert_eq!(context.ids.len(), 1);
        SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(SAVE as usize)), None);
        assert!(context.saved.is_none());
        assert!(read(hwnd, STATUS).contains("No se guardó:"));
        text(hwnd, SEARCH, "");

        HISTORY.with(|h| {
            let mut h = h.borrow_mut();
            h.clear_all();
            h.enabled = true;
            for i in 0..50 {
                h.capture(&format!("Fijado {i}"));
                let id = h.entries[0].id;
                h.pin(id);
            }
            h.enabled = false;
        });
        refresh(hwnd, &mut context);
        assert!(read(hwnd, STATUS).contains("Historial lleno"));
        assert!(
            !windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(GetDlgItem(
                Some(hwnd),
                UNDO
            )?)
            .as_bool()
        );
        assert!(
            windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(GetDlgItem(
                Some(hwnd),
                CLEANUP
            )?)
            .as_bool()
        );
        let list = GetDlgItem(Some(hwnd), LIST)?;
        SendMessageW(list, LB_SETCURSEL, Some(WPARAM(10)), None);
        SendMessageW(list, LB_SETTOPINDEX, Some(WPARAM(8)), None);
        selection(hwnd, &context);
        let selected_id = selected(hwnd, &context);
        let first = crate::dialog_theme::first_visible(hwnd, LIST, &context.ids);
        SendMessageW(content, EM_SETSEL, Some(WPARAM(2)), Some(LPARAM(8)));
        HISTORY.with(|h| {
            let mut h = h.borrow_mut();
            let last = h.entries.last().unwrap().id;
            h.pin(last);
            h.enabled = true;
            assert!(h.capture("Nueva copia sintética"));
            let newest = h.entries[0].id;
            h.pin(newest);
            h.enabled = false;
        });
        SendMessageW(hwnd, WM_APP + 31, None, None);
        assert_eq!(selected(hwnd, &context), selected_id);
        assert_eq!(
            crate::dialog_theme::first_visible(hwnd, LIST, &context.ids),
            first
        );
        SendMessageW(
            content,
            EM_GETSEL,
            Some(WPARAM(&mut selection_start as *mut u32 as usize)),
            Some(LPARAM(&mut selection_end as *mut u32 as isize)),
        );
        assert_eq!((selection_start, selection_end), (2, 8));
        let _ = DestroyWindow(hwnd);
        VIEW.set(None);
        HISTORY.set(History::default());
    }
    Ok(())
}

fn check_embedded() -> Result<()> {
    let previous = HISTORY.replace(History::default());
    let previous_view = VIEW.replace(None);
    HISTORY.with(|h| {
        let mut h = h.borrow_mut();
        h.enabled = true;
        h.capture("Copia incrustada sintética");
        h.enabled = false;
    });
    let result = (|| unsafe {
        let owner = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!(""),
            WS_POPUP,
            0,
            0,
            584,
            352,
            None,
            None,
            None,
            None,
        )?;
        let result = (|| -> Result<()> {
            let mut view = embedded(owner, true)?;
            crate::dialog_theme::check_embedded_backdrop(owner, view.hwnd(), CONTENT)?;
            for id in [SEARCH, CONTENT, STATUS] {
                crate::controls::check_native_buffer(
                    view.hwnd(),
                    GetDlgItem(Some(view.hwnd()), id)?,
                )?;
            }
            let hwnd = view.hwnd();
            for id in [PIN, REMOVE, UNDO] {
                assert_eq!(
                    GetWindowLongPtrW(GetDlgItem(Some(hwnd), id)?, GWL_STYLE) as u32 & WS_VISIBLE.0,
                    0,
                    "Secondary clipboard actions belong in More"
                );
            }
            let visible = |id| {
                GetWindowLongPtrW(GetDlgItem(Some(hwnd), id).unwrap(), GWL_STYLE) as u32
                    & WS_VISIBLE.0
                    != 0
            };
            let history_before = HISTORY.with(|h| (h.borrow().entries.len(), h.borrow().enabled));
            view.context.filter = Filter::Pinned;
            text(hwnd, SEARCH, "sin coincidencia de prueba");
            refresh(hwnd, &mut view.context);
            assert!(visible(RESET_FILTERS));
            assert_eq!(
                GetWindowLongPtrW(GetDlgItem(Some(hwnd), CONTENT)?, GWL_STYLE) as u32
                    & WS_TABSTOP.0,
                0,
                "Empty-state help should not interrupt keyboard navigation"
            );
            let search = GetDlgItem(Some(hwnd), SEARCH)?;
            SendMessageW(search, EM_SETSEL, Some(WPARAM(2)), Some(LPARAM(5)));
            text(hwnd, SEARCH, &read(hwnd, SEARCH));
            let selection =
                SendMessageW(search, windows::Win32::UI::Controls::EM_GETSEL, None, None).0;
            assert_eq!(selection & 0xffff, 2);
            assert_eq!(
                (selection >> 16) & 0xffff,
                5,
                "An unchanged query must preserve the text selection"
            );
            assert_eq!(read(hwnd, MORE), "Fijados ▾");
            SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(RESET_FILTERS as usize)), None);
            assert_eq!(view.context.filter, Filter::All);
            assert_eq!(read(hwnd, SEARCH), "");
            assert!(!visible(RESET_FILTERS));
            assert_eq!(
                HISTORY.with(|h| (h.borrow().entries.len(), h.borrow().enabled)),
                history_before,
                "Ver todo must only reset view filters"
            );
            let list = GetDlgItem(Some(hwnd), LIST)?;
            assert!(
                !visible(CONTENT) && !visible(COPY),
                "The clipboard inbox must not show a side reader"
            );
            SendMessageW(list, WM_KEYDOWN, Some(WPARAM(0x0d)), None);
            assert!(
                view.context.reading
                    && visible(CONTENT)
                    && visible(BACK)
                    && visible(COPY)
                    && visible(STATUS)
            );
            let key = selected(hwnd, &view.context);
            HISTORY.with(|h| {
                let mut h = h.borrow_mut();
                h.enabled = true;
                h.capture("Una copia nueva durante la lectura");
                h.enabled = false;
            });
            refresh(hwnd, &mut view.context);
            assert!(view.context.reading);
            assert_eq!(selected(hwnd, &view.context), key);
            let newcomer = HISTORY.with(|h| h.borrow().entries[0].id);
            HISTORY.with(|h| h.borrow_mut().remove(newcomer));
            refresh(hwnd, &mut view.context);
            SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(BACK as usize)), None);
            assert!(!view.context.reading && visible(LIST));
            SendMessageW(list, WM_LBUTTONUP, None, Some(LPARAM(20 | (20 << 16))));
            assert!(view.context.reading);
            SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(IDCANCEL.0 as usize)), None);
            assert!(
                !view.context.reading && visible(LIST),
                "Escape must return to the list"
            );
            assert_eq!(GetParent(hwnd)?, owner);
            assert!(VIEW.with(|v| v.borrow().is_none()));
            for width in [584, 672, 760] {
                for dpi in [96, 144, 192] {
                    view.layout(
                        crate::controls::scale(width, dpi),
                        crate::controls::scale(352, dpi),
                        dpi,
                    )?;
                    let mut bounds = RECT::default();
                    GetClientRect(hwnd, &mut bounds)?;
                    assert_eq!(bounds.right, crate::controls::scale(width - 64, dpi));
                    assert_eq!(bounds.bottom, crate::controls::scale(268, dpi));
                    let mut outer = RECT::default();
                    GetWindowRect(hwnd, &mut outer)?;
                    for reading in [false, true] {
                        view.context.reading = reading;
                        arrange(hwnd, &view.context)?;
                        let mut child = GetWindow(hwnd, GW_CHILD).ok();
                        while let Some(control) = child {
                            if GetWindowLongPtrW(control, GWL_STYLE) as u32 & WS_VISIBLE.0 != 0 {
                                let mut rect = RECT::default();
                                GetWindowRect(control, &mut rect)?;
                                assert!(
                                    rect.left >= outer.left
                                        && rect.top >= outer.top
                                        && rect.right <= outer.right
                                        && rect.bottom <= outer.bottom
                                );
                            }
                            child = GetWindow(control, GW_HWNDNEXT).ok();
                        }
                    }
                    view.context.reading = false;
                    arrange(hwnd, &view.context)?;
                }
            }
            crate::dialog_theme::check_accessible_name(hwnd, LIST, "Copias de esta sesión")?;
            view.show(true);
            assert_eq!(VIEW.with(|v| *v.borrow()), Some(hwnd));
            text(hwnd, SEARCH, "sintética");
            view.focus_search();
            let mut start = 0u32;
            let mut end = 0u32;
            SendMessageW(
                GetDlgItem(Some(hwnd), SEARCH)?,
                EM_GETSEL,
                Some(WPARAM(&mut start as *mut u32 as usize)),
                Some(LPARAM(&mut end as *mut u32 as isize)),
            );
            assert_eq!((start, end), (0, "sintética".encode_utf16().count() as u32));
            assert!(view.clear_search());
            assert_eq!(read(hwnd, SEARCH), "");
            assert!(!view.clear_search());
            view.show(false);
            assert!(VIEW.with(|v| v.borrow().is_none()));
            assert_eq!(HISTORY.with(|h| h.borrow().entries.len()), 1);
            view.show(true);
            SendMessageW(GetDlgItem(Some(hwnd), SAVE)?, BM_CLICK, None, None);
            let mut message = MSG::default();
            assert!(
                PeekMessageW(
                    &mut message,
                    Some(owner),
                    EMBED_SAVE_MESSAGE,
                    EMBED_SAVE_MESSAGE,
                    PM_REMOVE
                )
                .as_bool()
            );
            assert_eq!(
                view.take_saved().unwrap().value,
                "Copia incrustada sintética"
            );
            assert!(view.take_saved().is_none());
            SendMessageW(hwnd, WM_CLOSE, None, None);
            assert!(IsWindow(Some(hwnd)).as_bool());
            assert!(
                PeekMessageW(
                    &mut message,
                    Some(owner),
                    EMBED_CLOSE_MESSAGE,
                    EMBED_CLOSE_MESSAGE,
                    PM_REMOVE
                )
                .as_bool()
            );
            assert!(!HISTORY.with(|h| h.borrow().enabled));
            drop(view);
            assert!(!IsWindow(Some(hwnd)).as_bool());
            Ok(())
        })();
        DestroyWindow(owner)?;
        result
    })();
    VIEW.set(previous_view);
    HISTORY.set(previous);
    result
}

pub(crate) fn preview_history(mode: usize) {
    HISTORY.set(History::default());
    if mode == 0 {
        return;
    }
    HISTORY.with(|h| {
        let mut h = h.borrow_mut();
        h.enabled = true;
        h.capture("https://example.test/referencia");
        h.capture("Revisar el diseño mañana\nUna idea que puedes conservar en Guardados.");
        if mode == 2 {
            h.capture_image(synthetic_image());
        }
        h.enabled = false;
    });
}

pub fn render(path: &std::path::Path, count: usize, undo: bool) -> Result<()> {
    let previous = HISTORY.replace(History::default());
    HISTORY.with(|h| {
        let mut h = h.borrow_mut();
        h.enabled = true;
        if count > 0 {
            h.capture("Revisar el diseño de Nunvi");
            let id = h.entries[0].id;
            h.pin(id);
            h.capture("https://example.com/referencia");
            h.capture("Una nota con varias líneas\npara recuperar después.");
            let picture = synthetic_image();
            h.capture_image(picture);
            let id = h.entries[0].id;
            h.pin(id);
        }
        if count == 50 {
            for i in 4..50 {
                h.capture(&format!("Referencia fijada {i}"));
            }
            for entry in &mut h.entries {
                entry.pinned = true;
            }
        }
        if undo
            && let Some(id) = h
                .entries
                .iter()
                .find(|entry| entry.image.is_some())
                .map(|entry| entry.id)
        {
            h.remove(id);
        }
        h.enabled = false;
    });
    let mut context = Context {
        owner: HWND::default(),
        demo: true,
        embedded: false,
        dpi: 96,
        ids: vec![],
        saved: None,
        filter: Filter::All,
        reading: false,
    };
    let template = template();
    let result = (|| {
        let hwnd = unsafe {
            CreateDialogIndirectParamW(
                Some(HINSTANCE(GetModuleHandleW(None)?.0)),
                template.as_ptr().cast(),
                None,
                Some(procedure),
                LPARAM(&mut context as *mut Context as isize),
            )?
        };
        if count > 0
            && let Some(image_id) = HISTORY.with(|h| {
                h.borrow()
                    .entries
                    .iter()
                    .find(|e| e.image.is_some())
                    .map(|e| e.id)
            })
            && let Some(index) = context.ids.iter().position(|id| *id == image_id)
        {
            unsafe {
                SendMessageW(
                    GetDlgItem(Some(hwnd), LIST)?,
                    LB_SETCURSEL,
                    Some(WPARAM(index)),
                    None,
                );
            }
            selection(hwnd, &context);
        }
        let result = crate::dialog_theme::export(hwnd, path);
        let _ = unsafe { DestroyWindow(hwnd) };
        VIEW.set(None);
        result
    })();
    HISTORY.set(previous);
    result
}

fn synthetic_image() -> Arc<Image> {
    let mut pixels = Vec::with_capacity(160 * 90 * 4);
    for y in 0..90 {
        for x in 0..160 {
            pixels.extend([220, (60 + y * 2) as u8, (50 + x) as u8, 255]);
        }
    }
    Arc::new(Image::new(160, 90, pixels, ImageFormat::Dib, vec![]).unwrap())
}
