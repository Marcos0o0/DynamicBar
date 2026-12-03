use crate::{controls::scale, draw::Surface};
use dynamicbar_native_preview::{glow, state::Bounds};
use std::time::Instant;
use windows::{
    Win32::{
        Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
    core::{Result, w},
};

pub struct Painter {
    pub surface: Surface,
    rows: Vec<(f32, f32)>,
}
impl Painter {
    pub fn new(width: i32, dpi: u32) -> Result<Self> {
        let height = scale(56, dpi);
        Ok(Self {
            surface: Surface::new(width + scale(48, dpi), height)?,
            rows: (0..height)
                .map(|y| glow::vertical(y as f32 * 96.0 / dpi as f32))
                .collect(),
        })
    }
    pub fn paint(&mut self, color: u32, phase: f32) {
        let width = self.surface.width as usize;
        let pixels = self.surface.pixels_mut();
        for x in 0..width {
            let column = glow::column(x as f32 / (width - 1) as f32, phase);
            for (y, &row) in self.rows.iter().enumerate() {
                let alpha = (glow::blend(column, row) * 255.0).round() as u32;
                let pixel = &mut pixels[(y * width + x) * 4..][..4];
                pixel.copy_from_slice(&[
                    ((color & 255) * alpha / 255) as u8,
                    (((color >> 8) & 255) * alpha / 255) as u8,
                    (((color >> 16) & 255) * alpha / 255) as u8,
                    alpha as u8,
                ]);
            }
        }
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => unsafe { DefWindowProcW(hwnd, message, w, l) },
    }
}

pub struct Halo {
    hwnd: HWND,
    owner: HWND,
    painter: Option<Painter>,
    geometry: Option<(Bounds, u32, u32)>,
    motion: glow::Motion,
    at: Instant,
    animate: bool,
    visible: bool,
}
impl Halo {
    pub fn new(owner: HWND) -> Result<Self> {
        unsafe {
            let instance = HINSTANCE(GetModuleHandleW(None)?.0);
            let class = w!("DynamicBar.PassThroughHalo");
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
                painter: None,
                geometry: None,
                motion: Default::default(),
                at: Instant::now(),
                animate: false,
                visible: false,
            })
        }
    }
    pub fn sync(&mut self, bounds: Bounds, dpi: u32, color: u32, animate: bool) -> Result<bool> {
        if animate && !self.animate {
            self.at = Instant::now();
        }
        self.animate = animate;
        let visible =
            unsafe { IsWindowVisible(self.owner).as_bool() && !IsIconic(self.owner).as_bool() };
        if !visible {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.visible = false;
            self.animate = false;
            return Ok(false);
        }
        let geometry = (bounds, dpi, color);
        if !self.visible || self.geometry != Some(geometry) {
            if self
                .geometry
                .is_none_or(|(old, old_dpi, _)| old.width != bounds.width || old_dpi != dpi)
            {
                self.painter = Some(Painter::new(bounds.width, dpi)?);
            }
            self.geometry = Some(geometry);
            self.present()?;
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            self.visible = true;
        }
        Ok(animate)
    }
    pub fn hide(&mut self) {
        self.visible = false;
        self.animate = false;
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    pub fn tick(&mut self) -> Result<bool> {
        let elapsed = self.at.elapsed().as_secs_f32();
        self.at = Instant::now();
        if !unsafe { IsWindowVisible(self.owner).as_bool() }
            || unsafe { IsIconic(self.owner).as_bool() }
        {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.visible = false;
            self.animate = false;
            return Ok(false);
        }
        if self.motion.advance(elapsed, self.animate, false) {
            self.present()?;
        }
        Ok(self.animate)
    }
    fn present(&mut self) -> Result<()> {
        let Some((bounds, dpi, color)) = self.geometry else {
            return Ok(());
        };
        let painter = self.painter.as_mut().unwrap();
        painter.paint(color, self.motion.seconds());
        unsafe {
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&POINT {
                    x: bounds.x - scale(24, dpi),
                    y: bounds.y + bounds.height - scale(18, dpi),
                }),
                Some(&SIZE {
                    cx: painter.surface.width,
                    cy: painter.surface.height,
                }),
                Some(painter.surface.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )?;
        }
        Ok(())
    }
}
impl Drop for Halo {
    fn drop(&mut self) {
        unsafe {
            if IsWindow(Some(self.hwnd)).as_bool() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

pub fn check() -> Result<()> {
    let mut painter = Painter::new(280, 96)?;
    painter.paint(0xff9aaf, 0.0);
    assert_eq!(painter.surface.alpha(0, 10), 0);
    assert_eq!(painter.surface.alpha(164, 55), 0);
    assert!(painter.surface.alpha(164, 10) > 10);
    unsafe {
        let owner = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            None,
            WS_POPUP,
            0,
            0,
            280,
            40,
            None,
            None,
            None,
            None,
        )?;
        let result = (|| -> Result<()> {
            let mut halo = Halo::new(owner)?;
            assert_eq!(
                SendMessageW(halo.hwnd, WM_NCHITTEST, None, None).0,
                HTTRANSPARENT as isize
            );
            assert_eq!(
                SendMessageW(halo.hwnd, WM_MOUSEACTIVATE, None, None).0,
                MA_NOACTIVATE as isize
            );
            assert!(!halo.sync(
                Bounds {
                    x: 0,
                    y: 0,
                    width: 280,
                    height: 40
                },
                96,
                0xff9aaf,
                true
            )?);
            assert!(!IsWindowVisible(halo.hwnd).as_bool());
            let foreground = GetForegroundWindow();
            halo.geometry = Some((
                Bounds {
                    x: 10,
                    y: 20,
                    width: 280,
                    height: 40,
                },
                96,
                0xff9aaf,
            ));
            halo.painter = Some(Painter::new(280, 96)?);
            halo.present()?;
            let mut rect = RECT::default();
            GetWindowRect(halo.hwnd, &mut rect)?;
            assert_eq!(
                (
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top
                ),
                (-14, 42, 328, 56)
            );
            assert!(!IsWindowVisible(halo.hwnd).as_bool());
            assert_eq!(GetForegroundWindow(), foreground);
            Ok(())
        })();
        let _ = DestroyWindow(owner);
        result
    }
}

/// Composite the actual bar and halo over a synthetic desktop, without displaying any window.
pub fn export(
    source: &Surface,
    color: u32,
    folder: &std::path::Path,
    animated: bool,
) -> Result<()> {
    let mut painter = Painter::new(source.width, 96)?;
    let width = painter.surface.width;
    let height = source.height + 54;
    let base = Surface::new(width, height)?;
    let frame = Surface::new(width, height)?;
    unsafe {
        let background = CreateSolidBrush(COLORREF(0x00443328));
        FillRect(
            base.dc,
            &RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            },
            background,
        );
        let _ = DeleteObject(background.into());
        let points: Vec<_> = dynamicbar_native_preview::visual::bar_outline(
            source.width as f32,
            source.height as f32,
        )
        .into_iter()
        .map(|(x, y)| POINT {
            x: x.round() as i32 + 24,
            y: y.round() as i32,
        })
        .collect();
        let region = CreatePolygonRgn(&points, WINDING);
        SelectClipRgn(base.dc, Some(region));
        BitBlt(
            base.dc,
            24,
            0,
            source.width,
            source.height,
            Some(source.dc),
            0,
            0,
            SRCCOPY,
        )?;
        SelectClipRgn(base.dc, None);
        let _ = DeleteObject(region.into());
        for index in 0..if animated { 60 } else { 1 } {
            BitBlt(frame.dc, 0, 0, width, height, Some(base.dc), 0, 0, SRCCOPY)?;
            painter.paint(color, index as f32 * 8.0 / 60.0);
            GdiAlphaBlend(
                frame.dc,
                0,
                source.height - 18,
                width,
                56,
                painter.surface.dc,
                0,
                0,
                width,
                56,
                BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                },
            )
            .ok()?;
            frame.save_bmp(&folder.join(if animated {
                format!("halo-wave-{index:03}.bmp")
            } else {
                "music-halo.bmp".into()
            }))?;
        }
    }
    Ok(())
}

/// Render placement and the real halo on a synthetic work area; never move a desktop window.
pub fn export_positions(
    source: &Surface,
    color: u32,
    folder: &std::path::Path,
    prefix: &str,
) -> Result<()> {
    use dynamicbar_native_preview::{position, visual::bar_outline};
    let work = Bounds {
        x: 0,
        y: 0,
        width: 960,
        height: source.height + 126,
    };
    let area = position::inset_work_area(work, 584, 32);
    let mut halo = Painter::new(source.width, 96)?;
    halo.paint(color, 2.0);
    for (name, anchor) in [("left", 0), ("center", 500), ("right", 1000)] {
        let bounds = position::place(area, source.width, source.height, 0, anchor);
        assert!(bounds.x - 24 >= work.x && bounds.x + bounds.width + 24 <= work.width);
        let frame = Surface::new(work.width, work.height)?;
        unsafe {
            SetDCBrushColor(frame.dc, COLORREF(0x00443328));
            FillRect(
                frame.dc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: work.width,
                    bottom: work.height,
                },
                HBRUSH(GetStockObject(DC_BRUSH).0),
            );
            let points: Vec<_> = bar_outline(source.width as f32, source.height as f32)
                .into_iter()
                .map(|(x, y)| POINT {
                    x: bounds.x + x.round() as i32,
                    y: bounds.y + y.round() as i32,
                })
                .collect();
            let region = CreatePolygonRgn(&points, WINDING);
            SelectClipRgn(frame.dc, Some(region));
            let copied = BitBlt(
                frame.dc,
                bounds.x,
                bounds.y,
                source.width,
                source.height,
                Some(source.dc),
                0,
                0,
                SRCCOPY,
            );
            SelectClipRgn(frame.dc, None);
            let _ = DeleteObject(region.into());
            copied?;
            GdiAlphaBlend(
                frame.dc,
                bounds.x - 24,
                bounds.y + bounds.height - 18,
                halo.surface.width,
                halo.surface.height,
                halo.surface.dc,
                0,
                0,
                halo.surface.width,
                halo.surface.height,
                BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                },
            )
            .ok()?;
        }
        frame.save_bmp(&folder.join(format!("{prefix}-{name}.bmp")))?;
    }
    Ok(())
}
