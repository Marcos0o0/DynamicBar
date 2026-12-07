use crate::draw::Surface;
use dynamicbar_native_preview::{dock::Dock, state::Bounds};
use windows::{
    Win32::{
        Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
    core::{Result, w},
};

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => unsafe { DefWindowProcW(hwnd, message, w, l) },
    }
}

fn pill(width: i32, height: i32) -> Result<Surface> {
    let mut surface = Surface::new(width, height)?;
    let radius = width.min(height) as f32 / 2.0;
    for (index, pixel) in surface.pixels_mut().chunks_exact_mut(4).enumerate() {
        let x = (index as i32 % width) as f32 + 0.5;
        let y = (index as i32 / width) as f32 + 0.5;
        let cx = x.clamp(radius, width as f32 - radius);
        let cy = y.clamp(radius, height as f32 - radius);
        let coverage = (radius + 0.5 - (x - cx).hypot(y - cy)).clamp(0.0, 1.0);
        let alpha = (coverage * 210.0).round() as u8;
        // Premultiplied BGRA: a quiet neutral handle with antialiased ends.
        pixel.copy_from_slice(&[
            (200 * u16::from(alpha) / 255) as u8,
            (197 * u16::from(alpha) / 255) as u8,
            (193 * u16::from(alpha) / 255) as u8,
            alpha,
        ]);
    }
    Ok(surface)
}

pub struct EdgeHint(HWND);
impl EdgeHint {
    pub fn new(owner: HWND) -> Result<Self> {
        unsafe {
            let instance = HINSTANCE(GetModuleHandleW(None)?.0);
            let class = w!("Nunvi.HiddenEdgeHint");
            RegisterClassW(&WNDCLASSW {
                hInstance: instance,
                lpszClassName: class,
                lpfnWndProc: Some(procedure),
                ..Default::default()
            });
            Ok(Self(CreateWindowExW(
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
            )?))
        }
    }
    pub fn show(&self, bar: Bounds, dock: Dock, dpi: u32) -> Result<()> {
        let bounds = dock.hint_bounds(bar, dpi);
        let surface = pill(bounds.width, bounds.height)?;
        unsafe {
            UpdateLayeredWindow(
                self.0,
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
            let _ = ShowWindow(self.0, SW_SHOWNOACTIVATE);
        }
        Ok(())
    }
    pub fn keep_above(&self) {
        crate::window_visibility::keep_above(self.0);
    }
    pub fn hide(&self) {
        let _ = unsafe { ShowWindow(self.0, SW_HIDE) };
    }
}
impl Drop for EdgeHint {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

pub fn check() -> Result<()> {
    for (width, height) in [(36, 4), (4, 36), (54, 6), (6, 54)] {
        let mut surface = pill(width, height)?;
        let pixels = surface.pixels_mut();
        assert!(pixels[3] < 210);
        assert_eq!(
            pixels[((height / 2 * width + width / 2) * 4 + 3) as usize],
            210
        );
        assert!(
            pixels
                .chunks_exact(4)
                .all(|p| p[..3].iter().all(|channel| *channel <= p[3]))
        );
    }
    let hint = EdgeHint::new(HWND::default())?;
    assert!(!unsafe { IsWindowVisible(hint.0) }.as_bool());
    let style = unsafe { GetWindowLongW(hint.0, GWL_EXSTYLE) } as u32;
    assert_ne!(style & WS_EX_NOACTIVATE.0, 0);
    assert_ne!(style & WS_EX_TOOLWINDOW.0, 0);
    assert_ne!(style & WS_EX_TRANSPARENT.0, 0);
    assert_eq!(style & WS_EX_APPWINDOW.0, 0);
    Ok(())
}
