//! Keep the completed image above the root while Windows changes its backing store.
use crate::draw::Surface;
use dynamicbar_native_preview::{dock::Dock, state::Bounds};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::DwmFlush, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
    core::{Result, w},
};
const READY: windows::core::PCWSTR = w!("DynamicBar.HandoffReady");

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => unsafe { DefWindowProcW(hwnd, message, w, l) },
    }
}

pub struct Handoff {
    hwnd: HWND,
    owner: HWND,
    visible: bool,
    ready: bool,
}
impl Handoff {
    pub fn new(owner: HWND) -> Result<Self> {
        unsafe {
            let instance = HINSTANCE(GetModuleHandleW(None)?.0);
            let class = w!("DynamicBar.HandoffShield");
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: instance,
                lpszClassName: class,
                ..Default::default()
            });
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST,
                class,
                None,
                WS_POPUP,
                0,
                0,
                1,
                1,
                Some(owner),
                None,
                Some(instance),
                None,
            )?;
            Ok(Self {
                hwnd,
                owner,
                visible: false,
                ready: false,
            })
        }
    }
    pub fn cover(
        &mut self,
        surface: &Surface,
        bounds: Bounds,
        dpi: u32,
        dock: Dock,
        rounding: u8,
    ) -> Result<()> {
        unsafe {
            let points: Vec<_> = dock
                .outline_rounded(
                    bounds.width as f32 * 96.0 / dpi as f32,
                    bounds.height as f32 * 96.0 / dpi as f32,
                    rounding,
                )
                .into_iter()
                .map(|(x, y)| POINT {
                    x: (x * dpi as f32 / 96.0).round() as i32,
                    y: (y * dpi as f32 / 96.0).round() as i32,
                })
                .collect();
            let region = CreatePolygonRgn(&points, WINDING);
            if region.is_invalid() || SetWindowRgn(self.hwnd, Some(region), false) == 0 {
                let _ = DeleteObject(region.into());
                return Err(windows::core::Error::from_thread());
            }
            UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&POINT {
                    x: bounds.x,
                    y: bounds.y,
                }),
                Some(&SIZE {
                    cx: bounds.width,
                    cy: bounds.height,
                }),
                Some(surface.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                    ..Default::default()
                }),
                ULW_ALPHA,
            )?;
            // Publish readiness only after the complete bitmap and region are installed.
            SetPropW(self.owner, READY, Some(HANDLE(self.hwnd.0)))?;
            self.ready = true;
            self.visible = IsWindowVisible(self.owner).as_bool();
            let _ = ShowWindow(
                self.hwnd,
                if self.visible {
                    SW_SHOWNOACTIVATE
                } else {
                    SW_HIDE
                },
            );
            if self.visible {
                let _ = DwmFlush();
            }
            Ok(())
        }
    }
    /// Retire only after successful root presentation; errors keep the last shield for recovery.
    pub fn finish(&mut self) {
        if !self.ready {
            return;
        }
        unsafe {
            if self.visible && IsWindowVisible(self.owner).as_bool() {
                // Synchronization aid; the hidden harness cannot certify GDI presentation.
                let _ = DwmFlush();
            }
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            self.visible = false;
            self.ready = false;
            let _ = RemovePropW(self.owner, READY);
        }
    }
}

impl Drop for Handoff {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}
