use dynamicbar_native_preview::{preferences::fullscreen_covers, state::Bounds};
use windows::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    UI::WindowsAndMessaging::*,
};

/// None preserves explicit access to the bar and its own dialogs.
pub fn fullscreen(owner: HWND, monitor: HMONITOR) -> Option<bool> {
    unsafe {
        let window = GetForegroundWindow();
        if window == owner || GetAncestor(window, GA_ROOTOWNER) == owner {
            return None;
        }
        if window.is_invalid()
            || window == GetDesktopWindow()
            || window == GetShellWindow()
            || !IsWindowVisible(window).as_bool()
            || IsIconic(window).as_bool()
        {
            return Some(false);
        }
        let mut class = [0u16; 128];
        let count = GetClassNameW(window, &mut class).max(0) as usize;
        if matches!(
            String::from_utf16_lossy(&class[..count]).as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        ) {
            return Some(false);
        }
        if IsZoomed(window).as_bool()
            && GetWindowLongPtrW(window, GWL_STYLE) as u32 & WS_CAPTION.0 != 0
        {
            return Some(false);
        }
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return Some(false);
        }
        let mut bounds = RECT::default();
        if DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut bounds as *mut RECT).cast(),
            std::mem::size_of::<RECT>() as u32,
        )
        .is_err()
            && GetWindowRect(window, &mut bounds).is_err()
        {
            return Some(false);
        }
        let rect = |r: RECT| Bounds {
            x: r.left,
            y: r.top,
            width: r.right.saturating_sub(r.left),
            height: r.bottom.saturating_sub(r.top),
        };
        Some(fullscreen_covers(rect(bounds), rect(info.rcMonitor)))
    }
}
