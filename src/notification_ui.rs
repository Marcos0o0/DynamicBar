use crate::notification_provider::{Installation, MESSAGE, Worker};
use dynamicbar_native_preview::notifications::History;
use dynamicbar_native_preview::shelf::Item;
use std::{
    cell::RefCell,
    time::{Duration, Instant},
};
use windows::{
    UI::Notifications::Management::{
        UserNotificationListener, UserNotificationListenerAccessStatus,
    },
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{
                DRAWITEMSTRUCT, EM_GETFIRSTVISIBLELINE, EM_GETLINECOUNT, EM_GETSEL, EM_LINESCROLL,
                EM_SETCUEBANNER, EM_SETLIMITTEXT, EM_SETSEL, ShowScrollBar,
            },
            Input::KeyboardAndMouse::EnableWindow,
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, Result, w},
};
use windows_future::{AsyncStatus, IAsyncOperation};
thread_local! {static STATE:RefCell<State>=RefCell::new(State::default());static VIEW:RefCell<Option<HWND>>=const{RefCell::new(None)};}
const LIST: i32 = 1101;
const CONTENT: i32 = 1102;
const STATUS: i32 = 1103;
const ACTIVATE: i32 = 1104;
const PRIVACY: i32 = 1105;
const READ: i32 = 1106;
const REMOVE: i32 = 1107;
const CLEAR: i32 = 1108;
const MUTE: i32 = 1109;
const UNMUTE: i32 = 1110;
const SHOW: i32 = 1111;
const SEARCH: i32 = 1112;
const PENDING: i32 = 1113;
const SAVE: i32 = 1114;
const READ_ALL: i32 = 1115;
const BACK: i32 = 1124;
const DETAIL_APP: i32 = 1125;
const DETAIL_TITLE: i32 = 1126;
const DETAIL_LOGO: i32 = 1127;
const OPEN_DETAIL: i32 = 1128;
const RESET_FILTERS: i32 = 1129;
const USER: WINDOW_LONG_PTR_INDEX = WINDOW_LONG_PTR_INDEX(2 * std::mem::size_of::<isize>() as i32);
pub const EMBED_SAVE_MESSAGE: u32 = WM_APP + 71;
pub const EMBED_CLOSE_MESSAGE: u32 = WM_APP + 73;
struct State {
    history: History,
    worker: Option<Worker>,
    status: &'static str,
    request: Option<(
        IAsyncOperation<UserNotificationListenerAccessStatus>,
        Instant,
    )>,
    suppressed: bool,
    permission_attempted: bool,
    installation: Option<Installation>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            history: History::default(),
            worker: None,
            status: "Pausado · pulsa Activar para solicitar acceso a Windows",
            request: None,
            suppressed: false,
            permission_attempted: false,
            installation: None,
        }
    }
}
struct Context {
    owner: HWND,
    demo: bool,
    embedded: bool,
    dpi: u32,
    ids: Vec<(u32, String, i64)>,
    reveal: bool,
    reading: bool,
    pending_only: bool,
    saved: Option<Item>,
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
        reveal: false,
        reading: false,
        pending_only: false,
        saved: None,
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
    pub fn set_privacy(&self, private: bool) {
        let changed = STATE.with(|state| {
            let mut state = state.borrow_mut();
            if state.history.private == private {
                return false;
            }
            state.history.private = private;
            state.history.dismiss_preview();
            true
        });
        if changed {
            unsafe {
                SendMessageW(self.hwnd, WM_APP + 62, None, None);
            }
        }
    }
    pub fn configure_capture(&self, enabled: bool, request_permission: bool) {
        if self.context.demo {
            return;
        }
        if !enabled {
            cancel_request(self.hwnd);
            STATE.with(|s| {
                let mut s = s.borrow_mut();
                s.worker = None;
                s.history.dismiss_preview();
                s.permission_attempted = false;
                s.status = "Recepción desactivada en Ajustes";
            });
            return;
        }
        let ready = STATE.with(|s| {
            let s = s.borrow();
            s.worker.is_some() || s.request.is_some()
        });
        if ready {
            return;
        }
        let allowed = UserNotificationListener::Current()
            .and_then(|l| l.GetAccessStatus())
            .ok()
            == Some(UserNotificationListenerAccessStatus::Allowed);
        let attempted = STATE.with(|s| s.borrow().permission_attempted);
        if allowed || request_permission {
            STATE.with(|s| s.borrow_mut().permission_attempted = true);
            activate(self.hwnd, self.context.owner);
        } else if !attempted {
            STATE.with(|s| {
                s.borrow_mut().status = "Abre Notificaciones para conceder el permiso de Windows"
            });
        }
    }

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
            for id in [1120, 1121, IDCANCEL.0, MUTE, CLEAR, READ_ALL] {
                let _ = ShowWindow(GetDlgItem(Some(self.hwnd), id)?, SW_HIDE);
            }
            SendMessageW(
                GetDlgItem(Some(self.hwnd), LIST)?,
                LB_SETITEMHEIGHT,
                Some(WPARAM(0)),
                Some(LPARAM(s(64) as isize)),
            );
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
        }
        arrange(self.hwnd, &self.context)?;
        Ok(())
    }

    pub fn show(&self, visible: bool) {
        unsafe {
            let active = VIEW.with(|view| *view.borrow() == Some(self.hwnd));
            if visible && !active {
                VIEW.set(Some(self.hwnd));
                STATE.with(|s| s.borrow_mut().history.dismiss_preview());
                // Returning to Notificaciones requires revealing private content again.
                SendMessageW(self.hwnd, WM_APP + 62, None, None);
            } else if !visible && active {
                (*(GetWindowLongPtrW(self.hwnd, USER) as *mut Context)).reading = false;
                clear_view(self.hwnd);
                SendMessageW(self.hwnd, WM_APP + 62, None, None);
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
        if query(self.hwnd).is_empty() {
            false
        } else {
            set(self.hwnd, SEARCH, "");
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

fn reception_action(demo: bool, state: &State) -> (&'static str, bool) {
    if state.request.is_some() {
        ("Esperando permiso…", false)
    } else if state.worker.is_some() {
        ("Pausar recepción", !demo)
    } else {
        ("Activar recepción…", !demo)
    }
}

fn choose_more(hwnd: HWND, c: &Context) -> Option<i32> {
    let key = selected(hwnd, c);
    let selected = key.is_some() && (!c.embedded || c.reading);
    let (any, unread, private, _action_label, _action_enabled) = STATE.with(|s| {
        let s = s.borrow();
        (
            !s.history.entries.is_empty(),
            s.history.unread() > 0,
            s.history.private,
            reception_action(c.demo, &s).0,
            reception_action(c.demo, &s).1,
        )
    });
    unsafe {
        let control = GetDlgItem(Some(hwnd), UNMUTE).ok()?;
        let mut bounds = RECT::default();
        GetWindowRect(control, &mut bounds).ok()?;
        let menu = CreatePopupMenu().ok()?;
        for (id, label, enabled) in [
            (
                SAVE,
                w!("Guardar para después"),
                selected && (!private || c.reveal) && !c.demo,
            ),
            (REMOVE, w!("Descartar notificación"), selected),
            (
                PENDING,
                if c.pending_only {
                    w!("Mostrar todos")
                } else {
                    w!("Mostrar solo pendientes")
                },
                any,
            ),
            (READ_ALL, w!("Marcar todo leído"), unread),
            (MUTE, w!("Silenciar app seleccionada"), selected),
            (UNMUTE, w!("Restablecer apps silenciadas"), true),
            (CLEAR, w!("Vaciar lista…"), any),
        ] {
            let _ = AppendMenuW(
                menu,
                MF_STRING | if enabled { MF_ENABLED } else { MF_GRAYED },
                id as usize,
                label,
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
        .0 as i32;
        let _ = DestroyMenu(menu);
        if [SAVE, REMOVE, MUTE].contains(&choice)
            && key != crate::notification_ui::selected(hwnd, c)
        {
            return None;
        }
        [
            READ_ALL, MUTE, UNMUTE, CLEAR, SAVE, REMOVE, PENDING, PRIVACY, ACTIVATE,
        ]
        .contains(&choice)
        .then_some(choice)
    }
}
pub fn suppress(value: bool) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.suppressed = value;
        if value {
            s.history.dismiss_preview();
        }
    });
}
pub fn preview_logo() -> Option<std::sync::Arc<crate::media::Cover>> {
    STATE.with(|s| {
        crate::notification_provider::logo(s.borrow().history.preview_app_id(Instant::now())?)
    })
}
pub fn preview_started() -> Option<Instant> {
    STATE.with(|s| s.borrow().history.preview_started(Instant::now()))
}
pub fn summary() -> (usize, Option<(String, String)>, Option<u32>) {
    STATE.with(|s| {
        let s = s.borrow();
        let now = Instant::now();
        (
            s.history.unread(),
            s.history.preview(now),
            s.history.preview_delay(now),
        )
    })
}
pub fn receive() {
    let changed = STATE.with(|slot| {
        let mut s = slot.borrow_mut();
        let mut changed = false;
        while let Some(update) = s.worker.as_ref().and_then(Worker::take) {
            changed |= s.status != update.status || !update.available;
            s.status = update.status;
            let suppressed = s.suppressed;
            changed |= s.history.ingest(update.items, Instant::now(), suppressed);
            if !update.available {
                s.worker = None;
                s.history.dismiss_preview();
            }
        }
        changed
    });
    if changed {
        refresh_open();
    }
}
pub fn stop() {
    STATE.with(|slot| {
        *slot.borrow_mut() = State::default();
    });
    crate::notification_provider::clear_logos();
    LOGO_SURFACES.with(|cache| cache.borrow_mut().clear());
}
fn refresh_open() {
    VIEW.with(|v| {
        if let Some(hwnd) = *v.borrow() {
            let _ = unsafe { PostMessageW(Some(hwnd), WM_APP + 61, WPARAM(0), LPARAM(0)) };
        }
    });
}
fn set(hwnd: HWND, id: i32, value: &str) {
    let wide: Vec<_> = value.encode_utf16().chain(Some(0)).collect();
    unsafe {
        if let Ok(control) = GetDlgItem(Some(hwnd), id) {
            crate::controls::set_caption(control, PCWSTR(wide.as_ptr()));
        }
    }
}
fn selected(hwnd: HWND, c: &Context) -> Option<(u32, String, i64)> {
    let index =
        unsafe { SendMessageW(GetDlgItem(Some(hwnd), LIST).ok()?, LB_GETCURSEL, None, None).0 };
    (index >= 0)
        .then(|| c.ids.get(index as usize).cloned())
        .flatten()
}
fn query(hwnd: HWND) -> String {
    let mut text = [0u16; 201];
    let len = unsafe {
        GetDlgItem(Some(hwnd), SEARCH)
            .map(|control| GetWindowTextW(control, &mut text))
            .unwrap_or(0)
    }
    .max(0) as usize;
    String::from_utf16_lossy(&text[..len])
}
fn saved_selection(hwnd: HWND, c: &Context) -> Option<Item> {
    if c.demo {
        return None;
    }
    let key = selected(hwnd, c);
    STATE.with(|s| {
        let s = s.borrow();
        if s.history.private && !c.reveal {
            return None;
        }
        s.history
            .entries
            .iter()
            .find(|e| {
                key.as_ref() == Some(&(e.notice.id, e.notice.app_id.clone(), e.notice.created))
            })
            .and_then(|e| Item::text(&e.notice.saved_text()).ok())
    })
}
fn selection(hwnd: HWND, c: &Context) {
    let id = selected(hwnd, c);
    let content = STATE.with(|s| {
        let s = s.borrow();
        s.history.entries.iter().find(|e| {
            id.as_ref() == Some(&(e.notice.id, e.notice.app_id.clone(), e.notice.created))
        }).map(|e| {
            if s.history.private && !c.reveal {
                if c.embedded { "Contenido oculto. Puedes mostrarlo desde Ajustes → Uso.".into() }
                else { format!("{}\r\nContenido oculto. Puedes mostrarlo desde Ajustes → Uso.", e.notice.app) }
            } else {
                if c.embedded { if e.notice.body.is_empty() { "Sin texto adicional.".into() } else { e.notice.body.replace('\n', "\r\n") } }
                else { format!("{}\r\n{}\r\n\r\n{}", e.notice.app, e.notice.title, e.notice.body.replace('\n', "\r\n")) }
            }
        }).unwrap_or_else(|| {
            if !c.ids.is_empty() {
                "Selecciona una notificación para ver su contenido."
            } else if s.history.entries.is_empty() {
                if c.demo {
                    "Aquí leerás las notificaciones de tus aplicaciones. Esta demostración no recibe notificaciones de Windows."
                } else if s.request.is_some() {
                    "Esperando tu decisión en el permiso de Windows."
                } else if s.worker.is_some() {
                    "Esperando notificaciones nuevas. No se carga el historial anterior de Windows; las apps silenciadas no aparecen."
                } else if s.installation == Some(Installation::Unavailable) {
                    "No se pudo comprobar la instalación. Reabre Notificaciones para reintentar; no se ha solicitado permiso."
                } else {
                    if s.status=="Pausado · pulsa Activar para solicitar acceso a Windows" || s.status=="Recepción pausada · historial conservado en esta sesión" {
                        "La recepción está pausada. Activar recepción solicita acceso a Windows; no importa notificaciones anteriores."
                    } else {s.status}
                }
            } else if c.pending_only && s.history.unread() == 0 {
                if c.embedded { "No hay notificaciones sin leer. Ver todo recupera también las leídas." }
                else { "No hay notificaciones sin leer. Desactiva Solo sin leer para ver las leídas." }
            } else if c.pending_only {
                if c.embedded { "Prueba otra búsqueda o pulsa Ver todo para incluir también las leídas." }
                else { "Sin coincidencias. Cambia la búsqueda o desactiva Solo sin leer." }
            } else if s.history.private {
                "Sin coincidencias por aplicación. El contenido oculto no se incluye en la búsqueda. Esc limpia la búsqueda."
            } else if c.embedded {
                "Prueba otra búsqueda o pulsa Ver todo."
            } else {
                "Sin coincidencias. Cambia la búsqueda; Esc permite limpiarla."
            }.into()
        })
    });
    unsafe {
        if let Ok(control) = GetDlgItem(Some(hwnd), CONTENT) {
            let mut current = vec![0u16; GetWindowTextLengthW(control).max(0) as usize + 1];
            let len = GetWindowTextW(control, &mut current).max(0) as usize;
            if String::from_utf16_lossy(&current[..len]) != content {
                set(hwnd, CONTENT, &content);
            }
        }
    }
    if c.embedded {
        let header = STATE.with(|s| {
            let s = s.borrow();
            s.history
                .entries
                .iter()
                .find(|e| {
                    id.as_ref() == Some(&(e.notice.id, e.notice.app_id.clone(), e.notice.created))
                })
                .map(|e| {
                    (
                        e.notice.app.clone(),
                        if s.history.private && !c.reveal {
                            "Contenido oculto".to_owned()
                        } else if e.notice.title.is_empty() {
                            "Notificación".to_owned()
                        } else {
                            e.notice.title.clone()
                        },
                    )
                })
        });
        let (app, title) = header.unwrap_or_default();
        set(hwnd, DETAIL_APP, &app);
        set(hwnd, DETAIL_TITLE, &title);
    }
    let (unread, visible) = STATE.with(|s| {
        let s = s.borrow();
        (
            s.history
                .entries
                .iter()
                .find(|e| {
                    id.as_ref() == Some(&(e.notice.id, e.notice.app_id.clone(), e.notice.created))
                })
                .is_some_and(|e| e.unread),
            !s.history.private || c.reveal,
        )
    });
    set(
        hwnd,
        READ,
        if unread || id.is_none() {
            "Marcar leído"
        } else {
            "Marcar pendiente"
        },
    );
    unsafe {
        for control in [REMOVE, MUTE, SHOW, READ] {
            if let Ok(control) = GetDlgItem(Some(hwnd), control) {
                let _ = EnableWindow(control, id.is_some());
            }
        }
        if let Ok(control) = GetDlgItem(Some(hwnd), SAVE) {
            let _ = EnableWindow(control, id.is_some() && visible && !c.demo);
        }
    }
    let _ = arrange(hwnd, c);
}
fn arrange(hwnd: HWND, c: &Context) -> Result<()> {
    if !c.embedded {
        return Ok(());
    }
    let s = |v| crate::controls::scale(v, c.dpi.max(96));
    unsafe {
        let mut bounds = RECT::default();
        GetClientRect(hwnd, &mut bounds)?;
        let (width, height) = (bounds.right, bounds.bottom);
        let empty = c.ids.is_empty();
        let reading = c.reading && selected(hwnd, c).is_some();
        let (receiving, waiting) = STATE.with(|slot| {
            let state = slot.borrow();
            (state.worker.is_some(), state.request.is_some())
        });
        let status = !empty && !reading && !receiving && !c.demo;
        let filtered = !query(hwnd).trim().is_empty() || c.pending_only;
        for id in [
            1121, IDCANCEL.0, MUTE, CLEAR, READ_ALL, PRIVACY, PENDING, REMOVE, SAVE, SHOW,
        ] {
            crate::controls::visibility(GetDlgItem(Some(hwnd), id)?, false);
        }
        for (id, show) in [
            (SEARCH, !reading),
            (LIST, !empty && !reading),
            (CONTENT, empty || reading),
            (1120, empty),
            (BACK, reading),
            (DETAIL_APP, reading),
            (DETAIL_TITLE, reading),
            (DETAIL_LOGO, reading),
            (READ, reading),
            (RESET_FILTERS, empty && filtered),
            (
                ACTIVATE,
                empty && !filtered && !receiving && !waiting && !c.demo,
            ),
            (STATUS, status),
        ] {
            crate::controls::visibility(GetDlgItem(Some(hwnd), id)?, show);
        }
        set(
            hwnd,
            UNMUTE,
            if reading {
                "Acciones ▾"
            } else if c.pending_only {
                "Sin leer ▾"
            } else {
                "Más ▾"
            },
        );
        set(
            hwnd,
            1120,
            if STATE.with(|slot| slot.borrow().history.entries.is_empty()) {
                "Tus notificaciones, sin interrupciones"
            } else {
                "Sin coincidencias"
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
            (UNMUTE, width - s(92), s(10), s(92), s(30)),
            (BACK, 0, s(10), s(94), s(30)),
            (RESET_FILTERS, s(8), height - s(32), s(132), s(30)),
            (LIST, 0, s(52), width, body),
            (1120, s(8), s(77), width - s(16), s(28)),
            (DETAIL_LOGO, 0, s(52), s(44), s(44)),
            (DETAIL_APP, s(56), s(52), width - s(64), s(20)),
            (DETAIL_TITLE, s(56), s(76), width - s(64), s(42)),
            (
                CONTENT,
                s(8),
                if empty { s(112) } else { s(126) },
                width - s(16),
                if empty {
                    s(82)
                } else {
                    (height - s(168)).max(1)
                },
            ),
            (READ, width - s(150), height - s(30), s(150), s(30)),
            (ACTIVATE, s(8), height - s(32), s(190), s(30)),
            (STATUS, 0, height - s(24), width, s(24)),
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
            4
        } else {
            ((height - s(168)) / s(18)).max(1)
        };
        let _ = ShowScrollBar(content, SB_VERT, lines > visible_lines as isize);
    }
    Ok(())
}

fn refresh(hwnd: HWND, c: &mut Context) {
    refresh_content(hwnd, c, false);
}
fn refresh_content(hwnd: HWND, c: &mut Context, keep_reveal: bool) {
    c.reveal &= keep_reveal;
    let previous = selected(hwnd, c);
    let first = crate::dialog_theme::first_visible(hwnd, LIST, &c.ids);
    let query = query(hwnd);
    STATE.with(|s| {
        let s = s.borrow();
        let entries = s.history.matching(&query, c.pending_only);
        c.ids = entries
            .iter()
            .map(|e| (e.notice.id, e.notice.app_id.clone(), e.notice.created))
            .collect();
        unsafe {
            if let Ok(list) = GetDlgItem(Some(hwnd), LIST) {
                SendMessageW(list, WM_SETREDRAW, Some(WPARAM(0)), None);
                SendMessageW(list, LB_RESETCONTENT, None, None);
                for e in entries {
                    let label = format!(
                        "{}{} · {}",
                        if e.unread { "● " } else { "" },
                        e.notice.app,
                        if s.history.private {
                            "Contenido oculto"
                        } else {
                            &e.notice.title
                        }
                    );
                    let wide: Vec<_> = label.encode_utf16().chain(Some(0)).collect();
                    SendMessageW(
                        list,
                        LB_ADDSTRING,
                        None,
                        Some(LPARAM(wide.as_ptr() as isize)),
                    );
                }
                if !c.ids.is_empty() {
                    let index = previous
                        .as_ref()
                        .and_then(|key| c.ids.iter().position(|id| id == key))
                        .unwrap_or(0);
                    SendMessageW(list, LB_SETCURSEL, Some(WPARAM(index)), None);
                    if previous.as_ref() == c.ids.get(index)
                        && let Some(top) = first
                            .as_ref()
                            .and_then(|key| c.ids.iter().position(|id| id == key))
                    {
                        SendMessageW(list, LB_SETTOPINDEX, Some(WPARAM(top)), None);
                    }
                }
                SendMessageW(list, WM_SETREDRAW, Some(WPARAM(1)), None);
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(list), None, true);
            }
            if let Ok(control) = GetDlgItem(Some(hwnd), PRIVACY) {
                SendMessageW(
                    control,
                    BM_SETCHECK,
                    Some(WPARAM(usize::from(s.history.private))),
                    None,
                );
            }
            for (id, enabled) in [
                (ACTIVATE, reception_action(c.demo, &s).1),
                (CLEAR, !s.history.entries.is_empty()),
                (READ_ALL, s.history.unread() > 0),
            ] {
                if let Ok(control) = GetDlgItem(Some(hwnd), id) {
                    let _ = EnableWindow(control, enabled);
                }
            }
        }
        let cue: Vec<_> = "Buscar notificaciones…"
            .encode_utf16()
            .chain(Some(0))
            .collect();
        unsafe {
            if let Ok(control) = GetDlgItem(Some(hwnd), SEARCH) {
                SendMessageW(
                    control,
                    EM_SETCUEBANNER,
                    Some(WPARAM(1)),
                    Some(LPARAM(cue.as_ptr() as isize)),
                );
            }
        }
        set(hwnd, ACTIVATE, reception_action(c.demo, &s).0);
        set(
            hwnd,
            STATUS,
            if c.demo {
                "Demostración · sin recepción real"
            } else if s.worker.is_none() || s.request.is_some() {
                s.status
            } else {
                ""
            },
        );
    });
    // A revealed notice must never carry over to a different selection after eviction.
    let same = previous.is_some() && previous == selected(hwnd, c);
    c.reveal &= same;
    c.reading &= same;
    selection(hwnd, c);
}
fn activate(hwnd: HWND, owner: HWND) {
    STATE.with(|slot| {
        let mut s = slot.borrow_mut();
        if s.worker.take().is_some() {
            s.history.reset_baseline();
            s.status = "Recepción pausada · historial conservado en esta sesión";
            return;
        }
        if s.request.is_some() {
            return;
        }
        let installation = crate::notification_provider::installation();
        s.installation = Some(installation);
        if let Some(problem) = installation.problem() {
            s.status = problem;
            return;
        }
        let result = (|| -> Result<()> {
            let listener = UserNotificationListener::Current()?;
            if listener.GetAccessStatus()? == UserNotificationListenerAccessStatus::Allowed {
                s.worker = Some(Worker::start(owner).map_err(windows::core::Error::from)?);
                s.history.reset_baseline();
                s.status = "Preparando recepción · ignorando notificaciones anteriores";
            } else {
                s.request = Some((listener.RequestAccessAsync()?, Instant::now()));
                s.status = "Esperando tu decisión en el permiso de Windows";
                unsafe { SetTimer(Some(hwnd), 1, 150, None); }
            }
            Ok(())
        })();
        if result.is_err() {
            s.status = "Windows no permite recibir notificaciones desde esta instalación. Se necesita compatibilidad y permiso. Consulta la guía de Notificaciones.";
        }
    });
}
fn poll(hwnd: HWND, owner: HWND) {
    STATE.with(|slot| {
        let mut s = slot.borrow_mut();
        let Some((op, at)) = s.request.as_ref() else {
            return;
        };
        if op.Status().ok() == Some(AsyncStatus::Started) && at.elapsed() < Duration::from_secs(120)
        {
            return;
        }
        let result = op.GetResults();
        let _ = op.Cancel();
        s.request = None;
        let _ = unsafe { KillTimer(Some(hwnd), 1) };
        match result {
            Ok(UserNotificationListenerAccessStatus::Allowed) => match Worker::start(owner) {
                Ok(worker) => {
                    s.worker = Some(worker);
                    s.history.reset_baseline();
                    s.status = "Preparando recepción · sin importar notificaciones anteriores";
                }
                Err(_) => s.status = "No se pudo iniciar la recepción. Reintenta.",
            },
            Ok(UserNotificationListenerAccessStatus::Denied) => {
                s.status =
                    "Acceso denegado · habilita la escucha de notificaciones en la privacidad de Windows"
            }
            _ => s.status = "No se concedió acceso. Puedes volver a activar para reintentar.",
        }
    });
}

fn cancel_request(hwnd: HWND) {
    let _ = unsafe { KillTimer(Some(hwnd), 1) };
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        if let Some((op, _)) = s.request.take() {
            let _ = op.Cancel();
            s.status = "Solicitud cancelada · no se inició la recepción";
        }
    });
}
thread_local! {static LOGO_SURFACES:RefCell<std::collections::VecDeque<(std::sync::Arc<crate::media::Cover>,crate::draw::Surface)>>=const{RefCell::new(std::collections::VecDeque::new())};}
fn paint_notice_logo(
    item: &DRAWITEMSTRUCT,
    notice: &dynamicbar_native_preview::notifications::Notice,
    size: i32,
) {
    let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(item.hwndItem) }.max(96);
    let s = |v| crate::controls::scale(v, dpi);
    let bounds = RECT {
        left: item.rcItem.left + s(9),
        top: item.rcItem.top + (item.rcItem.bottom - item.rcItem.top - s(size)) / 2,
        right: item.rcItem.left + s(9 + size),
        bottom: item.rcItem.top + (item.rcItem.bottom - item.rcItem.top + s(size)) / 2,
    };
    paint_app_logo(
        item.hDC,
        bounds,
        crate::notification_provider::logo(&notice.app_id),
        &notice.app,
    );
}
pub(crate) fn paint_preview_logo(dc: windows::Win32::Graphics::Gdi::HDC, bounds: RECT, app: &str) {
    if let Some(cover) = preview_logo() {
        paint_app_logo(dc, bounds, Some(cover), app);
    } else {
        crate::draw::paint_control(
            dc,
            bounds,
            crate::draw::ControlStyle {
                kind: crate::draw::ControlKind::Bell,
                fill: None,
                ink: 0xf4f1eb,
                focused: false,
                playing: false,
            },
        );
    }
}
fn paint_app_logo(
    dc: windows::Win32::Graphics::Gdi::HDC,
    bounds: RECT,
    cover: Option<std::sync::Arc<crate::media::Cover>>,
    app: &str,
) {
    use windows::Win32::Graphics::Gdi::*;
    if let Some(cover) = cover {
        let painted = LOGO_SURFACES.with(|cache| {
            let mut cache = cache.borrow_mut();
            if !cache
                .iter()
                .any(|(saved, _)| std::sync::Arc::ptr_eq(saved, &cover))
            {
                let Ok(mut image) =
                    crate::draw::Surface::new(cover.width as i32, cover.height as i32)
                else {
                    return false;
                };
                image.pixels_mut().copy_from_slice(&cover.pixels);
                if cache.len() == 32 {
                    cache.pop_front();
                }
                cache.push_back((cover.clone(), image));
            }
            let Some((_, image)) = cache
                .iter()
                .find(|(saved, _)| std::sync::Arc::ptr_eq(saved, &cover))
            else {
                return false;
            };
            unsafe {
                GdiAlphaBlend(
                    dc,
                    bounds.left,
                    bounds.top,
                    bounds.right - bounds.left,
                    bounds.right - bounds.left,
                    image.dc,
                    0,
                    0,
                    image.width,
                    image.height,
                    BLENDFUNCTION {
                        BlendOp: AC_SRC_OVER as u8,
                        SourceConstantAlpha: 255,
                        AlphaFormat: AC_SRC_ALPHA as u8,
                        ..Default::default()
                    },
                )
                .as_bool()
            }
        });
        if painted {
            return;
        }
    }
    let letter = app
        .chars()
        .next()
        .unwrap_or('N')
        .to_uppercase()
        .collect::<String>();
    crate::draw::paint_control(
        dc,
        bounds,
        crate::draw::ControlStyle {
            kind: crate::draw::ControlKind::Surface,
            fill: Some(0x323238),
            ink: 0xf4f1eb,
            focused: false,
            playing: false,
        },
    );
    crate::draw::paint_text(
        dc,
        bounds,
        &letter,
        (bounds.bottom - bounds.top) / 2,
        0xf4f1eb,
        true,
    );
}
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> isize {
    if msg == WM_DRAWITEM && l.0 != 0 {
        let item = unsafe { &*(l.0 as *const DRAWITEMSTRUCT) };
        if [DETAIL_APP, DETAIL_TITLE, DETAIL_LOGO, 1120].contains(&(item.CtlID as i32)) {
            crate::controls::paint_backdrop(item.hwndItem, item.hDC, &item.rcItem);
            let ptr = unsafe { GetWindowLongPtrW(hwnd, USER) as *const Context };
            if let Some(c) = unsafe { ptr.as_ref() } {
                if item.CtlID == DETAIL_LOGO as u32 {
                    let key = selected(hwnd, c);
                    let notice = STATE.with(|slot| {
                        slot.borrow()
                            .history
                            .entries
                            .iter()
                            .find(|e| {
                                key.as_ref()
                                    == Some(&(
                                        e.notice.id,
                                        e.notice.app_id.clone(),
                                        e.notice.created,
                                    ))
                            })
                            .map(|e| e.notice.clone())
                    });
                    if let Some(notice) = notice {
                        paint_notice_logo(item, &notice, 32);
                    }
                } else {
                    let mut text =
                        vec![
                            0u16;
                            unsafe { GetWindowTextLengthW(item.hwndItem) }.max(0) as usize + 1
                        ];
                    let len = unsafe { GetWindowTextW(item.hwndItem, &mut text) }.max(0) as usize;
                    let value = String::from_utf16_lossy(&text[..len]);
                    let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(item.hwndItem) }
                        .max(96);
                    if item.CtlID == DETAIL_TITLE as u32 || (item.CtlID == 1120 && c.embedded) {
                        crate::draw::paint_active_lyric_text(
                            item.hDC,
                            item.rcItem,
                            &value,
                            crate::controls::scale(17, dpi),
                            crate::draw::INK,
                        );
                    } else {
                        crate::draw::paint_text(
                            item.hDC,
                            item.rcItem,
                            &value,
                            crate::controls::scale(12, dpi),
                            crate::draw::MUTED,
                            false,
                        );
                    }
                }
            }
            return 1;
        }
        if item.CtlID == LIST as u32 {
            let embedded = unsafe {
                (GetWindowLongPtrW(hwnd, USER) as *const Context)
                    .as_ref()
                    .is_some_and(|c| c.embedded)
            };
            let result = if embedded {
                crate::controls::paint_backdrop(item.hwndItem, item.hDC, &item.rcItem);
                let dpi =
                    unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(item.hwndItem) }.max(96);
                let mut area = item.rcItem;
                area.top += crate::controls::scale(2, dpi);
                area.bottom -= crate::controls::scale(3, dpi);
                area.right -= crate::controls::scale(3, dpi);
                crate::draw::paint_control_alpha(
                    item.hDC,
                    area,
                    crate::draw::ControlStyle {
                        kind: crate::draw::ControlKind::NotificationRow,
                        fill: Some(0xffffff),
                        ink: crate::draw::INK,
                        focused: item.itemState.0 & windows::Win32::UI::Controls::ODS_FOCUS.0 != 0,
                        playing: false,
                    },
                    if item.itemState.0 & windows::Win32::UI::Controls::ODS_SELECTED.0 != 0 {
                        24
                    } else {
                        7
                    },
                );
                1
            } else {
                crate::dialog_theme::message(hwnd, msg, w, l).unwrap_or(1)
            };
            let context = unsafe { GetWindowLongPtrW(hwnd, USER) as *const Context };
            if let Some(context) = unsafe { context.as_ref() } {
                let key = context.ids.get(item.itemID as usize).cloned();
                let notice = STATE.with(|s| {
                    s.borrow()
                        .history
                        .entries
                        .iter()
                        .find(|e| {
                            key.as_ref()
                                == Some(&(e.notice.id, e.notice.app_id.clone(), e.notice.created))
                        })
                        .map(|e| e.notice.clone())
                });
                if let Some(notice) = notice {
                    paint_notice_logo(item, &notice, if embedded { 32 } else { 24 });
                    let (private, unread) = STATE.with(|s| {
                        let s = s.borrow();
                        (
                            s.history.private,
                            s.history.entries.iter().any(|e| {
                                e.unread
                                    && e.notice.id == notice.id
                                    && e.notice.app_id == notice.app_id
                                    && e.notice.created == notice.created
                            }),
                        )
                    });
                    let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(item.hwndItem) }
                        .max(96);
                    let scale = |v| crate::controls::scale(v, dpi);
                    let text_rect = |top, bottom| RECT {
                        left: item.rcItem.left + scale(if embedded { 56 } else { 42 }),
                        top: item.rcItem.top + scale(top),
                        right: item.rcItem.right - scale(10),
                        bottom: item.rcItem.top + scale(bottom),
                    };
                    let mut app_rect = text_rect(6, if embedded { 22 } else { 25 });
                    if embedded && unread {
                        app_rect.right -= scale(64);
                    }
                    crate::draw::paint_text(
                        item.hDC,
                        app_rect,
                        &notice.app,
                        scale(if embedded { 11 } else { 13 }),
                        if unread { 0xf4f1eb } else { 0xa6a8b2 },
                        false,
                    );
                    crate::draw::paint_text(
                        item.hDC,
                        text_rect(
                            if embedded { 23 } else { 26 },
                            if embedded { 43 } else { 45 },
                        ),
                        if private {
                            "Contenido oculto"
                        } else if notice.title.is_empty() {
                            &notice.body
                        } else {
                            &notice.title
                        },
                        scale(if embedded { 14 } else { 12 }),
                        if embedded {
                            crate::draw::INK
                        } else {
                            crate::draw::MUTED
                        },
                        false,
                    );
                    if embedded {
                        if !private {
                            crate::draw::paint_text(
                                item.hDC,
                                text_rect(43, 60),
                                notice.body.lines().next().unwrap_or(""),
                                scale(12),
                                crate::draw::MUTED,
                                false,
                            );
                        }
                        if unread {
                            let mut area = text_rect(6, 22);
                            area.left = area.right - scale(58);
                            crate::draw::paint_text(
                                item.hDC,
                                area,
                                "Sin leer",
                                scale(11),
                                crate::draw::MUTED,
                                true,
                            );
                        }
                    }
                }
            }
            return result;
        }
    }
    if let Some(result) = crate::dialog_theme::message(hwnd, msg, w, l) {
        let ptr = unsafe { GetWindowLongPtrW(hwnd, USER) as *const Context };
        if !ptr.is_null() && unsafe { (*ptr).embedded } {
            use windows::Win32::Graphics::Gdi::*;
            unsafe {
                if msg == WM_ERASEBKGND {
                    let mut rect = RECT::default();
                    let _ = GetClientRect(hwnd, &mut rect);
                    crate::controls::paint_backdrop(hwnd, HDC(w.0 as *mut _), &rect);
                    return 1;
                }
                if msg == WM_CTLCOLORSTATIC {
                    return crate::controls::embedded_text_background(
                        HWND(l.0 as *mut _),
                        HDC(w.0 as *mut _),
                    )
                    .0;
                }
                if msg == WM_CTLCOLORLISTBOX {
                    return GetStockObject(HOLLOW_BRUSH).0 as isize;
                }
                if msg == WM_CTLCOLORDLG {
                    SetDCBrushColor(HDC(w.0 as *mut _), crate::controls::rgb(crate::draw::BACK));
                }
            }
        }
        return result;
    }
    unsafe {
        if msg == WM_INITDIALOG {
            SetWindowLongPtrW(hwnd, USER, l.0);
            preflight((*(l.0 as *const Context)).demo);
            let embedded = (*(l.0 as *const Context)).embedded;
            if embedded && let Ok(list) = GetDlgItem(Some(hwnd), LIST) {
                let style = GetWindowLongPtrW(list, GWL_STYLE) as u32;
                SetWindowLongPtrW(list, GWL_STYLE, (style & !WS_BORDER.0) as isize);
                let _ = windows::Win32::UI::Shell::SetWindowSubclass(
                    list,
                    Some(crate::controls::reader_list_input),
                    0xdb97,
                    OPEN_DETAIL as usize,
                );
            }
            for id in [BACK, DETAIL_APP, DETAIL_TITLE, DETAIL_LOGO] {
                let _ = ShowWindow(GetDlgItem(Some(hwnd), id).unwrap_or_default(), SW_HIDE);
            }
            crate::dialog_theme::apply(hwnd, if embedded { READ } else { SAVE });
            for id in [SHOW, PRIVACY] {
                if let Ok(control) = GetDlgItem(Some(hwnd), id) {
                    let _ = ShowWindow(control, SW_HIDE);
                }
            }
            if let Ok(content) = GetDlgItem(Some(hwnd), CONTENT) {
                let _ = windows::Win32::UI::Controls::SetWindowTheme(
                    content,
                    w!("DarkMode_Explorer"),
                    PCWSTR::null(),
                );
            }
            if let Ok(list) = GetDlgItem(Some(hwnd), LIST) {
                let dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd).max(96);
                SendMessageW(
                    list,
                    LB_SETITEMHEIGHT,
                    Some(WPARAM(0)),
                    Some(LPARAM(
                        crate::controls::scale(if embedded { 64 } else { 52 }, dpi) as isize,
                    )),
                );
                let _ = windows::Win32::UI::Controls::SetWindowTheme(
                    list,
                    w!("DarkMode_Explorer"),
                    PCWSTR::null(),
                );
            }
            let _ =
                crate::dialog_theme::accessible_name(hwnd, LIST, "Notificaciones de esta sesión");
            let _ = crate::dialog_theme::accessible_name(
                hwnd,
                CONTENT,
                "Contenido de la notificación seleccionada",
            );
            let _ = crate::dialog_theme::search_shortcuts(hwnd, SEARCH);
            if let Ok(reset) = GetDlgItem(Some(hwnd), RESET_FILTERS) {
                crate::controls::visibility(reset, false);
            }
            if let Ok(control) = GetDlgItem(Some(hwnd), SEARCH) {
                SendMessageW(control, EM_SETLIMITTEXT, Some(WPARAM(200)), None);
            }
            if !(*(l.0 as *const Context)).embedded {
                VIEW.set(Some(hwnd));
            }
            refresh(hwnd, &mut *(l.0 as *mut Context));
            return 1;
        }
        let ptr = GetWindowLongPtrW(hwnd, USER) as *mut Context;
        if ptr.is_null() {
            return 0;
        }
        let c = &mut *ptr;
        if c.embedded && matches!(msg, WM_ENTERMENULOOP | WM_EXITMENULOOP) {
            let _ = PostMessageW(Some(c.owner), msg, w, l);
        }
        if msg == WM_NCDESTROY {
            cancel_request(hwnd);
            clear_view(hwnd);
            SetWindowLongPtrW(hwnd, USER, 0);
            return 0;
        }
        if c.embedded
            && c.reading
            && msg == WM_COMMAND
            && [BACK as usize, IDCANCEL.0 as usize].contains(&(w.0 & 0xffff))
        {
            c.reading = false;
            c.reveal = false;
            selection(hwnd, c);
            if let Ok(list) = GetDlgItem(Some(hwnd), LIST) {
                let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(list));
            }
            return 1;
        }
        if c.embedded && msg == WM_COMMAND && w.0 & 0xffff == OPEN_DETAIL as usize {
            c.reading = selected(hwnd, c).is_some();
            selection(hwnd, c);
            if c.reading
                && let Ok(content) = GetDlgItem(Some(hwnd), CONTENT)
            {
                let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(content));
            }
            return 1;
        }
        if msg == WM_CLOSE || msg == WM_COMMAND && w.0 & 0xffff == IDCANCEL.0 as usize {
            cancel_request(hwnd);
            clear_view(hwnd);
            if c.embedded {
                c.reveal = false;
                let _ = ShowWindow(hwnd, SW_HIDE);
                let _ = PostMessageW(Some(c.owner), EMBED_CLOSE_MESSAGE, WPARAM(0), LPARAM(0));
            } else {
                let _ = EndDialog(hwnd, 0);
            }
            return 1;
        }
        if msg == WM_APP + 62 {
            refresh(hwnd, c);
            return 1;
        }
        if msg == WM_APP + 61 {
            refresh_content(hwnd, c, true);
            return 1;
        }
        if msg == WM_TIMER {
            poll(hwnd, c.owner);
            refresh_content(hwnd, c, true);
            return 1;
        }
        if msg != WM_COMMAND {
            return 0;
        }
        let id = (w.0 & 0xffff) as i32;
        let event = w.0 >> 16;
        if id == SEARCH && event == EN_CHANGE as usize {
            c.reading = false;
            refresh(hwnd, c);
            return 1;
        }
        if id == LIST && event == LBN_SELCHANGE as usize {
            c.reveal = false;
            selection(hwnd, c);
            return 1;
        }
        if event != BN_CLICKED as usize {
            return 0;
        }
        let key = selected(hwnd, c);
        let id = if id == UNMUTE && c.embedded {
            let Some(choice) = choose_more(hwnd, c) else {
                return 1;
            };
            choice
        } else {
            id
        };
        match id {
            ACTIVATE if !c.demo => activate(hwnd, c.owner),
            PRIVACY => {
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.history.private = !s.history.private;
                    s.history.dismiss_preview();
                });
                c.reveal = false;
            }
            READ => {
                if let Some((id, app, created)) = key {
                    STATE.with(|s| {
                        let mut s = s.borrow_mut();
                        if let Some(unread) = s
                            .history
                            .entries
                            .iter()
                            .find(|e| {
                                e.notice.id == id
                                    && e.notice.app_id == app
                                    && e.notice.created == created
                            })
                            .map(|e| e.unread)
                        {
                            s.history.mark(id, &app, created, !unread);
                        }
                    });
                }
            }
            READ_ALL => STATE.with(|s| s.borrow_mut().history.read_all()),
            PENDING => {
                c.pending_only = !c.pending_only;
            }
            RESET_FILTERS => {
                c.pending_only = false;
                c.reading = false;
                set(hwnd, SEARCH, "");
                refresh(hwnd, c);
                if IsWindowVisible(hwnd).as_bool()
                    && GetForegroundWindow() == GetAncestor(hwnd, GA_ROOT)
                    && let Ok(search) = GetDlgItem(Some(hwnd), SEARCH)
                {
                    let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(search));
                }
                return 1;
            }
            SAVE if !c.demo => {
                c.saved = saved_selection(hwnd, c);
                if c.saved.is_some() {
                    if c.embedded {
                        let _ =
                            PostMessageW(Some(c.owner), EMBED_SAVE_MESSAGE, WPARAM(0), LPARAM(0));
                    } else {
                        cancel_request(hwnd);
                        clear_view(hwnd);
                        let _ = EndDialog(hwnd, 1);
                    }
                    return 1;
                }
            }
            REMOVE => {
                if let Some((id, app, created)) = key {
                    STATE.with(|s| s.borrow_mut().history.dismiss(id, &app, created));
                }
                c.reveal = false;
            }
            CLEAR => {
                if MessageBoxW(
                    Some(hwnd),
                    w!(
                        "¿Vaciar solo la lista de Nunvi? El Centro de notificaciones de Windows se conserva."
                    ),
                    w!("Vaciar notificaciones"),
                    MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
                ) == IDYES
                {
                    STATE.with(|s| s.borrow_mut().history.clear());
                }
                c.reveal = false;
            }
            MUTE => {
                if let Some((_, app, _)) = key {
                    STATE.with(|s| s.borrow_mut().history.mute(&app));
                }
                c.reveal = false;
            }
            UNMUTE => STATE.with(|s| s.borrow_mut().history.unmute_all()),
            SHOW => {
                c.reveal = true;
                selection(hwnd, c);
                return 1;
            }
            _ => return 0,
        }
        refresh(hwnd, c);
        let _ = PostMessageW(Some(c.owner), MESSAGE, WPARAM(0), LPARAM(0));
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
            [12, 242, 100, 20],
            "Ver todo",
        ),
        (BACK, "BUTTON", WS_TABSTOP.0, [12, 10, 90, 20], "Volver"),
        (
            DETAIL_APP,
            "STATIC",
            windows::Win32::System::SystemServices::SS_OWNERDRAW.0,
            [12, 40, 350, 18],
            "",
        ),
        (
            DETAIL_TITLE,
            "STATIC",
            windows::Win32::System::SystemServices::SS_OWNERDRAW.0,
            [12, 60, 350, 40],
            "",
        ),
        (
            DETAIL_LOGO,
            "STATIC",
            windows::Win32::System::SystemServices::SS_OWNERDRAW.0,
            [12, 40, 44, 44],
            "",
        ),
        (
            1120,
            "STATIC",
            windows::Win32::System::SystemServices::SS_OWNERDRAW.0,
            [12, 10, 366, 20],
            "Notificaciones de esta sesión · las acciones no cambian las de Windows.",
        ),
        (1121, "STATIC", 0, [12, 42, 34, 12], "Buscar"),
        (
            SEARCH,
            "EDIT",
            WS_TABSTOP.0 | WS_BORDER.0 | ES_AUTOHSCROLL as u32 | ES_MULTILINE as u32,
            [48, 38, 210, 20],
            "",
        ),
        (
            PENDING,
            "BUTTON",
            WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
            [270, 38, 108, 20],
            "Solo sin leer",
        ),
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
            [12, 66, 174, 108],
            "",
        ),
        (
            CONTENT,
            "EDIT",
            WS_TABSTOP.0
                | WS_BORDER.0
                | WS_VSCROLL.0
                | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32,
            [198, 66, 180, 108],
            "",
        ),
        (
            SHOW,
            "BUTTON",
            WS_TABSTOP.0,
            [198, 182, 86, 20],
            "Mostrar selección",
        ),
        (
            REMOVE,
            "BUTTON",
            WS_TABSTOP.0,
            [292, 182, 86, 20],
            "Descartar",
        ),
        (
            READ,
            "BUTTON",
            WS_TABSTOP.0,
            [12, 182, 80, 20],
            "Marcar leído",
        ),
        (
            MUTE,
            "BUTTON",
            WS_TABSTOP.0,
            [100, 182, 86, 20],
            "Silenciar app",
        ),
        (
            PRIVACY,
            "BUTTON",
            WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
            [12, 216, 366, 16],
            "Ocultar el contenido de las notificaciones",
        ),
        (
            ACTIVATE,
            "BUTTON",
            WS_TABSTOP.0,
            [12, 242, 112, 20],
            "Activar recepción…",
        ),
        (
            UNMUTE,
            "BUTTON",
            WS_TABSTOP.0,
            [136, 242, 118, 20],
            "Restablecer apps",
        ),
        (
            CLEAR,
            "BUTTON",
            WS_TABSTOP.0,
            [266, 242, 112, 20],
            "Vaciar lista…",
        ),
        (STATUS, "STATIC", 0, [12, 273, 366, 40], ""),
        (
            READ_ALL,
            "BUTTON",
            WS_TABSTOP.0,
            [12, 324, 90, 20],
            "Todo leído",
        ),
        (
            SAVE,
            "BUTTON",
            WS_TABSTOP.0,
            [114, 324, 110, 20],
            "Guardar para después",
        ),
        (
            IDCANCEL.0,
            "BUTTON",
            WS_TABSTOP.0,
            [298, 324, 80, 20],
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
    out.extend([items.len() as u16, 0, 0, 390, 356, 0, 0]);
    text(&mut out, "Nunvi · Notificaciones");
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
pub(crate) fn check_music_previews(mut check: impl FnMut(u32) -> Result<()>) -> Result<()> {
    let old = STATE.with(|slot| std::mem::take(&mut *slot.borrow_mut()));
    STATE.with(|slot| {
        let mut state = slot.borrow_mut();
        state.history.private = false;
        state.history.ingest(vec![], Instant::now(), false);
    });
    let result = (|| {
        check(0)?;
        for id in 1..=3 {
            STATE.with(|slot| {
                let mut state = slot.borrow_mut();
                let suppressed = state.suppressed;
                assert!(
                    !suppressed,
                    "Open Music must allow fresh notification previews"
                );
                state.history.ingest(
                    vec![dynamicbar_native_preview::notifications::Notice {
                        id,
                        created: id as i64,
                        app_id: "synthetic".into(),
                        app: "App de prueba".into(),
                        title: format!("Mensaje {id}"),
                        body: String::new(),
                    }],
                    Instant::now(),
                    suppressed,
                );
            });
            check(id)?;
        }
        Ok(())
    })();
    STATE.with(|slot| *slot.borrow_mut() = old);
    result
}

pub(crate) fn preview_history(populated: bool) {
    STATE.with(|slot| {
        let mut s = slot.borrow_mut();
        *s = State::default();
        s.history.private = false;
        if populated {
            s.history.ingest(vec![], Instant::now(), true);
            let notices = (1..=20).map(|id| dynamicbar_native_preview::notifications::Notice {
                id, created: i64::from(id), app_id: format!("example-{}", id % 3),
                app: ["Correo", "Mensajes", "Calendario"][id as usize % 3].into(),
                title: format!("Notificación de ejemplo {id}"),
                body: "Revisar los documentos antes de las 10:00.\nContenido de prueba; no es una notificación real.".into(),
            }).collect();
            s.history.ingest(notices, Instant::now(), true);
        }
    });
}

pub fn render(path: &std::path::Path, empty: bool) -> Result<()> {
    let _keyboard = crate::dialog_theme::check_keyboard();
    let old = STATE.with(|s| std::mem::take(&mut *s.borrow_mut()));
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.history.ingest(vec![], Instant::now(), true);
        s.history.ingest(
            vec![dynamicbar_native_preview::notifications::Notice {
                id: 1,
                created: 1,
                app_id: "demo".into(),
                app: "Correo de ejemplo".into(),
                title: "Una notificación de demostración".into(),
                body: "Contenido sintético".into(),
            }],
            Instant::now(),
            true,
        );
    });
    let mut c = Context {
        owner: HWND::default(),
        demo: true,
        embedded: false,
        dpi: 96,
        ids: vec![],
        reveal: false,
        reading: false,
        pending_only: false,
        saved: None,
    };
    let t = template();
    let result = unsafe {
        CreateDialogIndirectParamW(
            Some(HINSTANCE(GetModuleHandleW(None)?.0)),
            t.as_ptr().cast(),
            None,
            Some(procedure),
            LPARAM(&mut c as *mut _ as isize),
        )
        .and_then(|hwnd| {
            assert!(!IsWindowVisible(hwnd).as_bool());
            crate::dialog_theme::check_accessible_name(
                hwnd,
                LIST,
                "Notificaciones de esta sesión",
            )?;
            crate::dialog_theme::check_accessible_name(
                hwnd,
                CONTENT,
                "Contenido de la notificación seleccionada",
            )?;
            let mut content = [0u16; 1024];
            let control = GetDlgItem(Some(hwnd), CONTENT)?;
            let len = GetWindowTextW(control, &mut content).max(0) as usize;
            assert!(String::from_utf16_lossy(&content[..len]).contains("Contenido oculto"));
            let list = GetDlgItem(Some(hwnd), LIST)?;
            let length = SendMessageW(list, LB_GETTEXTLEN, Some(WPARAM(0)), None).0;
            let mut label = vec![0u16; length as usize + 1];
            SendMessageW(
                list,
                LB_GETTEXT,
                Some(WPARAM(0)),
                Some(LPARAM(label.as_mut_ptr() as isize)),
            );
            assert!(!String::from_utf16_lossy(&label).contains("Nueva notificación"));
            assert!(saved_selection(hwnd, &c).is_none());
            // Only synthetic state is used below; no reception, clipboard or persistence actions.
            c.demo = false;
            assert!(saved_selection(hwnd, &c).is_none());
            SendMessageW(GetDlgItem(Some(hwnd), SHOW)?, BM_CLICK, None, None);
            let len = GetWindowTextW(control, &mut content).max(0) as usize;
            assert!(String::from_utf16_lossy(&content[..len]).contains("Contenido sintético"));
            assert!(
                windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(GetDlgItem(
                    Some(hwnd),
                    SAVE
                )?)
                .as_bool()
            );
            let item = saved_selection(hwnd, &c).expect("visible notice can be saved as text");
            assert_eq!(
                item.value,
                "Correo de ejemplo\nUna notificación de demostración\n\nContenido sintético"
            );
            assert!(item.reminder.is_none());
            SendMessageW(control, EM_SETSEL, Some(WPARAM(2)), Some(LPARAM(8)));
            SendMessageW(hwnd, WM_APP + 61, None, None);
            assert!(
                c.reveal,
                "background refresh must retain the explicitly revealed notice"
            );
            let mut start = 0u32;
            let mut end = 0u32;
            SendMessageW(
                control,
                EM_GETSEL,
                Some(WPARAM(&mut start as *mut u32 as usize)),
                Some(LPARAM(&mut end as *mut u32 as isize)),
            );
            assert_eq!(
                (start, end),
                (2, 8),
                "background refresh must retain text selection"
            );
            assert!(saved_selection(hwnd, &c).is_some());
            assert_eq!(STATE.with(|s| s.borrow().history.unread()), 1);
            set(hwnd, SEARCH, "sintético");
            assert!(c.ids.is_empty());
            let len = GetWindowTextW(control, &mut content).max(0) as usize;
            assert!(String::from_utf16_lossy(&content[..len]).contains("por aplicación"));
            SendMessageW(control, WM_KEYDOWN, Some(WPARAM(0x1b)), None);
            assert_eq!(query(hwnd), "");
            assert_eq!(c.ids.len(), 1);
            assert!(IsWindow(Some(hwnd)).as_bool());
            assert!(!c.reveal);
            assert!(saved_selection(hwnd, &c).is_none());
            set(hwnd, SEARCH, "CORREO");
            assert_eq!(c.ids.len(), 1);
            SendMessageW(GetDlgItem(Some(hwnd), PENDING)?, BM_CLICK, None, None);
            assert!(c.pending_only);
            SendMessageW(GetDlgItem(Some(hwnd), READ)?, BM_CLICK, None, None);
            assert!(c.ids.is_empty());
            assert_eq!(STATE.with(|s| s.borrow().history.entries.len()), 1);
            let len = GetWindowTextW(control, &mut content).max(0) as usize;
            assert!(
                String::from_utf16_lossy(&content[..len])
                    .contains("No hay notificaciones sin leer")
            );
            let status = GetDlgItem(Some(hwnd), STATUS)?;
            let len = GetWindowTextW(status, &mut content).max(0) as usize;
            assert!(!String::from_utf16_lossy(&content[..len]).contains("en sesión"));
            SendMessageW(GetDlgItem(Some(hwnd), PENDING)?, BM_CLICK, None, None);
            assert_eq!(c.ids.len(), 1);
            SendMessageW(GetDlgItem(Some(hwnd), READ)?, BM_CLICK, None, None);
            assert_eq!(STATE.with(|s| s.borrow().history.unread()), 1);
            SendMessageW(GetDlgItem(Some(hwnd), READ_ALL)?, BM_CLICK, None, None);
            assert_eq!(STATE.with(|s| s.borrow().history.unread()), 0);
            SendMessageW(GetDlgItem(Some(hwnd), READ)?, BM_CLICK, None, None);
            SendMessageW(GetDlgItem(Some(hwnd), PRIVACY)?, BM_CLICK, None, None);
            set(hwnd, SEARCH, "sintético");
            assert_eq!(c.ids.len(), 1);
            SendMessageW(GetDlgItem(Some(hwnd), PRIVACY)?, BM_CLICK, None, None);
            assert!(c.ids.is_empty());
            set(hwnd, SEARCH, "");
            c.demo = true;
            c.reveal = false;
            refresh(hwnd, &mut c);
            let result = if empty {
                Ok(())
            } else {
                crate::dialog_theme::export(hwnd, path)
            };
            STATE.with(|s| s.borrow_mut().history.clear());
            refresh(hwnd, &mut c);
            let len = GetWindowTextW(control, &mut content).max(0) as usize;
            assert!(String::from_utf16_lossy(&content[..len]).contains("demostración"));
            assert!(
                !windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(GetDlgItem(
                    Some(hwnd),
                    READ
                )?)
                .as_bool()
            );
            c.demo = false;
            refresh(hwnd, &mut c);
            let len = GetWindowTextW(control, &mut content).max(0) as usize;
            assert!(String::from_utf16_lossy(&content[..len]).contains("recepción está pausada"));
            for installation in [Installation::Portable, Installation::Unavailable] {
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.installation = Some(installation);
                    s.status = installation
                        .problem()
                        .unwrap_or("Recepción pausada · historial conservado en esta sesión");
                });
                refresh(hwnd, &mut c);
                if installation == Installation::Portable
                    && path.file_name() == Some(std::ffi::OsStr::new("notifications.bmp"))
                {
                    crate::dialog_theme::export(
                        hwnd,
                        &path.with_file_name("notifications-unavailable.bmp"),
                    )?;
                }
                let len = GetWindowTextW(control, &mut content).max(0) as usize;
                let displayed = String::from_utf16_lossy(&content[..len]);
                assert!(
                    displayed.contains("no se ha solicitado permiso")
                        || displayed.contains("recepción está pausada")
                );
                assert!(
                    STATE.with(|s| s.borrow().request.is_none() && s.borrow().worker.is_none())
                );
            }
            STATE.with(|s| s.borrow_mut().installation = None);
            c.demo = true;
            STATE.with(|s| s.borrow_mut().history.private = false);
            refresh(hwnd, &mut c);
            let result = result.and_then(|_| {
                if empty {
                    crate::dialog_theme::export(hwnd, path)
                } else {
                    Ok(())
                }
            });
            check_live_reading(hwnd, &mut c)?;
            let _ = DestroyWindow(hwnd);
            result
        })
    };
    VIEW.set(None);
    STATE.with(|s| *s.borrow_mut() = old);
    result
}

pub fn check() -> Result<()> {
    check_embedded()?;
    let path = std::env::temp_dir().join(format!(
        "dynamicbar-notice-check-{}-{}.bmp",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let result = render(&path, false);
    if path.parent() == Some(std::env::temp_dir().as_path()) {
        let _ = std::fs::remove_file(path);
    }
    result
}

fn check_embedded() -> Result<()> {
    let previous = STATE.with(|s| std::mem::take(&mut *s.borrow_mut()));
    let previous_view = VIEW.replace(None);
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.history.ingest(vec![], Instant::now(), true);
        s.history.ingest(
            vec![dynamicbar_native_preview::notifications::Notice {
                id: 1,
                created: 1,
                app_id: "synthetic".into(),
                app: "App sintética".into(),
                title: "Notificación incrustada".into(),
                body: "Contenido sintético".into(),
            }],
            Instant::now(),
            true,
        );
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
            let mut view = embedded(owner, false)?;
            let checked_installation = STATE.with(|s| s.borrow().installation);
            assert!(checked_installation.is_some());
            crate::dialog_theme::check_embedded_backdrop(owner, view.hwnd(), CONTENT)?;
            for id in [SEARCH, CONTENT, STATUS] {
                crate::controls::check_native_buffer(
                    view.hwnd(),
                    GetDlgItem(Some(view.hwnd()), id)?,
                )?;
            }
            let hwnd = view.hwnd();
            let held = STATE.with(|slot| std::mem::take(&mut *slot.borrow_mut()));
            STATE.with(|slot|slot.borrow_mut().status="Acceso denegado · habilita la escucha de notificaciones en la privacidad de Windows");
            refresh(hwnd, &mut view.context);
            let mut problem = [0u16; 512];
            let len =
                GetWindowTextW(GetDlgItem(Some(hwnd), CONTENT)?, &mut problem).max(0) as usize;
            assert!(
                String::from_utf16_lossy(&problem[..len]).contains("privacidad de Windows"),
                "Permission recovery must remain visible in the empty state"
            );
            STATE.with(|slot| *slot.borrow_mut() = held);
            refresh(hwnd, &mut view.context);
            view.set_privacy(false);
            assert!(!STATE.with(|s| s.borrow().history.private));
            assert_eq!(
                GetWindowLongW(GetDlgItem(Some(hwnd), SHOW)?, GWL_STYLE) as u32 & WS_VISIBLE.0,
                0
            );
            let visible = |id| {
                GetWindowLongPtrW(GetDlgItem(Some(hwnd), id).unwrap(), GWL_STYLE) as u32
                    & WS_VISIBLE.0
                    != 0
            };
            assert!(
                !visible(CONTENT),
                "The inbox must use the full width without a side reader"
            );
            assert!(!visible(READ));
            let before = STATE.with(|s| {
                (
                    s.borrow().history.entries.len(),
                    s.borrow().history.private,
                    s.borrow().history.unread(),
                )
            });
            view.context.pending_only = true;
            set(hwnd, SEARCH, "sin coincidencia de prueba");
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
            set(hwnd, SEARCH, &query(hwnd));
            let selection = SendMessageW(search, EM_GETSEL, None, None).0;
            assert_eq!(selection & 0xffff, 2);
            assert_eq!(
                (selection >> 16) & 0xffff,
                5,
                "An unchanged query must preserve the text selection"
            );
            let mut label = [0u16; 80];
            let len = GetWindowTextW(GetDlgItem(Some(hwnd), UNMUTE)?, &mut label).max(0) as usize;
            assert_eq!(String::from_utf16_lossy(&label[..len]), "Sin leer ▾");
            SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(RESET_FILTERS as usize)), None);
            assert!(!view.context.pending_only);
            assert_eq!(query(hwnd), "");
            assert!(!visible(RESET_FILTERS));
            assert_eq!(
                STATE.with(|s| (
                    s.borrow().history.entries.len(),
                    s.borrow().history.private,
                    s.borrow().history.unread()
                )),
                before,
                "Ver todo must not alter notifications or their privacy/read status"
            );
            let list = GetDlgItem(Some(hwnd), LIST)?;
            SendMessageW(list, WM_KEYDOWN, Some(WPARAM(0x0d)), None);
            assert!(view.context.reading && visible(CONTENT) && visible(BACK));
            assert!(!visible(LIST) && !visible(SEARCH));
            let reading_key = selected(hwnd, &view.context);
            STATE.with(|slot| {
                let mut state = slot.borrow_mut();
                let existing = state.history.entries[0].notice.clone();
                state.history.ingest(
                    vec![
                        existing,
                        dynamicbar_native_preview::notifications::Notice {
                            id: 2,
                            created: 2,
                            app_id: "new-app".into(),
                            app: "Nueva app".into(),
                            title: "Aviso nuevo".into(),
                            body: "No debe sustituir la lectura".into(),
                        },
                    ],
                    Instant::now(),
                    true,
                );
            });
            refresh_content(hwnd, &mut view.context, true);
            assert!(view.context.reading);
            assert_eq!(
                selected(hwnd, &view.context),
                reading_key,
                "A new notice must preserve the reader identity"
            );
            STATE.with(|slot| slot.borrow_mut().history.dismiss(2, "new-app", 2));
            refresh_content(hwnd, &mut view.context, true);

            SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(BACK as usize)), None);
            assert!(!view.context.reading && visible(LIST) && visible(SEARCH));
            assert_eq!(SendMessageW(list, LB_GETCURSEL, None, None).0, 0);
            SendMessageW(list, WM_LBUTTONUP, None, Some(LPARAM(20 | (20 << 16))));
            assert!(view.context.reading, "A row must open with one click");
            SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(IDCANCEL.0 as usize)), None);
            assert!(
                !view.context.reading && visible(LIST),
                "Escape must return to the inbox before closing the panel"
            );
            view.set_privacy(true);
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
                    let mut status = RECT::default();
                    GetClientRect(GetDlgItem(Some(hwnd), STATUS)?, &mut status)?;
                    assert_eq!(status.bottom, crate::controls::scale(24, dpi));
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
            crate::dialog_theme::check_accessible_name(
                hwnd,
                LIST,
                "Notificaciones de esta sesión",
            )?;
            view.show(true);
            set(hwnd, SEARCH, "sintética");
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
            assert_eq!(query(hwnd), "");
            assert!(!view.clear_search());
            assert!(saved_selection(hwnd, &view.context).is_none());
            SendMessageW(GetDlgItem(Some(hwnd), SHOW)?, BM_CLICK, None, None);
            view.show(true);
            assert!(
                view.context.reveal,
                "repainting the same view must preserve explicit reveal"
            );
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
            assert!(
                view.take_saved()
                    .unwrap()
                    .value
                    .contains("Contenido sintético")
            );
            assert!(view.take_saved().is_none());
            view.show(false);
            assert!(VIEW.with(|v| v.borrow().is_none()));
            assert_eq!(STATE.with(|s| s.borrow().history.entries.len()), 1);
            view.show(true);
            assert!(!view.context.reveal);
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
            assert!(STATE.with(|s| {
                let s = s.borrow();
                s.request.is_none() && s.worker.is_none() && s.installation == checked_installation
            }));
            drop(view);
            assert!(!IsWindow(Some(hwnd)).as_bool());
            Ok(())
        })();
        DestroyWindow(owner)?;
        result
    })();
    VIEW.set(previous_view);
    STATE.with(|s| *s.borrow_mut() = previous);
    result
}

fn check_live_reading(hwnd: HWND, c: &mut Context) -> Result<()> {
    use dynamicbar_native_preview::notifications::Notice;
    let notice = |id: u32| Notice {
        id,
        created: id as i64,
        app_id: "reading-check".into(),
        app: "Correo sintético".into(),
        title: format!("Notificación {id}"),
        body: (0..30).map(|n| format!("Línea {n}\n")).collect(),
    };
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.history = History::default();
        s.history.ingest(vec![], Instant::now(), true);
        s.history
            .ingest((1..=20).map(notice).collect(), Instant::now(), true);
    });
    c.demo = false;
    c.pending_only = false;
    set(hwnd, SEARCH, "");
    refresh(hwnd, c);
    unsafe {
        let list = GetDlgItem(Some(hwnd), LIST)?;
        let content = GetDlgItem(Some(hwnd), CONTENT)?;
        SendMessageW(list, LB_SETCURSEL, Some(WPARAM(8)), None);
        SendMessageW(list, LB_SETTOPINDEX, Some(WPARAM(6)), None);
        SendMessageW(GetDlgItem(Some(hwnd), SHOW)?, BM_CLICK, None, None);
        let key = selected(hwnd, c);
        let first = crate::dialog_theme::first_visible(hwnd, LIST, &c.ids);
        SendMessageW(content, EM_SETSEL, Some(WPARAM(80)), Some(LPARAM(90)));
        SendMessageW(content, EM_LINESCROLL, Some(WPARAM(0)), Some(LPARAM(8)));
        let line = SendMessageW(content, EM_GETFIRSTVISIBLELINE, None, None).0;
        assert!(line > 0);
        STATE.with(|s| {
            s.borrow_mut()
                .history
                .ingest(vec![notice(21)], Instant::now(), true)
        });
        for message in [WM_APP + 61, WM_APP + 61, WM_TIMER] {
            SendMessageW(hwnd, message, Some(WPARAM(1)), None);
            assert_eq!(selected(hwnd, c), key);
            assert_eq!(
                crate::dialog_theme::first_visible(hwnd, LIST, &c.ids),
                first
            );
            assert!(c.reveal);
            assert!(saved_selection(hwnd, c).is_some());
            let mut start = 0u32;
            let mut end = 0u32;
            SendMessageW(
                content,
                EM_GETSEL,
                Some(WPARAM(&mut start as *mut u32 as usize)),
                Some(LPARAM(&mut end as *mut u32 as isize)),
            );
            assert_eq!((start, end), (80, 90));
            assert_eq!(
                SendMessageW(content, EM_GETFIRSTVISIBLELINE, None, None).0,
                line
            );
        }
        // Explicit filter and selection changes still restore privacy.
        set(hwnd, SEARCH, "Correo");
        assert_eq!(selected(hwnd, c), key);
        assert!(!c.reveal);
        assert!(saved_selection(hwnd, c).is_none());
        SendMessageW(GetDlgItem(Some(hwnd), SHOW)?, BM_CLICK, None, None);
        SendMessageW(list, LB_SETCURSEL, Some(WPARAM(9)), None);
        SendMessageW(
            hwnd,
            WM_COMMAND,
            Some(WPARAM(LIST as usize | ((LBN_SELCHANGE as usize) << 16))),
            Some(LPARAM(list.0 as isize)),
        );
        assert!(!c.reveal);
        assert!(saved_selection(hwnd, c).is_none());
        SendMessageW(GetDlgItem(Some(hwnd), SHOW)?, BM_CLICK, None, None);
        SendMessageW(GetDlgItem(Some(hwnd), PRIVACY)?, BM_CLICK, None, None);
        SendMessageW(GetDlgItem(Some(hwnd), PRIVACY)?, BM_CLICK, None, None);
        assert!(STATE.with(|s| s.borrow().history.private));
        assert!(!c.reveal);
        assert!(saved_selection(hwnd, c).is_none());
        // Evicting the revealed oldest entry must not reveal the replacement.
        SendMessageW(list, LB_SETCURSEL, Some(WPARAM(19)), None);
        SendMessageW(GetDlgItem(Some(hwnd), SHOW)?, BM_CLICK, None, None);
        let evicted = selected(hwnd, c);
        assert!(c.reveal);
        STATE.with(|s| {
            s.borrow_mut()
                .history
                .ingest(vec![notice(22)], Instant::now(), true)
        });
        SendMessageW(hwnd, WM_APP + 61, None, None);
        assert_ne!(selected(hwnd, c), evicted);
        assert!(!c.reveal);
        assert!(saved_selection(hwnd, c).is_none());
    }
    Ok(())
}

fn preflight(demo: bool) {
    if demo {
        return;
    }
    STATE.with(|slot| {
        let mut state = slot.borrow_mut();
        if state.installation.is_none() {
            let installation = crate::notification_provider::installation();
            state.installation = Some(installation);
            if let Some(problem) = installation.problem() {
                state.status = problem;
            }
        }
    });
}

#[cfg(test)]
mod beta_preflight_tests {
    use super::*;
    #[test]
    fn real_view_classifies_installation_without_requesting_reception() {
        STATE.with(|slot| *slot.borrow_mut() = State::default());
        preflight(false);
        STATE.with(|slot| {
            let state = slot.borrow();
            assert!(
                state.installation.is_some(),
                "Real Notificaciones must explain availability before activation"
            );
            assert!(state.request.is_none() && state.worker.is_none());
        });
    }
    #[test]
    fn demo_does_not_query_or_request_windows_notifications() {
        STATE.with(|slot| *slot.borrow_mut() = State::default());
        preflight(true);
        STATE.with(|slot| {
            let state = slot.borrow();
            assert!(
                state.installation.is_none() && state.request.is_none() && state.worker.is_none()
            );
        });
    }
}

#[cfg(test)]
mod beta_reception_action_tests {
    use super::*;
    #[test]
    fn portable_beta_offers_explicit_reception_without_starting_a_reader() {
        let state = State {
            installation: Some(Installation::Portable),
            ..State::default()
        };
        assert_eq!(
            reception_action(false, &state),
            ("Activar recepción…", true)
        );
        assert!(state.request.is_none() && state.worker.is_none());
        assert!(!reception_action(true, &state).1);
    }
    #[test]
    fn unknown_installation_is_retriable_but_demo_is_not() {
        let state = State {
            installation: Some(Installation::Unavailable),
            ..State::default()
        };
        assert_eq!(
            reception_action(false, &state),
            ("Activar recepción…", true)
        );
        assert!(!reception_action(true, &state).1);
    }
}
