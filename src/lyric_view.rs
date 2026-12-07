use crate::{
    draw::{INK, Surface, paint_active_lyric_text, paint_lyric_text, paint_text},
    media::Snapshot,
};
use dynamicbar_native_preview::{
    lyric_motion::{Key, Motion},
    lyrics::{Context, Lyrics, Timing, panel_text},
};
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{
            Controls::EM_SETSEL,
            HiDpi::GetDpiForWindow,
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
    core::Result,
};

pub struct Content<'a> {
    pub track: u64,
    pub context: Context<'a>,
    pub fallback: &'a str,
}
impl<'a> Content<'a> {
    pub fn single(text: &'a str) -> Self {
        Self {
            track: 0,
            context: Context::default(),
            fallback: text,
        }
    }
    pub fn from_snapshot(
        data: &Snapshot,
        lyrics: Option<&'a Lyrics>,
        timing: Timing,
        pending: bool,
        retry: bool,
        status: &'a str,
    ) -> Self {
        let context = lyrics
            .and_then(|lyrics| {
                let clock = data.track.as_ref()?.timeline.as_ref()?;
                let (position, duration) = clock.position(Instant::now());
                (position < duration).then(|| lyrics.context_with_timing(position, timing))
            })
            .unwrap_or_default();
        Self {
            track: data.track.as_ref().map_or(0, |t| t.generation),
            fallback: if data.track.is_some() && lyrics.is_none() && !pending && !retry {
                status
            } else {
                panel_text(
                    context.current,
                    data.track.is_some(),
                    pending,
                    retry,
                    lyrics.is_some(),
                )
            },
            context,
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
struct Text {
    track: u64,
    index: Option<usize>,
    previous: String,
    current: String,
    next: String,
    active: bool,
}
impl From<Content<'_>> for Text {
    fn from(value: Content<'_>) -> Self {
        Self {
            track: value.track,
            index: value.context.index,
            previous: value.context.previous.unwrap_or_default().into(),
            current: value.context.current.unwrap_or(value.fallback).into(),
            next: value.context.next.unwrap_or_default().into(),
            active: value.context.current.is_some(),
        }
    }
}
#[derive(Default)]
struct State {
    text: Text,
    motion: Motion,
    from: Option<Surface>,
    to: Option<Surface>,
    glow: Option<Surface>,
    dpi: u32,
}

pub struct View {
    hwnd: HWND,
    state: Rc<RefCell<State>>,
}
const SUBCLASS: usize = 0xdb61;
impl View {
    pub fn attach(hwnd: HWND) -> Result<Self> {
        let state = Rc::new(RefCell::new(State::default()));
        let data = Box::into_raw(Box::new(state.clone()));
        if let Err(error) =
            unsafe { SetWindowSubclass(hwnd, Some(procedure), SUBCLASS, data as usize).ok() }
        {
            drop(unsafe { Box::from_raw(data) });
            return Err(error);
        }
        Ok(Self { hwnd, state })
    }
    pub fn update(&self, content: Content<'_>, animate: bool) {
        let now = Instant::now();
        let next = Text::from(content);
        let mut state = self.state.borrow_mut();
        if state.text == next {
            if !animate && state.motion.active(now) {
                state.motion.stop();
                state.from = None;
                unsafe {
                    let _ = InvalidateRect(Some(self.hwnd), None, false);
                }
            }
            return;
        }
        // Capture the presentation before retargeting, including an interrupted fade.
        let presentation = if animate {
            state.composition(now).ok().flatten()
        } else {
            None
        };
        state.motion.retarget(
            Key {
                track: next.track,
                line: next.index,
                current: next.active,
            },
            animate && presentation.is_some(),
            now,
        );
        state.from = if state.motion.active(now) {
            presentation
        } else {
            None
        };
        let accessible = [&next.previous, &next.current, &next.next]
            .into_iter()
            .filter(|s| !s.is_empty())
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\r\n");
        state.text = next;
        state.to = None;
        drop(state);
        let wide: Vec<_> = accessible.encode_utf16().chain(Some(0)).collect();
        crate::controls::set_caption(self.hwnd, windows::core::PCWSTR(wide.as_ptr()));
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }
    pub fn active(&self) -> bool {
        self.state.borrow().motion.active(Instant::now())
    }
    pub fn advance(&self, now: Instant) -> bool {
        let mut state = self.state.borrow_mut();
        if state.from.is_none() {
            return false;
        }
        let active = state.motion.active(now) && unsafe { IsWindowVisible(self.hwnd).as_bool() };
        if !active {
            state.motion.stop();
            state.from = None;
        }
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
        active
    }
    pub fn stop(&self) {
        let mut state = self.state.borrow_mut();
        state.motion.stop();
        state.from = None;
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }
}

fn clear(width: i32, height: i32) -> Result<Surface> {
    let mut surface = Surface::new(width.max(1), height.max(1))?;
    surface.pixels_mut().fill(0);
    Ok(surface)
}
fn blend(dc: HDC, source: &Surface, y: i32, opacity: f32) {
    unsafe {
        let _ = GdiAlphaBlend(
            dc,
            0,
            y,
            source.width,
            source.height,
            source.dc,
            0,
            0,
            source.width,
            source.height,
            BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: (opacity.clamp(0.0, 1.0) * 255.0).round() as u8,
                AlphaFormat: AC_SRC_ALPHA as u8,
            },
        );
    }
}
impl State {
    fn composition(&self, now: Instant) -> Result<Option<Surface>> {
        let Some(to) = self.to.as_ref() else {
            return Ok(None);
        };
        let image = clear(to.width, to.height)?;
        self.layers(image.dc, now);
        Ok(Some(image))
    }
    fn layers(&self, dc: HDC, now: Instant) {
        let Some(to) = &self.to else { return };
        let progress = self.motion.progress(now);
        if let Some(from) = &self.from {
            let distance = crate::controls::scale(8, self.dpi) as f32;
            blend(
                dc,
                from,
                (-distance * progress).round() as i32,
                1.0 - progress,
            );
            let y = (distance * (1.0 - progress)).round() as i32;
            if let Some(glow) = &self.glow {
                let pulse = 4.0 * progress * (1.0 - progress);
                blend(dc, glow, y, progress * (0.35 + 0.65 * pulse));
            }
            blend(dc, to, y, progress);
        } else {
            if let Some(glow) = &self.glow {
                blend(dc, glow, 0, 0.35);
            }
            blend(dc, to, 0, 1.0);
        }
    }
    fn prepare(&mut self, width: i32, height: i32, dpi: u32) -> Result<()> {
        if self
            .to
            .as_ref()
            .is_some_and(|s| s.width == width && s.height == height)
            && self.dpi == dpi
        {
            return Ok(());
        }
        if self.dpi != dpi
            || self
                .from
                .as_ref()
                .is_some_and(|s| s.width != width || s.height != height)
        {
            self.motion.stop();
            self.from = None;
        }
        self.dpi = dpi;
        let image = clear(width, height)?;
        let px = |v| crate::controls::scale(v, dpi);
        let area = |top, bottom| RECT {
            left: px(4),
            top: px(top),
            right: width - px(4),
            bottom: px(bottom).min(height),
        };
        let (fitting, current_height) =
            crate::draw::active_lyric_size(area(43, 137), &self.text.current, px(25));
        let top = (px(90) - current_height / 2).max(px(43));
        let current_area = RECT {
            top,
            bottom: top + current_height,
            ..area(43, 137)
        };
        let previous_area = RECT {
            top: top - px(28),
            bottom: top - px(6),
            ..area(16, 38)
        };
        let next_area = RECT {
            top: top + current_height + px(6),
            bottom: top + current_height + px(28),
            ..area(148, 170)
        };
        self.glow = None;
        if self.text.active {
            let glyphs = clear(width, height)?;
            if !paint_active_lyric_text(glyphs.dc, current_area, &self.text.current, fitting, INK) {
                return Err(windows::core::Error::from_thread());
            }
            self.glow = Some(soft_glow(&glyphs, px(4).max(1))?);
            blend(image.dc, &glyphs, 0, 1.0);
        } else {
            paint_lyric_text(
                image.dc,
                area(43, 137),
                &self.text.current,
                px(16),
                crate::draw::MUTED,
            );
        }
        paint_text(
            image.dc,
            previous_area,
            &self.text.previous,
            px(13),
            crate::draw::MUTED,
            false,
        );
        paint_text(
            image.dc,
            next_area,
            &self.text.next,
            px(13),
            crate::draw::MUTED,
            false,
        );
        self.to = Some(image);
        Ok(())
    }
}

fn soft_glow(source: &Surface, radius: i32) -> Result<Surface> {
    // copy_of is for opaque window frames; preserve glyph alpha for this mask.
    let mut mask = clear(source.width, source.height)?;
    unsafe {
        BitBlt(
            mask.dc,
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
    let (width, height) = (source.width as usize, source.height as usize);
    let alpha: Vec<u32> = mask
        .pixels_mut()
        .chunks_exact(4)
        .map(|p| u32::from(p[3]))
        .collect();
    let r = radius as usize;
    let mut horizontal = vec![0u32; alpha.len()];
    for y in 0..height {
        let mut sum = 0u32;
        for x in 0..width {
            if x == 0 {
                sum = alpha[y * width..y * width + (r + 1).min(width)]
                    .iter()
                    .sum();
            } else {
                if x + r < width {
                    sum += alpha[y * width + x + r];
                }
                if x > r {
                    sum -= alpha[y * width + x - r - 1];
                }
            }
            horizontal[y * width + x] = sum / (2 * r + 1) as u32;
        }
    }
    let pixels = mask.pixels_mut();
    for x in 0..width {
        let mut sum = 0u32;
        for y in 0..height {
            if y == 0 {
                sum = (0..(r + 1).min(height))
                    .map(|dy| horizontal[dy * width + x])
                    .sum();
            } else {
                if y + r < height {
                    sum += horizontal[(y + r) * width + x];
                }
                if y > r {
                    sum -= horizontal[(y - r - 1) * width + x];
                }
            }
            let a = (sum / (2 * r + 1) as u32) * 22 / 100;
            let i = (y * width + x) * 4;
            pixels[i] = (a * 235 / 255) as u8;
            pixels[i + 1] = (a * 241 / 255) as u8;
            pixels[i + 2] = (a * 244 / 255) as u8;
            pixels[i + 3] = a as u8;
        }
    }
    Ok(mask)
}

unsafe extern "system" fn procedure(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    unsafe {
        if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(procedure), id);
            drop(Box::from_raw(data as *mut Rc<RefCell<State>>));
            return DefSubclassProc(hwnd, msg, w, l);
        }
        if msg == WM_ERASEBKGND {
            return LRESULT(1);
        }
        if matches!(msg, WM_PAINT | WM_PRINTCLIENT) {
            let state = &*(data as *const Rc<RefCell<State>>);
            let mut paint = PAINTSTRUCT::default();
            let dc = if msg == WM_PAINT {
                BeginPaint(hwnd, &mut paint)
            } else {
                HDC(w.0 as *mut _)
            };
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            let draw = |target: HDC| {
                if let Ok(parent) = GetParent(hwnd) {
                    SendMessageW(
                        parent,
                        WM_CTLCOLORSTATIC,
                        Some(WPARAM(target.0 as usize)),
                        Some(LPARAM(hwnd.0 as isize)),
                    );
                }
                crate::controls::embedded_text_background(hwnd, target);
                let mut state = state.borrow_mut();
                if state
                    .prepare(rect.right, rect.bottom, GetDpiForWindow(hwnd).max(96))
                    .is_ok()
                {
                    state.layers(target, Instant::now());
                }
            };
            if !crate::draw::buffered_paint(dc, rect, draw) {
                draw(dc)
            }
            if msg == WM_PAINT {
                let _ = EndPaint(hwnd, &paint);
            }
            return LRESULT(0);
        }
        if msg == WM_SETFOCUS {
            let result = DefSubclassProc(hwnd, msg, w, l);
            let _ = HideCaret(Some(hwnd));
            return result;
        }
        if msg == WM_SETCURSOR {
            let _ = SetCursor(LoadCursorW(None, IDC_ARROW).ok());
            return LRESULT(1);
        }
        if msg == WM_COPY {
            SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
        }
        if matches!(msg, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK) {
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(hwnd));
            SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            let _ = HideCaret(Some(hwnd));
            return LRESULT(0);
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}

// Native DWrite checks run on the UI thread, like the other render diagnostics.
fn image(state: &State, now: Instant) -> Vec<u8> {
    state
        .composition(now)
        .unwrap()
        .unwrap()
        .pixels_mut()
        .to_vec()
}

pub fn check() -> Result<()> {
    for dpi in [96, 120, 144, 192] {
        let px = |value| crate::controls::scale(value, dpi);
        let now = Instant::now();
        let mut state = State {
            text: Text {
                track: 1,
                index: Some(0),
                previous: "Anterior sintética".into(),
                current: "Aunque la noche se vuelva más larga, siempre encuentro el camino para volver a casa".into(),
                next: "Siguiente sintética".into(),
                active: true,
            },
            ..Default::default()
        };
        state.motion.retarget(
            Key {
                track: 1,
                line: Some(0),
                current: true,
            },
            false,
            now,
        );
        state.prepare(px(318), px(180), dpi).unwrap();
        let old = image(&state, now);
        for (top, bottom) in [(16, 38), (43, 137), (148, 170)] {
            assert!(
                (px(top)..px(bottom))
                    .any(|y| (0..px(318)).any(|x| old[((y * px(318) + x) * 4 + 3) as usize] > 0)),
                "A lyric row must contain rendered text at {dpi} DPI"
            );
        }
        let mut in_line = false;
        let mut lines = 0;
        for y in px(43)..px(137) {
            let ink = (0..px(318)).any(|x| old[((y * px(318) + x) * 4 + 3) as usize] > 80);
            if ink && !in_line {
                lines += 1;
            }
            in_line = ink;
        }
        assert!(
            lines >= 3,
            "A long current lyric must wrap across three rows at {dpi} DPI"
        );
        for y in [px(43), px(137) - 1] {
            assert!(
                (0..px(318)).all(|x| old[((y * px(318) + x) * 4 + 3) as usize] < 80),
                "Current lyric glyphs must leave room above and below at {dpi} DPI"
            );
        }
        state.prepare(px(318), px(180), dpi).unwrap();
        assert!(
            image(&state, now) == old,
            "An idle repaint must remain stable"
        );
        state.from = state.composition(now).unwrap();
        state.text.previous = state.text.current.clone();
        state.text.current = state.text.next.clone();
        state.text.next = "Otra línea sintética".into();
        state.motion.retarget(
            Key {
                track: 1,
                line: Some(1),
                current: true,
            },
            true,
            now,
        );
        state.to = None;
        state.prepare(px(318), px(180), dpi).unwrap();
        assert!(
            image(&state, now) == old,
            "The first fade frame must match the previous image at {dpi} DPI"
        );
        let mid = image(&state, now + Duration::from_millis(110));
        let end = image(&state, now + Duration::from_millis(220));
        assert!(
            mid != old,
            "The middle frame must differ from the old image"
        );
        assert!(
            mid != end,
            "The middle frame must differ from the final image"
        );
        state.motion.stop();
        state.from = None;
        assert!(
            image(&state, now + Duration::from_millis(220)) == end,
            "The final fade frame must match the resting image"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lyric_glow_follows_glyph_alpha_instead_of_filling_a_rectangle() {
        let mut glyphs = clear(32, 32).unwrap();
        let transparent = soft_glow(&glyphs, 2).unwrap();
        let mut copy = transparent;
        assert!(copy.pixels_mut().iter().all(|v| *v == 0));
        let i = (16 * 32 + 16) * 4;
        glyphs.pixels_mut()[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
        let mut glow = soft_glow(&glyphs, 2).unwrap();
        assert_eq!(&glow.pixels_mut()[..4], &[0, 0, 0, 0]);
        assert!(glow.pixels_mut()[i + 3] > 0);
        assert!(glow.pixels_mut()[i + 3] < 64);
    }
}
