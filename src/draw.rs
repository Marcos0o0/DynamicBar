use std::{cell::RefCell, collections::VecDeque, ffi::c_void, sync::Arc};

use windows::{
    Win32::{
        Foundation::RECT,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::*,
        },
    },
    core::{Result, w},
};

use crate::media::{Cover, Snapshot, Track};
use dynamicbar_native_preview::dock::Dock;
use dynamicbar_native_preview::playback::format_media_time;

pub const FIELD: u32 = 0x202127;
pub const INPUT_FILL: u32 = 0x17191f;
pub const INK: u32 = 0xf4f1eb;
pub const MUTED: u32 = 0xa6a8b2;
pub const ACCENT: u32 = 0xf0ede6;
pub const BACK: u32 = dynamicbar_native_preview::visual::BASE;
const DIM: u32 = 0x29292f;

pub struct Surface {
    pub dc: HDC,
    bitmap: HBITMAP,
    original: HGDIOBJ,
    bits: *mut c_void,
    pub width: i32,
    pub height: i32,
}

impl Surface {
    pub fn copy_of(source: &Self) -> Result<Self> {
        let mut copy = Self::new(source.width, source.height)?;
        unsafe {
            BitBlt(
                copy.dc,
                0,
                0,
                source.width,
                source.height,
                Some(source.dc),
                0,
                0,
                SRCCOPY,
            )?;
        }
        for pixel in copy.pixels_mut().chunks_exact_mut(4) {
            pixel[3] = 255;
        }
        Ok(copy)
    }
    pub(crate) fn pixels_mut(&mut self) -> &mut [u8] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(
                self.bits.cast(),
                (self.width * self.height * 4) as usize,
            )
        }
    }
    pub fn save_bmp(&self, path: &std::path::Path) -> Result<()> {
        use std::io::Write;
        let length = (self.width * self.height * 4) as u32;
        let mut header = b"BM".to_vec();
        header.extend((54 + length).to_le_bytes());
        header.extend([0; 4]);
        header.extend(54u32.to_le_bytes());
        header.extend(40u32.to_le_bytes());
        header.extend(self.width.to_le_bytes());
        header.extend((-self.height).to_le_bytes());
        header.extend(1u16.to_le_bytes());
        header.extend(32u16.to_le_bytes());
        header.extend([0; 24]);
        let mut file = std::fs::File::create(path)?;
        file.write_all(&header)?;
        unsafe {
            let _ = GdiFlush();
            file.write_all(std::slice::from_raw_parts(
                self.bits.cast::<u8>(),
                length as usize,
            ))?;
        }
        Ok(())
    }

    pub(crate) fn new(width: i32, height: i32) -> Result<Self> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return Err(windows::core::Error::from_thread());
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            {
                Ok(bitmap) => bitmap,
                Err(error) => {
                    let _ = DeleteDC(dc);
                    return Err(error);
                }
            };
            let original = SelectObject(dc, bitmap.into());
            if original.is_invalid() {
                let error = windows::core::Error::from_thread();
                let _ = DeleteObject(bitmap.into());
                let _ = DeleteDC(dc);
                return Err(error);
            }
            Ok(Self {
                dc,
                bitmap,
                original,
                bits,
                width,
                height,
            })
        }
    }

    pub(crate) fn alpha(&self, x: i32, y: i32) -> u8 {
        assert!((0..self.width).contains(&x) && (0..self.height).contains(&y));
        unsafe {
            let _ = GdiFlush();
            *self
                .bits
                .cast::<u8>()
                .add(((y * self.width + x) * 4 + 3) as usize)
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            let _ = SelectObject(self.dc, self.original);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

fn create_bell_shape(factory: &ID2D1Factory) -> Result<ID2D1PathGeometry> {
    let point = |x, y| windows_numerics::Vector2 { X: x, Y: y };
    unsafe {
        let shape = factory.CreatePathGeometry()?;
        let sink = shape.Open()?;
        sink.BeginFigure(point(0.0, -5.9), D2D1_FIGURE_BEGIN_FILLED);
        for (p1, p2, p3) in [
            ((-3.0, -5.9), (-5.1, -4.0), (-5.1, -1.4)),
            ((-5.1, 1.1), (-5.1, 2.5), (-6.6, 4.2)),
            ((-6.9, 4.7), (-6.5, 5.0), (-5.8, 5.0)),
            ((-2.0, 5.0), (2.0, 5.0), (5.8, 5.0)),
            ((6.5, 5.0), (6.9, 4.7), (6.6, 4.2)),
            ((5.1, 2.5), (5.1, 1.1), (5.1, -1.4)),
            ((5.1, -4.0), (3.0, -5.9), (0.0, -5.9)),
        ] {
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: point(p1.0, p1.1),
                point2: point(p2.0, p2.1),
                point3: point(p3.0, p3.1),
            });
        }
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        Ok(shape)
    }
}

fn format(
    writer: &IDWriteFactory,
    size: f32,
    weight: DWRITE_FONT_WEIGHT,
) -> Result<IDWriteTextFormat> {
    unsafe {
        let text = writer.CreateTextFormat(
            w!("Segoe UI"),
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("en-US"),
        )?;
        text.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        text.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        let ellipsis = writer.CreateEllipsisTrimmingSign(&text)?;
        text.SetTrimming(
            &DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                ..Default::default()
            },
            &ellipsis,
        )?;
        Ok(text)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ControlKind {
    Surface,
    NotificationRow,
    Play,
    Previous,
    Next,
    Dot,
    Search,
    Menu,
    Chevron,
    ChevronLeft,
    ChevronRight,
    File,
    Link,
    Text,
    Music,
    Tray,
    Speaker,
    Microphone,
    Mixer,
    Output,
    Bell,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ControlStyle {
    pub kind: ControlKind,
    pub fill: Option<u32>,
    pub ink: u32,
    pub focused: bool,
    pub playing: bool,
}
struct ControlPainter {
    renderer: Renderer,
    cache: VecDeque<(i32, i32, ControlStyle, Surface)>,
}
#[derive(PartialEq, Eq)]
struct TextKey {
    text: String,
    width: i32,
    height: i32,
    size: i32,
    ink: u32,
    centered: bool,
    wrapped: bool,
    bold: bool,
}
struct TextPainter {
    renderer: Renderer,
    formats: VecDeque<(i32, bool, bool, bool, IDWriteTextFormat)>,
    cache: VecDeque<(TextKey, Surface)>,
}
thread_local! {
    static CONTROL_PAINTER: RefCell<Option<ControlPainter>> = const { RefCell::new(None) };
    static TEXT_PAINTER: RefCell<Option<TextPainter>> = const { RefCell::new(None) };
}

thread_local! {
    static PAINT_BUFFER: RefCell<Option<Surface>> = const { RefCell::new(None) };
}

/// Publish the complete background, icon and text together, including synchronous owner draw.
pub fn buffered_paint(dc: HDC, area: RECT, paint: impl FnOnce(HDC)) -> bool {
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    if width <= 0 || height <= 0 {
        return true;
    }
    PAINT_BUFFER.with(|slot| {
        let Ok(mut cache) = slot.try_borrow_mut() else {
            return Surface::new(width, height)
                .is_ok_and(|surface| present_control(&surface, dc, area, paint));
        };
        if cache
            .as_ref()
            .is_none_or(|surface| surface.width < width || surface.height < height)
        {
            let next_width = cache
                .as_ref()
                .map_or(width, |surface| surface.width.max(width));
            let next_height = cache
                .as_ref()
                .map_or(height, |surface| surface.height.max(height));
            *cache = Surface::new(next_width, next_height).ok();
        }
        cache
            .as_ref()
            .is_some_and(|surface| present_control(surface, dc, area, paint))
    })
}

fn present_control(surface: &Surface, dc: HDC, area: RECT, paint: impl FnOnce(HDC)) -> bool {
    unsafe {
        let saved = SaveDC(surface.dc);
        if saved == 0 {
            return false;
        }
        let _ = SetViewportOrgEx(surface.dc, -area.left, -area.top, None);
        IntersectClipRect(surface.dc, area.left, area.top, area.right, area.bottom);
        paint(surface.dc);
        if !RestoreDC(surface.dc, saved).as_bool() {
            return false;
        }
        BitBlt(
            dc,
            area.left,
            area.top,
            area.right - area.left,
            area.bottom - area.top,
            Some(surface.dc),
            0,
            0,
            SRCCOPY,
        )
        .is_ok()
    }
}

/// Keep native control names and behavior; only their visible text uses DirectWrite.
pub fn paint_text(dc: HDC, area: RECT, text: &str, size: i32, ink: u32, centered: bool) -> bool {
    paint_text_layout(dc, area, text, size, ink, (centered, false, false))
}

pub fn paint_lyric_text(dc: HDC, area: RECT, text: &str, size: i32, ink: u32) -> bool {
    paint_text_layout(dc, area, text, size, ink, (false, true, false))
}

pub fn active_lyric_size(area: RECT, text: &str, size: i32) -> (i32, i32) {
    (|| -> Result<(i32, i32)> {
        unsafe {
            let writer: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let letters: Vec<_> = text.encode_utf16().collect();
            let minimum = (size * 4 / 5).max(1);
            for candidate in (minimum..=size).rev() {
                let font = format(&writer, candidate as f32, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
                font.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
                font.SetLineSpacing(
                    DWRITE_LINE_SPACING_METHOD_UNIFORM,
                    (candidate as f32 * 1.2).floor(),
                    candidate as f32 * 0.95,
                )?;
                let layout = writer.CreateTextLayout(
                    &letters,
                    &font,
                    (area.right - area.left).max(1) as f32,
                    2000.0,
                )?;
                let mut metrics = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut metrics)?;
                if metrics.height <= (area.bottom - area.top) as f32 && metrics.lineCount <= 3 {
                    return Ok((candidate, metrics.height.ceil() as i32));
                }
            }
            Ok((minimum, area.bottom - area.top))
        }
    })()
    .unwrap_or((size, area.bottom - area.top))
}

pub fn paint_active_lyric_text(dc: HDC, area: RECT, text: &str, size: i32, ink: u32) -> bool {
    paint_text_layout(dc, area, text, size, ink, (false, true, true))
}

fn paint_text_layout(
    dc: HDC,
    area: RECT,
    text: &str,
    size: i32,
    ink: u32,
    style: (bool, bool, bool),
) -> bool {
    let (centered, wrapped, bold) = style;
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    if text.is_empty() || width <= 0 || height <= 0 {
        return true;
    }
    TEXT_PAINTER.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            let Ok(renderer) = Renderer::new() else {
                return false;
            };
            *slot = Some(TextPainter {
                renderer,
                formats: VecDeque::new(),
                cache: VecDeque::new(),
            });
        }
        let painter = slot.as_mut().unwrap();
        let index = if let Some(index) = painter.cache.iter().position(|(key, _)| {
            key.width == width
                && key.height == height
                && key.size == size
                && key.ink == ink
                && key.centered == centered
                && key.wrapped == wrapped
                && key.bold == bold
                && key.text == text
        }) {
            index
        } else {
            let format_index = if let Some(index) =
                painter.formats.iter().position(|(s, c, w, b, _)| {
                    *s == size && *c == centered && *w == wrapped && *b == bold
                }) {
                index
            } else {
                let Ok(format) = format(
                    &painter.renderer.writer,
                    size as f32,
                    if bold {
                        DWRITE_FONT_WEIGHT_SEMI_BOLD
                    } else {
                        DWRITE_FONT_WEIGHT_NORMAL
                    },
                ) else {
                    return false;
                };
                if centered
                    && unsafe { format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER) }.is_err()
                {
                    return false;
                }
                if wrapped && unsafe { format.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP) }.is_err()
                {
                    return false;
                }
                if wrapped
                    && unsafe {
                        format.SetLineSpacing(
                            DWRITE_LINE_SPACING_METHOD_UNIFORM,
                            (size as f32 * 1.2).floor(),
                            size as f32 * 0.95,
                        )
                    }
                    .is_err()
                {
                    return false;
                }
                if painter.formats.len() == 16 {
                    painter.formats.pop_front();
                }
                painter
                    .formats
                    .push_back((size, centered, wrapped, bold, format));
                painter.formats.len() - 1
            };
            let Ok(surface) = Surface::new(width, height) else {
                return false;
            };
            let renderer = &painter.renderer;
            unsafe {
                if renderer
                    .canvas
                    .BindDC(
                        surface.dc,
                        &RECT {
                            left: 0,
                            top: 0,
                            right: width,
                            bottom: height,
                        },
                    )
                    .is_err()
                {
                    return false;
                }
                renderer.canvas.BeginDraw();
                renderer.canvas.Clear(Some(&color(0, 0.0)));
                renderer.text(
                    text,
                    rect(0.0, 0.0, width as f32, height as f32),
                    &painter.formats[format_index].4,
                    ink,
                );
                if renderer.canvas.EndDraw(None, None).is_err() {
                    return false;
                }
            }
            if painter.cache.len() == 48 {
                painter.cache.pop_front();
            }
            painter.cache.push_back((
                TextKey {
                    text: text.to_owned(),
                    width,
                    height,
                    size,
                    ink,
                    centered,
                    wrapped,
                    bold,
                },
                surface,
            ));
            painter.cache.len() - 1
        };
        unsafe {
            GdiAlphaBlend(
                dc,
                area.left,
                area.top,
                width,
                height,
                painter.cache[index].1.dc,
                0,
                0,
                width,
                height,
                BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                },
            )
            .as_bool()
        }
    })
}

/// Small premultiplied sprites retain D2D antialiasing when composited into native child controls.
pub fn paint_control(dc: HDC, area: RECT, style: ControlStyle) -> bool {
    paint_control_alpha(dc, area, style, 255)
}
pub fn paint_control_alpha(dc: HDC, area: RECT, style: ControlStyle, opacity: u8) -> bool {
    if style.kind == ControlKind::Surface && style.fill.is_none() && !style.focused {
        return true;
    }
    CONTROL_PAINTER.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            let Ok(renderer) = Renderer::new() else {
                return false;
            };
            *slot = Some(ControlPainter {
                renderer,
                cache: VecDeque::new(),
            });
        }
        let painter = slot.as_mut().unwrap();
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        if width <= 0 || height <= 0 {
            return false;
        }
        let index = if let Some(index) = painter
            .cache
            .iter()
            .position(|(w, h, key, _)| *w == width && *h == height && *key == style)
        {
            index
        } else {
            let Ok(surface) = painter.renderer.control_sprite(width, height, style) else {
                return false;
            };
            if painter.cache.len() == 24 {
                painter.cache.pop_front();
            }
            painter.cache.push_back((width, height, style, surface));
            painter.cache.len() - 1
        };
        let surface = &painter.cache[index].3;
        unsafe {
            GdiAlphaBlend(
                dc,
                area.left,
                area.top,
                width,
                height,
                surface.dc,
                0,
                0,
                width,
                height,
                BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: opacity,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                },
            )
            .as_bool()
        }
    })
}

struct CompactLine {
    generation: u64,
    text: String,
    width: f32,
    layout: IDWriteTextLayout,
    overflow: f32,
    started: std::time::Instant,
}
pub struct Renderer {
    bell_shape: ID2D1PathGeometry,
    weather: Option<dynamicbar_native_preview::weather::Reading>,
    notice_logo: Option<(Arc<Cover>, ID2D1Bitmap)>,
    corner_rounding: u8,
    notice_attention: f32,
    compact_motion: bool,
    compact_line: std::cell::RefCell<Option<CompactLine>>,
    mixer: bool,
    music_volume: Option<u8>,
    home_date: String,
    dock: Dock,
    update_available: Option<String>,
    update_notice: bool,
    writer: IDWriteFactory,
    factory: ID2D1Factory,
    canvas: ID2D1DCRenderTarget,
    bitmap: Option<(Arc<Cover>, ID2D1Bitmap)>,
    surface: Option<Surface>,
    back: Option<Surface>,
    brush: ID2D1SolidColorBrush,
    small: IDWriteTextFormat,
    label: IDWriteTextFormat,
    centered_small: IDWriteTextFormat,
    centered_label: IDWriteTextFormat,
    copy_text_widths: [f32; 2],
    heading: IDWriteTextFormat,
    compact_status: IDWriteTextFormat,
    track_heading: IDWriteTextFormat,
    time_heading: IDWriteTextFormat,
    tint: u32,
    automatic_tint: u32,
    accent_choice: dynamicbar_native_preview::preferences::Accent,
    glow_visible: bool,
    color_spread: u8,
    face: ID2D1LinearGradientBrush,
    mood: Option<ID2D1RadialGradientBrush>,
    rim: Option<ID2D1RadialGradientBrush>,
    glow_phase: f32,
    transition_pixels: Option<(u64, Vec<u8>)>,
}

#[derive(Clone, Copy)]
pub struct Frame<'a> {
    pub view: crate::panel::View,
    pub time: dynamicbar_native_preview::countdown::Countdown,
    pub time_remaining: u64,
    pub system: Option<crate::performance::Sample>,
    pub transition: Option<(u64, &'a Surface, f32, (f32, f32))>,
    pub notification_preview: Option<(&'a str, &'a str)>,
    pub notification_count: usize,
    pub copy_feedback: Option<dynamicbar_native_preview::feedback::CopyKind>,
    pub concentration: bool,
    pub countdown_label: Option<&'a str>,
    pub countdown_notice: bool,
    pub width: i32,
    pub height: i32,
    pub dpi: u32,
    pub full: bool,
    pub data: &'a Snapshot,
    pub clock: &'a str,
    pub demo: bool,
    pub shelf: bool,
    pub shelf_count: usize,
    pub shelf_unavailable: bool,
    pub shelf_searching: bool,
    pub shelf_composing: bool,
    pub volume_hud: bool,
    pub field_focus: u32,
    pub shelf_has_query: bool,
    pub shelf_view: dynamicbar_native_preview::shelf::View,
    pub lyric_line: Option<&'a str>,
    pub reminder_alert: Option<&'a str>,
    pub reminder_count: usize,
    pub seek_preview: Option<u64>,
}

impl Renderer {
    pub fn set_home_date(&mut self, date: String) {
        self.home_date = date;
    }
    pub fn set_music_volume(&mut self, value: Option<u8>) {
        self.music_volume = value;
    }
    pub fn set_mixer(&mut self, show: bool) {
        self.mixer = show;
    }
    pub fn set_update(&mut self, version: Option<&str>, notice: bool) {
        if self.update_available.as_deref() != version {
            self.update_available = version.map(str::to_owned);
        }
        self.update_notice = notice;
    }
    pub fn set_weather(&mut self, value: Option<dynamicbar_native_preview::weather::Reading>) {
        self.weather = value;
    }

    pub fn set_dock(&mut self, dock: Dock) {
        self.dock = dock;
    }
    pub fn reset_compact_scroll(&self) {
        self.compact_line.borrow_mut().take();
    }
    pub fn set_notice_logo(&mut self, cover: Option<Arc<Cover>>) {
        if let Some(cover) = cover {
            if self
                .notice_logo
                .as_ref()
                .is_some_and(|(cached, _)| Arc::ptr_eq(cached, &cover))
            {
                return;
            }
            self.notice_logo = self.load_cover(&cover).ok().map(|image| (cover, image));
        } else {
            self.notice_logo = None;
        }
    }
    fn notice_icon(&self, x: f32, y: f32, size: f32) {
        if let Some((_, bitmap)) = &self.notice_logo {
            unsafe {
                self.canvas.DrawBitmap(
                    bitmap,
                    Some(&rect(x, y, x + size, y + size)),
                    1.0,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            }
        } else {
            self.bell(x + size / 2.0, y + size / 2.0, size * 0.7, true);
        }
    }
    fn bell(&self, x: f32, y: f32, size: f32, active: bool) {
        self.brush(if active { INK } else { MUTED }, 1.0);
        unsafe {
            let mut previous = windows_numerics::Matrix3x2::default();
            self.canvas.GetTransform(&mut previous);
            self.canvas.SetTransform(&windows_numerics::Matrix3x2 {
                M11: size / 18.0,
                M12: 0.0,
                M21: 0.0,
                M22: size / 18.0,
                M31: x,
                M32: y,
            });
            if active {
                self.canvas
                    .FillGeometry(&self.bell_shape, &self.brush, None);
            } else {
                self.canvas
                    .DrawGeometry(&self.bell_shape, &self.brush, 1.5, None);
            }
            self.circle(0.0, -6.8, 1.1);
            self.circle(0.0, 6.9, 1.25);
            self.canvas.SetTransform(&previous);
        }
    }
    pub fn set_corner_rounding(&mut self, value: u8) {
        self.corner_rounding = value.min(3);
    }
    pub fn set_notice_attention(&mut self, value: f32) {
        self.notice_attention = if value.is_finite() {
            value.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }
    pub fn set_compact_motion(&mut self, enabled: bool) {
        self.compact_motion = enabled;
        if !enabled {
            self.compact_line.borrow_mut().take();
        }
    }
    pub fn compact_scroll_active(&self) -> bool {
        self.compact_motion
            && self.compact_line.borrow().as_ref().is_some_and(|line| {
                line.overflow > 0.0
                    && dynamicbar_native_preview::lyric_motion::compact_offset(
                        line.started.elapsed().as_secs_f32(),
                        line.overflow,
                    ) < line.overflow
            })
    }
    fn compact_lyric(&self, generation: u64, text: &str, area: D2D_RECT_F) {
        if !self.compact_motion {
            self.text(text, area, &self.label, INK);
            return;
        }
        let width = area.right - area.left;
        let mut cache = self.compact_line.borrow_mut();
        if !cache.as_ref().is_some_and(|line| {
            line.generation == generation && line.text == text && line.width == width
        }) {
            let value: Vec<_> = text.encode_utf16().collect();
            let prepared = (|| -> Result<CompactLine> {
                unsafe {
                    let layout = self.writer.CreateTextLayout(
                        &value,
                        &self.label,
                        16384.0,
                        area.bottom - area.top,
                    )?;
                    layout.SetTrimming(
                        &DWRITE_TRIMMING {
                            granularity: DWRITE_TRIMMING_GRANULARITY_NONE,
                            ..Default::default()
                        },
                        None,
                    )?;
                    let mut metrics = DWRITE_TEXT_METRICS::default();
                    layout.GetMetrics(&mut metrics)?;
                    Ok(CompactLine {
                        generation,
                        text: text.into(),
                        width,
                        layout,
                        overflow: (metrics.width - width).max(0.0),
                        started: std::time::Instant::now(),
                    })
                }
            })();
            *cache = prepared.ok();
        }
        let Some(line) = cache.as_ref() else {
            self.text(text, area, &self.label, INK);
            return;
        };
        if line.overflow <= 0.0 {
            self.text(text, area, &self.label, INK);
            return;
        }
        let offset = dynamicbar_native_preview::lyric_motion::compact_offset(
            line.started.elapsed().as_secs_f32(),
            line.overflow,
        );
        self.brush(INK, 1.0);
        unsafe {
            self.canvas
                .PushAxisAlignedClip(&area, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            self.canvas.DrawTextLayout(
                windows_numerics::Vector2 {
                    X: area.left - offset,
                    Y: area.top,
                },
                &line.layout,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
            self.canvas.PopAxisAlignedClip();
        }
    }
    pub fn set_glow_phase(&mut self, phase: f32) {
        self.glow_phase = phase;
    }
    pub fn set_glow_visible(&mut self, visible: bool) {
        self.glow_visible = visible;
    }
    pub fn set_color_spread(&mut self, value: u8) {
        if self.color_spread != value.min(3) {
            self.color_spread = value.min(3);
            self.rim = None;
        }
    }
    pub fn set_accent(&mut self, accent: dynamicbar_native_preview::preferences::Accent) {
        self.accent_choice = accent;
    }
    pub fn accent(&self) -> u32 {
        if self.bitmap.is_some()
            || self.accent_choice != dynamicbar_native_preview::preferences::Accent::Automatic
        {
            self.tint
        } else {
            0x9da9bf
        }
    }
    pub fn new() -> Result<Self> {
        unsafe {
            let api: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let bell_shape = create_bell_shape(&api)?;
            let canvas = api.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: pixel_format(),
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            })?;
            canvas.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = canvas.CreateSolidColorBrush(&color(INK, 1.0), None)?;
            let writer: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let small = format(&writer, 12.0, DWRITE_FONT_WEIGHT_NORMAL)?;
            let label = format(&writer, 14.0, DWRITE_FONT_WEIGHT_NORMAL)?;
            let centered_small = format(&writer, 12.0, DWRITE_FONT_WEIGHT_NORMAL)?;
            let centered_label = format(&writer, 14.0, DWRITE_FONT_WEIGHT_NORMAL)?;
            centered_small.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            centered_label.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            let copy_width = |kind: dynamicbar_native_preview::feedback::CopyKind| -> Result<f32> {
                let text: Vec<_> = kind.label().encode_utf16().collect();
                let layout = writer.CreateTextLayout(&text, &label, 500.0, 32.0)?;
                let mut metrics = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut metrics)?;
                Ok(metrics.width)
            };
            let copy_text_widths = [
                copy_width(dynamicbar_native_preview::feedback::CopyKind::Text)?,
                copy_width(dynamicbar_native_preview::feedback::CopyKind::Image)?,
            ];
            let heading = format(&writer, 22.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
            let compact_status = format(&writer, 20.0, DWRITE_FONT_WEIGHT_MEDIUM)?;
            let track_heading = format(&writer, 20.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
            let time_heading = format(&writer, 36.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
            time_heading.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            track_heading.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            track_heading.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, 24.0, 19.0)?;
            let face_stops = canvas.CreateGradientStopCollection(
                &[
                    D2D1_GRADIENT_STOP {
                        position: 0.0,
                        color: color(0x202126, 1.0),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.45,
                        color: color(0x15161b, 1.0),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.0,
                        color: color(0x101115, 1.0),
                    },
                ],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            let face = canvas.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: windows_numerics::Vector2 { X: 0.0, Y: 0.0 },
                    endPoint: windows_numerics::Vector2 { X: 0.0, Y: 352.0 },
                },
                None,
                &face_stops,
            )?;
            Ok(Self {
                corner_rounding: 0,
                notice_attention: 0.0,
                bell_shape,
                weather: None,
                notice_logo: None,
                compact_motion: false,
                compact_line: Default::default(),
                mixer: false,
                music_volume: None,
                home_date: dynamicbar_native_preview::calendar::today_label(),
                dock: Dock::Top,
                update_available: None,
                update_notice: false,
                writer,
                factory: api,
                canvas,
                bitmap: None,
                surface: None,
                back: None,
                brush,
                small,
                label,
                centered_small,
                centered_label,
                copy_text_widths,
                heading,
                compact_status,
                track_heading,
                time_heading,
                tint: BACK,
                automatic_tint: BACK,
                accent_choice: Default::default(),
                glow_visible: true,
                color_spread: 0,
                face,
                mood: None,
                rim: None,
                glow_phase: 0.0,
                transition_pixels: None,
            })
        }
    }

    fn control_sprite(&self, width: i32, height: i32, style: ControlStyle) -> Result<Surface> {
        let surface = Surface::new(width, height)?;
        let (w, h) = (width as f32, height as f32);
        let (cx, cy) = (
            if matches!(style.kind, ControlKind::Music | ControlKind::Tray) {
                16.0 * h / 28.0
            } else {
                w / 2.0
            },
            h / 2.0,
        );
        let scale = h / 48.0;
        unsafe {
            self.canvas.BindDC(
                surface.dc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: width,
                    bottom: height,
                },
            )?;
            self.canvas.BeginDraw();
            self.canvas.Clear(Some(&color(0, 0.0)));
            if let Some(fill) = style.fill {
                self.brush(fill, 1.0);
                if matches!(style.kind, ControlKind::Play | ControlKind::Dot) {
                    self.circle(cx, cy, w.min(h) / 2.0 - 2.0 * scale);
                } else {
                    self.canvas.FillRoundedRectangle(
                        &rounded(
                            rect(0.0, 0.0, w, h),
                            if style.kind == ControlKind::NotificationRow {
                                h * 0.18
                            } else {
                                h * 0.38
                            },
                        ),
                        &self.brush,
                    );
                }
            }
            self.brush(style.ink, 1.0);
            if matches!(
                style.kind,
                ControlKind::Search
                    | ControlKind::Menu
                    | ControlKind::Chevron
                    | ControlKind::ChevronLeft
                    | ControlKind::ChevronRight
                    | ControlKind::File
                    | ControlKind::Link
                    | ControlKind::Text
                    | ControlKind::Music
                    | ControlKind::Tray
                    | ControlKind::Speaker
                    | ControlKind::Microphone
                    | ControlKind::Mixer
                    | ControlKind::Output
                    | ControlKind::Bell
            ) {
                let unit = h / 28.0;
                let line = |x1: f32, y1: f32, x2: f32, y2: f32| {
                    self.canvas.DrawLine(
                        windows_numerics::Vector2 {
                            X: cx + x1 * unit,
                            Y: cy + y1 * unit,
                        },
                        windows_numerics::Vector2 {
                            X: cx + x2 * unit,
                            Y: cy + y2 * unit,
                        },
                        &self.brush,
                        1.5 * unit,
                        None,
                    );
                };
                match style.kind {
                    ControlKind::Speaker => {
                        for (x1, y1, x2, y2) in [
                            (-7.0, -2.5, -3.0, -2.5),
                            (-3.0, -2.5, 1.0, -6.0),
                            (1.0, -6.0, 1.0, 6.0),
                            (1.0, 6.0, -3.0, 2.5),
                            (-3.0, 2.5, -7.0, 2.5),
                            (-7.0, 2.5, -7.0, -2.5),
                        ] {
                            line(x1, y1, x2, y2);
                        }
                        if style.playing {
                            line(4.0, -4.0, 6.0, -2.0);
                            line(6.0, -2.0, 6.0, 2.0);
                            line(6.0, 2.0, 4.0, 4.0);
                        } else {
                            line(-7.0, -7.0, 7.0, 7.0);
                        }
                    }
                    ControlKind::Microphone => {
                        self.canvas.DrawRoundedRectangle(
                            &rounded(
                                rect(
                                    cx - 2.5 * unit,
                                    cy - 7.0 * unit,
                                    cx + 2.5 * unit,
                                    cy + 1.0 * unit,
                                ),
                                2.5 * unit,
                            ),
                            &self.brush,
                            1.5 * unit,
                            None,
                        );
                        line(-5.0, -1.0, -5.0, 1.0);
                        line(-5.0, 1.0, -3.0, 4.0);
                        line(-3.0, 4.0, 3.0, 4.0);
                        line(3.0, 4.0, 5.0, 1.0);
                        line(5.0, 1.0, 5.0, -1.0);
                        line(0.0, 4.0, 0.0, 7.0);
                        line(-3.0, 7.0, 3.0, 7.0);
                        if !style.playing {
                            line(-7.0, -7.0, 7.0, 7.0);
                        }
                    }
                    ControlKind::Mixer => {
                        for (x, y) in [(-6.0, -2.0), (0.0, 3.0), (6.0, -4.0)] {
                            line(x, -7.0, x, y - 1.5);
                            line(x, y + 1.5, x, 7.0);
                            line(x - 2.0, y, x + 2.0, y);
                        }
                    }
                    ControlKind::Output => {
                        for (x1, y1, x2, y2) in [
                            (-7.0, -5.0, 7.0, -5.0),
                            (7.0, -5.0, 7.0, 3.0),
                            (7.0, 3.0, -7.0, 3.0),
                            (-7.0, 3.0, -7.0, -5.0),
                            (0.0, 3.0, 0.0, 7.0),
                            (-4.0, 7.0, 4.0, 7.0),
                        ] {
                            line(x1, y1, x2, y2);
                        }
                    }
                    ControlKind::Bell => self.bell(cx, cy, 17.0 * unit, true),
                    ControlKind::Music => {
                        line(-1.0, 4.0, -1.0, -5.0);
                        line(-1.0, -5.0, 5.0, -6.5);
                        line(5.0, -6.5, 5.0, 2.5);
                        self.canvas.DrawEllipse(
                            &D2D1_ELLIPSE {
                                point: windows_numerics::Vector2 {
                                    X: cx - 3.0 * unit,
                                    Y: cy + 4.0 * unit,
                                },
                                radiusX: 2.0 * unit,
                                radiusY: 1.6 * unit,
                            },
                            &self.brush,
                            1.5 * unit,
                            None,
                        );
                        self.canvas.DrawEllipse(
                            &D2D1_ELLIPSE {
                                point: windows_numerics::Vector2 {
                                    X: cx + 3.0 * unit,
                                    Y: cy + 2.5 * unit,
                                },
                                radiusX: 2.0 * unit,
                                radiusY: 1.6 * unit,
                            },
                            &self.brush,
                            1.5 * unit,
                            None,
                        );
                    }
                    ControlKind::Tray => {
                        line(-6.0, -1.0, -4.0, -5.0);
                        line(-4.0, -5.0, 4.0, -5.0);
                        line(4.0, -5.0, 6.0, -1.0);
                        line(-6.0, -1.0, -6.0, 5.0);
                        line(-6.0, 5.0, 6.0, 5.0);
                        line(6.0, 5.0, 6.0, -1.0);
                        line(-6.0, -1.0, -2.0, -1.0);
                        line(-2.0, -1.0, -1.0, 1.0);
                        line(-1.0, 1.0, 1.0, 1.0);
                        line(1.0, 1.0, 2.0, -1.0);
                        line(2.0, -1.0, 6.0, -1.0);
                    }
                    ControlKind::File => {
                        line(-5.0, -7.0, 1.0, -7.0);
                        line(1.0, -7.0, 5.0, -3.0);
                        line(5.0, -3.0, 5.0, 7.0);
                        line(5.0, 7.0, -5.0, 7.0);
                        line(-5.0, 7.0, -5.0, -7.0);
                        line(1.0, -7.0, 1.0, -3.0);
                        line(1.0, -3.0, 5.0, -3.0);
                    }
                    ControlKind::Link => {
                        line(-5.0, 5.0, 5.0, -5.0);
                        line(-2.0, -5.0, 5.0, -5.0);
                        line(5.0, -5.0, 5.0, 2.0);
                    }
                    ControlKind::Text => {
                        line(-6.0, -5.0, 6.0, -5.0);
                        line(-6.0, 0.0, 3.0, 0.0);
                        line(-6.0, 5.0, 5.0, 5.0);
                    }
                    ControlKind::Search => {
                        self.canvas.DrawEllipse(
                            &D2D1_ELLIPSE {
                                point: windows_numerics::Vector2 {
                                    X: cx - unit,
                                    Y: cy - unit,
                                },
                                radiusX: 4.5 * unit,
                                radiusY: 4.5 * unit,
                            },
                            &self.brush,
                            1.5 * unit,
                            None,
                        );
                        line(2.5, 2.5, 6.0, 6.0);
                    }
                    ControlKind::Menu => {
                        for y in [-4.0, 0.0, 4.0] {
                            line(-5.0, y, 5.0, y);
                        }
                    }
                    ControlKind::Chevron => {
                        line(-5.0, 2.0, 0.0, -3.0);
                        line(0.0, -3.0, 5.0, 2.0);
                    }
                    ControlKind::ChevronLeft => {
                        line(2.0, -5.0, -3.0, 0.0);
                        line(-3.0, 0.0, 2.0, 5.0);
                    }
                    ControlKind::ChevronRight => {
                        line(-2.0, -5.0, 3.0, 0.0);
                        line(3.0, 0.0, -2.0, 5.0);
                    }
                    _ => {}
                }
            } else if style.kind == ControlKind::Play && style.playing {
                for offset in [-5.5, 2.0] {
                    self.canvas.FillRoundedRectangle(
                        &rounded(
                            rect(
                                cx + offset * scale,
                                cy - 7.0 * scale,
                                cx + (offset + 3.5) * scale,
                                cy + 7.0 * scale,
                            ),
                            1.2 * scale,
                        ),
                        &self.brush,
                    );
                }
            } else if matches!(
                style.kind,
                ControlKind::Play | ControlKind::Previous | ControlKind::Next
            ) {
                let previous = style.kind == ControlKind::Previous;
                let direction = if previous { -1.0 } else { 1.0 };
                let geometry = self.factory.CreatePathGeometry()?;
                let sink = geometry.Open()?;
                sink.BeginFigure(
                    windows_numerics::Vector2 {
                        X: cx - 4.0 * scale * direction,
                        Y: cy - 6.5 * scale,
                    },
                    D2D1_FIGURE_BEGIN_FILLED,
                );
                sink.AddLines(&[
                    windows_numerics::Vector2 {
                        X: cx + 5.5 * scale * direction,
                        Y: cy,
                    },
                    windows_numerics::Vector2 {
                        X: cx - 4.0 * scale * direction,
                        Y: cy + 6.5 * scale,
                    },
                ]);
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                sink.Close()?;
                self.canvas.FillGeometry(&geometry, &self.brush, None);
                if style.kind != ControlKind::Play {
                    let x = cx + if previous { -7.0 } else { 7.0 } * scale;
                    self.canvas.FillRoundedRectangle(
                        &rounded(
                            rect(x - scale, cy - 6.5 * scale, x + scale, cy + 6.5 * scale),
                            scale * 0.7,
                        ),
                        &self.brush,
                    );
                }
            }
            if style.focused {
                self.brush(style.ink, 0.9);
                self.canvas.DrawRoundedRectangle(
                    &rounded(rect(1.0, 1.0, w - 1.0, h - 1.0), h * 0.38),
                    &self.brush,
                    1.0,
                    None,
                );
            }
            self.canvas.EndDraw(None, None)?;
        }
        Ok(surface)
    }

    pub fn paint(&mut self, frame: Frame<'_>) -> Result<&Surface> {
        self.paint_sized(frame, frame.width, frame.height)
    }

    pub fn paint_animation(
        &mut self,
        frame: Frame<'_>,
        width: i32,
        height: i32,
    ) -> Result<&Surface> {
        self.paint_sized(frame, width.max(frame.width), height.max(frame.height))
    }

    fn paint_sized(
        &mut self,
        frame: Frame<'_>,
        buffer_width: i32,
        buffer_height: i32,
    ) -> Result<&Surface> {
        if !self
            .back
            .as_ref()
            .is_some_and(|s| s.width == buffer_width && s.height == buffer_height)
        {
            self.back = Some(Surface::new(buffer_width, buffer_height)?);
        }
        let surface = self.back.as_ref().unwrap();
        unsafe {
            self.canvas.BindDC(
                surface.dc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: buffer_width,
                    bottom: buffer_height,
                },
            )?;
            self.canvas.SetDpi(frame.dpi as f32, frame.dpi as f32);
            self.canvas.BeginDraw();
            self.canvas
                .Clear(Some(&color(BACK, if frame.full { 1.0 } else { 0.0 })));
        }
        let cover = frame
            .data
            .track
            .as_ref()
            .and_then(|track| track.cover.as_ref());
        let mut art_changed = false;
        if let Some(cover) = cover {
            if !self
                .bitmap
                .as_ref()
                .is_some_and(|(cached, _)| Arc::ptr_eq(cached, cover))
            {
                art_changed = true;
                self.automatic_tint =
                    dynamicbar_native_preview::visual::cover_accent(&cover.pixels);
                self.bitmap = self
                    .load_cover(cover)
                    .ok()
                    .map(|bitmap| (Arc::clone(cover), bitmap));
            }
        } else {
            art_changed = self.bitmap.take().is_some();
            self.automatic_tint = if frame.demo && frame.data.track.is_some() {
                0x201625
            } else {
                BACK
            };
        }
        let tint = self.accent_choice.resolve(self.automatic_tint);
        if self.tint != tint || art_changed || self.rim.is_none() {
            self.tint = tint;
            self.mood = if tint == BACK {
                None
            } else {
                self.mood_brush(tint).ok()
            };
            self.rim = self.rim_brush(self.accent()).ok();
        }
        let w = frame.width as f32 * 96.0 / frame.dpi as f32;
        let h = frame.height as f32 * 96.0 / frame.dpi as f32;
        let whole = self.outline(w, h)?;
        self.brush(BACK, 1.0);
        unsafe {
            self.face
                .SetEndPoint(windows_numerics::Vector2 { X: 0.0, Y: h });
            self.canvas.FillGeometry(&whole, &self.face, None);
            if let Some(mood) = &self.mood {
                self.canvas.FillGeometry(&whole, mood, None);
            }
        }
        if self.glow_visible {
            self.lower_light(&whole, w, h, frame.data.track.is_some());
        }
        self.brush(0x5b606d, 0.5);
        unsafe { self.canvas.DrawGeometry(&whole, &self.brush, 1.0, None) };
        if frame.full {
            self.expanded(&frame, w);
        } else {
            if frame
                .transition
                .is_none_or(|(_, _, progress, _)| progress < 0.25)
            {
                // Retire the compact label early so it cannot sit behind the expanded header.
                if let Some((_, _, progress, _)) = frame.transition {
                    let fade = (progress / 0.25).clamp(0.0, 1.0);
                    let compact_layer = D2D1_LAYER_PARAMETERS {
                        contentBounds: rect(0.0, 0.0, w, h),
                        opacity: 1.0 - fade * fade * (3.0 - 2.0 * fade),
                        ..Default::default()
                    };
                    unsafe {
                        self.canvas.PushLayer(&compact_layer, None);
                    }
                }
                self.compact(&frame, w, h);
                if frame.transition.is_some() {
                    unsafe {
                        self.canvas.PopLayer();
                    }
                }
            }
        }
        if frame.reminder_count > 0
            && (frame.full || self.dock == Dock::Top)
            && (!frame.full || w < 560.0)
        {
            self.brush(0xf5bc70, 1.0);
            self.circle(w - if frame.full { 112.0 } else { 25.0 }, 20.0, 3.0);
        }
        if frame.full && frame.concentration {
            self.moon(w - 240.0, 28.0);
        }
        if self.update_available.is_some() {
            self.brush(0xb6d8c4, 1.0);
            if frame.full {
                self.circle(w - 102.0, 17.0, 3.0);
            } else if self.dock != Dock::Top {
                self.circle(w - 16.0, 18.0, 3.0);
            } else {
                self.circle(w - 25.0, 10.0, 3.0);
            }
        }
        if !frame.full && frame.notification_count > 0 {
            let side = self.dock != Dock::Top;
            let y = if side { h - 28.0 } else { 20.0 };
            self.bell(if side { w / 2.0 - 11.0 } else { w - 54.0 }, y, 18.0, true);
            let left = if side { w / 2.0 + 2.0 } else { w - 43.0 };
            self.text(
                &if frame.notification_count > 9 {
                    "9+".into()
                } else {
                    frame.notification_count.to_string()
                },
                rect(
                    left,
                    y - 11.0,
                    left + if side { 21.0 } else { 19.0 },
                    y + 11.0,
                ),
                &self.centered_label,
                INK,
            );
        }
        unsafe { self.canvas.EndDraw(None, None)? };
        if !frame.full
            && let Some((revision, source, progress, (left, top))) = frame.transition
        {
            if self
                .transition_pixels
                .as_ref()
                .is_none_or(|(cached, _)| *cached != revision)
            {
                unsafe {
                    let _ = GdiFlush();
                    let pixels = std::slice::from_raw_parts(
                        source.bits.cast::<u8>(),
                        (source.width * source.height * 4) as usize,
                    );
                    self.transition_pixels = Some((revision, pixels.to_vec()));
                }
            }
            let factor = frame.dpi as f32 / 96.0;
            let surface = self.back.as_mut().unwrap();
            let stride = surface.width as usize;
            crate::transition::composite(
                surface.pixels_mut(),
                (frame.width as usize, frame.height as usize),
                stride,
                &self.transition_pixels.as_ref().unwrap().1,
                (source.width as usize, source.height as usize),
                (
                    (left * factor).round() as i32,
                    (top * factor).round() as i32,
                ),
                (crate::panel::reveal(progress) * 255.0).round() as u8,
            );
        }
        std::mem::swap(&mut self.surface, &mut self.back);
        Ok(self.surface.as_ref().unwrap())
    }

    fn compact_side(&self, frame: &Frame<'_>, width: f32, height: f32) {
        let center = width / 2.0;
        if frame.notification_preview.is_some() {
            self.notice_icon(center - 16.0, 18.0 - self.notice_attention * 3.0, 32.0);
        } else if frame.data.track.is_some() {
            self.art(center - 20.0, 14.0, 40.0, frame.demo);
        }
        if frame.notification_count == 0 {
            self.bell(center, height - 28.0, 18.0, false);
        }
    }

    fn compact(&self, frame: &Frame<'_>, width: f32, height: f32) {
        if frame.lyric_line.is_none() {
            self.compact_line.borrow_mut().take();
        }
        if self.dock != Dock::Top {
            self.compact_side(frame, width, height);
            return;
        }
        if self.update_notice && self.update_available.is_some() {
            self.text(
                "Actualización disponible",
                rect(32.0, 2.0, width - 32.0, 20.0),
                &self.centered_label,
                INK,
            );
            self.text(
                "Clic para revisar",
                rect(32.0, 20.0, width - 32.0, 38.0),
                &self.centered_small,
                0xb6d8c4,
            );
            return;
        }
        if let Some((app, title)) = frame.notification_preview {
            self.notice_icon(27.0, 6.0 - self.notice_attention * 3.0, 28.0);
            self.text(
                &format!("{app} · Nueva"),
                rect(63.0, 2.0, width - 64.0, 20.0),
                &self.small,
                MUTED,
            );
            self.text(
                title,
                rect(63.0, 19.0, width - 64.0, 38.0),
                &self.label,
                INK,
            );
            return;
        }
        if frame.reminder_alert.is_none()
            && !frame.volume_hud
            && let Some(label) = frame.countdown_label
        {
            if !frame.concentration && (frame.countdown_notice || frame.data.track.is_none()) {
                let (kind, value) = if let Some(kind) = label.strip_suffix(" completado") {
                    (kind, "Completado")
                } else if let Some(kind) = label.strip_suffix(" terminado") {
                    (kind, "Terminado")
                } else {
                    label.split_once(" · ").unwrap_or(("Temporizador", label))
                };
                self.text(
                    kind,
                    rect(33.0, 2.0, width - 33.0, 20.0),
                    &self.centered_small,
                    0xf5bc70,
                );
                self.text(
                    value,
                    rect(33.0, 19.0, width - 33.0, 38.0),
                    &self.centered_label,
                    INK,
                );
                return;
            }
            self.brush(0xf5bc70, 1.0);
            self.circle(width - 17.0, 9.0, 2.5);
        }
        if let Some(alert) = frame.reminder_alert {
            self.text(
                "Recordatorio",
                rect(33.0, 2.0, width - 33.0, 20.0),
                &self.centered_small,
                0xf5bc70,
            );
            self.text(
                alert,
                rect(33.0, 19.0, width - 33.0, 37.0),
                &self.centered_label,
                INK,
            );
            return;
        }
        if frame.volume_hud {
            self.text(
                if frame.data.muted == Some(true) && width > 180.0 {
                    "Volumen del PC · silenciado"
                } else if frame.data.muted == Some(true) {
                    "Silencio"
                } else if width > 180.0 {
                    "Volumen del PC"
                } else {
                    "Volumen"
                },
                rect(25.0, 0.0, width - 20.0, 19.0),
                &self.small,
                MUTED,
            );
            let percent = frame
                .data
                .volume
                .map_or_else(|| "—".into(), |value| format!("{value}%"));
            self.text(&percent, rect(25.0, 17.0, 68.0, 38.0), &self.label, INK);
            self.rule(76.0, 28.0, width - 25.0, 3.0, DIM);
            if let Some(value) = frame.data.volume {
                self.rule(
                    76.0,
                    28.0,
                    76.0 + (width - 101.0).max(0.0) * f32::from(value) / 100.0,
                    3.0,
                    ACCENT,
                );
            }
            return;
        }
        if let Some(copy) = frame.copy_feedback {
            let text_width = self.copy_text_widths[match copy {
                dynamicbar_native_preview::feedback::CopyKind::Text => 0,
                dynamicbar_native_preview::feedback::CopyKind::Image => 1,
            }];
            let check_left = (width - text_width) / 2.0 - 18.0;
            self.text(
                copy.label(),
                rect(38.0, 4.0, width - 38.0, 36.0),
                &self.centered_label,
                INK,
            );
            self.brush(0xb6d8c4, 1.0);
            unsafe {
                for (a, b) in [((0.0, 20.0), (4.0, 24.0)), ((4.0, 24.0), (11.0, 16.0))] {
                    self.canvas.DrawLine(
                        windows_numerics::Vector2 {
                            X: check_left + a.0,
                            Y: a.1,
                        },
                        windows_numerics::Vector2 {
                            X: check_left + b.0,
                            Y: b.1,
                        },
                        &self.brush,
                        1.6,
                        None,
                    );
                }
            }
            return;
        }
        if let Some(track) = &frame.data.track {
            self.art(27.0, 7.0, 26.0, frame.demo);
            unsafe {
                self.brush(BACK, 0.95);
                self.canvas
                    .FillRoundedRectangle(&rounded(rect(44.0, 23.0, 58.0, 38.0), 5.0), &self.brush);
            }
            self.play_state(51.0, 30.5, track.playing);
            let (clock_left, clock_right) = dynamicbar_native_preview::activity::clock_bounds(
                width.round() as i32,
                frame.notification_count > 0,
            );
            let right = clock_left as f32 - 8.0;
            let clock = rounded(
                rect(clock_left as f32 - 2.0, 7.0, clock_right as f32 + 2.0, 33.0),
                9.0,
            );
            unsafe {
                self.brush(0xffffff, 0.07);
                self.canvas.FillRoundedRectangle(&clock, &self.brush);
            }
            self.text(
                frame.clock,
                rect(clock_left as f32, 6.0, clock_right as f32, 34.0),
                &self.centered_small,
                INK,
            );
            if let Some(line) = frame.lyric_line {
                self.compact_lyric(track.generation, line, rect(63.0, 4.0, right, 35.0));
            } else {
                self.text(&track.title, rect(63.0, 3.0, right, 21.0), &self.label, INK);
                self.text(
                    &track.artist,
                    rect(63.0, 19.0, right, 36.0),
                    &self.small,
                    MUTED,
                );
            }
            if height > 62.0 {
                self.rule(14.0, 43.0, width - 14.0, 1.0, DIM);
                self.text(
                    if let Some(label) = frame.countdown_label {
                        label
                    } else if track.playing {
                        "Reproduciendo"
                    } else {
                        "En pausa"
                    },
                    rect(40.0, 46.0, width - 130.0, 68.0),
                    &self.small,
                    MUTED,
                );
                self.progress(track, width - 116.0, 56.0, width - 28.0);
            }
        } else if let Some(weather) = self.weather.filter(|_| width >= 210.0) {
            let temperature = weather.label();
            let clock_width = self.status_width(frame.clock);
            let temperature_width = self.status_width(&temperature);
            let group_width = clock_width + 52.0 + temperature_width;
            let left = ((width - group_width) / 2.0).round().max(28.0);
            self.text(
                frame.clock,
                rect(left, 2.0, left + clock_width + 2.0, 38.0),
                &self.compact_status,
                INK,
            );
            self.rule(
                left + clock_width + 13.0,
                12.0,
                left + clock_width + 14.0,
                16.0,
                DIM,
            );
            self.weather_icon(weather, left + clock_width + 33.0, 20.0);
            self.text(
                &temperature,
                rect(
                    left + clock_width + 52.0,
                    2.0,
                    left + group_width + 2.0,
                    38.0,
                ),
                &self.compact_status,
                INK,
            );
        } else {
            let clock_width = self.status_width(frame.clock);
            let clock_left = (width - clock_width - 32.0) / 2.0;
            if frame.concentration {
                self.moon(clock_left + 10.0, 20.0);
            } else {
                self.brush(DIM, 1.0);
                self.circle(clock_left + 10.0, 20.0, 10.0);
                self.brush(ACCENT, 1.0);
                self.rule(clock_left + 9.5, 14.5, clock_left + 11.0, 6.0, ACCENT);
                self.rule(clock_left + 10.0, 19.3, clock_left + 14.5, 1.5, ACCENT);
            }
            self.text(
                frame.clock,
                rect(
                    clock_left + 32.0,
                    1.0,
                    clock_left + 32.0 + clock_width + 2.0,
                    38.0,
                ),
                &self.compact_status,
                INK,
            );
            if height > 65.0 {
                self.rule(15.0, 43.0, width - 15.0, 1.0, DIM);
                self.text(
                    "Música y tareas",
                    rect(40.0, 46.0, width - 28.0, 70.0),
                    &self.small,
                    MUTED,
                );
            }
        }
    }

    fn status_width(&self, value: &str) -> f32 {
        let text: Vec<_> = value.encode_utf16().collect();
        unsafe {
            let mut metrics = DWRITE_TEXT_METRICS::default();
            self.writer
                .CreateTextLayout(&text, &self.compact_status, 200.0, 40.0)
                .and_then(|layout| layout.GetMetrics(&mut metrics))
                .map_or(64.0, |_| metrics.widthIncludingTrailingWhitespace.ceil())
        }
    }

    fn resource_icon(&self, x: f32, y: f32, memory: bool) {
        self.brush(MUTED, 1.0);
        unsafe {
            let line = |x1, y1, x2, y2| {
                self.canvas.DrawLine(
                    windows_numerics::Vector2 {
                        X: x + x1,
                        Y: y + y1,
                    },
                    windows_numerics::Vector2 {
                        X: x + x2,
                        Y: y + y2,
                    },
                    &self.brush,
                    1.4,
                    None,
                )
            };
            let bounds = if memory {
                rect(x - 8.0, y - 4.0, x + 8.0, y + 4.0)
            } else {
                rect(x - 5.0, y - 5.0, x + 5.0, y + 5.0)
            };
            self.canvas
                .DrawRoundedRectangle(&rounded(bounds, 1.5), &self.brush, 1.4, None);
            if memory {
                for offset in [-4.0, 0.0, 4.0] {
                    line(offset, -1.5, offset, 1.5);
                    line(offset, 4.0, offset, 7.0);
                }
            } else {
                self.canvas.DrawRectangle(
                    &rect(x - 2.0, y - 2.0, x + 2.0, y + 2.0),
                    &self.brush,
                    1.2,
                    None,
                );
                for offset in [-3.0, 3.0] {
                    line(offset, -8.0, offset, -5.0);
                    line(offset, 5.0, offset, 8.0);
                    line(-8.0, offset, -5.0, offset);
                    line(5.0, offset, 8.0, offset);
                }
            }
        }
    }
    fn weather_icon(&self, weather: dynamicbar_native_preview::weather::Reading, x: f32, y: f32) {
        if weather.code <= 1 {
            if !weather.day {
                self.moon(x, y);
                return;
            }
            self.brush(0xf0c989, 1.0);
            self.circle(x, y, 4.0);
            for n in 0..8 {
                let angle = n as f32 * std::f32::consts::FRAC_PI_4;
                let (dx, dy) = (angle.cos(), angle.sin());
                unsafe {
                    self.canvas.DrawLine(
                        windows_numerics::Vector2 {
                            X: x + dx * 7.0,
                            Y: y + dy * 7.0,
                        },
                        windows_numerics::Vector2 {
                            X: x + dx * 9.0,
                            Y: y + dy * 9.0,
                        },
                        &self.brush,
                        1.5,
                        None,
                    );
                }
            }
        } else {
            // Cloud lobes sit above their logical center; align their visual mass to the digits.
            let y = y + 2.0;
            self.brush(0xc5cbd3, 1.0);
            self.circle(x - 5.0, y, 4.5);
            self.circle(x, y - 3.0, 6.0);
            self.circle(x + 6.0, y, 4.0);
            self.rule(x - 5.0, y, x + 7.0, 4.0, 0xc5cbd3);
            if matches!(weather.code, 45 | 48) {
                self.rule(x - 8.0, y + 7.0, x + 8.0, 1.5, 0xa6a8b2);
                self.rule(x - 6.0, y + 10.0, x + 6.0, 1.5, 0xa6a8b2);
            } else if matches!(weather.code, 71 | 73 | 75 | 77 | 85 | 86) {
                self.brush(0xcbe4f0, 1.0);
                for dx in [-5.0, 1.0, 7.0] {
                    self.circle(x + dx, y + 8.0, 1.5);
                }
            } else if weather.code >= 51 {
                self.rule(x - 5.0, y + 7.0, x - 3.0, 3.0, 0x93c4e5);
                self.rule(x + 1.0, y + 7.0, x + 3.0, 3.0, 0x93c4e5);
                self.rule(x + 6.0, y + 7.0, x + 8.0, 3.0, 0x93c4e5);
            }
        }
    }

    fn moon(&self, x: f32, y: f32) {
        self.text(
            "☾",
            rect(x - 7.0, y - 11.0, x + 9.0, y + 11.0),
            &self.label,
            0xc7cde5,
        );
    }

    fn expanded(&self, frame: &Frame<'_>, width: f32) {
        let split = width / 2.0;
        let right = split + 14.0;
        let navigation = rounded(rect(34.0, 12.0, 436.0, 44.0), 16.0);
        unsafe {
            self.brush(0xffffff, 0.035);
            self.canvas.FillRoundedRectangle(&navigation, &self.brush);
            self.brush(0xffffff, 0.10);
            self.canvas
                .DrawRoundedRectangle(&navigation, &self.brush, 0.75, None);
        }
        if self.mixer {
            return;
        }
        use crate::panel::View;
        match frame.view {
            View::Time => {
                let label = match frame.time.routine() {
                    dynamicbar_native_preview::countdown::Routine::Work => "Pomodoro · enfoque",
                    dynamicbar_native_preview::countdown::Routine::ShortBreak => "Descanso corto",
                    dynamicbar_native_preview::countdown::Routine::LongBreak => "Descanso largo",
                    _ => "Tiempo",
                };
                self.text(
                    label,
                    rect(40.0, 76.0, width - 28.0, 104.0),
                    &self.heading,
                    INK,
                );
                let remaining = frame.time_remaining;
                let clock = format!("{:02}:{:02}", remaining / 60, remaining % 60);
                self.text(
                    &clock,
                    rect(width * 0.5 - 100.0, 112.0, width * 0.5 + 100.0, 157.0),
                    &self.time_heading,
                    INK,
                );
                let state = match frame.time.phase {
                    dynamicbar_native_preview::countdown::Phase::Idle => {
                        "Elige una duración o comienza un Pomodoro"
                    }
                    dynamicbar_native_preview::countdown::Phase::Running => {
                        "En curso · puedes seguir usando la barra"
                    }
                    dynamicbar_native_preview::countdown::Phase::Paused => "En pausa",
                    _ => "Tiempo cumplido",
                };
                self.text(
                    state,
                    rect(40.0, 168.0, width - 28.0, 190.0),
                    &self.small,
                    MUTED,
                );
                return;
            }
            View::System => {
                self.text(
                    frame.clock,
                    rect(40.0, 64.0, split - 16.0, 108.0),
                    &self.time_heading,
                    INK,
                );
                self.text(
                    &self.home_date,
                    rect(40.0, 110.0, split - 16.0, 132.0),
                    &self.centered_small,
                    MUTED,
                );
                if let Some(weather) = self.weather {
                    self.weather_icon(weather, (right + width - 40.0) / 2.0 - 40.0, 86.0);
                    self.text(
                        &weather.label(),
                        rect(right + 16.0, 64.0, width - 24.0, 108.0),
                        &self.time_heading,
                        INK,
                    );
                } else {
                    self.text(
                        "—",
                        rect(right, 78.0, width - 40.0, 105.0),
                        &self.centered_small,
                        MUTED,
                    );
                }

                let cpu = frame.system.and_then(|sample| sample.cpu_percent);
                for (left, end, name, value, ratio) in [
                    (
                        40.0,
                        split - 16.0,
                        "Procesador",
                        cpu.map_or_else(|| "—".into(), |v| format!("{v:.0} %")),
                        cpu.unwrap_or(0.0) / 100.0,
                    ),
                    (
                        right,
                        width - 40.0,
                        "Memoria RAM",
                        frame
                            .system
                            .map_or_else(|| "—".into(), |v| format!("{} %", v.memory_percent)),
                        frame
                            .system
                            .map_or(0.0, |v| v.memory_percent as f32 / 100.0),
                    ),
                ] {
                    self.resource_icon(left + 8.0, 159.0, name == "Memoria RAM");
                    self.text(
                        name,
                        rect(left + 24.0, 146.0, end - 70.0, 172.0),
                        &self.label,
                        MUTED,
                    );
                    self.text(
                        &value,
                        rect(end - 70.0, 146.0, end, 172.0),
                        &self.centered_label,
                        INK,
                    );
                    self.rule(left, 183.0, end, 3.0, DIM);
                    if ratio > 0.0 {
                        self.rule(
                            left,
                            183.0,
                            left + (end - left) * ratio.clamp(0.0, 1.0),
                            3.0,
                            INK,
                        );
                    }
                }
                if let Some(sample) = frame.system {
                    self.text(
                        &format!(
                            "{:.1} / {:.1} GB",
                            sample.memory_used_bytes as f64 / 1073741824.0,
                            sample.memory_total_bytes as f64 / 1073741824.0
                        ),
                        rect(right + 24.0, 188.0, width - 40.0, 207.0),
                        &self.small,
                        MUTED,
                    );
                }
                self.text(
                    "Volumen general",
                    rect(40.0, 211.0, width - 110.0, 237.0),
                    &self.label,
                    INK,
                );
                let level = frame
                    .data
                    .volume
                    .map_or_else(|| "—".into(), |v| format!("{v} %"));
                self.text(
                    &level,
                    rect(width - 104.0, 211.0, width - 40.0, 237.0),
                    &self.centered_label,
                    INK,
                );
                return;
            }
            View::Copies | View::Notices => return,
            _ => {}
        }
        if frame.shelf {
            if frame.shelf_composing {
                self.text(
                    "Guardar para después",
                    rect(40.0, 76.0, width - 176.0, 106.0),
                    &self.heading,
                    INK,
                );
                self.input_surface(
                    rect(40.0, 124.0, width - 28.0, 258.0),
                    12.0,
                    frame.field_focus == crate::shelf_ui::INPUT,
                );
                return;
            }
            if frame.shelf_searching {
                self.input_surface(
                    rect(88.0, 76.0, width - 28.0, 109.0),
                    10.0,
                    frame.field_focus == crate::shelf_ui::SEARCH_INPUT,
                );
            } else {
                let title = match frame.shelf_view {
                    dynamicbar_native_preview::shelf::View::Pending => "Pendientes",
                    dynamicbar_native_preview::shelf::View::Scheduled => "Próximos",
                    _ => "Guardados",
                };
                self.text(
                    title,
                    rect(40.0, 76.0, width - 176.0, 106.0),
                    &self.heading,
                    INK,
                );
            }
            if frame.shelf_count == 0 {
                self.text(
                    if frame.shelf_unavailable {
                        "No se pudo abrir Guardados"
                    } else if frame.shelf_has_query {
                        "Sin coincidencias"
                    } else {
                        match frame.shelf_view {
                            dynamicbar_native_preview::shelf::View::Pending => {
                                "No hay recordatorios pendientes"
                            }
                            dynamicbar_native_preview::shelf::View::Scheduled => {
                                "No hay recordatorios próximos"
                            }
                            _ => "Guarda lo que quieras retomar",
                        }
                    },
                    rect(44.0, 152.0, width - 44.0, 180.0),
                    &self.label,
                    INK,
                );
                self.text(
                    if frame.shelf_unavailable {
                        "Reintenta desde Más. Tus datos se conservan."
                    } else if frame.shelf_has_query {
                        "Prueba otra búsqueda o pulsa Esc para ver todo"
                    } else if frame.shelf_view != dynamicbar_native_preview::shelf::View::All {
                        "Tu contenido sigue disponible en Guardados."
                    } else {
                        "Textos, enlaces y accesos a archivos, hasta que los retires."
                    },
                    rect(44.0, 187.0, width - 44.0, 213.0),
                    &self.small,
                    MUTED,
                );
                if !frame.shelf_unavailable
                    && !frame.shelf_has_query
                    && frame.shelf_view == dynamicbar_native_preview::shelf::View::All
                {
                    self.text(
                        "Elige Añadir o arrastra algo. Puedes añadir un recordatorio.",
                        rect(44.0, 218.0, width - 44.0, 244.0),
                        &self.small,
                        MUTED,
                    );
                }
            }
            return;
        }
        self.art(40.0, 64.0, 128.0, frame.demo && frame.data.track.is_some());
        if let Some(track) = &frame.data.track {
            let title_height = self.music_title_height(&track.title);
            self.text(
                &track.title,
                rect(40.0, 201.0, 208.0, 201.0 + title_height),
                &self.track_heading,
                INK,
            );
            self.text(
                &track.artist,
                rect(40.0, 205.0 + title_height, 208.0, 225.0 + title_height),
                &self.small,
                MUTED,
            );
            if !frame.full || track.seek_target().is_none() {
                self.progress(track, 86.0, 283.0, width - 86.0);
            }
            if let Some(clock) = &track.timeline {
                let (position, duration) = clock.position(std::time::Instant::now());
                self.text(
                    &format_media_time(frame.seek_preview.unwrap_or(position)),
                    rect(40.0, 274.0, 78.0, 294.0),
                    &self.small,
                    MUTED,
                );
                self.text(
                    &format_media_time(duration),
                    rect(width - 78.0, 274.0, width - 28.0, 294.0),
                    &self.small,
                    MUTED,
                );
            }
        } else {
            self.text(
                "Tu música, aquí",
                rect(40.0, 201.0, 208.0, 249.0),
                &self.track_heading,
                INK,
            );
            self.text(
                "Abre tu reproductor",
                rect(40.0, 253.0, 208.0, 273.0),
                &self.small,
                MUTED,
            );
        }
        let volume = self
            .music_volume
            .map_or_else(|| "—".to_owned(), |value| format!("{value}%"));
        self.text(
            &volume,
            rect(width - 64.0, 311.0, width - 32.0, 331.0),
            &self.small,
            INK,
        );
    }

    fn music_title_height(&self, title: &str) -> f32 {
        let text: Vec<_> = title.encode_utf16().collect();
        unsafe {
            let mut metrics = DWRITE_TEXT_METRICS::default();
            self.writer
                .CreateTextLayout(&text, &self.track_heading, 168.0, 48.0)
                .and_then(|layout| layout.GetMetrics(&mut metrics))
                .map_or(48.0, |_| metrics.height.clamp(24.0, 48.0))
        }
    }

    fn input_surface(&self, edges: D2D_RECT_F, radius: f32, focused: bool) {
        self.brush(INPUT_FILL, 1.0);
        unsafe {
            self.canvas
                .FillRoundedRectangle(&rounded(edges, radius), &self.brush);
            self.brush(if focused { 0xc0ccdf } else { 0x6d7380 }, 1.0);
            self.canvas.DrawRoundedRectangle(
                &rounded(edges, radius),
                &self.brush,
                if focused { 1.5 } else { 1.0 },
                None,
            );
        }
    }

    fn text(&self, value: &str, edges: D2D_RECT_F, format: &IDWriteTextFormat, rgb: u32) {
        if edges.right <= edges.left {
            return;
        }
        self.brush(rgb, 1.0);
        let text: Vec<u16> = value.encode_utf16().collect();
        unsafe {
            self.canvas.DrawText(
                &text,
                format,
                &edges,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    fn outline(&self, width: f32, height: f32) -> Result<ID2D1PathGeometry> {
        let points: Vec<_> = self
            .dock
            .outline_rounded(width, height, self.corner_rounding)
            .into_iter()
            .map(|(x, y)| windows_numerics::Vector2 { X: x, Y: y })
            .collect();
        unsafe {
            let geometry = self.factory.CreatePathGeometry()?;
            let sink = geometry.Open()?;
            sink.BeginFigure(points[0], D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLines(&points[1..]);
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            Ok(geometry)
        }
    }

    fn mood_brush(&self, rgb: u32) -> Result<ID2D1RadialGradientBrush> {
        let (reach, opacity) = match self.color_spread {
            1 => (0.55, 0.16),
            2 => (1.7, 0.25),
            3 => (3.0, 0.28),
            _ => (1.0, 0.20),
        };
        unsafe {
            let stops = self.canvas.CreateGradientStopCollection(
                &[
                    D2D1_GRADIENT_STOP {
                        position: 0.0,
                        color: color(rgb, opacity),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.55,
                        color: color(rgb, opacity * 0.275),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.0,
                        color: color(rgb, 0.0),
                    },
                ],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            self.canvas.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: windows_numerics::Vector2 { X: 150.0, Y: 120.0 },
                    gradientOriginOffset: windows_numerics::Vector2 { X: -30.0, Y: -20.0 },
                    radiusX: 380.0 * reach,
                    radiusY: 310.0 * reach,
                },
                None,
                &stops,
            )
        }
    }

    fn rim_brush(&self, rgb: u32) -> Result<ID2D1RadialGradientBrush> {
        unsafe {
            let stops = self.canvas.CreateGradientStopCollection(
                &[
                    D2D1_GRADIENT_STOP {
                        position: 0.0,
                        color: color(rgb, 0.68),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.42,
                        color: color(rgb, 0.26),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.8,
                        color: color(rgb, 0.025),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.0,
                        color: color(rgb, 0.0),
                    },
                ],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            self.canvas.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: windows_numerics::Vector2 { X: 292.0, Y: 344.0 },
                    gradientOriginOffset: windows_numerics::Vector2 { X: 0.0, Y: 0.0 },
                    radiusX: 260.0,
                    radiusY: 76.0,
                },
                None,
                &stops,
            )
        }
    }

    fn lower_light(&self, outline: &ID2D1PathGeometry, width: f32, height: f32, media: bool) {
        if let Some(rim) = &self.rim {
            unsafe {
                rim.SetOpacity(
                    ((if media { 1.0_f32 } else { 0.65 }) + self.notice_attention * 0.35).min(1.0),
                );
                rim.SetCenter(windows_numerics::Vector2 {
                    X: match self.dock {
                        Dock::Top => {
                            width
                                * (0.5
                                    + 0.14 * (self.glow_phase * std::f32::consts::TAU / 8.0).sin())
                        }
                        Dock::Left => width + 1.0,
                        Dock::Right => -1.0,
                    },
                    Y: if self.dock == Dock::Top {
                        height + 1.0
                    } else {
                        height
                            * (0.5 + 0.14 * (self.glow_phase * std::f32::consts::TAU / 8.0).sin())
                    },
                });
                rim.SetRadiusX(if self.dock == Dock::Top {
                    width * 0.65
                } else if width > 177.0 {
                    36.0
                } else {
                    14.0 + self.notice_attention * 18.0
                });
                rim.SetRadiusY(if self.dock != Dock::Top {
                    height * 0.65
                } else if height > 177.0 {
                    36.0
                } else {
                    14.0 + self.notice_attention * 18.0
                });
                self.canvas.FillGeometry(outline, rim, None);
            }
        }
    }

    fn load_cover(&self, cover: &Cover) -> Result<ID2D1Bitmap> {
        let rounded = dynamicbar_native_preview::visual::rounded_art(
            cover.width,
            cover.height,
            &cover.pixels,
        );
        let pixels = rounded.as_deref().unwrap_or(&cover.pixels);
        unsafe {
            self.canvas.CreateBitmap(
                D2D_SIZE_U {
                    width: cover.width,
                    height: cover.height,
                },
                Some(pixels.as_ptr().cast()),
                cover.width * 4,
                &D2D1_BITMAP_PROPERTIES {
                    pixelFormat: pixel_format(),
                    dpiX: 96.0,
                    dpiY: 96.0,
                },
            )
        }
    }

    fn art(&self, x: f32, y: f32, size: f32, demo: bool) {
        let edges = rect(x, y, x + size, y + size);
        self.brush(if demo { 0x322759 } else { DIM }, 1.0);
        unsafe {
            self.canvas
                .FillRoundedRectangle(&rounded(edges, size / 6.0), &self.brush)
        };
        if let Some((cover, bitmap)) = &self.bitmap {
            let (w, h) = (cover.width as f32, cover.height as f32);
            let side = w.min(h);
            let source = rect(
                (w - side) / 2.0,
                (h - side) / 2.0,
                (w + side) / 2.0,
                (h + side) / 2.0,
            );
            unsafe {
                self.canvas.DrawBitmap(
                    bitmap,
                    Some(&edges),
                    1.0,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    Some(&source),
                );
            }
        } else if demo {
            self.brush(0x7551a5, 1.0);
            self.circle(x + size * 0.51, y + size * 0.48, size * 0.34);
            self.brush(0xdf9aa3, 1.0);
            self.circle(x + size * 0.59, y + size * 0.40, size * 0.18);
            self.rule(
                x + size * 0.20,
                y + size * 0.61,
                x + size * 0.81,
                size * 0.042,
                0xeea7a7,
            );
            self.rule(
                x + size * 0.24,
                y + size * 0.71,
                x + size * 0.74,
                size * 0.038,
                0x9f78c3,
            );
        } else {
            self.brush(MUTED, 1.0);
            let center_x = x + size / 2.0;
            let center_y = y + size / 2.0;
            self.circle(center_x, center_y, size * 0.22);
            self.brush(DIM, 1.0);
            self.circle(center_x, center_y, size * 0.145);
            self.brush(MUTED, 1.0);
            self.circle(center_x, center_y, size * 0.035);
        }
    }

    fn play_state(&self, x: f32, y: f32, playing: bool) {
        let rgb = if playing { ACCENT } else { MUTED };
        if playing {
            self.rule(x - 5.0, y - 2.5, x - 3.0, 5.0, rgb);
            self.rule(x - 1.0, y - 5.0, x + 1.0, 10.0, rgb);
            self.rule(x + 3.0, y - 3.5, x + 5.0, 7.0, rgb);
        } else {
            self.rule(x - 3.5, y - 4.0, x - 1.2, 8.0, rgb);
            self.rule(x + 1.2, y - 4.0, x + 3.5, 8.0, rgb);
        }
    }

    fn progress(&self, track: &Track, left: f32, y: f32, right: f32) {
        if let Some((position, duration)) = track
            .timeline
            .as_ref()
            .map(|clock| clock.position(std::time::Instant::now()))
            && right > left
        {
            self.rule(left, y, right, 2.0, DIM);
            self.rule(
                left,
                y,
                left + (right - left) * (position as f32 / duration as f32),
                2.0,
                ACCENT,
            );
        }
    }

    fn circle(&self, x: f32, y: f32, radius: f32) {
        unsafe {
            self.canvas.FillEllipse(
                &D2D1_ELLIPSE {
                    point: windows_numerics::Vector2 { X: x, Y: y },
                    radiusX: radius,
                    radiusY: radius,
                },
                &self.brush,
            );
        }
    }

    fn rule(&self, x: f32, y: f32, right: f32, weight: f32, rgb: u32) {
        if right > x {
            self.brush(rgb, 1.0);
            unsafe {
                self.canvas
                    .FillRectangle(&rect(x, y, right, y + weight), &self.brush)
            };
        }
    }

    fn brush(&self, rgb: u32, alpha: f32) {
        unsafe { self.brush.SetColor(&color(rgb, alpha)) };
    }
}

pub fn check_control_art() -> Result<()> {
    let renderer = Renderer::new()?;
    let style = ControlStyle {
        kind: ControlKind::Play,
        fill: Some(ACCENT),
        ink: 0x101113,
        focused: false,
        playing: true,
    };
    let surface = renderer.control_sprite(48, 48, style)?;
    assert_eq!(surface.alpha(0, 0), 0);
    assert_eq!(surface.alpha(24, 24), 255);
    assert!((0..48).any(|y| (0..48).any(|x| (1..255).contains(&surface.alpha(x, y)))));
    let destination = Surface::new(90, 48)?;
    for width in 48..82 {
        assert!(paint_control(
            destination.dc,
            RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: 48
            },
            style
        ));
    }
    CONTROL_PAINTER.with(|slot| assert_eq!(slot.borrow().as_ref().unwrap().cache.len(), 24));
    let target = Surface::new(80, 80)?;
    unsafe {
        SetDCBrushColor(target.dc, windows::Win32::Foundation::COLORREF(0x00332211));
        FillRect(
            target.dc,
            &RECT {
                right: 80,
                bottom: 80,
                ..Default::default()
            },
            HBRUSH(GetStockObject(DC_BRUSH).0),
        );
    }
    assert!(buffered_paint(
        target.dc,
        RECT {
            left: 10,
            top: 20,
            right: 60,
            bottom: 60
        },
        |staging| unsafe {
            SetDCBrushColor(staging, windows::Win32::Foundation::COLORREF(0x00665544));
            FillRect(
                staging,
                &RECT {
                    left: 10,
                    top: 20,
                    right: 60,
                    bottom: 60,
                },
                HBRUSH(GetStockObject(DC_BRUSH).0),
            );
            assert_eq!(
                GetPixel(target.dc, 12, 22),
                windows::Win32::Foundation::COLORREF(0x00332211),
                "A control must not expose its cleared background before its text and icon are composed"
            );
        }
    ));
    assert_eq!(
        unsafe { GetPixel(target.dc, 12, 22) },
        windows::Win32::Foundation::COLORREF(0x00665544)
    );
    assert_eq!(
        unsafe { GetPixel(target.dc, 2, 2) },
        windows::Win32::Foundation::COLORREF(0x00332211)
    );
    let text_area = RECT {
        left: 0,
        top: 0,
        right: 90,
        bottom: 48,
    };
    for number in 0..60 {
        assert!(paint_text(
            destination.dc,
            text_area,
            &format!("Música {number}"),
            14,
            INK,
            false
        ));
    }
    TEXT_PAINTER.with(|slot| {
        let slot = slot.borrow();
        let painter = slot.as_ref().unwrap();
        assert_eq!(painter.cache.len(), 48);
        assert_eq!(painter.formats.len(), 1);
        let sprite = &painter.cache.back().unwrap().1;
        assert_eq!(sprite.alpha(0, 0), 0);
        assert!((0..48).any(|y| (0..90).any(|x| sprite.alpha(x, y) > 0)));
    });
    Ok(())
}

pub fn check() -> Result<()> {
    let mut renderer = Renderer::new()?;
    for clock in ["02:35", "00:00", "11:11", "23:59"] {
        let text: Vec<_> = clock.encode_utf16().collect();
        let layout = unsafe {
            renderer
                .writer
                .CreateTextLayout(&text, &renderer.heading, 500.0, 40.0)?
        };
        let mut metrics = DWRITE_TEXT_METRICS::default();
        unsafe {
            layout.GetMetrics(&mut metrics)?;
        }
        assert!(
            metrics.width <= 64.0,
            "Clock must fit without clipping: {clock}"
        );
    }
    let surface = renderer.paint(Frame {
        view: crate::panel::View::Music,
        time: Default::default(),
        time_remaining: 1500,
        system: None,
        transition: None,
        notification_preview: None,
        notification_count: 0,
        copy_feedback: None,
        concentration: false,
        countdown_label: None,
        countdown_notice: false,
        width: dynamicbar_native_preview::preferences::CompactSize::Medium.width(false),
        height: 40,
        dpi: 96,
        full: false,
        data: &Snapshot::default(),
        clock: "19:24",
        demo: false,
        shelf: false,
        shelf_count: 0,
        shelf_unavailable: false,
        shelf_searching: false,
        shelf_composing: false,
        volume_hud: false,
        field_focus: 0,
        shelf_has_query: false,
        shelf_view: Default::default(),
        lyric_line: None,
        reminder_alert: None,
        reminder_count: 0,
        seek_preview: None,
    })?;
    assert_eq!(surface.alpha(0, 20), 0);
    assert_eq!(surface.alpha(63, 20), 255);
    assert!((0..40).any(|y| (0..26).any(|x| (1..255).contains(&surface.alpha(x, y)))));
    let mut demo = Snapshot::demo();
    demo.track.as_mut().unwrap().cover = Some(Arc::new(Cover {
        width: 32,
        height: 32,
        pixels: [70, 100, 180, 255].repeat(32 * 32),
    }));
    for (dpi, notice) in [(96, false), (120, false), (144, false), (96, true)] {
        let width = 584 * dpi / 96;
        let height = 352 * dpi / 96;
        let frame = Frame {
            view: crate::panel::View::Music,
            time: Default::default(),
            time_remaining: 1500,
            system: None,
            transition: None,
            notification_preview: None,
            notification_count: 0,
            copy_feedback: None,
            concentration: false,
            countdown_label: Some("Temporizador · 4:59"),
            countdown_notice: notice,
            width,
            height,
            dpi: dpi as u32,
            full: false,
            data: &demo,
            clock: "19:24",
            demo: true,
            shelf: false,
            shelf_count: 0,
            shelf_unavailable: false,
            shelf_searching: false,
            shelf_composing: false,
            volume_hud: false,
            field_focus: 0,
            shelf_has_query: false,
            shelf_view: Default::default(),
            lyric_line: Some("Línea sintética de prueba para la barra"),
            reminder_alert: None,
            reminder_count: 0,
            seek_preview: None,
        };
        let surface = renderer.paint(frame)?;
        assert_eq!(surface.alpha(0, height / 2), 0);
        assert_eq!(surface.alpha(width / 2, height / 2), 255);
        assert!(surface.alpha(width / 2, height - 1) > 0);
        let published = renderer
            .paint(Frame {
                full: true,
                view: crate::panel::View::Time,
                ..frame
            })?
            .dc;
        let old_clock: Vec<_> = (120..154)
            .step_by(3)
            .flat_map(|y| {
                (210..376)
                    .step_by(3)
                    .map(move |x| unsafe { GetPixel(published, x, y) })
            })
            .collect();
        renderer.paint(Frame {
            full: true,
            view: crate::panel::View::Copies,
            ..frame
        })?;
        let still_published: Vec<_> = (120..154)
            .step_by(3)
            .flat_map(|y| {
                (210..376)
                    .step_by(3)
                    .map(move |x| unsafe { GetPixel(published, x, y) })
            })
            .collect();
        assert!(
            old_clock == still_published,
            "Preparing another view must not overwrite the published background"
        );
        let cached = renderer.bitmap.as_ref().unwrap().1.clone();
        for accent in [
            dynamicbar_native_preview::preferences::Accent::Ocean,
            dynamicbar_native_preview::preferences::Accent::Sand,
            dynamicbar_native_preview::preferences::Accent::Neutral,
            dynamicbar_native_preview::preferences::Accent::Automatic,
        ] {
            renderer.set_accent(accent);
            renderer.paint(frame)?;
            assert_eq!(renderer.accent(), accent.resolve(renderer.automatic_tint));
            assert_eq!(
                windows::core::Interface::as_raw(&cached),
                windows::core::Interface::as_raw(&renderer.bitmap.as_ref().unwrap().1)
            );
        }
        renderer.set_glow_visible(false);
        renderer.paint(frame)?;
        renderer.set_glow_visible(true);
    }
    Ok(())
}

fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left,
        top,
        right,
        bottom,
    }
}

fn rounded(rect: D2D_RECT_F, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect,
        radiusX: radius,
        radiusY: radius,
    }
}

fn color(rgb: u32, alpha: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((rgb >> 16) & 255) as f32 / 255.0,
        g: ((rgb >> 8) & 255) as f32 / 255.0,
        b: (rgb & 255) as f32 / 255.0,
        a: alpha,
    }
}

fn pixel_format() -> D2D1_PIXEL_FORMAT {
    D2D1_PIXEL_FORMAT {
        format: DXGI_FORMAT_B8G8R8A8_UNORM,
        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
    }
}
