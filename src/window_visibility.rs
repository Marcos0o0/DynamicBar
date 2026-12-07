use dynamicbar_native_preview::{preferences::fullscreen_covers, state::Bounds};
use windows::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    UI::{Input::KeyboardAndMouse::IsWindowEnabled, WindowsAndMessaging::*},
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

fn behind(owner: HWND, blocker: HWND) -> bool {
    if owner == blocker || blocker.is_invalid() {
        return false;
    }
    let mut previous = unsafe { GetWindow(owner, GW_HWNDPREV) }.ok();
    for _ in 0..512 {
        let Some(window) = previous else {
            break;
        };
        if window == blocker {
            return true;
        }
        previous = unsafe { GetWindow(window, GW_HWNDPREV) }.ok();
    }
    false
}

fn restore_order(owner: HWND, blocker: HWND) -> windows::core::Result<bool> {
    if !behind(owner, blocker) {
        return Ok(false);
    }
    unsafe {
        SetWindowPos(
            owner,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
        )?;
    }
    Ok(true)
}

/// Call only for a foreground fullscreen window on this bar's monitor.
pub fn keep_above(owner: HWND) {
    unsafe {
        if !IsWindowVisible(owner).as_bool() || !IsWindowEnabled(owner).as_bool() {
            return;
        }
        let foreground = GetForegroundWindow();
        if foreground == owner
            || GetAncestor(foreground, GA_ROOTOWNER) == GetAncestor(owner, GA_ROOTOWNER)
        {
            return;
        }
        let _ = restore_order(owner, foreground);
    }
}

pub fn check() -> windows::core::Result<()> {
    struct Hidden(HWND);
    impl Drop for Hidden {
        fn drop(&mut self) {
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }
    unsafe {
        let foreground = GetForegroundWindow();
        let make = || {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                windows::core::w!("STATIC"),
                None,
                WS_POPUP,
                20,
                20,
                10,
                10,
                None,
                None,
                None,
                None,
            )
            .map(Hidden)
        };
        let bar = make()?;
        let game = make()?;
        SetWindowPos(
            game.0,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )?;
        assert!(behind(bar.0, game.0));
        let mut before = RECT::default();
        GetWindowRect(bar.0, &mut before)?;
        assert!(restore_order(bar.0, game.0)?);
        assert!(!behind(bar.0, game.0));
        assert!(!restore_order(bar.0, game.0)?);
        let mut after = RECT::default();
        GetWindowRect(bar.0, &mut after)?;
        assert_eq!(before, after);
        assert_eq!(GetForegroundWindow(), foreground);
        assert!(!IsWindowVisible(bar.0).as_bool() && !IsWindowVisible(game.0).as_bool());
        assert_eq!(
            GetWindowLongW(bar.0, GWL_EXSTYLE) as u32 & WS_EX_APPWINDOW.0,
            0
        );
    }
    Ok(())
}
