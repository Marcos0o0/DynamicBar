use crate::mixer_audio::{Change, Snapshot, Worker};
use dynamicbar_native_preview::mixer::{Group, Session, Target, groups};
use std::{
    cell::Cell,
    collections::BTreeMap,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES,
        System::{LibraryLoader::GetModuleHandleW, SystemServices::*},
        UI::{
            Controls::*,
            Input::KeyboardAndMouse::{
                EnableWindow, GetCapture, GetFocus, ReleaseCapture, SetFocus,
            },
            Shell::{
                DefSubclassProc, RemoveWindowSubclass, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON,
                SHGetFileInfoW, SetWindowSubclass,
            },
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, Result, w},
};
const USER: WINDOW_LONG_PTR_INDEX = WINDOW_LONG_PTR_INDEX(2 * std::mem::size_of::<isize>() as i32);
const MASTER: i32 = 900;
const MASTER_MUTE: i32 = 901;
const MASTER_VALUE: i32 = 902;
const STATUS: i32 = 903;
const EMPTY: i32 = 904;
const SCROLL: i32 = 905;
const FIRST: i32 = 920;
const VISIBLE: usize = 3;
pub const BACK: u32 = 946;
const TBM_GETPOS: u32 = WM_USER;
const RESUME: u32 = WM_APP + 87;
const ACTIVE: u32 = WM_APP + 88;
#[derive(Default)]
struct Context {
    owner: HWND,
    embedded: bool,
    active: bool,
    dirty: Cell<bool>,
    demo: bool,
    worker: Option<Worker>,
    latest: Snapshot,
    shown: Snapshot,
    rows: Vec<Group>,
    offset: usize,
    icons: BTreeMap<PathBuf, Option<HICON>>,
    heading: HFONT,
    sent: usize,
}
impl Drop for Context {
    fn drop(&mut self) {
        self.worker = None;
        for icon in self.icons.values().flatten() {
            let _ = unsafe { DestroyIcon(*icon) };
        }
        if !self.heading.is_invalid() {
            let _ = unsafe { DeleteObject(self.heading.into()) };
        }
    }
}
pub struct Embedded {
    hwnd: HWND,
    context: Box<Context>,
}
pub fn embedded(owner: HWND, demo: bool) -> Result<Embedded> {
    unsafe {
        InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_BAR_CLASSES,
        })
        .ok()?;
    }
    let mut context = Box::new(Context::new(
        demo,
        if demo {
            fixture(7)
        } else {
            Snapshot::default()
        },
    ));
    context.owner = owner;
    context.embedded = true;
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
    let mut panel = Embedded { hwnd, context };
    crate::controls::buffer_embedded(hwnd)?;
    let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(owner) }.max(96);
    panel.layout(
        crate::controls::scale(584, dpi),
        crate::controls::scale(352, dpi),
        dpi,
    )?;
    Ok(panel)
}
impl Embedded {
    /// Parent client dimensions, in physical pixels.
    pub fn layout(&mut self, width: i32, height: i32, dpi: u32) -> Result<()> {
        let s = |v| crate::controls::scale(v, dpi.max(96));
        unsafe {
            SetWindowPos(
                self.hwnd,
                None,
                s(32),
                s(62),
                (width - s(64)).max(1),
                (height - s(78)).max(1),
                SWP_NOZORDER | SWP_NOACTIVATE,
            )?;
        }
        arrange(self.hwnd, dpi)
    }
    pub fn show(&self, visible: bool) {
        unsafe {
            SendMessageW(self.hwnd, ACTIVE, Some(WPARAM(visible as usize)), None);
        }
        crate::controls::visibility(self.hwnd, visible);
    }
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }
    pub fn take_updates(&self) -> bool {
        self.context.dirty.replace(false)
    }
    pub fn focus_first(&self) {
        let _ = unsafe { SetFocus(Some(control(self.hwnd, BACK as i32))) };
    }
}
impl Drop for Embedded {
    fn drop(&mut self) {
        unsafe {
            if GetWindowLongPtrW(self.hwnd, USER) == self.context.as_mut() as *mut Context as isize
            {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}
fn arrange(hwnd: HWND, dpi: u32) -> Result<()> {
    let s = |v| crate::controls::scale(v, dpi.max(96));
    let mut bounds = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut bounds)?;
    }
    let width = bounds.right;
    let mut items = vec![
        (906, 0, 0, width - s(160), s(28)),
        (BACK as i32, width - s(148), 0, s(148), s(28)),
        (908, s(4), s(38), s(64), s(20)),
        (MASTER_VALUE, width - s(150), s(38), s(46), s(20)),
        (MASTER, 0, s(58), width - s(104), s(22)),
        (MASTER_MUTE, width - s(92), s(48), s(92), s(30)),
        (907, s(72), s(38), width - s(240), s(20)),
        (EMPTY, s(4), s(120), width - s(8), s(64)),
        (SCROLL, width - s(10), s(88), s(10), s(152)),
        (STATUS, s(4), bounds.bottom - s(22), width - s(8), s(20)),
    ];
    for slot in 0..VISIBLE {
        let id = FIRST + slot as i32 * 10;
        let y = s(88 + slot as i32 * 52);
        items.extend([
            (id, 0, y + s(8), s(32), s(32)),
            (id + 1, s(42), y, width - s(204), s(21)),
            (id + 4, width - s(166), y, s(46), s(21)),
            (id + 2, s(40), y + s(22), width - s(160), s(22)),
            (id + 3, width - s(108), y + s(10), s(92), s(30)),
        ]);
    }
    for (id, x, y, width, height) in items {
        unsafe {
            SetWindowPos(
                control(hwnd, id),
                None,
                x,
                y,
                width.max(1),
                height.max(1),
                SWP_NOZORDER | SWP_NOACTIVATE,
            )?;
        }
    }
    Ok(())
}
fn control(hwnd: HWND, id: i32) -> HWND {
    unsafe { GetDlgItem(Some(hwnd), id) }.unwrap_or_default()
}
fn text(hwnd: HWND, id: i32, value: &str) {
    let child = control(hwnd, id);
    let mut old = vec![0u16; unsafe { GetWindowTextLengthW(child) }.max(0) as usize + 1];
    let len = unsafe { GetWindowTextW(child, &mut old) }.max(0) as usize;
    if String::from_utf16_lossy(&old[..len]) != value {
        let wide: Vec<_> = value.encode_utf16().chain(Some(0)).collect();
        let _ = unsafe { SetWindowTextW(child, PCWSTR(wide.as_ptr())) };
    }
}
fn dragging(hwnd: HWND) -> bool {
    let capture = unsafe { GetCapture() };
    capture == control(hwnd, MASTER)
        || capture == control(hwnd, MASTER_MUTE)
        || (0..VISIBLE).any(|i| {
            [2, 3]
                .iter()
                .any(|j| capture == control(hwnd, FIRST + i as i32 * 10 + j))
        })
}
impl Context {
    fn new(demo: bool, latest: Snapshot) -> Self {
        let mut context = Self::default();
        context.demo = demo;
        context.latest = latest;
        context
    }
    fn update(&mut self, hwnd: HWND) {
        if dragging(hwnd) || !self.demo && self.latest.revision < self.sent as u64 {
            return;
        }
        let rows = groups(&self.latest.sessions);
        let focused = unsafe { GetFocus() };
        let changed = self.shown.generation != self.latest.generation
            || rows
                .iter()
                .map(|g| &g.ids)
                .ne(self.rows.iter().map(|g| &g.ids));
        if changed
            && (0..VISIBLE).any(|i| {
                [2, 3]
                    .iter()
                    .any(|j| focused == control(hwnd, FIRST + i as i32 * 10 + j))
            })
        {
            let _ = unsafe { SetFocus(Some(control(hwnd, BACK as i32))) };
        }
        self.shown = self.latest.clone();
        text(
            hwnd,
            907,
            if self.shown.device.is_empty() {
                "Salida predeterminada de Windows"
            } else {
                &self.shown.device
            },
        );
        self.rows = rows;
        self.offset = self.offset.min(self.rows.len().saturating_sub(VISIBLE));
        let ready = self.shown.volume.is_some();
        Self::level(
            hwnd,
            MASTER,
            MASTER_VALUE,
            MASTER_MUTE,
            self.shown.volume.unwrap_or(0),
            self.shown.muted,
            ready,
        );
        let _ = crate::dialog_theme::accessible_name(
            hwnd,
            MASTER_MUTE,
            if self.shown.muted {
                "Activar sonido general"
            } else {
                "Silenciar sonido general"
            },
        );
        text(
            hwnd,
            EMPTY,
            if ready {
                "Abre una app y reproduce audio para verla aquí."
            } else {
                "Conecta una salida de audio para usar el mezclador."
            },
        );
        crate::controls::visibility(control(hwnd, EMPTY), self.rows.is_empty());
        text(
            hwnd,
            STATUS,
            self.shown.error.as_deref().unwrap_or(if self.demo {
                "Demostración · no cambia el sonido del equipo"
            } else {
                "Apps con audio · cambios aplicados en Windows"
            }),
        );
        for slot in 0..VISIBLE {
            let id = FIRST + slot as i32 * 10;
            let row = self.rows.get(self.offset + slot).cloned();
            for j in 0..5 {
                crate::controls::visibility(control(hwnd, id + j), row.is_some());
            }
            if let Some(row) = row {
                let caption = if row.mixed {
                    format!("{} · niveles distintos", row.name)
                } else {
                    row.name.clone()
                };
                text(hwnd, id + 1, &caption);
                if changed {
                    let _ = crate::dialog_theme::accessible_name(
                        hwnd,
                        id + 2,
                        &format!("Volumen de {}", row.name),
                    );
                }
                Self::level(hwnd, id + 2, id + 4, id + 3, row.volume, row.muted, true);
                let _ = crate::dialog_theme::accessible_name(
                    hwnd,
                    id + 3,
                    &format!(
                        "{} sonido de {}",
                        if row.muted { "Activar" } else { "Silenciar" },
                        row.name
                    ),
                );
                if let Some(path) = &row.path {
                    self.icons.entry(path.clone()).or_insert_with(|| {
                        let mut info = SHFILEINFOW::default();
                        let path: Vec<_> = path
                            .as_os_str()
                            .to_string_lossy()
                            .encode_utf16()
                            .chain(Some(0))
                            .collect();
                        let found = unsafe {
                            SHGetFileInfoW(
                                PCWSTR(path.as_ptr()),
                                FILE_FLAGS_AND_ATTRIBUTES(0),
                                Some(&mut info),
                                std::mem::size_of::<SHFILEINFOW>() as u32,
                                SHGFI_ICON | SHGFI_LARGEICON,
                            )
                        };
                        if found == 0 || info.hIcon.is_invalid() {
                            None
                        } else {
                            Some(info.hIcon)
                        }
                    });
                }
                if changed {
                    let _ = unsafe { InvalidateRect(Some(control(hwnd, id)), None, false) };
                }
            }
        }
        let info = SCROLLINFO {
            cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
            nMin: 0,
            nMax: self.rows.len().saturating_sub(1) as i32,
            nPage: VISIBLE as u32,
            nPos: self.offset as i32,
            ..Default::default()
        };
        unsafe {
            SetScrollInfo(control(hwnd, SCROLL), SB_CTL, &info, true);
        }
        crate::controls::visibility(control(hwnd, SCROLL), self.rows.len() > VISIBLE);
        if focused == control(hwnd, SCROLL) && self.rows.len() <= VISIBLE {
            let _ = unsafe { SetFocus(Some(control(hwnd, MASTER))) };
        }
        self.dirty.set(true);
    }
    fn level(
        hwnd: HWND,
        slider: i32,
        value: i32,
        mute: i32,
        level: u8,
        muted: bool,
        enabled: bool,
    ) {
        text(hwnd, value, &format!("{level} %"));
        text(hwnd, mute, if muted { "Activar" } else { "Silenciar" });
        let _ = unsafe { EnableWindow(control(hwnd, slider), enabled) };
        let _ = unsafe { EnableWindow(control(hwnd, mute), enabled) };
        if unsafe { SendMessageW(control(hwnd, slider), TBM_GETPOS, None, None) }.0
            != level as isize
        {
            unsafe {
                SendMessageW(
                    control(hwnd, slider),
                    TBM_SETPOS,
                    Some(WPARAM(1)),
                    Some(LPARAM(level as isize)),
                );
            }
        }
    }
    fn target(&self, id: i32) -> Option<(Target, bool)> {
        let ids = if id == MASTER || id == MASTER_MUTE {
            vec![]
        } else {
            self.rows
                .get(self.offset + (id - FIRST) as usize / 10)?
                .ids
                .clone()
        };
        let muted = if ids.is_empty() {
            self.shown.muted
        } else {
            self.rows
                .get(self.offset + (id - FIRST) as usize / 10)?
                .muted
        };
        Some((
            Target {
                generation: self.shown.generation,
                ids,
            },
            muted,
        ))
    }
    fn change(&mut self, target: Target, change: Change) {
        if !self.demo && (!self.active || self.worker.is_none()) {
            return;
        }
        self.sent += 1;
        match change {
            Change::Mute(muted) if target.ids.is_empty() => self.shown.muted = muted,
            Change::Mute(muted) => {
                if let Some(row) = self.rows.iter_mut().find(|r| r.ids == target.ids) {
                    row.muted = muted;
                }
            }
            _ => {}
        }
        if let Some(worker) = &self.worker {
            worker.change(self.sent as u64, target, change);
        } else if self.demo {
            if target.ids.is_empty() {
                match change {
                    Change::Volume(v) => self.latest.volume = Some(v),
                    Change::Mute(v) => self.latest.muted = v,
                }
            } else {
                for session in self
                    .latest
                    .sessions
                    .iter_mut()
                    .filter(|s| target.ids.contains(&s.id))
                {
                    match change {
                        Change::Volume(v) => session.volume = v,
                        Change::Mute(v) => session.muted = v,
                    }
                }
            }
        }
    }
    fn scroll(&mut self, hwnd: HWND, offset: usize) {
        if dragging(hwnd) || !self.demo && self.latest.revision < self.sent as u64 {
            return;
        }
        let old = self.offset;
        self.offset = offset.min(self.rows.len().saturating_sub(VISIBLE));
        if old != self.offset {
            // Fixed controls get their labels, accessible names and targets together.
            self.shown.generation = u64::MAX;
            self.update(hwnd);
        }
    }
}
unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> isize {
    unsafe {
        if message == WM_DRAWITEM && l.0 != 0 {
            let item = &*(l.0 as *const DRAWITEMSTRUCT);
            let id = item.CtlID as i32;
            if id >= FIRST && id < FIRST + VISIBLE as i32 * 10 && (id - FIRST) % 10 == 0 {
                let context = GetWindowLongPtrW(hwnd, USER) as *const Context;
                if !context.is_null() {
                    paint_icon(item, &*context);
                    return 1;
                }
            }
        }
        if message == WM_NOTIFY && l.0 != 0 {
            let header = &*(l.0 as *const NMHDR);
            let id = header.idFrom as i32;
            let slider = id == MASTER
                || (id >= FIRST && id < FIRST + VISIBLE as i32 * 10 && (id - FIRST) % 10 == 2);
            if header.code == NM_CUSTOMDRAW && slider && !crate::dialog_theme::high_contrast() {
                let context = GetWindowLongPtrW(hwnd, USER) as *const Context;
                let embedded = !context.is_null() && (*context).embedded;
                let value = crate::controls::draw_slider_on(
                    &*(l.0 as *const NMCUSTOMDRAW),
                    if embedded { None } else { Some(0x1c1d22) },
                )
                .0;
                SetWindowLongPtrW(hwnd, WINDOW_LONG_PTR_INDEX(DWLP_MSGRESULT as i32), value);
                return 1;
            }
        }
        if let Some(result) = crate::dialog_theme::message(hwnd, message, w, l) {
            let context = GetWindowLongPtrW(hwnd, USER) as *const Context;
            if !context.is_null() && (*context).embedded {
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
                if message == WM_CTLCOLORDLG {
                    SetDCBrushColor(HDC(w.0 as *mut _), crate::controls::rgb(crate::draw::BACK));
                }
            }
            return result;
        }
        if message == WM_INITDIALOG {
            SetWindowLongPtrW(hwnd, USER, l.0);
            crate::dialog_theme::apply(hwnd, -1);
            let context = &mut *(l.0 as *mut Context);
            let font = SendMessageW(control(hwnd, 906), WM_GETFONT, None, None);
            let mut info = LOGFONTW::default();
            if GetObjectW(
                HGDIOBJ(font.0 as *mut _),
                std::mem::size_of::<LOGFONTW>() as i32,
                Some((&mut info as *mut LOGFONTW).cast()),
            ) > 0
            {
                info.lfHeight = info.lfHeight * 13 / 10;
                info.lfWeight = 600;
                context.heading = CreateFontIndirectW(&info);
                if !context.heading.is_invalid() {
                    SendMessageW(
                        control(hwnd, 906),
                        WM_SETFONT,
                        Some(WPARAM(context.heading.0 as usize)),
                        Some(LPARAM(1)),
                    );
                }
            }
            for id in std::iter::once(MASTER).chain((0..VISIBLE).map(|i| FIRST + i as i32 * 10 + 2))
            {
                SendMessageW(
                    control(hwnd, id),
                    TBM_SETRANGE,
                    Some(WPARAM(1)),
                    Some(LPARAM(100 << 16)),
                );
                SendMessageW(control(hwnd, id), TBM_SETPAGESIZE, None, Some(LPARAM(5)));
                let _ = crate::controls::buffer_native(control(hwnd, id));
                let _ = SetWindowSubclass(control(hwnd, id), Some(slider_events), 86, 0);
                let _ = crate::dialog_theme::accessible_name(hwnd, id, "Volumen de aplicación");
            }
            let _ = crate::dialog_theme::accessible_name(
                hwnd,
                MASTER,
                "Volumen general de la salida de audio",
            );
            let _ = crate::dialog_theme::accessible_name(
                hwnd,
                SCROLL,
                "Desplazar la lista de aplicaciones",
            );
            for id in
                std::iter::once(MASTER_MUTE).chain((0..VISIBLE).map(|i| FIRST + i as i32 * 10 + 3))
            {
                let _ = SetWindowSubclass(control(hwnd, id), Some(slider_events), 86, 0);
            }
            context.shown.generation = u64::MAX;
            context.update(hwnd);
            return 1;
        }
        let context = GetWindowLongPtrW(hwnd, USER) as *mut Context;
        if context.is_null() {
            return 0;
        }
        let context = &mut *context;
        if message == ACTIVE {
            let active = w.0 != 0;
            if active != context.active {
                context.active = active;
                if !active {
                    if dragging(hwnd) {
                        SendMessageW(GetCapture(), WM_CANCELMODE, None, None);
                        let _ = ReleaseCapture();
                    }
                    context.worker = None;
                } else if !context.demo {
                    // Worker restarts reset the serial and device-generation scope.
                    context.sent = 0;
                    context.latest = Snapshot::default();
                    context.shown = Snapshot::default();
                    match Worker::new(hwnd) {
                        Ok(worker) => context.worker = Some(worker),
                        Err(_) => {
                            context.latest.error =
                                Some("No se pudo iniciar el mezclador. Vuelve a abrirlo.".into())
                        }
                    }
                }
                context.shown.generation = u64::MAX;
                context.update(hwnd);
            }
            return 1;
        }
        if message == RESUME {
            context.update(hwnd);
            return 1;
        }
        if message == WM_CLOSE
            || message == WM_COMMAND
                && [IDCANCEL.0 as usize, BACK as usize].contains(&(w.0 & 0xffff))
        {
            context.worker = None;
            context.active = false;
            if context.embedded {
                let _ = PostMessageW(
                    Some(context.owner),
                    WM_COMMAND,
                    WPARAM(BACK as usize),
                    LPARAM(0),
                );
            } else {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            return 1;
        }
        if message == crate::mixer_audio::UPDATED {
            if let Some(worker) = &context.worker {
                context.latest = worker.take();
                context.update(hwnd);
            }
            return 1;
        }
        if message == WM_HSCROLL {
            let slider = HWND(l.0 as *mut _);
            let id = GetDlgCtrlID(slider);
            if id == MASTER
                || (id >= FIRST && (id - FIRST) % 10 == 2 && id < FIRST + VISIBLE as i32 * 10)
            {
                let code = (w.0 & 0xffff) as u32;
                if code != TB_ENDTRACK {
                    let level = SendMessageW(slider, TBM_GETPOS, None, None).0.clamp(0, 100) as u8;
                    if let Some((target, _)) = context.target(id) {
                        context.change(target, Change::Volume(level));
                    }
                    text(
                        hwnd,
                        if id == MASTER { MASTER_VALUE } else { id + 2 },
                        &format!("{level} %"),
                    );
                }
                if context.demo || code == TB_ENDTRACK {
                    context.update(hwnd);
                }
                if code == TB_ENDTRACK {
                    let _ = PostMessageW(Some(hwnd), RESUME, WPARAM(0), LPARAM(0));
                }
                return 1;
            }
        }
        if message == WM_COMMAND {
            let id = (w.0 & 0xffff) as i32;
            if (id == MASTER_MUTE
                || (id >= FIRST && (id - FIRST) % 10 == 3 && id < FIRST + VISIBLE as i32 * 10))
                && w.0 >> 16 == BN_CLICKED as usize
            {
                if let Some((target, muted)) = context.target(id) {
                    context.change(target, Change::Mute(!muted));
                    text(hwnd, id, if muted { "Silenciar" } else { "Activar" });
                }
                if context.demo {
                    context.update(hwnd);
                }
                return 1;
            }
        }
        if message == WM_VSCROLL && HWND(l.0 as *mut _) == control(hwnd, SCROLL) {
            let code = SCROLLBAR_COMMAND((w.0 & 0xffff) as i32);
            let next = match code {
                SB_LINEUP => context.offset.saturating_sub(1),
                SB_LINEDOWN => context.offset + 1,
                SB_PAGEUP => context.offset.saturating_sub(VISIBLE),
                SB_PAGEDOWN => context.offset + VISIBLE,
                SB_TOP => 0,
                SB_BOTTOM => context.rows.len(),
                SB_THUMBTRACK | SB_THUMBPOSITION => {
                    let mut info = SCROLLINFO {
                        cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
                        fMask: SIF_TRACKPOS,
                        ..Default::default()
                    };
                    let _ = GetScrollInfo(control(hwnd, SCROLL), SB_CTL, &mut info);
                    info.nTrackPos.max(0) as usize
                }
                _ => context.offset,
            };
            context.scroll(hwnd, next);
            return 1;
        }
        if message == WM_MOUSEWHEEL {
            let delta = (w.0 >> 16) as i16;
            let next = if delta > 0 {
                context.offset.saturating_sub(1)
            } else {
                context.offset + 1
            };
            context.scroll(hwnd, next);
            return 1;
        }
        if message == WM_DESTROY {
            context.worker = None;
        }
        if message == WM_NCDESTROY {
            SetWindowLongPtrW(hwnd, USER, 0);
        }
        0
    }
}
fn paint_icon(item: &DRAWITEMSTRUCT, context: &Context) {
    let slot = (item.CtlID as i32 - FIRST) as usize / 10;
    let Some(row) = context.rows.get(context.offset + slot) else {
        return;
    };
    unsafe {
        let dc = item.hDC;
        let saved = SaveDC(dc);
        crate::controls::paint_backdrop(item.hwndItem, dc, &item.rcItem);
        let dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(item.hwndItem).max(96);
        let s = |v| crate::controls::scale(v, dpi);
        let size = s(24);
        let x = item.rcItem.left + (item.rcItem.right - item.rcItem.left - size) / 2;
        let y = item.rcItem.top + (item.rcItem.bottom - item.rcItem.top - size) / 2;
        let icon = row
            .path
            .as_ref()
            .and_then(|path| context.icons.get(path))
            .copied()
            .flatten();
        if let Some(icon) = icon
            && DrawIconEx(dc, x, y, icon, size, size, 0, None, DI_NORMAL).is_ok()
        {
            let _ = RestoreDC(dc, saved);
            return;
        }
        // Missing executables and system sessions use a transparent audio glyph.
        let ink = if crate::dialog_theme::high_contrast() {
            GetSysColor(COLOR_WINDOWTEXT)
        } else {
            crate::controls::rgb(0xc8cad3).0
        };
        let pen = CreatePen(PS_SOLID, s(2).max(1), COLORREF(ink));
        SelectObject(dc, pen.into());
        SelectObject(dc, GetStockObject(NULL_BRUSH));
        if row.name == "Sonidos del sistema" {
            let points = [
                POINT {
                    x: x + s(3),
                    y: y + s(9),
                },
                POINT {
                    x: x + s(7),
                    y: y + s(9),
                },
                POINT {
                    x: x + s(12),
                    y: y + s(5),
                },
                POINT {
                    x: x + s(12),
                    y: y + s(19),
                },
                POINT {
                    x: x + s(7),
                    y: y + s(15),
                },
                POINT {
                    x: x + s(3),
                    y: y + s(15),
                },
                POINT {
                    x: x + s(3),
                    y: y + s(9),
                },
            ];
            let _ = Polyline(dc, &points);
            let _ = Arc(
                dc,
                x + s(10),
                y + s(5),
                x + s(21),
                y + s(19),
                x + s(17),
                y + s(5),
                x + s(17),
                y + s(19),
            );
        } else {
            let _ = MoveToEx(dc, x + s(8), y + s(17), None);
            let _ = LineTo(dc, x + s(8), y + s(6));
            let _ = LineTo(dc, x + s(19), y + s(3));
            let _ = LineTo(dc, x + s(19), y + s(14));
            SelectObject(dc, GetStockObject(DC_BRUSH));
            SetDCBrushColor(dc, COLORREF(ink));
            let _ = Ellipse(dc, x + s(3), y + s(14), x + s(9), y + s(20));
            let _ = Ellipse(dc, x + s(14), y + s(11), x + s(20), y + s(17));
        }
        let _ = RestoreDC(dc, saved);
        let _ = DeleteObject(pen.into());
    }
}
unsafe extern "system" fn slider_events(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        if message == WM_CAPTURECHANGED
            && let Ok(parent) = GetParent(hwnd)
        {
            let _ = PostMessageW(Some(parent), RESUME, WPARAM(0), LPARAM(0));
        }
        if message == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(slider_events), id);
        }
        DefSubclassProc(hwnd, message, w, l)
    }
}
fn template() -> Vec<u32> {
    fn dword(out: &mut Vec<u16>, value: u32) {
        out.extend([value as u16, (value >> 16) as u16]);
    }
    fn text(out: &mut Vec<u16>, value: &str) {
        out.extend(value.encode_utf16().chain(Some(0)));
    }
    let mut items = vec![
        (906, "STATIC", 0, "Mezclador"),
        (BACK as i32, "BUTTON", WS_TABSTOP.0, "Volver"),
        (
            907,
            "STATIC",
            SS_ENDELLIPSIS.0,
            "Salida predeterminada de Windows",
        ),
        (908, "STATIC", 0, "General"),
        (MASTER_VALUE, "STATIC", SS_RIGHT.0, "0 %"),
        (
            MASTER,
            "msctls_trackbar32",
            WS_TABSTOP.0 | TBS_NOTICKS,
            "Volumen general",
        ),
        (MASTER_MUTE, "BUTTON", WS_TABSTOP.0, "Silenciar"),
        (EMPTY, "STATIC", 0, ""),
        (SCROLL, "SCROLLBAR", SBS_VERT as u32 | WS_TABSTOP.0, ""),
        (STATUS, "STATIC", SS_ENDELLIPSIS.0, ""),
    ];
    for slot in 0..VISIBLE {
        let id = FIRST + slot as i32 * 10;
        items.extend([
            (id, "STATIC", SS_OWNERDRAW.0, ""),
            (id + 1, "STATIC", SS_ENDELLIPSIS.0, ""),
            (id + 4, "STATIC", SS_RIGHT.0, ""),
            (id + 2, "msctls_trackbar32", WS_TABSTOP.0 | TBS_NOTICKS, ""),
            (id + 3, "BUTTON", WS_TABSTOP.0, "Silenciar"),
        ]);
    }
    let mut out = vec![];
    dword(&mut out, WS_POPUP.0 | DS_SETFONT as u32 | WS_CLIPCHILDREN.0);
    dword(&mut out, 0);
    out.extend([items.len() as u16, 0, 0, 338, 180, 0, 0]);
    text(&mut out, "Nunvi · Mezclador");
    out.push(10);
    text(&mut out, "Segoe UI");
    for (id, class, style, caption) in items {
        if !out.len().is_multiple_of(2) {
            out.push(0);
        }
        dword(&mut out, style | WS_CHILD.0 | WS_VISIBLE.0);
        dword(&mut out, 0);
        out.extend([0, 0, 1, 1, id as u16]);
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
fn fixture(count: usize) -> Snapshot {
    let names = [
        "Spotify",
        "Microsoft Edge",
        "Discord",
        "VLC media player",
        "Un nombre de aplicación muy largo para comprobar sus límites",
        "Sonidos del sistema",
        "Firefox",
    ];
    Snapshot {
        generation: 1,
        revision: 0,
        device: "Altavoces · salida predeterminada".into(),
        volume: Some(62),
        muted: false,
        error: None,
        sessions: names
            .iter()
            .take(count)
            .enumerate()
            .map(|(i, name)| Session {
                id: i.to_string(),
                app: name.to_string(),
                name: name.to_string(),
                path: None,
                source_id: None,
                volume: (90 - i * 9) as u8,
                muted: i == 2,
            })
            .collect(),
    }
}
fn hidden(context: &mut Context) -> Result<HWND> {
    let template = template();
    unsafe {
        InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_BAR_CLASSES,
        })
        .ok()?;
        let hwnd = CreateDialogIndirectParamW(
            Some(HINSTANCE(GetModuleHandleW(None)?.0)),
            template.as_ptr().cast(),
            None,
            Some(procedure),
            LPARAM(context as *mut _ as isize),
        )?;
        SetWindowPos(hwnd, None, 0, 0, 520, 274, SWP_NOZORDER | SWP_NOACTIVATE)?;
        arrange(hwnd, 96)?;
        Ok(hwnd)
    }
}
pub fn render(path: &Path, empty: bool) -> Result<()> {
    let mut context = Context::new(true, fixture(if empty { 0 } else { 7 }));
    let hwnd = hidden(&mut context)?;
    let result = crate::dialog_theme::export(hwnd, path);
    let _ = unsafe { DestroyWindow(hwnd) };
    result
}
pub fn check() -> Result<()> {
    let mut context = Context::new(true, fixture(7));
    let hwnd = hidden(&mut context)?;
    let result = (|| -> Result<()> {
        unsafe {
            assert!(!IsWindowVisible(hwnd).as_bool());
            assert!(context.worker.is_none());
            assert_eq!(context.sent, 0);
            assert_eq!(context.rows.len(), 7);
            assert_ne!(
                GetWindowLongPtrW(control(hwnd, SCROLL), GWL_STYLE) as u32 & WS_TABSTOP.0,
                0
            );
            let first = context.target(FIRST + 2).unwrap().0;
            SendMessageW(
                hwnd,
                WM_VSCROLL,
                Some(WPARAM(SB_BOTTOM.0 as usize)),
                Some(LPARAM(control(hwnd, SCROLL).0 as isize)),
            );
            assert_eq!(context.offset, 7 - VISIBLE);
            assert_ne!(context.target(FIRST + 2).unwrap().0, first);
            crate::dialog_theme::check_accessible_name(
                hwnd,
                FIRST + 2,
                &format!("Volumen de {}", context.rows[7 - VISIBLE].name),
            )?;
            context.scroll(hwnd, 0);
            let target = context.target(FIRST + 3).unwrap().0;
            let level = context
                .latest
                .sessions
                .iter()
                .find(|s| target.ids.contains(&s.id))
                .unwrap()
                .volume;
            SendMessageW(control(hwnd, FIRST + 3), BM_CLICK, None, None);
            assert_eq!(
                context
                    .latest
                    .sessions
                    .iter()
                    .find(|s| target.ids.contains(&s.id))
                    .unwrap()
                    .volume,
                level
            );
            assert_eq!(context.sent, 1);
            crate::dialog_theme::check_accessible_name(
                hwnd,
                FIRST + 3,
                &format!("Silenciar sonido de {}", context.rows[0].name),
            )?;
            // A queued write must not let scrolling reassign controls before its acknowledgement.
            context.demo = false;
            let before = context.target(FIRST + 2).unwrap().0;
            context.scroll(hwnd, 3);
            assert_eq!(context.offset, 0);
            assert_eq!(context.target(FIRST + 2).unwrap().0, before);
            context.latest.revision = context.sent as u64;
            context.update(hwnd);
            context.demo = true;
            let mut bounds = RECT::default();
            GetClientRect(hwnd, &mut bounds)?;
            let mut child = GetWindow(hwnd, GW_CHILD).ok();
            while let Some(item) = child {
                let mut rect = RECT::default();
                GetWindowRect(item, &mut rect)?;
                MapWindowPoints(
                    None,
                    Some(hwnd),
                    std::slice::from_raw_parts_mut((&mut rect as *mut RECT).cast::<POINT>(), 2),
                );
                assert!(
                    rect.left >= 0
                        && rect.top >= 0
                        && rect.right <= bounds.right
                        && rect.bottom <= bounds.bottom,
                    "Mixer control overflows"
                );
                child = GetWindow(item, GW_HWNDNEXT).ok();
            }
            context.latest.sessions.clear();
            context.update(hwnd);
            assert!(context.rows.is_empty());
            assert_eq!(context.offset, 0);
            Ok(())
        }
    })();
    let _ = unsafe { DestroyWindow(hwnd) };
    result?;
    check_embedded()
}
fn check_embedded() -> Result<()> {
    unsafe {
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
            let mut panel = embedded(owner, true)?;
            let hwnd = panel.hwnd();
            assert_eq!(GetParent(hwnd)?, owner);
            assert_eq!(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_POPUP.0, 0);
            assert!(panel.context.worker.is_none());
            crate::dialog_theme::check_embedded_backdrop(owner, hwnd, 906)?;
            for width in [584, 672, 760] {
                for dpi in [96, 144, 192] {
                    let s = |value| crate::controls::scale(value, dpi);
                    panel.layout(s(width), s(352), dpi)?;
                    let mut bounds = RECT::default();
                    GetClientRect(hwnd, &mut bounds)?;
                    assert_eq!((bounds.right, bounds.bottom), (s(width - 64), s(274)));
                    let mut item = GetWindow(hwnd, GW_CHILD).ok();
                    while let Some(child) = item {
                        let mut rect = RECT::default();
                        GetWindowRect(child, &mut rect)?;
                        MapWindowPoints(
                            None,
                            Some(hwnd),
                            std::slice::from_raw_parts_mut(
                                (&mut rect as *mut RECT).cast::<POINT>(),
                                2,
                            ),
                        );
                        assert!(
                            rect.left >= 0
                                && rect.top >= 0
                                && rect.right <= bounds.right
                                && rect.bottom <= bounds.bottom,
                            "Embedded mixer control overflows at {dpi} DPI"
                        );
                        item = GetWindow(child, GW_HWNDNEXT).ok();
                    }
                    for slot in 0..VISIBLE {
                        let icon = control(hwnd, FIRST + slot as i32 * 10);
                        let mut rect = RECT::default();
                        GetClientRect(icon, &mut rect)?;
                        assert_eq!((rect.right, rect.bottom), (s(32), s(32)));
                        assert_eq!(
                            GetWindowLongPtrW(icon, GWL_STYLE) as u32 & SS_TYPEMASK.0,
                            SS_OWNERDRAW.0
                        );
                    }
                }
            }
            panel.show(true);
            assert!(panel.context.active);
            assert!(
                panel.context.worker.is_none(),
                "Demo must never connect to live audio"
            );
            assert!(panel.take_updates());
            assert!(!panel.take_updates());
            panel.show(false);
            assert!(!panel.context.active);
            assert!(panel.context.worker.is_none());
            panel.show(true);
            SendMessageW(control(hwnd, BACK as i32), BM_CLICK, None, None);
            let mut message = MSG::default();
            assert!(
                PeekMessageW(&mut message, Some(owner), WM_COMMAND, WM_COMMAND, PM_REMOVE)
                    .as_bool()
            );
            assert_eq!(message.wParam.0, BACK as usize);
            assert!(
                IsWindow(Some(hwnd)).as_bool(),
                "Back must preserve the embedded panel"
            );
            Ok(())
        })();
        let _ = DestroyWindow(owner);
        result
    }
}
