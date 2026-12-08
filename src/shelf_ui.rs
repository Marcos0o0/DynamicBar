use crate::controls::scale;
use dynamicbar_native_preview::shelf::{Item, Kind, Section, Shelf, View, visible_items_with_kind};
use std::{cell::RefCell, io, path::PathBuf};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::DataExchange::*,
        UI::{
            Controls::{Dialogs::*, *},
            Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus},
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, PWSTR, Result, w},
};

pub const SECTION: u32 = 110;
pub const SAVE: u32 = 111;
pub const FILE: u32 = 112;
pub const USE: u32 = 113;
pub const REMOVE: u32 = 114;
pub const LIST: u32 = 115;
pub const INPUT: u32 = 116;
pub const REMIND: u32 = 119;
pub const SEARCH: u32 = 121;
pub const SEARCH_INPUT: u32 = 122;
pub const MORE: u32 = 124;
pub const EDIT: u32 = 125;
pub const UNDO_REMOVE: u32 = 126;
pub const COPY: u32 = 127;
pub const CANCEL_EDIT: u32 = 128;
pub const OPEN_FOLDER: u32 = 129;
pub const SECTION_SHELF: u32 = 130;
pub const TYPE_FILTER: u32 = 133;
pub const REOPEN: u32 = 134;
pub const DRAFT_SAVE: u32 = 135;
pub const DRAFT_RESTORE: u32 = 136;
pub const DRAFT_CLEAR: u32 = 137;
pub const DETAIL: u32 = 138;
pub const COPY_FILE: u32 = 139;
pub const RELINK: u32 = 140;
pub const COMPOSE: u32 = 147;

struct Row {
    id: u64,
    kind: Kind,
    title: String,
    subtitle: String,
    attention: bool,
}
impl Row {
    fn new(item: &Item, now: u64) -> Self {
        let title = item
            .path()
            .and_then(|path| {
                path.file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| item.value.clone());
        let title = title
            .chars()
            .take(160)
            .map(|ch| if ch.is_whitespace() { ' ' } else { ch })
            .collect();
        let kind = match item.kind {
            Kind::Text => "Texto",
            Kind::Link => "Enlace",
            Kind::File => "Archivo",
        };
        let missing = !item.available();
        let mut subtitle = if missing {
            "Archivo · original no disponible".to_owned()
        } else {
            kind.to_owned()
        };
        if let Some(due) = item.reminder {
            subtitle.push_str(&format!(
                " · {}{}",
                if due <= now { "Venció " } else { "" },
                dynamicbar_native_preview::calendar::describe_due(due)
            ));
        }
        Self {
            id: item.id,
            kind: item.kind,
            title,
            subtitle,
            attention: missing || item.reminder.is_some_and(|due| due <= now),
        }
    }
}

pub fn draw_row(item: &DRAWITEMSTRUCT) -> LRESULT {
    unsafe {
        let dc = item.hDC;
        let saved = SaveDC(dc);
        let dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(item.hwndItem).max(96);
        let p = |v| scale(v, dpi);
        let rgb =
            |value: u32| COLORREF(((value & 255) << 16) | (value & 0xff00) | ((value >> 16) & 255));
        let rect = item.rcItem;
        let _ = SelectObject(dc, GetStockObject(DC_BRUSH));
        let _ = SelectObject(dc, GetStockObject(NULL_PEN));
        crate::controls::paint_backdrop(item.hwndItem, dc, &rect);
        if item.itemData == 0 || item.itemID == u32::MAX {
            let _ = RestoreDC(dc, saved);
            return LRESULT(1);
        }
        let row = &*(item.itemData as *const Row);
        let selected = item.itemState.0 & ODS_SELECTED.0 != 0;
        if selected {
            let area = RECT {
                left: rect.left + p(2),
                top: rect.top + p(3),
                right: rect.right - p(2),
                bottom: rect.bottom - p(3),
            };
            if !crate::draw::paint_control(
                dc,
                area,
                crate::draw::ControlStyle {
                    kind: crate::draw::ControlKind::Surface,
                    fill: Some(0x36373f),
                    ink: crate::draw::INK,
                    focused: false,
                    playing: false,
                },
            ) {
                SetDCBrushColor(dc, rgb(0x36373f));
                let _ = RoundRect(
                    dc,
                    rect.left + p(2),
                    rect.top + p(3),
                    rect.right - p(2),
                    rect.bottom - p(3),
                    p(20),
                    p(20),
                );
            }
        }

        let icon_fill = if selected { 0x2c2d35 } else { 0x25262d };
        let icon_area = RECT {
            left: rect.left + p(7),
            top: rect.top + p(12),
            right: rect.left + p(37),
            bottom: rect.top + p(42),
        };
        if !crate::draw::paint_control(
            dc,
            icon_area,
            crate::draw::ControlStyle {
                kind: crate::draw::ControlKind::Surface,
                fill: Some(icon_fill),
                ink: crate::draw::MUTED,
                focused: false,
                playing: false,
            },
        ) {
            SetDCBrushColor(dc, rgb(icon_fill));
            let _ = RoundRect(
                dc,
                rect.left + p(7),
                rect.top + p(12),
                rect.left + p(37),
                rect.top + p(42),
                p(12),
                p(12),
            );
        }
        let _ = SetBkMode(dc, TRANSPARENT);
        let body = SendMessageW(item.hwndItem, WM_GETFONT, None, None);
        if body.0 != 0 {
            let _ = SelectObject(dc, HGDIOBJ(body.0 as *mut _));
        }
        let _ = SetTextColor(dc, rgb(crate::draw::INK));
        let mut title: Vec<_> = row.title.encode_utf16().collect();
        let mut edges = RECT {
            left: rect.left + p(49),
            top: rect.top + p(7),
            right: rect.right - p(10),
            bottom: rect.top + p(28),
        };
        if !crate::draw::paint_text(dc, edges, &row.title, p(14), crate::draw::INK, false) {
            DrawTextW(
                dc,
                &mut title,
                &mut edges,
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        }
        let caption = GetWindowLongPtrW(item.hwndItem, GWLP_USERDATA);
        if caption != 0 {
            let _ = SelectObject(dc, HGDIOBJ(caption as *mut _));
        }
        let _ = SetTextColor(
            dc,
            rgb(if row.attention {
                0xd7ad7c
            } else {
                crate::draw::MUTED
            }),
        );
        let mut subtitle: Vec<_> = row.subtitle.encode_utf16().collect();
        edges.top = rect.top + p(31);
        edges.bottom = rect.top + p(47);
        if !crate::draw::paint_text(
            dc,
            edges,
            &row.subtitle,
            p(12),
            if row.attention {
                0xd7ad7c
            } else {
                crate::draw::MUTED
            },
            false,
        ) {
            DrawTextW(
                dc,
                &mut subtitle,
                &mut edges,
                DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        }
        let _ = SelectObject(dc, GetStockObject(DC_PEN));
        let _ = SelectObject(dc, GetStockObject(NULL_BRUSH));
        let _ = SetDCPenColor(dc, rgb(crate::draw::MUTED));
        let x = rect.left + p(15);
        let y = rect.top + p(20);
        let kind = match row.kind {
            Kind::File => crate::draw::ControlKind::File,
            Kind::Link => crate::draw::ControlKind::Link,
            Kind::Text => crate::draw::ControlKind::Text,
        };
        if !crate::draw::paint_control(
            dc,
            RECT {
                left: rect.left + p(7),
                top: rect.top + p(12),
                right: rect.left + p(37),
                bottom: rect.top + p(42),
            },
            crate::draw::ControlStyle {
                kind,
                fill: None,
                ink: crate::draw::MUTED,
                focused: false,
                playing: false,
            },
        ) {
            match row.kind {
                Kind::File => {
                    let _ = Rectangle(dc, x, y - p(2), x + p(13), y + p(14));
                    let _ = MoveToEx(dc, x + p(8), y - p(2), None);
                    let _ = LineTo(dc, x + p(8), y + p(3));
                    let _ = LineTo(dc, x + p(13), y + p(3));
                }
                Kind::Link => {
                    let _ = MoveToEx(dc, x, y + p(12), None);
                    let _ = LineTo(dc, x + p(12), y);
                    let _ = MoveToEx(dc, x + p(4), y, None);
                    let _ = LineTo(dc, x + p(12), y);
                    let _ = LineTo(dc, x + p(12), y + p(8));
                }
                Kind::Text => {
                    for (offset, length) in [(0, 13), (5, 10), (10, 12)] {
                        let _ = MoveToEx(dc, x, y + p(offset), None);
                        let _ = LineTo(dc, x + p(length), y + p(offset));
                    }
                }
            }
        }
        if item.itemState.0 & ODS_FOCUS.0 != 0 {
            let _ = SetDCPenColor(dc, rgb(crate::draw::INK));
            let _ = RoundRect(
                dc,
                rect.left + p(2),
                rect.top + p(1),
                rect.right - p(2),
                rect.bottom - p(1),
                p(16),
                p(16),
            );
        }
        let _ = RestoreDC(dc, saved);
    }
    LRESULT(1)
}

pub struct ShelfUi {
    pub kind: Option<Kind>,
    filter_button: HWND,
    pub section_button: HWND,
    shelf_button: HWND,
    pub list: HWND,
    pub input: HWND,
    pub reminder_button: HWND,
    pub view: View,
    pub searching: bool,
    pub composing: bool,
    laid_out_composing: bool,
    compose_button: HWND,
    editing: Option<(u64, String)>,
    search_button: HWND,
    search_label: HWND,
    pub search_input: HWND,
    rows: RefCell<Vec<Row>>,
    caption_font: HFONT,
    input_label: HWND,
    status: HWND,
    buttons: [HWND; 4],
    font: HFONT,
    dpi: u32,
    pub store: Option<Shelf>,
    pub section: Section,
    pub error: Option<String>,
}

impl ShelfUi {
    pub fn new(parent: HWND, instance: HINSTANCE, result: io::Result<Shelf>) -> Result<Self> {
        let create = |class, text, style, id| unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class,
                text,
                WS_CHILD | style,
                0,
                0,
                20,
                20,
                Some(parent),
                Some(HMENU(id as usize as *mut _)),
                Some(instance),
                None,
            )
        };
        let button = |text, id| -> Result<HWND> {
            let handle = create(
                w!("BUTTON"),
                text,
                WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32),
                id,
            )?;
            crate::controls::style_button(handle)?;
            Ok(handle)
        };
        let (store, error) = match result {
            Ok(s) => (Some(s), None),
            Err(e) => (None, Some(format!("Guardados bloqueado: {e}"))),
        };
        let section = store
            .as_ref()
            .map_or(Section::Music, Shelf::selected_section);
        let ui = Self {
            kind: None,
            filter_button: button(w!("Todos ▾"), TYPE_FILTER)?,
            section_button: button(w!("Música"), SECTION)?,
            shelf_button: button(w!("Guardados"), SECTION_SHELF)?,
            reminder_button: button(w!("Recordar ▾"), REMIND)?,
            view: View::All,
            searching: false,
            composing: false,
            laid_out_composing: false,
            compose_button: button(w!("Añadir…"), COMPOSE)?,
            editing: None,
            search_button: button(w!("Buscar"), SEARCH)?,
            search_label: create(w!("STATIC"), w!("Buscar"), WINDOW_STYLE::default(), 123)?,
            search_input: create(
                w!("EDIT"),
                w!(""),
                WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                SEARCH_INPUT,
            )?,
            rows: RefCell::new(Vec::new()),
            caption_font: HFONT::default(),
            list: create(
                w!("LISTBOX"),
                w!("Contenido guardado"),
                WS_TABSTOP
                    | WS_VSCROLL
                    | WINDOW_STYLE(
                        LBS_NOTIFY as u32
                            | LBS_NOINTEGRALHEIGHT as u32
                            | LBS_OWNERDRAWFIXED as u32
                            | LBS_HASSTRINGS as u32,
                    ),
                LIST,
            )?,
            input_label: create(
                w!("STATIC"),
                w!("Texto o enlace"),
                WINDOW_STYLE::default(),
                118,
            )?,
            input: create(
                w!("EDIT"),
                w!(""),
                WS_TABSTOP
                    | WINDOW_STYLE(
                        ES_MULTILINE as u32 | ES_AUTOVSCROLL as u32 | ES_WANTRETURN as u32,
                    ),
                INPUT,
            )?,
            status: create(w!("STATIC"), w!(""), WINDOW_STYLE::default(), 117)?,
            buttons: [
                button(w!("Añadir"), SAVE)?,
                button(w!("Archivo…"), FILE)?,
                button(w!("Usar"), USE)?,
                button(w!("Más ▾"), MORE)?,
            ],
            font: HFONT::default(),
            dpi: 0,
            store,
            section,
            error,
        };
        unsafe {
            let _ = SendMessageW(ui.search_input, EM_SETLIMITTEXT, Some(WPARAM(256)), None);
            let _ = SendMessageW(
                ui.search_input,
                EM_SETCUEBANNER,
                Some(WPARAM(0)),
                Some(LPARAM(w!("Texto, enlace o archivo…").0 as isize)),
            );
            let _ = SendMessageW(ui.input, EM_SETLIMITTEXT, Some(WPARAM(32768)), None);
            let _ = SendMessageW(
                ui.input,
                EM_SETCUEBANNER,
                Some(WPARAM(0)),
                Some(LPARAM(w!("").0 as isize)),
            );
        }
        crate::controls::style_input(ui.input)?;
        crate::controls::style_input(ui.search_input)?;
        crate::controls::add_tooltips(
            parent,
            &[
                (ui.search_button, w!("Buscar en Guardados · Ctrl+F")),
                (
                    ui.buttons[3],
                    w!("Acciones del elemento · Shift+F10 desde la lista"),
                ),
                (
                    ui.filter_button,
                    w!("Mostrar todo, textos, enlaces o archivos"),
                ),
                (ui.section_button, w!("Música · Ctrl+1")),
                (ui.shelf_button, w!("Guardados · Ctrl+2")),
            ],
        );
        for label in [ui.status, ui.input_label, ui.search_label] {
            crate::controls::style_label(label)?;
        }
        // Tab follows the two visible groups: selected item, then capture.
        let order = [
            ui.section_button,
            ui.shelf_button,
            ui.reminder_button,
            ui.search_button,
            ui.search_input,
            ui.filter_button,
            ui.compose_button,
            ui.list,
            ui.buttons[2],
            ui.buttons[3],
            ui.input,
            ui.buttons[0],
            ui.buttons[1],
        ];
        for pair in order.windows(2) {
            unsafe {
                SetWindowPos(
                    pair[1],
                    Some(pair[0]),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                )?;
            }
        }
        for (id, name) in [
            (LIST as i32, "Contenido guardado en Guardados"),
            (INPUT as i32, "Texto o enlace para guardar"),
            (SEARCH_INPUT as i32, "Buscar en Guardados"),
        ] {
            let _ = crate::dialog_theme::accessible_name(parent, id, name);
        }
        ui.refresh(None);
        Ok(ui)
    }
    pub(crate) fn handles(&self) -> [HWND; 16] {
        [
            self.compose_button,
            self.filter_button,
            self.section_button,
            self.shelf_button,
            self.reminder_button,
            self.search_button,
            self.search_label,
            self.search_input,
            self.list,
            self.status,
            self.input_label,
            self.input,
            self.buttons[0],
            self.buttons[1],
            self.buttons[2],
            self.buttons[3],
        ]
    }
    pub fn is_button(&self, hwnd: HWND) -> bool {
        hwnd == self.filter_button
            || hwnd == self.section_button
            || hwnd == self.shelf_button
            || hwnd == self.reminder_button
            || hwnd == self.search_button
            || self.buttons.contains(&hwnd)
    }
    pub fn needs_layout(&self) -> bool {
        self.laid_out_composing != (self.composing || self.is_editing())
    }
    pub fn layout(&mut self, width: i32, dpi: u32) {
        self.laid_out_composing = self.composing || self.is_editing();
        let p = |v| scale(v, dpi);
        if self.dpi != dpi {
            self.dpi = dpi;
            let font = unsafe {
                CreateFontW(
                    -p(14),
                    0,
                    0,
                    0,
                    FW_NORMAL.0 as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    ANTIALIASED_QUALITY,
                    0,
                    w!("Segoe UI"),
                )
            };
            if !font.is_invalid() {
                for hwnd in self.handles() {
                    unsafe {
                        SendMessageW(
                            hwnd,
                            WM_SETFONT,
                            Some(WPARAM(font.0 as usize)),
                            Some(LPARAM(1)),
                        )
                    };
                }
                if !self.font.is_invalid() {
                    let _ = unsafe { DeleteObject(self.font.into()) };
                }
                self.font = font;
                let caption = unsafe {
                    CreateFontW(
                        -p(12),
                        0,
                        0,
                        0,
                        FW_NORMAL.0 as i32,
                        0,
                        0,
                        0,
                        DEFAULT_CHARSET,
                        OUT_DEFAULT_PRECIS,
                        CLIP_DEFAULT_PRECIS,
                        ANTIALIASED_QUALITY,
                        0,
                        w!("Segoe UI"),
                    )
                };
                if !caption.is_invalid() {
                    unsafe {
                        for control in [self.status, self.input_label, self.search_label] {
                            SendMessageW(
                                control,
                                WM_SETFONT,
                                Some(WPARAM(caption.0 as usize)),
                                Some(LPARAM(1)),
                            );
                        }
                        SetWindowLongPtrW(self.list, GWLP_USERDATA, caption.0 as isize);
                        if !self.caption_font.is_invalid() {
                            let _ = DeleteObject(self.caption_font.into());
                        }
                    }
                    self.caption_font = caption;
                }
            }
        }
        let place = |h, x, y, w, height| unsafe {
            let _ = SetWindowPos(
                h,
                None,
                p(x),
                p(y),
                w,
                p(height),
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
        };
        for (handle, view) in [
            (self.section_button, crate::panel::View::Music),
            (self.shelf_button, crate::panel::View::Shelf),
        ] {
            let (x, y, w, h) = view.navigation_bounds();
            place(handle, x, y, p(w), h);
        }
        let composing = self.composing || self.is_editing();
        for (handle, x, y, w, h) in [
            (self.search_button, width - p(92), 14, p(24), 28),
            (self.compose_button, width - p(164), 76, p(124), 30),
            (self.search_label, p(40), 80, p(48), 24),
            (self.search_input, p(94), 80, width - p(134), 24),
            (self.list, p(36), 114, width - p(72), 172),
            (
                self.status,
                p(40),
                if composing { 266 } else { 290 },
                width - p(80),
                20,
            ),
            (self.input_label, p(40), 100, width - p(80), 20),
            (self.input, p(52), 136, width - p(104), 110),
            (self.buttons[0], width - p(144), 304, p(104), 32),
            (self.buttons[1], p(40), 304, p(112), 32),
            (self.buttons[2], p(40), 310, p(112), 28),
            (self.buttons[3], width - p(104), 310, p(68), 28),
        ] {
            unsafe {
                let _ = SetWindowPos(
                    handle,
                    None,
                    x,
                    p(y),
                    w.max(1),
                    p(h),
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
        }
        unsafe {
            SendMessageW(
                self.list,
                LB_SETITEMHEIGHT,
                Some(WPARAM(0)),
                Some(LPARAM(p(54) as isize)),
            );
        }
        self.update_list_region();
        unsafe {
            let mut bounds = RECT::default();
            let _ = GetClientRect(self.input, &mut bounds);
            let region =
                CreateRoundRectRgn(0, 0, bounds.right + 1, bounds.bottom + 1, p(14), p(14));
            if SetWindowRgn(self.input, Some(region), false) == 0 {
                let _ = DeleteObject(region.into());
            }
        }
    }
    fn update_list_region(&self) {
        unsafe {
            let mut bounds = RECT::default();
            if GetWindowRect(self.list, &mut bounds).is_err() {
                return;
            }
            let width = (bounds.right - bounds.left).max(1);
            let height = (bounds.bottom - bounds.top)
                .min(scale(54, self.dpi.max(96)) * self.visible_count().max(1) as i32)
                .max(1);
            let region = CreateRoundRectRgn(
                0,
                0,
                width + 1,
                height + 1,
                scale(20, self.dpi.max(96)),
                scale(20, self.dpi.max(96)),
            );
            if SetWindowRgn(self.list, Some(region), false) == 0 {
                let _ = DeleteObject(region.into());
            }
        }
    }
    pub fn visibility(&self, full: bool, fit: bool) {
        self.visibility_for(full, fit, self.section == Section::Shelf);
        self.select_view(if self.section == Section::Shelf {
            crate::panel::View::Shelf
        } else {
            crate::panel::View::Music
        });
    }
    pub fn visibility_for(&self, full: bool, fit: bool, selected: bool) {
        let shelf = full && fit && selected;
        let composing = self.composing || self.is_editing();
        for h in self.handles() {
            let show = if h == self.section_button || h == self.shelf_button {
                full && fit
            } else if h == self.search_button {
                shelf && !composing
            } else if h == self.compose_button {
                shelf && !self.searching
            } else if h == self.input || h == self.buttons[0] || h == self.buttons[1] {
                shelf && composing
            } else if h == self.buttons[2] {
                shelf && !composing && self.selected().is_some()
            } else if h == self.buttons[3] {
                shelf && !composing
            } else if h == self.list {
                shelf && !composing && self.visible_count() > 0
            } else if h == self.search_input || h == self.search_label {
                shelf && self.searching && !composing
            } else if h == self.filter_button || h == self.reminder_button || h == self.input_label
            {
                false
            } else {
                shelf
            };
            crate::controls::visibility(h, show);
        }
        unsafe {
            set_text(
                self.compose_button,
                if self.is_editing() {
                    "Cancelar edición"
                } else if composing {
                    "Volver"
                } else {
                    "Añadir…"
                },
            );
            set_text(
                self.search_button,
                if self.searching {
                    "Buscar ×"
                } else {
                    "Buscar"
                },
            );
            for h in [
                self.filter_button,
                self.input,
                self.search_input,
                self.search_button,
                self.buttons[1],
            ] {
                let _ = EnableWindow(h, self.store.is_some());
            }
            let chosen = self.selected().is_some();
            let pending = self.store.as_ref().map_or(0, |s| {
                s.items()
                    .iter()
                    .filter(|i| {
                        i.reminder
                            .is_some_and(|d| d <= dynamicbar_native_preview::reminders::unix_now())
                    })
                    .count()
            });
            set_text(
                self.reminder_button,
                &if pending == 0 {
                    "Recordar ▾".to_owned()
                } else {
                    format!("Pendientes {pending} ▾")
                },
            );
            self.sync_save_enabled();
            let caption = self.selected().map_or("Sin selección", |item| {
                if !item.available() {
                    "Vincular"
                } else if item.kind == Kind::Text {
                    "Copiar"
                } else {
                    "Abrir"
                }
            });
            set_text(self.buttons[2], caption);
            let _ = EnableWindow(self.buttons[2], chosen);
            let _ = EnableWindow(self.buttons[3], true);
            set_text(
                self.buttons[0],
                if self.is_editing() {
                    "Actualizar"
                } else {
                    "Añadir"
                },
            );
            set_text(
                self.input_label,
                if self.is_editing() {
                    "Editar · Esc cancela"
                } else {
                    "Texto o enlace"
                },
            );
            if !IsWindowVisible(GetFocus()).as_bool()
                && full
                && GetParent(self.input)
                    .ok()
                    .is_some_and(|parent| GetForegroundWindow() == parent)
            {
                self.focus();
            }
        }
    }
    pub fn sync_save_enabled(&self) {
        let enabled = self.store.is_some() && !self.input_text().trim().is_empty();
        let _ = unsafe { EnableWindow(self.buttons[0], enabled) };
    }
    pub fn toggle_compose(&mut self) {
        if self.composing || self.is_editing() {
            self.cancel_edit();
            self.composing = false;
            if !self.is_editing() {
                self.refresh(None);
            }
        } else {
            self.composing = true;
            self.searching = false;
            self.status("Texto o enlace · pulsa Añadir para guardarlo");
        }
    }
    pub fn focus(&self) {
        if !unsafe { IsWindowVisible(GetAncestor(self.input, GA_ROOT)) }.as_bool() {
            return;
        }
        let _ = unsafe {
            SetFocus(Some(if self.section == Section::Shelf {
                if self.composing || self.is_editing() {
                    self.input
                } else if self.visible_count() > 0 {
                    self.list
                } else {
                    self.compose_button
                }
            } else {
                self.section_button
            }))
        };
    }
    pub fn clear_search(&self) {
        set_text(self.search_input, "");
    }
    pub fn focus_search(&self) {
        unsafe {
            if IsWindowVisible(self.search_input).as_bool() {
                let _ = SetFocus(Some(self.search_input));
            }
            SendMessageW(
                self.search_input,
                EM_SETSEL,
                Some(WPARAM(0)),
                Some(LPARAM(-1)),
            );
        }
    }
    pub fn selected(&self) -> Option<Item> {
        let index = unsafe { SendMessageW(self.list, LB_GETCURSEL, None, None).0 };
        if index < 0 {
            None
        } else {
            let id = self.rows.borrow().get(index as usize)?.id;
            self.store
                .as_ref()?
                .items()
                .iter()
                .find(|i| i.id == id)
                .cloned()
        }
    }
    pub fn select_view(&self, view: crate::panel::View) {
        crate::controls::select_tab(
            self.section_button,
            view == crate::panel::View::Music,
            "Música",
        );
        crate::controls::select_tab(
            self.shelf_button,
            view == crate::panel::View::Shelf,
            "Guardados",
        );
    }
    pub fn context_anchor(&self, screen: Option<POINT>) -> Option<POINT> {
        unsafe {
            let index = if let Some(mut point) = screen {
                ScreenToClient(self.list, &mut point).ok().ok()?;
                let hit = SendMessageW(
                    self.list,
                    LB_ITEMFROMPOINT,
                    None,
                    Some(LPARAM(
                        ((point.x as u16 as u32) | ((point.y as u16 as u32) << 16)) as isize,
                    )),
                )
                .0 as u32;
                if hit >> 16 != 0 {
                    return None;
                }
                (hit & 0xffff) as usize
            } else {
                let selected = SendMessageW(self.list, LB_GETCURSEL, None, None).0;
                if selected < 0 {
                    return None;
                }
                selected as usize
            };
            if index >= self.rows.borrow().len() {
                return None;
            }
            let mut rect = RECT::default();
            if SendMessageW(
                self.list,
                LB_GETITEMRECT,
                Some(WPARAM(index)),
                Some(LPARAM(&mut rect as *mut RECT as isize)),
            )
            .0 == LB_ERR as isize
            {
                return None;
            }
            if let Some(mut point) = screen {
                ScreenToClient(self.list, &mut point).ok().ok()?;
                if point.x < rect.left
                    || point.x >= rect.right
                    || point.y < rect.top
                    || point.y >= rect.bottom
                {
                    return None;
                }
                SendMessageW(self.list, LB_SETCURSEL, Some(WPARAM(index)), None);
                return screen;
            }
            let mut point = POINT {
                x: rect.left + scale(12, self.dpi.max(96)),
                y: rect.bottom,
            };
            ClientToScreen(self.list, &mut point).ok().ok()?;
            Some(point)
        }
    }
    pub fn set_section(&mut self, section: Section) {
        self.section = section;
        if let Some(store) = &mut self.store
            && let Err(e) = store.section(section)
        {
            self.error = Some(format!("No se guardó la sección: {e}"));
        }
    }
    pub fn is_editing(&self) -> bool {
        self.editing.is_some()
    }
    pub fn show_view(&mut self, view: View) {
        self.view = view;
        self.searching = false;
        self.kind = None;
        self.clear_search();
        self.refresh(None);
    }
    pub fn reopen(&mut self, directory: &std::path::Path) -> bool {
        if self.store.is_some() {
            return false;
        }
        match Shelf::open(directory) {
            Ok(store) => {
                self.store = Some(store);
                self.error = None;
                self.refresh(Some("Guardados disponible · borrador conservado"));
                true
            }
            Err(error) => {
                self.error = Some(format!("Guardados no disponible: {error}"));
                self.refresh(None);
                false
            }
        }
    }
    pub fn begin_edit(&mut self) {
        if self.is_editing() {
            self.status("Guarda o cancela la edición actual");
            return;
        }
        let Some(item) = self.selected().filter(|item| item.kind != Kind::File) else {
            return;
        };
        self.composing = true;
        self.searching = false;
        self.editing = Some((item.id, self.input_text()));
        set_text(self.input, &item.value);
        self.status("Editar · Ctrl+Enter guarda · Esc cancela");
        self.focus();
    }
    pub fn cancel_edit(&mut self) {
        if let Some((_, draft)) = self.editing.take() {
            set_text(self.input, &draft);
            self.error = None;
            self.status("Edición cancelada · borrador recuperado");
        }
    }
    pub fn save_input(&mut self) -> bool {
        let Some((id, _)) = self.editing.as_ref() else {
            let saved = self.save(Item::text(&self.input_text()).map(|item| vec![item]), true);
            if saved {
                self.composing = false;
            }
            return saved;
        };
        let id = *id;
        let value = self.input_text();
        let result = self
            .store
            .as_mut()
            .ok_or_else(|| io::Error::other("Guardados bloqueado."))
            .and_then(|store| store.edit_text(id, &value));
        match result {
            Ok(()) => {
                self.composing = false;
                let (_, draft) = self.editing.take().unwrap();
                set_text(self.input, &draft);
                self.error = None;
                self.view = View::All;
                self.kind = None;
                self.clear_search();
                self.refresh(Some("Actualizado · recordatorio conservado"));
                self.select_id(id);
                true
            }
            Err(error) => {
                self.error = Some(format!("No se actualizó: {error}"));
                self.status(self.error.as_deref().unwrap());
                false
            }
        }
    }
    fn select_id(&self, id: u64) {
        if let Some(index) = self.rows.borrow().iter().position(|row| row.id == id) {
            unsafe {
                SendMessageW(self.list, LB_SETCURSEL, Some(WPARAM(index)), None);
            }
        }
    }
    pub fn undo_remove(&mut self) {
        if self.is_editing() {
            self.status("Guarda o cancela la edición actual");
            return;
        }
        let result = self
            .store
            .as_mut()
            .ok_or_else(|| io::Error::other("Guardados bloqueado."))
            .and_then(Shelf::undo_remove);
        match result {
            Ok(id) => {
                self.error = None;
                self.view = View::All;
                self.kind = None;
                self.clear_search();
                self.refresh(Some("Restaurado · contenido y recordatorio"));
                self.select_id(id);
            }
            Err(error) => {
                self.error = Some(format!("No se restauró: {error}"));
                self.status(self.error.as_deref().unwrap());
            }
        }
    }
    pub fn prepare_capture(&mut self) {
        self.composing = true;
        self.kind = None;
        self.set_section(Section::Shelf);
        self.view = View::All;
        self.searching = false;
        self.clear_search();
        self.refresh(Some(if self.is_editing() {
            "Edición conservada · guarda o cancela para capturar"
        } else {
            "Escribe o pega · Ctrl+Enter guarda"
        }));
    }
    pub fn input_text(&self) -> String {
        read_text(self.input)
    }
    pub fn restore_draft(&self, value: &str) -> bool {
        if self.is_editing() {
            return false;
        }
        set_text(self.input, value);
        self.sync_save_enabled();
        true
    }
    pub fn save(&mut self, items: io::Result<Vec<Item>>, clear: bool) -> bool {
        let result = items.and_then(|items| {
            self.store
                .as_mut()
                .ok_or_else(|| io::Error::other("Guardados bloqueado."))
                .and_then(|s| s.add(items))
        });
        let committed = result.is_ok();
        match result {
            Ok(()) => {
                self.view = View::All;
                self.kind = None;
                self.error = None;
                self.clear_search();
                if clear {
                    unsafe {
                        let _ = SetWindowTextW(self.input, w!(""));
                    }
                }
                self.refresh(Some("Guardado · permanece hasta retirarlo"));
            }
            Err(e) => {
                self.error = Some(format!("No se guardó: {e}"));
                self.status(self.error.as_deref().unwrap());
            }
        }
        committed
    }
    pub fn remove(&mut self) {
        if self.is_editing() {
            self.status("Guarda o cancela la edición antes de retirar");
            return;
        }
        if let Some(item) = self.selected()
            && let Some(store) = &mut self.store
        {
            match store.remove(item.id) {
                Ok(()) => {
                    self.error = None;
                    self.refresh(Some("Retirado · Más: deshacer · original intacto"));
                }
                Err(e) => {
                    self.error = Some(format!("No se retiró: {e}"));
                    self.status(self.error.as_deref().unwrap());
                }
            }
        }
    }
    pub fn relink(&mut self, id: u64, path: PathBuf) {
        if let Some(store) = &mut self.store {
            match store.relink(id, path) {
                Ok(()) => {
                    self.error = None;
                    self.refresh(Some("Archivo vinculado"));
                }
                Err(e) => {
                    self.error = Some(format!("No se vinculó: {e}"));
                    self.status(self.error.as_deref().unwrap());
                }
            }
        }
    }
    pub fn visible_count(&self) -> usize {
        self.rows.borrow().len()
    }
    pub fn has_query(&self) -> bool {
        !read_text(self.search_input).trim().is_empty()
    }
    pub fn status(&self, text: &str) {
        set_text(self.status, text);
    }
    pub fn refresh(&self, message: Option<&str>) {
        set_text(
            self.filter_button,
            match self.kind {
                None => "Todos ▾",
                Some(Kind::Text) => "Textos ▾",
                Some(Kind::Link) => "Enlaces ▾",
                Some(Kind::File) => "Archivos ▾",
            },
        );
        let selected = self.selected().map(|i| i.id);
        let top = unsafe { SendMessageW(self.list, LB_GETTOPINDEX, None, None).0 };
        let first = usize::try_from(top)
            .ok()
            .and_then(|top| self.rows.borrow().get(top).map(|row| row.id));
        let query = read_text(self.search_input);
        let was_visible =
            unsafe { GetWindowLongPtrW(self.list, GWL_STYLE) } as u32 & WS_VISIBLE.0 != 0;
        unsafe {
            SendMessageW(self.list, WM_SETREDRAW, Some(WPARAM(0)), None);
            SendMessageW(self.list, LB_RESETCONTENT, None, None);
        }
        let now = dynamicbar_native_preview::reminders::unix_now();
        let rows = self
            .store
            .as_ref()
            .map(|store| {
                visible_items_with_kind(store.items(), self.view, &query, now, self.kind)
                    .into_iter()
                    .map(|item| Row::new(item, now))
                    .collect()
            })
            .unwrap_or_default();
        // Complete the vector before publishing pointers; reset the native list before replacing it.
        *self.rows.borrow_mut() = rows;
        for (index, row) in self.rows.borrow().iter().enumerate() {
            let label: Vec<_> = format!("{} · {}", row.title, row.subtitle)
                .encode_utf16()
                .chain(Some(0))
                .collect();
            unsafe {
                SendMessageW(
                    self.list,
                    LB_ADDSTRING,
                    None,
                    Some(LPARAM(label.as_ptr() as isize)),
                );
                SendMessageW(
                    self.list,
                    LB_SETITEMDATA,
                    Some(WPARAM(index)),
                    Some(LPARAM(row as *const Row as isize)),
                );
                if selected == Some(row.id) {
                    SendMessageW(self.list, LB_SETCURSEL, Some(WPARAM(index)), None);
                }
            }
        }
        if selected.is_some_and(|id| self.rows.borrow().iter().any(|row| row.id == id))
            && let Some(top) =
                first.and_then(|id| self.rows.borrow().iter().position(|row| row.id == id))
        {
            unsafe {
                SendMessageW(self.list, LB_SETTOPINDEX, Some(WPARAM(top)), None);
            }
        }
        self.update_list_region();
        unsafe {
            SendMessageW(self.list, WM_SETREDRAW, Some(WPARAM(1)), None);
            if !was_visible {
                let _ = ShowWindow(self.list, SW_HIDE);
            }
            let _ = InvalidateRect(Some(self.list), None, false);
        }
        let count = self.visible_count();
        let default_status = format!(
            "{count} {} · {}",
            if count == 1 { "elemento" } else { "elementos" },
            match (self.view, self.kind) {
                (View::Pending, _) => "pendientes · ordenados por fecha",
                (View::Scheduled, _) => "próximos · ordenados por fecha",
                (_, Some(Kind::Text)) => "textos · el resto sigue en Todos",
                (_, Some(Kind::Link)) => "enlaces · el resto sigue en Todos",
                (_, Some(Kind::File)) => "archivos · referencias a los originales",
                _ => "guardados en este equipo",
            }
        );
        let search_status = if query.trim().is_empty() {
            None
        } else if count == 0 {
            Some("Sin coincidencias · borra la búsqueda".to_owned())
        } else {
            Some(format!(
                "{count} {} · borra para ver todo",
                if count == 1 {
                    "coincidencia"
                } else {
                    "coincidencias"
                }
            ))
        };
        self.status(
            self.error
                .as_deref()
                .or(message)
                .or(search_status.as_deref())
                .unwrap_or(&default_status),
        );
    }
}
impl Drop for ShelfUi {
    fn drop(&mut self) {
        for h in self.handles() {
            if unsafe { IsWindow(Some(h)) }.as_bool() {
                let _ = unsafe { DestroyWindow(h) };
            }
        }
        if !self.font.is_invalid() {
            let _ = unsafe { DeleteObject(self.font.into()) };
        }
        if !self.caption_font.is_invalid() {
            let _ = unsafe { DeleteObject(self.caption_font.into()) };
        }
    }
}
fn set_text(hwnd: HWND, value: &str) {
    let text: Vec<_> = value.encode_utf16().chain(Some(0)).collect();
    crate::controls::set_caption(hwnd, PCWSTR(text.as_ptr()));
}
fn read_text(hwnd: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(hwnd) }.max(0) as usize;
    let mut text = vec![0; len + 1];
    let read = unsafe { GetWindowTextW(hwnd, &mut text) }.max(0) as usize;
    String::from_utf16_lossy(&text[..read])
}

pub fn pick_files(hwnd: HWND, multiple: bool) -> io::Result<Option<Vec<PathBuf>>> {
    let mut buffer = vec![0u16; 65536];
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFile: PWSTR(buffer.as_mut_ptr()),
        nMaxFile: buffer.len() as u32,
        lpstrTitle: if multiple {
            w!("Guardar accesos a los archivos originales")
        } else {
            w!("Vincular un archivo original")
        },
        Flags: OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_EXPLORER
            | if multiple {
                OFN_ALLOWMULTISELECT
            } else {
                OPEN_FILENAME_FLAGS(0)
            },
        ..Default::default()
    };
    if unsafe { GetOpenFileNameW(&mut dialog) }.as_bool() {
        let paths = picked_paths(&buffer)?;
        if !multiple && paths.len() != 1 {
            return Err(io::Error::other("Elige un único archivo para vincular."));
        }
        Ok(Some(paths))
    } else {
        let error = unsafe { CommDlgExtendedError() }.0;
        if error == 0 {
            Ok(None)
        } else if error == FNERR_BUFFERTOOSMALL.0 {
            Err(io::Error::other(
                "La selección es demasiado grande. Añade los archivos en grupos más pequeños.",
            ))
        } else {
            Err(io::Error::other(format!("Diálogo de archivos: {error}")))
        }
    }
}

fn picked_paths(buffer: &[u16]) -> io::Result<Vec<PathBuf>> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    let invalid = || io::Error::other("La selección de archivos no es válida. Vuelve a elegirlos.");
    let end = buffer
        .iter()
        .position(|&ch| ch == 0)
        .filter(|&end| end > 0)
        .ok_or_else(invalid)?;
    let first = PathBuf::from(std::ffi::OsString::from_wide(&buffer[..end]));
    if !first.is_absolute() || end > 32767 {
        return Err(invalid());
    }
    let mut rest = &buffer[end + 1..];
    if rest.first().is_none_or(|&ch| ch == 0) {
        return Ok(vec![first]);
    }
    let mut paths = Vec::new();
    loop {
        let end = rest.iter().position(|&ch| ch == 0).ok_or_else(invalid)?;
        if end == 0 {
            return Ok(paths);
        }
        let name = PathBuf::from(std::ffi::OsString::from_wide(&rest[..end]));
        let mut parts = name.components();
        if !matches!(parts.next(), Some(std::path::Component::Normal(_)))
            || parts.next().is_some()
            || paths.len() >= 1000
        {
            return Err(invalid());
        }
        let path = first.join(name);
        if path.as_os_str().encode_wide().count() > 32767 {
            return Err(invalid());
        }
        paths.push(path);
        rest = &rest[end + 1..];
    }
}

pub fn dropped_files(drop: HDROP) -> io::Result<Vec<Item>> {
    let result = read_drop_files(drop);
    unsafe { DragFinish(drop) };
    result
}
pub fn read_drop_files(drop: HDROP) -> io::Result<Vec<Item>> {
    let count = unsafe { DragQueryFileW(drop, u32::MAX, None) };
    if count == 0 || count > 1000 {
        return Err(io::Error::other("Suelta hasta 1000 archivos por vez."));
    }
    (0..count)
        .map(|i| {
            let len = unsafe { DragQueryFileW(drop, i, None) } as usize;
            if len == 0 || len > 32767 {
                return Err(io::Error::other("Ruta de archivo no válida."));
            }
            let mut buffer = vec![0; len + 1];
            unsafe {
                DragQueryFileW(drop, i, Some(&mut buffer));
            }
            use std::os::windows::ffi::OsStringExt;
            Item::file(std::ffi::OsString::from_wide(&buffer[..len]).into())
        })
        .collect()
}
pub fn use_item(hwnd: HWND, item: &Item) -> Result<()> {
    if item.kind == Kind::Text {
        return copy_text(hwnd, &item.value);
    }
    open_value(hwnd, &item.value)
}
pub fn open_folder(hwnd: HWND, item: &Item) -> Result<()> {
    if let Some(path) = item.path().filter(|path| path.exists()) {
        use std::os::windows::ffi::OsStrExt;
        let path: Vec<_> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        unsafe {
            let pidl = ILCreateFromPathW(PCWSTR(path.as_ptr()));
            if pidl.is_null() {
                return Err(windows::core::Error::new(
                    E_FAIL,
                    "No se pudo localizar el original en Windows.",
                ));
            }
            let result = SHOpenFolderAndSelectItems(pidl, None, 0);
            ILFree(Some(pidl));
            return result;
        }
    }
    let folder = item
        .parent_folder()
        .filter(|folder| folder.is_dir())
        .ok_or_else(|| {
            windows::core::Error::new(
                windows::core::HRESULT(0x80004005u32 as i32),
                "La carpeta de origen no está disponible.",
            )
        })?;
    open_value(hwnd, &folder.to_string_lossy())
}
pub fn copy_file(hwnd: HWND, item: &Item) -> Result<()> {
    use dynamicbar_native_preview::{clipboard_memory::Memory, drop_content::file_drop_data};
    let path = item.path().filter(|path| path.is_file()).ok_or_else(|| {
        windows::core::Error::new(
            E_INVALIDARG,
            "El archivo original no está disponible. Vincúlalo de nuevo.",
        )
    })?;
    let packet = file_drop_data(&path)?;
    unsafe {
        let effect = RegisterClipboardFormatW(w!("Preferred DropEffect"));
        if effect == 0 {
            return Err(windows::core::Error::from_thread());
        }
        let mut files = Memory::new(&packet)?;
        let mut preferred = Memory::new(&1u32.to_le_bytes())?; // DROPEFFECT_COPY, never a requested move.
        OpenClipboard(Some(hwnd))?;
        let result = EmptyClipboard()
            .and_then(|_| preferred.submit(effect))
            .and_then(|_| files.submit(15));
        let _ = CloseClipboard();
        result
    }
}
fn open_value(hwnd: HWND, value: &str) -> Result<()> {
    let text: Vec<_> = value.encode_utf16().chain(Some(0)).collect();
    let result = unsafe {
        ShellExecuteW(
            Some(hwnd),
            w!("open"),
            PCWSTR(text.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize <= 32 {
        return Err(windows::core::Error::new(
            windows::core::HRESULT(0x80004005u32 as i32),
            "Windows no pudo abrir el elemento.",
        ));
    }
    Ok(())
}
pub fn copy_text(hwnd: HWND, value: &str) -> Result<()> {
    let text: Vec<_> = value
        .encode_utf16()
        .chain(Some(0))
        .flat_map(u16::to_le_bytes)
        .collect();
    let mut memory = dynamicbar_native_preview::clipboard_memory::Memory::new(&text)?;
    unsafe {
        OpenClipboard(Some(hwnd))?;
        let result = EmptyClipboard().and_then(|_| memory.submit(13));
        let _ = CloseClipboard();
        result
    }
}

pub fn check_search() -> Result<()> {
    let temp_root = std::env::temp_dir();
    let path = temp_root.join(format!(
        "dynamicbar-search-check-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let result = (|| -> Result<()> {
        let mut store = Shelf::open(&path)?;
        store.add(vec![Item::text("Alpha informe")?, Item::text("Beta nota")?])?;
        let alpha = store.items()[0].id;
        let beta = store.items()[1].id;
        store.remind(beta, Some(1))?;
        unsafe {
            let parent = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("Search check"),
                WINDOW_STYLE::default(),
                0,
                0,
                584,
                352,
                None,
                None,
                None,
                None,
            )?;
            let checked = (|| -> Result<()> {
                let mut ui = ShelfUi::new(parent, HINSTANCE::default(), Ok(store))?;
                crate::dialog_theme::check_accessible_name(
                    parent,
                    LIST as i32,
                    "Contenido guardado en Guardados",
                )?;
                crate::dialog_theme::check_accessible_name(
                    parent,
                    INPUT as i32,
                    "Texto o enlace para guardar",
                )?;
                crate::dialog_theme::check_accessible_name(
                    parent,
                    SEARCH_INPUT as i32,
                    "Buscar en Guardados",
                )?;
                ui.section = Section::Shelf;
                ui.sync_save_enabled();
                assert!(
                    !windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(ui.buttons[0])
                        .as_bool()
                );
                set_text(ui.input, " \r\n ");
                ui.sync_save_enabled();
                assert!(
                    !windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(ui.buttons[0])
                        .as_bool()
                );
                set_text(ui.input, "Borrador sin guardar");
                SendMessageW(ui.input, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(0)));
                SendMessageW(ui.input, WM_CHAR, Some(WPARAM(1)), None);
                let mut end = 0u32;
                SendMessageW(
                    ui.input,
                    EM_GETSEL,
                    None,
                    Some(LPARAM(&mut end as *mut u32 as isize)),
                );
                assert_eq!(end as usize, "Borrador sin guardar".encode_utf16().count());
                assert_eq!(ui.input_text(), "Borrador sin guardar");
                ui.sync_save_enabled();
                assert!(
                    windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(ui.buttons[0])
                        .as_bool()
                );
                SendMessageW(ui.list, LB_SETCURSEL, Some(WPARAM(1)), None);
                ui.searching = true;
                for dpi in [96, 120, 144] {
                    let _ = SetWindowPos(
                        parent,
                        None,
                        0,
                        0,
                        scale(584, dpi),
                        scale(352, dpi),
                        SWP_NOACTIVATE | SWP_NOZORDER,
                    );
                    ui.layout(scale(584, dpi), dpi);
                    for handle in ui.handles() {
                        let mut bounds = RECT::default();
                        GetWindowRect(handle, &mut bounds)?;
                        let mut point = POINT {
                            x: bounds.right,
                            y: bounds.bottom,
                        };
                        ScreenToClient(parent, &mut point).ok()?;
                        assert!(point.x <= scale(584, dpi) && point.y <= scale(352, dpi));
                    }
                    ui.visibility(true, true);
                    set_text(ui.search_input, "BETA");
                    ui.refresh(None);
                    assert_eq!(SendMessageW(ui.list, LB_GETCOUNT, None, None).0, 1);
                    assert_eq!(ui.selected().unwrap().id, beta);
                    set_text(ui.search_input, "Alpha");
                    ui.refresh(None);
                    assert_eq!(SendMessageW(ui.list, LB_GETCOUNT, None, None).0, 1);
                    assert!(ui.selected().is_none());
                    SendMessageW(ui.list, LB_SETCURSEL, Some(WPARAM(0)), None);
                    assert_eq!(ui.selected().unwrap().id, alpha);
                    ui.view = View::Pending;
                    ui.refresh(None);
                    assert_eq!(SendMessageW(ui.list, LB_GETCOUNT, None, None).0, 0);
                    ui.clear_search();
                    ui.refresh(None);
                    assert_eq!(SendMessageW(ui.list, LB_GETCOUNT, None, None).0, 1);
                    SendMessageW(ui.list, LB_SETCURSEL, Some(WPARAM(0)), None);
                    assert_eq!(ui.selected().unwrap().id, beta);
                    ui.view = View::All;
                    ui.refresh(None);
                    SendMessageW(ui.list, LB_SETCURSEL, Some(WPARAM(1)), None);
                    assert_eq!(read_text(ui.input), "Borrador sin guardar");
                }
                ui.store
                    .as_mut()
                    .unwrap()
                    .remind(alpha, Some(253_402_300_799))?;
                ui.view = View::Scheduled;
                ui.clear_search();
                ui.refresh(None);
                assert_eq!(SendMessageW(ui.list, LB_GETCOUNT, None, None).0, 1);
                SendMessageW(ui.list, LB_SETCURSEL, Some(WPARAM(0)), None);
                assert_eq!(ui.selected().unwrap().id, alpha);
                set_text(ui.search_input, "Beta");
                ui.refresh(None);
                assert_eq!(SendMessageW(ui.list, LB_GETCOUNT, None, None).0, 0);
                ui.view = View::All;
                ui.searching = false;
                ui.clear_search();
                ui.refresh(None);
                ui.layout(584, 96);
                ui.select_id(alpha);
                ui.kind = Some(Kind::Link);
                ui.refresh(None);
                assert_eq!(ui.visible_count(), 0);
                ui.kind = Some(Kind::Text);
                ui.refresh(None);
                assert_eq!(ui.visible_count(), 2);
                assert_eq!(ui.input_text(), "Borrador sin guardar");
                ui.kind = None;
                ui.refresh(None);
                ui.select_id(alpha);
                ui.visibility(true, true);
                assert_eq!(
                    GetNextDlgTabItem(parent, Some(ui.list), false)?,
                    ui.buttons[2]
                );
                assert_eq!(
                    GetNextDlgTabItem(parent, Some(ui.buttons[3]), false)?,
                    ui.section_button
                );
                assert_eq!(
                    GetWindowLongPtrW(ui.search_input, GWL_STYLE) as u32 & WS_VISIBLE.0,
                    0
                );
                let canvas = crate::draw::Surface::new(124, 30)?;
                let item = DRAWITEMSTRUCT {
                    CtlType: ODT_BUTTON,
                    CtlID: COMPOSE,
                    hwndItem: ui.compose_button,
                    hDC: canvas.dc,
                    rcItem: RECT {
                        right: 124,
                        bottom: 30,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                crate::controls::draw_button(
                    &DRAWITEMSTRUCT {
                        CtlID: 9999,
                        ..item
                    },
                    false,
                );
                let mut background = Vec::new();
                for y in 0..30 {
                    for x in 0..124 {
                        background.push(GetPixel(canvas.dc, x, y));
                    }
                }
                crate::controls::draw_button(&item, false);
                let mut changed = 0;
                for y in 0..30 {
                    for x in 0..124 {
                        if GetPixel(canvas.dc, x, y) != background[(y * 124 + x) as usize] {
                            changed += 1;
                        }
                    }
                }
                assert!(
                    changed > 20,
                    "Add/Back must paint a visible caption, not an empty surface"
                );
                ui.toggle_compose();
                ui.layout(scale(584, 96), 96);
                ui.visibility(true, true);
                assert_ne!(
                    GetWindowLongPtrW(ui.input, GWL_STYLE) as u32 & WS_VISIBLE.0,
                    0
                );
                assert_eq!(
                    GetWindowLongPtrW(ui.list, GWL_STYLE) as u32 & WS_VISIBLE.0,
                    0
                );
                assert_eq!(
                    GetNextDlgTabItem(parent, Some(ui.input), false)?,
                    ui.buttons[0]
                );
                ui.toggle_compose();
                ui.layout(scale(584, 96), 96);
                ui.visibility(true, true);
                assert_eq!(ui.input_text(), "Borrador sin guardar");
                assert_eq!(
                    GetWindowLongPtrW(ui.input, GWL_STYLE) as u32 & WS_VISIBLE.0,
                    0
                );
                assert_eq!(ui.store.as_ref().unwrap().items().len(), 2);
                let mut row = RECT::default();
                SendMessageW(
                    ui.list,
                    LB_GETITEMRECT,
                    Some(WPARAM(0)),
                    Some(LPARAM(&mut row as *mut RECT as isize)),
                );
                let mut point = POINT {
                    x: row.left + 8,
                    y: row.top + 8,
                };
                ClientToScreen(ui.list, &mut point).ok()?;
                assert!(ui.context_anchor(Some(point)).is_some());
                assert_eq!(ui.selected().unwrap().id, alpha);
                assert_eq!(ui.input_text(), "Borrador sin guardar");
                assert!(ui.context_anchor(None).is_some());
                assert!(
                    ui.context_anchor(Some(POINT {
                        x: -30000,
                        y: -30000
                    }))
                    .is_none()
                );
                assert_eq!(ui.selected().unwrap().id, alpha);
                ui.select_id(beta);
                let mut blank = RECT::default();
                GetClientRect(ui.list, &mut blank)?;
                let mut point = POINT {
                    x: blank.left + 8,
                    y: blank.bottom - 2,
                };
                ClientToScreen(ui.list, &mut point).ok()?;
                assert!(ui.context_anchor(Some(point)).is_none());
                assert_eq!(ui.selected().unwrap().id, beta);
                ui.begin_edit();
                ui.visibility(true, true);
                assert_eq!(read_text(ui.buttons[0]), "Actualizar");
                set_text(ui.input, "Cambio cancelado");
                assert!(ui.context_anchor(None).is_some());
                assert!(ui.is_editing());
                assert_eq!(ui.input_text(), "Cambio cancelado");
                assert!(!ui.restore_draft("No reemplazar la edición"));
                assert_eq!(ui.input_text(), "Cambio cancelado");
                ui.searching = true;
                set_text(ui.search_input, "sin coincidencias");
                ui.prepare_capture();
                assert!(ui.is_editing());
                assert_eq!(ui.input_text(), "Cambio cancelado");
                assert_eq!(ui.view, View::All);
                assert!(!ui.searching);
                assert_eq!(read_text(ui.search_input), "");
                ui.cancel_edit();
                assert_eq!(ui.input_text(), "Borrador sin guardar");
                ui.prepare_capture();
                assert_eq!(ui.input_text(), "Borrador sin guardar");
                assert!(!ui.is_editing());
                ui.kind = Some(Kind::Text);
                ui.refresh(None);
                ui.select_id(beta);
                ui.begin_edit();
                set_text(ui.input, "https://example.com/editado");
                assert!(ui.save_input());
                assert_eq!(ui.selected().unwrap().id, beta);
                assert_eq!(ui.selected().unwrap().reminder, Some(1));
                assert_eq!(ui.selected().unwrap().kind, Kind::Link);
                assert_eq!(ui.input_text(), "Borrador sin guardar");
                ui.begin_edit();
                set_text(ui.input, " ");
                assert!(!ui.save_input());
                assert!(ui.is_editing());
                assert_eq!(ui.input_text(), " ");
                ui.remove();
                assert_eq!(ui.store.as_ref().unwrap().items().len(), 2);
                ui.cancel_edit();
                ui.begin_edit();
                set_text(ui.input, "Cambio para reintentar");
                std::fs::create_dir(path.join("shelf.next"))?;
                assert!(!ui.save_input());
                assert!(ui.is_editing());
                assert_eq!(ui.input_text(), "Cambio para reintentar");
                std::fs::remove_dir(path.join("shelf.next"))?;
                assert!(ui.save_input());
                assert_eq!(ui.input_text(), "Borrador sin guardar");
                ui.remove();
                assert_eq!(ui.store.as_ref().unwrap().items().len(), 1);
                ui.kind = Some(Kind::File);
                set_text(ui.search_input, "no coincide");
                ui.refresh(None);
                ui.undo_remove();
                assert_eq!(ui.selected().unwrap().id, beta);
                assert_eq!(ui.selected().unwrap().reminder, Some(1));
                assert_eq!(ui.input_text(), "Borrador sin guardar");
                ui.view = View::Pending;
                ui.kind = Some(Kind::File);
                set_text(ui.search_input, "no coincide");
                assert!(ui.save(Ok(vec![Item::text("Captura desde Copias")?]), false));
                assert_eq!(ui.view, View::All);
                assert_eq!(ui.kind, None);
                assert!(!ui.has_query());
                assert_eq!(ui.visible_count(), 3);
                assert_eq!(ui.input_text(), "Borrador sin guardar");
                let before_scroll_selection = ui.selected().map(|item| item.id);
                ui.store.as_mut().unwrap().add(
                    (0..35)
                        .map(|n| Item::text(&format!("Lectura {n}")))
                        .collect::<io::Result<Vec<_>>>()?,
                )?;
                ui.refresh(None);
                SendMessageW(ui.list, LB_SETCURSEL, Some(WPARAM(15)), None);
                SendMessageW(ui.list, LB_SETTOPINDEX, Some(WPARAM(12)), None);
                let first_index = SendMessageW(ui.list, LB_GETTOPINDEX, None, None).0;
                let first_id = ui.rows.borrow()[first_index as usize].id;
                let selected_id = ui.selected().unwrap().id;
                let count = ui.visible_count();
                assert!(first_index > 0);
                ui.refresh(None);
                let top = SendMessageW(ui.list, LB_GETTOPINDEX, None, None).0;
                assert_eq!(ui.rows.borrow()[top as usize].id, first_id);
                assert_eq!(ui.selected().unwrap().id, selected_id);
                assert_eq!(ui.visible_count(), count);
                assert_eq!(ui.input_text(), "Borrador sin guardar");
                let added_ids: Vec<_> = ui.store.as_ref().unwrap().items()[3..]
                    .iter()
                    .map(|item| item.id)
                    .collect();
                for id in added_ids {
                    ui.store.as_mut().unwrap().remove(id)?;
                }
                ui.refresh(None);
                if let Some(id) = before_scroll_selection {
                    ui.select_id(id);
                }
                ui.view = View::Pending;
                ui.kind = Some(Kind::Text);
                set_text(ui.search_input, "Beta");
                set_text(ui.input, "Nuevo borrador");
                std::fs::create_dir(path.join("shelf.next"))?;
                assert!(!ui.save_input());
                assert_eq!(ui.view, View::Pending);
                assert_eq!(ui.kind, Some(Kind::Text));
                assert_eq!(read_text(ui.search_input), "Beta");
                assert_eq!(ui.input_text(), "Nuevo borrador");
                assert_eq!(ui.store.as_ref().unwrap().items().len(), 3);
                std::fs::remove_dir(path.join("shelf.next"))?;
                ui.searching = true;
                ui.show_view(View::Pending);
                assert_eq!(ui.kind, None);
                assert!(!ui.searching);
                assert!(!ui.has_query());
                assert_eq!(ui.input_text(), "Nuevo borrador");
                let blocked_path = path.join("blocked-profile");
                let held = Shelf::open(&blocked_path)?;
                let mut blocked = ShelfUi::new(
                    parent,
                    HINSTANCE::default(),
                    Err(io::Error::other("Perfil bloqueado")),
                )?;
                set_text(blocked.input, "Borrador para recuperar");
                assert!(!blocked.reopen(&blocked_path));
                assert!(blocked.store.is_none());
                assert_eq!(blocked.input_text(), "Borrador para recuperar");
                drop(held);
                assert!(blocked.reopen(&blocked_path));
                assert!(blocked.store.is_some());
                assert_eq!(blocked.input_text(), "Borrador para recuperar");
                assert!(!blocked.reopen(&blocked_path));
                assert!(blocked.restore_draft("Recuperado 🎵\r\nSegunda línea"));
                assert_eq!(blocked.input_text(), "Recuperado 🎵\r\nSegunda línea");
                Ok(())
            })();
            let _ = DestroyWindow(parent);
            checked
        }
    })();
    assert_eq!(path.parent(), Some(temp_root.as_path()));
    let _ = std::fs::remove_dir_all(&path);
    result
}

#[cfg(test)]
mod file_selection_tests {
    use super::*;

    #[test]
    fn reads_single_and_multiple_unicode_files_and_rejects_incomplete_or_unsafe_names() {
        let encode = |value: &str| value.encode_utf16().collect::<Vec<_>>();
        assert_eq!(
            picked_paths(&encode("C:\\Trabajo\\á 🎵.pdf\0\0")).unwrap(),
            [PathBuf::from("C:\\Trabajo\\á 🎵.pdf")]
        );
        assert_eq!(
            picked_paths(&encode("C:\\Trabajo\0á 🎵.pdf\0informe final.txt\0\0")).unwrap(),
            [
                PathBuf::from("C:\\Trabajo\\á 🎵.pdf"),
                PathBuf::from("C:\\Trabajo\\informe final.txt")
            ]
        );
        assert_eq!(
            picked_paths(&encode("\\\\servidor\\carpeta\0uno.pdf\0dos.txt\0\0"))
                .unwrap()
                .len(),
            2
        );
        for invalid in [
            "",
            "C:\\sin terminador",
            "relativa.txt\0\0",
            "C:\\Trabajo\0..\\otro.txt\0\0",
            "C:\\Trabajo\0C:\\otro.txt\0\0",
            "C:\\Trabajo\0uno.pdf",
        ] {
            assert!(picked_paths(&encode(invalid)).is_err(), "{invalid:?}");
        }
        let too_many = format!("C:\\Trabajo\0{}\0", "a.txt\0".repeat(1001));
        assert!(picked_paths(&encode(&too_many)).is_err());
    }
}
