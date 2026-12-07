use std::path::Path;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        UI::{
            Controls::*,
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::{
                GetFocus, GetKeyState, SetFocus, VK_CONTROL, VK_MENU, VK_SHIFT,
            },
            Shell::{DefSubclassProc, GetWindowSubclass, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
    core::{BOOL, PCWSTR, Result, w},
};
const ROOT: PCWSTR = w!("DynamicBar.DialogTheme");
const BACK: u32 = 0x1c1d22;
const FIELD: u32 = 0x25262d;
const INK: u32 = 0xf1efea;
thread_local! {
    static SYNTHETIC_KEYS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
pub struct CheckKeyboard(bool);
pub fn check_keyboard() -> CheckKeyboard {
    CheckKeyboard(SYNTHETIC_KEYS.replace(true))
}
impl Drop for CheckKeyboard {
    fn drop(&mut self) {
        SYNTHETIC_KEYS.set(self.0);
    }
}
struct AccessibleLabel {
    service: windows::Win32::UI::Accessibility::IAccPropServices,
    _apartment: crate::drag_drop::OleApartment,
}
pub fn accessible_name(hwnd: HWND, id: i32, name: &str) -> Result<()> {
    use windows::Win32::{
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UI::Accessibility::{CAccPropServices, IAccPropServices, PROPID_ACC_NAME},
    };
    let control = unsafe { GetDlgItem(Some(hwnd), id)? };
    let name: Vec<_> = name.encode_utf16().chain(Some(0)).collect();
    let mut existing = 0;
    if unsafe { GetWindowSubclass(control, Some(accessible_label), 55, Some(&mut existing)) }
        .as_bool()
    {
        let label = unsafe { &*(existing as *const AccessibleLabel) };
        return unsafe {
            label.service.SetHwndPropStr(
                control,
                OBJID_CLIENT.0 as u32,
                CHILDID_SELF,
                PROPID_ACC_NAME,
                PCWSTR(name.as_ptr()),
            )
        };
    }
    let apartment = crate::drag_drop::OleApartment::new()?;
    let service: IAccPropServices =
        unsafe { CoCreateInstance(&CAccPropServices, None, CLSCTX_INPROC_SERVER)? };
    let label = Box::new(AccessibleLabel {
        service,
        _apartment: apartment,
    });
    unsafe {
        label.service.SetHwndPropStr(
            control,
            OBJID_CLIENT.0 as u32,
            CHILDID_SELF,
            PROPID_ACC_NAME,
            PCWSTR(name.as_ptr()),
        )?;
        if let Err(error) = SetWindowSubclass(
            control,
            Some(accessible_label),
            55,
            (&*label as *const AccessibleLabel) as usize,
        )
        .ok()
        {
            let _ = label.service.ClearHwndProps(
                control,
                OBJID_CLIENT.0 as u32,
                CHILDID_SELF,
                &[PROPID_ACC_NAME],
            );
            return Err(error);
        }
    }
    let _ = Box::into_raw(label);
    Ok(())
}
unsafe extern "system" fn accessible_label(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    unsafe {
        if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(accessible_label), id);
            let label = Box::from_raw(data as *mut AccessibleLabel);
            let _ = label.service.ClearHwndProps(
                hwnd,
                OBJID_CLIENT.0 as u32,
                CHILDID_SELF,
                &[windows::Win32::UI::Accessibility::PROPID_ACC_NAME],
            );
            let result = DefSubclassProc(hwnd, msg, w, l);
            drop(label);
            return result;
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}
pub fn check_embedded_backdrop(owner: HWND, dialog: HWND, content: i32) -> Result<()> {
    let source = crate::draw::Surface::new(1200, 900)?;
    let target = crate::draw::Surface::new(400, 300)?;
    unsafe {
        let brush = CreateSolidBrush(COLORREF(0x00443322));
        FillRect(
            source.dc,
            &RECT {
                right: 1200,
                bottom: 900,
                ..Default::default()
            },
            brush,
        );
        let _ = DeleteObject(brush.into());
        SetPropW(owner, crate::controls::BACKDROP, Some(HANDLE(source.dc.0)))?;
        let result = (|| -> Result<()> {
            let child = GetDlgItem(Some(dialog), content)?;
            SetPixelV(target.dc, 4, 4, COLORREF(0x0000ff00)).ok()?;
            SendMessageW(
                dialog,
                WM_CTLCOLORSTATIC,
                Some(WPARAM(target.dc.0 as usize)),
                Some(LPARAM(child.0 as isize)),
            );
            assert_eq!(
                GetPixel(target.dc, 4, 4),
                COLORREF(0x00443322),
                "Transparent embedded text must replace the previous panel background before drawing"
            );
            Ok(())
        })();
        let _ = RemovePropW(owner, crate::controls::BACKDROP);
        result
    }
}

pub fn check_accessible_name(hwnd: HWND, id: i32, expected: &str) -> Result<()> {
    use windows::{
        Win32::{
            System::Variant::VARIANT,
            UI::Accessibility::{AccessibleObjectFromWindow, IAccessible},
        },
        core::Interface,
    };
    let _ole = crate::drag_drop::OleApartment::new()?;
    let mut object: Option<IAccessible> = None;
    unsafe {
        AccessibleObjectFromWindow(
            GetDlgItem(Some(hwnd), id)?,
            OBJID_CLIENT.0 as u32,
            &IAccessible::IID,
            (&mut object as *mut Option<IAccessible>).cast(),
        )?;
        let object = object.ok_or_else(windows::core::Error::from_thread)?;
        assert_eq!(
            object.get_accName(&VARIANT::from(0i32))?.to_string(),
            expected
        );
    }
    Ok(())
}
pub fn first_visible<T: Clone>(hwnd: HWND, id: i32, keys: &[T]) -> Option<T> {
    let index =
        unsafe { SendMessageW(GetDlgItem(Some(hwnd), id).ok()?, LB_GETTOPINDEX, None, None).0 };
    keys.get(usize::try_from(index).ok()?).cloned()
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SearchAction {
    Focus,
    Clear,
}
fn search_action(
    key: usize,
    ctrl: bool,
    alt: bool,
    shift: bool,
    has_query: bool,
) -> Option<SearchAction> {
    if alt || shift {
        return None;
    }
    match key {
        0x46 if ctrl => Some(SearchAction::Focus),
        0x1b if !ctrl && has_query => Some(SearchAction::Clear),
        _ => None,
    }
}
pub fn search_shortcuts(hwnd: HWND, id: i32) -> Result<()> {
    unsafe {
        let search = GetDlgItem(Some(hwnd), id)?;
        let mut child = GetWindow(hwnd, GW_CHILD).ok();
        while let Some(control) = child {
            SetWindowSubclass(control, Some(search_keys), 54, search.0 as usize).ok()?;
            child = GetWindow(control, GW_HWNDNEXT).ok();
        }
    }
    Ok(())
}
unsafe extern "system" fn search_keys(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    unsafe {
        if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(search_keys), id);
            return DefSubclassProc(hwnd, msg, w, l);
        }
        let search = HWND(data as *mut _);
        if !IsWindow(Some(search)).as_bool() {
            return DefSubclassProc(hwnd, msg, w, l);
        }
        if matches!(msg, WM_KEYDOWN | WM_GETDLGCODE | WM_CHAR) {
            let synthetic = SYNTHETIC_KEYS.get();
            let ctrl = !synthetic && GetKeyState(VK_CONTROL.0 as i32) < 0;
            let alt = !synthetic && GetKeyState(VK_MENU.0 as i32) < 0;
            let shift = !synthetic && GetKeyState(VK_SHIFT.0 as i32) < 0;
            let action = search_action(w.0, ctrl, alt, shift, GetWindowTextLengthW(search) > 0);
            if msg == WM_GETDLGCODE && action.is_some() {
                return LRESULT(DefSubclassProc(hwnd, msg, w, l).0 | DLGC_WANTMESSAGE as isize);
            }
            if msg == WM_GETDLGCODE && matches!(w.0, 9 | 13 | 27) {
                return LRESULT(
                    DefSubclassProc(hwnd, msg, w, l).0
                        & !((DLGC_WANTMESSAGE | DLGC_WANTTAB) as isize),
                );
            }
            if msg == WM_KEYDOWN {
                match action {
                    Some(SearchAction::Focus) => {
                        let _ = SetFocus(Some(search));
                        SendMessageW(search, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                        return LRESULT(0);
                    }
                    Some(SearchAction::Clear) => {
                        let _ = SetWindowTextW(search, w!(""));
                        return LRESULT(0);
                    }
                    None => {}
                }
            }
            if msg == WM_CHAR && !alt && !shift && ((w.0 == 6 && ctrl) || (w.0 == 27 && !ctrl)) {
                return LRESULT(0);
            }
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}
fn rgb(v: u32) -> COLORREF {
    COLORREF(((v & 255) << 16) | (v & 0xff00) | ((v >> 16) & 255))
}
pub(crate) fn high_contrast() -> bool {
    #[repr(C)]
    struct Contrast {
        size: u32,
        flags: u32,
        scheme: *mut u16,
    }
    let mut value = Contrast {
        size: std::mem::size_of::<Contrast>() as u32,
        flags: 0,
        scheme: std::ptr::null_mut(),
    };
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            value.size,
            Some((&mut value as *mut Contrast).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS::default(),
        )
        .is_ok()
            && value.flags & 1 != 0
    }
}
fn class(hwnd: HWND) -> String {
    let mut value = [0u16; 32];
    let length = unsafe { GetClassNameW(hwnd, &mut value) }.max(0) as usize;
    String::from_utf16_lossy(&value[..length])
}
pub fn apply(hwnd: HWND, primary: i32) {
    // Text behavior also applies when high contrast keeps the native painting.
    unsafe {
        let mut child = GetWindow(hwnd, GW_CHILD).ok();
        while let Some(control) = child {
            if class(control).eq_ignore_ascii_case("Edit") {
                let _ = crate::controls::text_shortcuts(control);
            }
            child = GetWindow(control, GW_HWNDNEXT).ok();
        }
    }
    if high_contrast() {
        return;
    }
    unsafe {
        if !GetPropW(hwnd, ROOT).is_invalid() {
            return;
        }
        let _ = SetPropW(hwnd, ROOT, Some(HANDLE(std::ptr::dangling_mut())));
        let dark = BOOL(1);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark as *const BOOL).cast(),
            std::mem::size_of::<BOOL>() as u32,
        );
        let mut child = GetWindow(hwnd, GW_CHILD).ok();
        while let Some(control) = child {
            let style = GetWindowLongPtrW(control, GWL_STYLE) as u32;
            match class(control).as_str() {
                "Button" | "BUTTON" if style & 0xf <= BS_DEFPUSHBUTTON as u32 => {
                    let _ = crate::controls::style_button(control);
                    let _ = SetWindowSubclass(
                        control,
                        Some(button),
                        51,
                        usize::from(GetDlgCtrlID(control) == primary),
                    );
                }
                "Button" | "BUTTON" if style & 0xf == BS_AUTOCHECKBOX as u32 => {
                    let _ = crate::controls::style_button(control);
                    let _ = SetWindowSubclass(control, Some(button), 51, 2);
                }
                "Button" | "BUTTON" if style & 0xf == BS_AUTORADIOBUTTON as u32 => {
                    let _ = crate::controls::style_button(control);
                    let _ = SetWindowSubclass(control, Some(button), 51, 3);
                }
                "Edit" | "EDIT" => {
                    SetWindowLongPtrW(control, GWL_STYLE, (style & !WS_BORDER.0) as isize);
                    SetWindowLongPtrW(
                        control,
                        GWL_EXSTYLE,
                        GetWindowLongPtrW(control, GWL_EXSTYLE) & !(WS_EX_CLIENTEDGE.0 as isize),
                    );
                    let _ = SetWindowSubclass(control, Some(field), 52, 0);
                    let _ = SetWindowPos(
                        control,
                        None,
                        0,
                        0,
                        0,
                        0,
                        SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    field_geometry(control);
                }
                "ListBox" | "LISTBOX" => {
                    SetWindowLongPtrW(control, GWL_STYLE, (style & !WS_BORDER.0) as isize);
                    SetWindowLongPtrW(
                        control,
                        GWL_EXSTYLE,
                        GetWindowLongPtrW(control, GWL_EXSTYLE) & !(WS_EX_CLIENTEDGE.0 as isize),
                    );
                    let _ = SetWindowSubclass(control, Some(list), 53, 0);
                    let _ = SetWindowPos(
                        control,
                        None,
                        0,
                        0,
                        0,
                        0,
                        SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    clip_list(control);
                }
                _ => {}
            }
            child = GetWindow(control, GW_HWNDNEXT).ok();
        }
    }
}
pub fn reading_surface(hwnd: HWND, id: i32) -> Result<()> {
    unsafe {
        let control = GetDlgItem(Some(hwnd), id)?;
        let _ = RemoveWindowSubclass(control, Some(field), 52);
        if SetWindowRgn(control, None, false) == 0 {
            return Err(windows::core::Error::from_thread());
        }
    }
    Ok(())
}

pub fn message(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> Option<isize> {
    unsafe {
        if message == WM_MEASUREITEM && l.0 != 0 {
            let item = &mut *(l.0 as *mut MEASUREITEMSTRUCT);
            if item.CtlType == ODT_MENU {
                return Some(crate::popup_menu::measure(item).0);
            }
            if item.CtlType == ODT_LISTBOX {
                item.itemHeight = crate::controls::scale(28, GetDpiForWindow(hwnd).max(96)) as u32;
                return Some(1);
            }
        }
        if message == WM_DRAWITEM && l.0 != 0 {
            let item = &*(l.0 as *const DRAWITEMSTRUCT);
            if item.CtlType == ODT_MENU {
                return Some(crate::popup_menu::draw(item).0);
            }
            if item.CtlType == ODT_LISTBOX {
                paint_list(hwnd, item);
                return Some(1);
            }
        }
        if message == WM_MENUCHAR {
            return Some(crate::popup_menu::menu_char(w.0 as u16, HMENU(l.0 as *mut _)).0);
        }
        if GetPropW(hwnd, ROOT).is_invalid() {
            return None;
        }
        match message {
            WM_ERASEBKGND => {
                let dc = HDC(w.0 as *mut _);
                let mut rect = RECT::default();
                let _ = GetClientRect(hwnd, &mut rect);
                SetDCBrushColor(dc, rgb(BACK));
                FillRect(dc, &rect, HBRUSH(GetStockObject(DC_BRUSH).0));
                Some(1)
            }
            WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX
            | WM_CTLCOLORBTN => {
                let dc = HDC(w.0 as *mut _);
                let control = HWND(l.0 as *mut _);
                let name = class(control);
                let background =
                    if name.eq_ignore_ascii_case("edit") || name.eq_ignore_ascii_case("listbox") {
                        FIELD
                    } else {
                        BACK
                    };
                let enabled =
                    windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(control).as_bool();
                SetTextColor(dc, rgb(if enabled { INK } else { 0x999ba5 }));
                SetBkColor(dc, rgb(background));
                SetDCBrushColor(dc, rgb(background));
                Some(GetStockObject(DC_BRUSH).0 as isize)
            }
            WM_NCDESTROY => {
                let _ = RemovePropW(hwnd, ROOT);
                None
            }
            _ => None,
        }
    }
}
unsafe fn clip_list(hwnd: HWND) {
    unsafe {
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return;
        }
        let radius = crate::controls::scale(16, GetDpiForWindow(hwnd).max(96));
        let region = CreateRoundRectRgn(
            0,
            0,
            rect.right - rect.left + 1,
            rect.bottom - rect.top + 1,
            radius,
            radius,
        );
        if !region.is_invalid() && SetWindowRgn(hwnd, Some(region), true) == 0 {
            let _ = DeleteObject(region.into());
        }
    }
}
unsafe fn paint_list(owner: HWND, item: &DRAWITEMSTRUCT) {
    unsafe {
        let dc = item.hDC;
        let saved = SaveDC(dc);
        let dark = !GetPropW(owner, ROOT).is_invalid();
        let base = if dark {
            rgb(FIELD)
        } else {
            COLORREF(GetSysColor(COLOR_WINDOW))
        };
        let selected = item.itemState.0 & ODS_SELECTED.0 != 0;
        SetDCBrushColor(dc, base);
        FillRect(dc, &item.rcItem, HBRUSH(GetStockObject(DC_BRUSH).0));
        let mut edges = item.rcItem;
        edges.left += 4;
        edges.right -= 4;
        edges.top += 2;
        edges.bottom -= 2;
        if selected {
            SetDCBrushColor(
                dc,
                if dark {
                    rgb(0x3a3d49)
                } else {
                    COLORREF(GetSysColor(COLOR_HIGHLIGHT))
                },
            );
            SelectObject(dc, GetStockObject(DC_BRUSH));
            SelectObject(dc, GetStockObject(NULL_PEN));
            let _ = RoundRect(dc, edges.left, edges.top, edges.right, edges.bottom, 12, 12);
        }
        if item.itemID != u32::MAX && item.CtlID != 1101 {
            let length = SendMessageW(
                item.hwndItem,
                LB_GETTEXTLEN,
                Some(WPARAM(item.itemID as usize)),
                None,
            )
            .0;
            if (0..=512).contains(&length) {
                let mut value = vec![0u16; length as usize + 1];
                SendMessageW(
                    item.hwndItem,
                    LB_GETTEXT,
                    Some(WPARAM(item.itemID as usize)),
                    Some(LPARAM(value.as_mut_ptr() as isize)),
                );
                let font = SendMessageW(item.hwndItem, WM_GETFONT, None, None);
                if font.0 != 0 {
                    SelectObject(dc, HGDIOBJ(font.0 as *mut _));
                }
                let ink = if dark {
                    rgb(INK)
                } else {
                    COLORREF(GetSysColor(if selected {
                        COLOR_HIGHLIGHTTEXT
                    } else {
                        COLOR_WINDOWTEXT
                    }))
                };
                SetTextColor(dc, ink);
                SetBkMode(dc, TRANSPARENT);
                edges.left += if item.CtlID == 1101 {
                    crate::controls::scale(34, GetDpiForWindow(item.hwndItem).max(96))
                } else {
                    8
                };
                edges.right -= 8;
                let color = if dark {
                    INK
                } else {
                    ((ink.0 & 255) << 16) | (ink.0 & 0xff00) | ((ink.0 >> 16) & 255)
                };
                if !crate::draw::paint_text(
                    dc,
                    edges,
                    &String::from_utf16_lossy(&value[..length as usize]),
                    crate::controls::scale(14, GetDpiForWindow(item.hwndItem).max(96)),
                    color,
                    false,
                ) {
                    DrawTextW(
                        dc,
                        &mut value[..length as usize],
                        &mut edges,
                        DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
                    );
                }
            }
        }
        if item.itemState.0 & ODS_FOCUS.0 != 0 {
            let _ = DrawFocusRect(dc, &item.rcItem);
        }
        let _ = RestoreDC(dc, saved);
    }
}
unsafe fn notice_scrollbar(hwnd: HWND, target: Option<HDC>) {
    unsafe {
        if GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_VSCROLL.0 == 0 {
            return;
        }
        let mut window = RECT::default();
        let mut client = RECT::default();
        let mut scroll = SCROLLINFO {
            cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
            fMask: SIF_ALL,
            ..Default::default()
        };
        if GetWindowRect(hwnd, &mut window).is_err()
            || GetClientRect(hwnd, &mut client).is_err()
            || GetScrollInfo(hwnd, SB_VERT, &mut scroll).is_err()
        {
            return;
        }
        let dc = target.unwrap_or_else(|| GetWindowDC(Some(hwnd)));
        if dc.is_invalid() {
            return;
        }
        let saved = SaveDC(dc);
        let width = window.right - window.left;
        let height = window.bottom - window.top;
        let track = RECT {
            left: client.right,
            top: 0,
            right: width,
            bottom: height,
        };
        SetDCBrushColor(dc, rgb(FIELD));
        FillRect(dc, &track, HBRUSH(GetStockObject(DC_BRUSH).0));
        let dpi = GetDpiForWindow(hwnd).max(96);
        let inset = crate::controls::scale(16, dpi).min(height / 3);
        let travel = (height - 2 * inset).max(1);
        let range = (i64::from(scroll.nMax) - i64::from(scroll.nMin) + 1).max(1);
        let page = i64::from(scroll.nPage).min(range);
        if range > page {
            let length = ((i64::from(travel) * page / range) as i32)
                .max(crate::controls::scale(14, dpi))
                .min(travel);
            let offset = ((i64::from(scroll.nPos) - i64::from(scroll.nMin)).clamp(0, range - page)
                * i64::from(travel - length)
                / (range - page)) as i32;
            let thickness = crate::controls::scale(4, dpi).min((width - client.right).max(1));
            let x = client.right + (width - client.right - thickness) / 2;
            SetDCBrushColor(dc, rgb(0x737580));
            SelectObject(dc, GetStockObject(DC_BRUSH));
            SelectObject(dc, GetStockObject(NULL_PEN));
            let _ = RoundRect(
                dc,
                x,
                inset + offset,
                x + thickness,
                inset + offset + length,
                thickness,
                thickness,
            );
        }
        let _ = RestoreDC(dc, saved);
        if target.is_none() {
            ReleaseDC(Some(hwnd), dc);
        }
    }
}

unsafe extern "system" fn list(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        let themed_notice = GetDlgCtrlID(hwnd) == 1101
            && GetParent(hwnd).is_ok_and(|parent| !GetPropW(parent, ROOT).is_invalid());
        if themed_notice && msg == WM_NCPAINT {
            notice_scrollbar(hwnd, None);
            return LRESULT(0);
        }
        if matches!(msg, WM_PAINT | WM_PRINTCLIENT)
            && SendMessageW(hwnd, LB_GETCOUNT, None, None).0 == 0
        {
            let mut paint = PAINTSTRUCT::default();
            let dc = if msg == WM_PAINT {
                BeginPaint(hwnd, &mut paint)
            } else {
                HDC(w.0 as *mut _)
            };
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            if !crate::draw::buffered_paint(dc, rect, |staging| {
                paint_empty_list(hwnd, staging, rect)
            }) {
                paint_empty_list(hwnd, dc, rect);
            }
            if msg == WM_PAINT {
                let _ = EndPaint(hwnd, &paint);
            }
            return LRESULT(0);
        }
        let result = DefSubclassProc(hwnd, msg, w, l);
        if themed_notice
            && matches!(
                msg,
                WM_PAINT | WM_VSCROLL | WM_MOUSEWHEEL | LB_SETTOPINDEX | WM_SIZE | WM_PRINT
            )
        {
            notice_scrollbar(
                hwnd,
                if msg == WM_PRINT {
                    Some(HDC(w.0 as *mut _))
                } else {
                    None
                },
            );
        }
        if msg == WM_SIZE {
            clip_list(hwnd);
        }
        if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(list), id);
        }
        result
    }
}

unsafe fn paint_empty_list(hwnd: HWND, dc: HDC, mut rect: RECT) {
    unsafe {
        let saved = SaveDC(dc);
        SetDCBrushColor(dc, rgb(FIELD));
        FillRect(dc, &rect, HBRUSH(GetStockObject(DC_BRUSH).0));
        rect.left += 16;
        rect.right -= 16;
        rect.top += 24;
        SetTextColor(dc, rgb(0xb7b9c4));
        SetBkMode(dc, TRANSPARENT);
        let font = SendMessageW(hwnd, WM_GETFONT, None, None);
        if font.0 != 0 {
            SelectObject(dc, HGDIOBJ(font.0 as *mut _));
        }
        let mut text: Vec<_> = "Sin elementos para mostrar".encode_utf16().collect();
        DrawTextW(
            dc,
            &mut text,
            &mut rect,
            DT_CENTER | DT_WORDBREAK | DT_NOPREFIX,
        );
        let _ = RestoreDC(dc, saved);
    }
}
unsafe fn field_geometry(hwnd: HWND) {
    unsafe {
        let mut rect = RECT::default();
        if GetClientRect(hwnd, &mut rect).is_err() {
            return;
        }
        let dpi = GetDpiForWindow(hwnd).max(96);
        let p = |v| crate::controls::scale(v, dpi);
        let mut outer = RECT::default();
        let _ = GetWindowRect(hwnd, &mut outer);
        let region = CreateRoundRectRgn(
            0,
            0,
            outer.right - outer.left + 1,
            outer.bottom - outer.top + 1,
            p(16),
            p(16),
        );
        if !region.is_invalid() && SetWindowRgn(hwnd, Some(region), true) == 0 {
            let _ = DeleteObject(region.into());
        }
        SendMessageW(
            hwnd,
            EM_SETMARGINS,
            Some(WPARAM(3)),
            Some(LPARAM((p(8) | p(8) << 16) as isize)),
        );
        if GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & ES_MULTILINE as u32 != 0 {
            rect.left = p(8);
            let search = matches!(GetDlgCtrlID(hwnd), 950 | 1112);
            let mut metrics = TEXTMETRICW::default();
            let dc = GetDC(Some(hwnd));
            let font = SendMessageW(hwnd, WM_GETFONT, None, None);
            let previous = SelectObject(dc, HGDIOBJ(font.0 as *mut _));
            let _ = GetTextMetricsW(dc, &mut metrics);
            SelectObject(dc, previous);
            let _ = ReleaseDC(Some(hwnd), dc);
            rect.top = if search {
                ((rect.bottom - metrics.tmHeight) / 2).max(0)
            } else {
                p(6)
            };
            rect.right -= p(8);
            rect.bottom -= if search { rect.top } else { p(6) };
            SendMessageW(
                hwnd,
                EM_SETRECT,
                None,
                Some(LPARAM(&rect as *const RECT as isize)),
            );
        }
    }
}
unsafe fn border(hwnd: HWND, dc: HDC) {
    unsafe {
        let saved = SaveDC(dc);
        let mut rect = RECT::default();
        let _ = GetClientRect(hwnd, &mut rect);
        SelectObject(dc, GetStockObject(NULL_BRUSH));
        SelectObject(dc, GetStockObject(DC_PEN));
        SetDCPenColor(
            dc,
            rgb(if GetFocus() == hwnd {
                0xc0ccdf
            } else {
                if matches!(GetDlgCtrlID(hwnd), 950 | 1112) {
                    0x3d3f48
                } else {
                    0x676b77
                }
            }),
        );
        let radius = crate::controls::scale(16, GetDpiForWindow(hwnd).max(96));
        let _ = RoundRect(dc, 0, 0, rect.right, rect.bottom, radius, radius);
        let _ = RestoreDC(dc, saved);
    }
}
unsafe fn search_hint(hwnd: HWND, dc: HDC) {
    unsafe {
        let id = GetDlgCtrlID(hwnd);
        if !matches!(id, 950 | 1112) || GetWindowTextLengthW(hwnd) > 0 {
            return;
        }
        let mut rect = RECT::default();
        let _ = GetClientRect(hwnd, &mut rect);
        let dpi = GetDpiForWindow(hwnd).max(96);
        rect.left = crate::controls::scale(8, dpi);
        rect.right -= crate::controls::scale(8, dpi);
        crate::draw::paint_text(
            dc,
            rect,
            if id == 950 {
                "Buscar en tus copias…"
            } else {
                "Buscar notificaciones…"
            },
            crate::controls::scale(14, dpi),
            0x9699a4,
            false,
        );
    }
}
unsafe extern "system" fn field(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        if msg == WM_CHAR && matches!(GetDlgCtrlID(hwnd), 950 | 1112) && matches!(w.0, 10 | 13) {
            return LRESULT(0);
        }
        let search = matches!(GetDlgCtrlID(hwnd), 950 | 1112);
        if search && msg == WM_PRINTCLIENT {
            let mut bounds = RECT::default();
            let _ = GetClientRect(hwnd, &mut bounds);
            crate::draw::paint_control(
                HDC(w.0 as *mut _),
                bounds,
                crate::draw::ControlStyle {
                    kind: crate::draw::ControlKind::Surface,
                    fill: Some(FIELD),
                    ink: INK,
                    focused: false,
                    playing: false,
                },
            );
        }
        let normalized = if search && matches!(msg, WM_SETTEXT | EM_REPLACESEL) && l.0 != 0 {
            PCWSTR(l.0 as *const u16)
                .to_string()
                .ok()
                .filter(|s| s.contains(['\r', '\n']))
                .map(|s| {
                    s.replace("\r\n", " ")
                        .replace(['\r', '\n'], " ")
                        .encode_utf16()
                        .chain(Some(0))
                        .collect::<Vec<_>>()
                })
        } else {
            None
        };
        let input = normalized
            .as_ref()
            .map_or(l, |v| LPARAM(v.as_ptr() as isize));
        let result = DefSubclassProc(hwnd, msg, w, input);
        if search && msg == WM_PASTE {
            let mut value = [0u16; 201];
            let length = GetWindowTextW(hwnd, &mut value).max(0) as usize;
            let text = String::from_utf16_lossy(&value[..length]);
            if text.contains(['\r', '\n']) {
                let mut caret = 0u32;
                SendMessageW(
                    hwnd,
                    EM_GETSEL,
                    None,
                    Some(LPARAM(&mut caret as *mut u32 as isize)),
                );
                let caret = String::from_utf16_lossy(&value[..(caret as usize).min(length)])
                    .replace("\r\n", " ")
                    .replace(['\r', '\n'], " ")
                    .encode_utf16()
                    .count();
                let text: Vec<_> = text
                    .replace("\r\n", " ")
                    .replace(['\r', '\n'], " ")
                    .encode_utf16()
                    .chain(Some(0))
                    .collect();
                SendMessageW(hwnd, WM_SETTEXT, None, Some(LPARAM(text.as_ptr() as isize)));
                SendMessageW(
                    hwnd,
                    EM_SETSEL,
                    Some(WPARAM(caret)),
                    Some(LPARAM(caret as isize)),
                );
            }
        }

        match msg {
            WM_SETTEXT if matches!(GetDlgCtrlID(hwnd), 950 | 1112) => {
                // Multiline Edit omits EN_CHANGE for WM_SETTEXT; searches still need to refresh.
                if let Ok(parent) = GetParent(hwnd) {
                    SendMessageW(
                        parent,
                        WM_COMMAND,
                        Some(WPARAM(
                            GetDlgCtrlID(hwnd) as usize | ((EN_CHANGE as usize) << 16),
                        )),
                        Some(LPARAM(hwnd.0 as isize)),
                    );
                }
            }
            WM_SIZE | WM_SETFONT => field_geometry(hwnd),
            WM_PAINT => {
                let dc = GetDC(Some(hwnd));
                if !dc.is_invalid() {
                    search_hint(hwnd, dc);
                    border(hwnd, dc);
                    ReleaseDC(Some(hwnd), dc);
                }
            }
            WM_PRINTCLIENT => {
                search_hint(hwnd, HDC(w.0 as *mut _));
                border(hwnd, HDC(w.0 as *mut _));
            }
            WM_SETFOCUS | WM_KILLFOCUS => {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(hwnd, Some(field), id);
            }
            _ => {}
        }
        result
    }
}
unsafe fn paint_button(hwnd: HWND, dc: HDC, mode: usize) {
    let mut rect = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rect);
    }
    if !crate::draw::buffered_paint(dc, rect, |staging| unsafe {
        paint_button_contents(hwnd, staging, mode)
    }) {
        unsafe {
            paint_button_contents(hwnd, dc, mode);
        }
    }
}

unsafe fn paint_button_contents(hwnd: HWND, dc: HDC, mode: usize) {
    unsafe {
        let saved = SaveDC(dc);
        let mut rect = RECT::default();
        let _ = GetClientRect(hwnd, &mut rect);
        let mut parent = GetParent(hwnd).ok();
        let mut embedded = false;
        while let Some(owner) = parent {
            if !GetPropW(owner, crate::controls::BACKDROP).is_invalid() {
                embedded = true;
                break;
            }
            if GetWindowLongPtrW(owner, GWL_STYLE) as u32 & WS_CHILD.0 == 0 {
                break;
            }
            parent = GetParent(owner).ok();
        }
        if embedded {
            crate::controls::paint_backdrop(hwnd, dc, &rect);
        } else {
            SetDCBrushColor(dc, rgb(BACK));
            FillRect(dc, &rect, HBRUSH(GetStockObject(DC_BRUSH).0));
        }
        let enabled = windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(hwnd).as_bool();
        let state = SendMessageW(hwnd, BM_GETSTATE, None, None).0 as u32;
        let hover = !GetPropW(hwnd, w!("DynamicBar.Hover")).is_invalid();
        let pressed = state & BST_PUSHED != 0;
        let primary = mode == 1 || mode == 3 && SendMessageW(hwnd, BM_GETCHECK, None, None).0 == 1;
        if mode == 2 {
            let dpi = GetDpiForWindow(hwnd).max(96);
            let p = |v| crate::controls::scale(v, dpi);
            let checked = SendMessageW(hwnd, BM_GETCHECK, None, None).0 == 1;
            let y = (rect.bottom - p(16)) / 2;
            let edges = RECT {
                left: p(1),
                top: y,
                right: p(17),
                bottom: y + p(16),
            };
            let _ = crate::draw::paint_control(
                dc,
                edges,
                crate::draw::ControlStyle {
                    kind: crate::draw::ControlKind::Surface,
                    fill: Some(if checked { 0xe8e7e3 } else { FIELD }),
                    ink: INK,
                    focused: GetFocus() == hwnd,
                    playing: false,
                },
            );
            SelectObject(dc, GetStockObject(DC_PEN));
            SetDCPenColor(dc, rgb(if checked { 0x191a20 } else { 0x979ba7 }));
            if checked {
                let _ = MoveToEx(dc, p(4), y + p(8), None);
                let _ = LineTo(dc, p(7), y + p(11));
                let _ = LineTo(dc, p(13), y + p(5));
            } else {
                SelectObject(dc, GetStockObject(NULL_BRUSH));
                let _ = RoundRect(
                    dc,
                    edges.left,
                    edges.top,
                    edges.right,
                    edges.bottom,
                    p(6),
                    p(6),
                );
            }
            let mut value = [0u16; 256];
            let len = GetWindowTextW(hwnd, &mut value).max(0) as usize;
            let font = SendMessageW(hwnd, WM_GETFONT, None, None);
            if font.0 != 0 {
                SelectObject(dc, HGDIOBJ(font.0 as *mut _));
            }
            SetTextColor(dc, rgb(if enabled { INK } else { 0x999ba5 }));
            SetBkMode(dc, TRANSPARENT);
            rect.left = p(25);
            if !crate::draw::paint_text(
                dc,
                rect,
                &String::from_utf16_lossy(&value[..len]),
                p(13),
                if enabled { INK } else { 0x999ba5 },
                false,
            ) {
                DrawTextW(
                    dc,
                    &mut value[..len],
                    &mut rect,
                    DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
                );
            }
            let _ = RestoreDC(dc, saved);
            return;
        }
        let fill = if primary && enabled {
            if pressed {
                0xc7c7c5
            } else if hover {
                0xf9f7f1
            } else {
                0xe8e7e3
            }
        } else if pressed {
            0x40424c
        } else if hover && enabled {
            0x383a45
        } else {
            0x2c2e37
        };
        let hover_amount = crate::controls::feedback_value(hwnd, false);
        let press_amount = crate::controls::feedback_value(hwnd, true);
        let fill = if enabled {
            let base = if primary { 0xe8e7e3 } else { 0x2c2e37 };
            let hovered = if primary { 0xf9f7f1 } else { 0x383a45 };
            crate::controls::blend_color(
                crate::controls::blend_color(base, hovered, hover_amount),
                if primary { 0xc7c7c5 } else { 0x40424c },
                press_amount,
            )
        } else {
            fill
        };
        let inset = ((rect.bottom - rect.top) as f32 * 0.02 * press_amount).round() as i32;
        rect.left += inset;
        rect.right -= inset;
        rect.top += inset;
        rect.bottom -= inset;
        let ink = if primary && enabled {
            0x17181c
        } else if enabled {
            INK
        } else {
            0x999ba5
        };
        let _ = crate::draw::paint_control(
            dc,
            rect,
            crate::draw::ControlStyle {
                kind: crate::draw::ControlKind::Surface,
                fill: Some(fill),
                ink,
                focused: GetFocus() == hwnd,
                playing: false,
            },
        );
        let mut value = [0u16; 256];
        let length = GetWindowTextW(hwnd, &mut value).max(0) as usize;
        let font = SendMessageW(hwnd, WM_GETFONT, None, None);
        if font.0 != 0 {
            SelectObject(dc, HGDIOBJ(font.0 as *mut _));
        }
        SetTextColor(dc, rgb(ink));
        SetBkMode(dc, TRANSPARENT);
        rect.left += 6;
        rect.right -= 6;
        if !crate::draw::paint_text(
            dc,
            rect,
            &String::from_utf16_lossy(&value[..length]),
            crate::controls::scale(14, GetDpiForWindow(hwnd).max(96)),
            ink,
            true,
        ) {
            DrawTextW(
                dc,
                &mut value[..length],
                &mut rect,
                DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        }
        let _ = RestoreDC(dc, saved);
    }
}
unsafe extern "system" fn button(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    primary: usize,
) -> LRESULT {
    unsafe {
        if msg == WM_PAINT {
            let mut paint = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut paint);
            paint_button(hwnd, dc, primary);
            let _ = EndPaint(hwnd, &paint);
            return LRESULT(0);
        }
        if msg == WM_PRINTCLIENT {
            paint_button(hwnd, HDC(w.0 as *mut _), primary);
            return LRESULT(0);
        }
        let result = DefSubclassProc(hwnd, msg, w, l);
        if matches!(
            msg,
            WM_SETFOCUS
                | WM_KILLFOCUS
                | WM_ENABLE
                | WM_MOUSEMOVE
                | WM_MOUSELEAVE
                | WM_LBUTTONDOWN
                | WM_LBUTTONUP
                | WM_KEYDOWN
                | WM_KEYUP
                | BM_SETSTYLE
                | BM_SETSTATE
                | BM_SETCHECK
        ) {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
        if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(button), id);
        }
        result
    }
}
pub fn export(hwnd: HWND, path: &Path) -> Result<()> {
    unsafe {
        let mut rect = RECT::default();
        GetWindowRect(hwnd, &mut rect)?;
        let surface = crate::draw::Surface::new(rect.right - rect.left, rect.bottom - rect.top)?;
        SendMessageW(
            hwnd,
            WM_PRINT,
            Some(WPARAM(surface.dc.0 as usize)),
            Some(LPARAM(
                (PRF_NONCLIENT | PRF_CLIENT | PRF_ERASEBKGND | PRF_CHILDREN) as isize,
            )),
        );
        assert!(!IsWindowVisible(hwnd).as_bool());
        surface.save_bmp(path)
    }
}

#[cfg(test)]
mod search_key_tests {
    use super::*;
    #[test]
    fn search_keys_leave_navigation_and_system_combinations_native() {
        assert_eq!(
            search_action(0x46, true, false, false, false),
            Some(SearchAction::Focus)
        );
        assert_eq!(
            search_action(0x1b, false, false, false, true),
            Some(SearchAction::Clear)
        );
        assert!(search_action(0x1b, false, false, false, false).is_none());
        for key in [0x09, 0x0d, 0x25, 0x28, 0x41] {
            assert!(search_action(key, false, false, false, true).is_none());
        }
        assert!(search_action(0x46, true, true, false, true).is_none());
        assert!(search_action(0x46, true, false, true, true).is_none());
        assert!(search_action(0x1b, true, false, false, true).is_none());
    }
}
