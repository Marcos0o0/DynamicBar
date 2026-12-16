use std::cell::Cell;

use windows::{
    Win32::{
        Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::*,
        UI::{
            Controls::*,
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::{
                EnableWindow, GetCapture, GetFocus, IsWindowEnabled, ReleaseCapture, SetFocus,
                TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
            },
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, Result, w},
};

use crate::{
    draw::{ACCENT, BACK, FIELD, INK, MUTED},
    media::Snapshot,
};

pub const COLLAPSE: u32 = 101;
pub const PREVIOUS: u32 = 102;
pub const PLAY: u32 = 103;
pub const NEXT: u32 = 104;
pub const SOURCE_SELECT: u32 = 109;
pub const QUICK_CONTROLS: u32 = 131;
pub const ACTIVITY: u32 = 132;
pub const OPEN_TIME: u32 = 141;
pub const OPEN_COPIES: u32 = 142;
pub const OPEN_NOTICES: u32 = 143;
pub const OPEN_SYSTEM: u32 = 144;
pub const OPEN_MIXER: u32 = 145;
pub const HOME_VOLUME: u32 = 147;
pub const HOME_MUTE: u32 = 148;
pub const HOME_MIC: u32 = 149;
pub const HOME_MIXER: u32 = 150;
pub const HOME_OUTPUT: u32 = 151;
pub const MUSIC_MUTE: u32 = 152;
pub const HOME_WEATHER: u32 = 153;
pub const VOLUME_MIXER: u32 = 105;
pub const VOLUME_BEGIN: u32 = WM_APP + 3;
pub const VOLUME_END: u32 = WM_APP + 4;
pub const SEEK_BEGIN: u32 = WM_APP + 5;
pub const SEEK_END: u32 = WM_APP + 6;
pub const SEEK_CANCEL: u32 = WM_APP + 7;
pub const FIELD_FOCUS: u32 = WM_APP + 9;
const SEEK_CONTROL: u32 = 120;
const VOLUME_CONTROL: u32 = 106;
const TRACKBAR_POSITION: u32 = WM_USER;
const BUTTON_FILL: u32 = 0x24252c;

thread_local! {
    static CAPTURE_ONLY: Cell<bool> = const { Cell::new(false) };
    static REDUCED_MOTION:Cell<bool>=const{Cell::new(false)};
    static BRUSHES: Cell<(HBRUSH, HBRUSH, HBRUSH)> = const {
        Cell::new((HBRUSH(std::ptr::null_mut()), HBRUSH(std::ptr::null_mut()), HBRUSH(std::ptr::null_mut())))
    };
}
pub fn set_reduce_motion(value: bool) {
    REDUCED_MOTION.set(value);
}

type NoticeTipKey = (i32, i32, u32, bool, usize);
#[derive(Default)]
pub struct Controls {
    notice_tip: std::cell::Cell<Option<NoticeTipKey>>,
    notice_tip_text: std::cell::RefCell<Vec<u16>>,
    buttons: [HWND; 4],
    volume_label: HWND,
    music_mute: HWND,
    home_weather: HWND,
    weather_name: std::cell::RefCell<String>,
    pub volume: HWND,
    pub home_volume: HWND,
    home_buttons: [HWND; 4],
    pub seek: HWND,
    pub scratch: HWND,
    lyric_view: Option<crate::lyric_view::View>,
    pub source: HWND,
    pub quick: HWND,
    pub activity: HWND,
    time: HWND,
    copies: HWND,
    notices: HWND,
    system: HWND,
    mixer: HWND,
    mixer_fit: Cell<bool>,
    activity_caption: String,
    font: HFONT,
    fonts_at_dpi: u32,
    playing: bool,
    lyric_font: HFONT,
    tips: HWND,
    source_tip: Vec<u16>,
}

impl Controls {
    pub fn notification_tip(
        &self,
        width: i32,
        height: i32,
        dpi: u32,
        side: bool,
        count: usize,
        visible: bool,
    ) {
        let key = visible.then_some((width, height, dpi, side, count));
        if self.notice_tip.get() == key || self.tips.is_invalid() {
            return;
        }
        unsafe {
            let Ok(parent) = GetParent(self.scratch) else {
                return;
            };
            let mut tool = TTTOOLINFOW {
                cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
                hwnd: parent,
                uId: 42,
                ..Default::default()
            };
            SendMessageW(
                self.tips,
                TTM_DELTOOLW,
                None,
                Some(LPARAM(&tool as *const TTTOOLINFOW as isize)),
            );
            if visible {
                tool.uFlags = TTF_SUBCLASS;
                let area = dynamicbar_native_preview::notifications::badge_hit_bounds(
                    width, height, dpi, side,
                );
                tool.rect = RECT {
                    left: area.x,
                    top: area.y,
                    right: area.x + area.width,
                    bottom: area.y + area.height,
                };
                let caption = match count {
                    0 => "Notificaciones. Haz clic para abrirlas.".to_owned(),
                    1 => "1 notificación sin leer. Haz clic para abrirla.".to_owned(),
                    value => format!("{value} notificaciones sin leer. Haz clic para abrirlas."),
                };
                let mut text = self.notice_tip_text.borrow_mut();
                *text = caption.encode_utf16().chain(Some(0)).collect();
                tool.lpszText = windows::core::PWSTR(text.as_mut_ptr());
                SendMessageW(
                    self.tips,
                    TTM_ADDTOOLW,
                    None,
                    Some(LPARAM(&tool as *const TTTOOLINFOW as isize)),
                );
            }
        }
        self.notice_tip.set(key);
    }
    pub fn new(parent: HWND, instance: HINSTANCE) -> Result<Self> {
        unsafe {
            let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_BAR_CLASSES | ICC_STANDARD_CLASSES,
            });
            let control = |class, caption, style, id| {
                CreateWindowExW(
                    WINDOW_EX_STYLE::default(),
                    class,
                    caption,
                    WS_CHILD | style,
                    0,
                    0,
                    20,
                    20,
                    Some(parent),
                    Some(HMENU(id as usize as *mut _)),
                    Some(instance),
                    None,
                )
            };
            let button = |caption, id| -> Result<HWND> {
                let handle = control(
                    w!("BUTTON"),
                    caption,
                    WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32),
                    id,
                )?;
                style_button(handle)?;
                Ok(handle)
            };
            let mut controls = Self::default();
            controls.buttons[0] = button(w!("Replegar"), COLLAPSE)?;
            controls.buttons[1] = button(w!("Anterior"), PREVIOUS)?;
            controls.buttons[2] = button(w!("Reproducir"), PLAY)?;
            controls.buttons[3] = button(w!("Siguiente"), NEXT)?;
            controls.source = button(w!("Elegir reproductor"), SOURCE_SELECT)?;
            controls.quick = button(w!("Ajustes"), QUICK_CONTROLS)?;
            controls.time = button(w!("Tiempo"), OPEN_TIME)?;
            controls.copies = button(w!("Copias"), OPEN_COPIES)?;
            controls.notices = button(w!("Notificaciones"), OPEN_NOTICES)?;
            controls.system = button(w!("Inicio"), OPEN_SYSTEM)?;
            controls.mixer = button(w!("Mezclador de volumen…"), OPEN_MIXER)?;
            controls.activity = button(w!("En curso"), ACTIVITY)?;
            controls.volume_label = button(w!("Mezclador"), VOLUME_MIXER)?;
            controls.music_mute = button(w!("Silenciar música"), MUSIC_MUTE)?;
            controls.home_weather = button(w!("Configurar clima"), HOME_WEATHER)?;
            controls.volume = control(
                TRACKBAR_CLASSW,
                w!("Volumen de la música"),
                WS_TABSTOP | WINDOW_STYLE(TBS_NOTICKS),
                VOLUME_CONTROL,
            )?;
            SetWindowSubclass(controls.volume, Some(volume_subclass), 1, 0).ok()?;
            controls.home_volume = control(
                TRACKBAR_CLASSW,
                w!("Volumen general"),
                WS_TABSTOP | WINDOW_STYLE(TBS_NOTICKS),
                HOME_VOLUME,
            )?;
            SetWindowSubclass(controls.home_volume, Some(volume_subclass), 1, 0).ok()?;
            SendMessageW(
                controls.home_volume,
                TBM_SETRANGE,
                Some(WPARAM(1)),
                Some(LPARAM(100 << 16)),
            );
            SendMessageW(controls.home_volume, TBM_SETPAGESIZE, None, Some(LPARAM(5)));
            controls.home_buttons = [
                button(w!("Silenciar"), HOME_MUTE)?,
                button(w!("Silenciar mic."), HOME_MIC)?,
                button(w!("Mezclador"), HOME_MIXER)?,
                button(w!("Salida de audio"), HOME_OUTPUT)?,
            ];
            controls.seek = control(
                TRACKBAR_CLASSW,
                w!("Posición de la canción"),
                WS_TABSTOP | WINDOW_STYLE(TBS_NOTICKS),
                SEEK_CONTROL,
            )?;
            SetWindowSubclass(controls.seek, Some(seek_subclass), 1, 0).ok()?;
            SendMessageW(
                controls.seek,
                TBM_SETRANGE,
                Some(WPARAM(1)),
                Some(LPARAM(1000 << 16)),
            );
            SendMessageW(controls.seek, TBM_SETPAGESIZE, None, Some(LPARAM(50)));
            controls.scratch = control(
                w!("EDIT"),
                PCWSTR::null(),
                WS_TABSTOP | WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY) as u32),
                108,
            )?;
            text_shortcuts(controls.scratch)?;
            buffer_native(controls.scratch)?;
            controls.lyric_view = Some(crate::lyric_view::View::attach(controls.scratch)?);
            let _ = SendMessageW(
                controls.volume,
                TBM_SETRANGE,
                Some(WPARAM(1)),
                Some(LPARAM(100 << 16)),
            );
            let _ = SendMessageW(controls.volume, TBM_SETPAGESIZE, None, Some(LPARAM(5)));
            let _ = SendMessageW(controls.scratch, EM_SETLIMITTEXT, Some(WPARAM(8192)), None);
            let _ = SendMessageW(
                controls.scratch,
                EM_SETCUEBANNER,
                Some(WPARAM(0)),
                Some(LPARAM(w!("Sin línea actual").0 as isize)),
            );
            BRUSHES.set((
                CreateSolidBrush(rgb(BACK)),
                CreateSolidBrush(rgb(FIELD)),
                CreateSolidBrush(rgb(crate::draw::INPUT_FILL)),
            ));
            controls.tips = add_tooltips(
                parent,
                &[
                    (controls.buttons[0], w!("Replegar la barra")),
                    (controls.source, w!("Elegir el reproductor de música")),
                    (
                        controls.quick,
                        w!(
                            "Herramientas: saltos de 10 s (Ctrl+←/→ en Música), Copias, temporizador y ajustes"
                        ),
                    ),
                    (
                        controls.volume,
                        w!(
                            "Volumen del reproductor activo. En navegadores afecta a la aplicación. Si no se identifica, usa Mezclador."
                        ),
                    ),
                    (
                        controls.home_buttons[2],
                        w!("Volumen por aplicación, dentro de Nunvi"),
                    ),
                    (
                        controls.home_buttons[3],
                        w!("Elegir salida de audio en Windows"),
                    ),
                    (
                        controls.music_mute,
                        w!("Silenciar o activar solo el reproductor"),
                    ),
                    (
                        controls.home_weather,
                        w!("Revisar o cambiar la zona del clima"),
                    ),
                    (controls.buttons[1], w!("Canción anterior")),
                    (controls.buttons[2], w!("Reproducir o pausar")),
                    (controls.buttons[3], w!("Canción siguiente")),
                    (
                        controls.volume_label,
                        w!("Abrir el mezclador de aplicaciones"),
                    ),
                    (
                        controls.activity,
                        w!("Abrir la notificación reciente o la actividad en curso"),
                    ),
                ],
            );
            for (id, name) in [
                (SEEK_CONTROL as i32, "Posición de la canción"),
                (VOLUME_CONTROL as i32, "Volumen de la música"),
                (HOME_VOLUME as i32, "Volumen general del PC"),
                (108, "Letra sincronizada: anterior, actual y siguiente"),
            ] {
                let _ = crate::dialog_theme::accessible_name(parent, id, name);
            }
            Ok(controls)
        }
    }

    pub fn layout(&mut self, width: i32, height: i32, dpi: u32) {
        let px = |dip| scale(dip, dpi);
        if dpi != self.fonts_at_dpi {
            self.fonts_at_dpi = dpi;
            let font = unsafe {
                CreateFontW(
                    -px(14),
                    0,
                    0,
                    0,
                    FW_NORMAL.0 as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    ANTIALIASED_QUALITY,
                    0,
                    w!("Segoe UI"),
                )
            };
            if !font.is_invalid() {
                for handle in self.handles() {
                    unsafe {
                        SendMessageW(
                            handle,
                            WM_SETFONT,
                            Some(WPARAM(font.0 as usize)),
                            Some(LPARAM(1)),
                        )
                    };
                }
                if !self.font.is_invalid() {
                    let _ = unsafe { DeleteObject(self.font.into()) };
                }
                self.font = font;
                let lyric_font = unsafe {
                    CreateFontW(
                        -px(19),
                        0,
                        0,
                        0,
                        FW_NORMAL.0 as i32,
                        0,
                        0,
                        0,
                        DEFAULT_CHARSET,
                        OUT_DEFAULT_PRECIS,
                        CLIP_DEFAULT_PRECIS,
                        ANTIALIASED_QUALITY,
                        0,
                        w!("Segoe UI"),
                    )
                };
                if !lyric_font.is_invalid() {
                    unsafe {
                        SendMessageW(
                            self.scratch,
                            WM_SETFONT,
                            Some(WPARAM(lyric_font.0 as usize)),
                            Some(LPARAM(1)),
                        );
                    }
                    if !self.lyric_font.is_invalid() {
                        let _ = unsafe { DeleteObject(self.lyric_font.into()) };
                    }
                    self.lyric_font = lyric_font;
                }
            }
        }
        let place = |hwnd, x, y, w: i32, h| unsafe {
            let _ = SetWindowPos(
                hwnd,
                None,
                x,
                px(y),
                w.max(1),
                px(h),
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
        };
        place(self.home_volume, px(40), 241, width - px(80), 30);
        let button_width = (width - px(80) - px(24)) / 4;
        for (i, button) in self.home_buttons.iter().enumerate() {
            place(
                *button,
                px(40) + i as i32 * (button_width + px(8)),
                282,
                button_width,
                50,
            );
        }
        place(self.buttons[0], width - px(60), 14, px(24), 28);
        place(self.source, width - px(92), 14, px(24), 28);
        place(self.quick, width - px(128), 14, px(28), 28);
        place(self.mixer, width - px(240), 297, px(200), 34);
        for (handle, view) in [
            (self.time, crate::panel::View::Time),
            (self.copies, crate::panel::View::Copies),
            (self.notices, crate::panel::View::Notices),
            (self.system, crate::panel::View::System),
        ] {
            let (x, y, w, h) = view.navigation_bounds();
            place(handle, px(x), y, px(w), h);
        }
        place(self.activity, px(40), 299, width / 2 - px(124), 40);
        place(self.buttons[1], width / 2 - px(76), 305, px(32), 32);
        place(self.buttons[2], width / 2 - px(20), 301, px(40), 40);
        place(self.buttons[3], width / 2 + px(44), 305, px(32), 32);
        place(self.seek, px(75), 274, width - px(150), 20);
        place(self.music_mute, width - px(214), 306, px(30), 30);
        place(self.volume_label, width - px(180), 306, px(30), 30);
        place(
            self.home_weather,
            width / 2 + px(14),
            109,
            width / 2 - px(54),
            24,
        );
        place(self.volume, width - px(140), 306, px(78), 30);
        place(self.scratch, px(226), 72, width - px(266), 180);
        if width < px(560) || height < px(348) {
            for handle in self.handles().into_iter().skip(1) {
                visibility(handle, false);
            }
        }
    }

    pub fn sync(
        &mut self,
        snapshot: &Snapshot,
        full: bool,
        fit: bool,
        shelf: bool,
        lyric: Option<crate::lyric_view::Content<'_>>,
        seeking: bool,
    ) {
        let expanded = full;
        let full = full && !shelf;
        self.playing = snapshot.track.as_ref().is_some_and(|track| track.playing);
        let [collapse, previous, play, next] = self.buttons;
        unsafe {
            if self.playing {
                let _ = SetPropW(
                    play,
                    w!("DynamicBar.Playing"),
                    Some(windows::Win32::Foundation::HANDLE(std::ptr::dangling_mut())),
                );
            } else {
                let _ = RemovePropW(play, w!("DynamicBar.Playing"));
            }
        }
        let snapshot_track = snapshot.track.as_ref();
        self.sync_source_tip(snapshot_track);
        let old_focus = unsafe { GetFocus() };
        visibility(collapse, expanded);
        visibility(self.source, full && fit);
        visibility(self.quick, expanded && fit);
        visibility(self.time, expanded && fit);
        visibility(self.copies, expanded && fit);
        visibility(self.notices, expanded && fit);
        visibility(self.system, expanded && fit);
        self.mixer_fit.set(expanded && fit);
        if !expanded || !fit {
            visibility(self.mixer, false);
        }
        if !expanded || !fit {
            visibility(self.activity, false);
        }
        set_caption(self.volume_label, w!("Mezclador"));
        visibility(
            previous,
            full && fit && snapshot_track.is_some_and(|track| track.can_previous),
        );
        visibility(play, full && fit);
        visibility(
            next,
            full && fit && snapshot_track.is_some_and(|track| track.can_next),
        );
        for handle in [self.music_mute, self.volume_label, self.volume] {
            visibility(handle, full && fit);
        }
        visibility(
            self.seek,
            full && fit && snapshot_track.and_then(|t| t.seek_target()).is_some(),
        );
        visibility(self.scratch, full && fit);
        if let Some(view) = &self.lyric_view {
            let fallback = dynamicbar_native_preview::lyrics::panel_text(
                None,
                snapshot_track.is_some(),
                false,
                false,
                false,
            );
            if full && fit {
                view.update(
                    lyric.unwrap_or_else(|| crate::lyric_view::Content::single(fallback)),
                    full && fit && !seeking && !REDUCED_MOTION.get() && !CAPTURE_ONLY.get(),
                );
            } else {
                view.stop();
            }
        }
        if full && fit {
            unsafe {
                let _ = EnableWindow(play, snapshot_track.is_some_and(|track| track.can_toggle));
                set_caption(
                    play,
                    if self.playing {
                        w!("Pausar")
                    } else {
                        w!("Reproducir")
                    },
                );
                if !seeking
                    && GetCapture() != self.seek
                    && let Some(track) = snapshot_track
                    && let Some(target) = track.seek_target()
                    && let Some(clock) = &track.timeline
                {
                    let relative = clock.position(std::time::Instant::now()).0;
                    let absolute = (i128::from(target.start) + i128::from(relative)) as i64;
                    let step = target.step(absolute);
                    if self.seek_value() != step {
                        SendMessageW(
                            self.seek,
                            TBM_SETPOS,
                            Some(WPARAM(1)),
                            Some(LPARAM(step as isize)),
                        );
                    }
                }
                let _ = EnableWindow(self.volume, snapshot.volume.is_some());
                let _ = EnableWindow(self.music_mute, snapshot.muted.is_some());
                set_caption(
                    self.music_mute,
                    if snapshot.muted == Some(true) {
                        w!("Activar sonido de música")
                    } else {
                        w!("Silenciar música")
                    },
                );
                let muted = snapshot.muted == Some(true);
                if muted != !GetPropW(self.music_mute, w!("Nunvi.MusicMuted")).is_invalid() {
                    if muted {
                        let _ = SetPropW(
                            self.music_mute,
                            w!("Nunvi.MusicMuted"),
                            Some(windows::Win32::Foundation::HANDLE(std::ptr::dangling_mut())),
                        );
                    } else {
                        let _ = RemovePropW(self.music_mute, w!("Nunvi.MusicMuted"));
                    }
                    let _ = InvalidateRect(Some(self.music_mute), None, false);
                }
                if let Some(value) = snapshot.volume
                    && GetCapture() != self.volume
                    && self.volume_value() != value
                {
                    let _ = SendMessageW(
                        self.volume,
                        TBM_SETPOS,
                        Some(WPARAM(1)),
                        Some(LPARAM(value.into())),
                    );
                }
                if self.handles().contains(&old_focus)
                    && GetParent(self.volume)
                        .ok()
                        .is_some_and(|parent| GetForegroundWindow() == parent)
                    && (!IsWindowVisible(old_focus).as_bool()
                        || !IsWindowEnabled(old_focus).as_bool())
                {
                    self.focus_first();
                }
            }
        }
    }

    fn sync_source_tip(&mut self, track: Option<&crate::media::Track>) {
        let caption = track.map_or_else(
            || "Elegir el reproductor de música".to_owned(),
            |track| {
                format!(
                    "{}\n{}\n\nElegir el reproductor de música",
                    track.title, track.artist
                )
            },
        );
        let caption: Vec<_> = caption.encode_utf16().chain(Some(0)).collect();
        if caption == self.source_tip {
            return;
        }
        unsafe {
            if !self.tips.is_invalid() {
                SendMessageW(self.tips, TTM_POP, None, None);
            }
            self.source_tip = caption;
            let name = track.map_or_else(
                || "Elegir reproductor".to_owned(),
                |track| format!("Elegir reproductor · {} · {}", track.title, track.artist),
            );
            let name: Vec<_> = name.encode_utf16().chain(Some(0)).collect();
            let _ = SetWindowTextW(self.source, PCWSTR(name.as_ptr()));
            if !self.tips.is_invalid()
                && let Ok(parent) = GetParent(self.source)
            {
                let tool = TTTOOLINFOW {
                    cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
                    uFlags: TTF_IDISHWND | TTF_SUBCLASS,
                    hwnd: parent,
                    uId: self.source.0 as usize,
                    lpszText: windows::core::PWSTR(self.source_tip.as_mut_ptr()),
                    ..Default::default()
                };
                SendMessageW(
                    self.tips,
                    TTM_UPDATETIPTEXTW,
                    None,
                    Some(LPARAM(&tool as *const TTTOOLINFOW as isize)),
                );
            }
        }
    }

    pub fn seek_value(&self) -> u16 {
        unsafe {
            SendMessageW(self.seek, TRACKBAR_POSITION, None, None)
                .0
                .clamp(0, 1000) as u16
        }
    }

    pub fn sync_weather(&self, city: Option<&str>) {
        let caption = city.map_or_else(
            || "Configurar clima".to_owned(),
            |city| {
                format!(
                    "{} · Cambiar zona",
                    dynamicbar_native_preview::weather::short_city(city)
                )
            },
        );
        let text: Vec<_> = caption.encode_utf16().chain(Some(0)).collect();
        set_caption(self.home_weather, PCWSTR(text.as_ptr()));
        let full = city.map_or_else(
            || "Configurar clima".to_owned(),
            |city| format!("Clima para {city}. Cambiar zona"),
        );
        if *self.weather_name.borrow() != full {
            if let Ok(parent) = unsafe { GetParent(self.home_weather) } {
                let _ = crate::dialog_theme::accessible_name(parent, HOME_WEATHER as i32, &full);
            }
            *self.weather_name.borrow_mut() = full;
        }
    }
    pub fn home_volume_value(&self) -> u8 {
        unsafe {
            SendMessageW(self.home_volume, TRACKBAR_POSITION, None, None)
                .0
                .clamp(0, 100) as u8
        }
    }
    pub fn sync_home(&self, data: &Snapshot, show: bool) {
        unsafe {
            for button in self.home_buttons {
                visibility(button, show);
            }
            visibility(self.home_volume, show);
            visibility(self.home_weather, show);
            let _ = EnableWindow(self.home_volume, show && data.volume.is_some());
            let _ = EnableWindow(self.home_buttons[0], show && data.muted.is_some());
            let _ = EnableWindow(
                self.home_buttons[1],
                show && data.microphone_muted.is_some(),
            );
            set_caption(
                self.home_buttons[0],
                if data.muted == Some(true) {
                    w!("Activar sonido")
                } else {
                    w!("Silenciar")
                },
            );
            set_caption(
                self.home_buttons[1],
                if data.microphone_muted == Some(true) {
                    w!("Activar mic.")
                } else {
                    w!("Silenciar mic.")
                },
            );
            if GetCapture() != self.home_volume
                && let Some(value) = data.volume
            {
                let current = SendMessageW(self.home_volume, TRACKBAR_POSITION, None, None).0;
                if current != value as isize {
                    SendMessageW(
                        self.home_volume,
                        TBM_SETPOS,
                        Some(WPARAM(1)),
                        Some(LPARAM(value as isize)),
                    );
                }
            }
        }
    }

    pub fn volume_value(&self) -> u8 {
        unsafe {
            SendMessageW(self.volume, TRACKBAR_POSITION, None, None)
                .0
                .clamp(0, 100) as u8
        }
    }

    pub fn cancel_volume_drag(&self) {
        unsafe {
            if [self.volume, self.home_volume].contains(&GetCapture()) {
                let captured = GetCapture();
                let _ = SendMessageW(captured, WM_CANCELMODE, None, None);
                if GetCapture() == captured {
                    let _ = ReleaseCapture();
                }
            }
        }
    }

    pub fn focus_home(&self) {
        if CAPTURE_ONLY.get() {
            return;
        }
        unsafe {
            let entry = [self.home_volume, self.home_weather, self.quick]
                .into_iter()
                .find(|handle| {
                    IsWindowVisible(*handle).as_bool() && IsWindowEnabled(*handle).as_bool()
                });
            if let Some(entry) = entry {
                let _ = SetFocus(Some(entry));
            }
        }
    }
    pub fn focus_first(&self) {
        if CAPTURE_ONLY.get() {
            return;
        }
        unsafe {
            let play = self.buttons[2];
            let preferred = if IsWindowVisible(play).as_bool() && IsWindowEnabled(play).as_bool() {
                play
            } else if IsWindowVisible(self.scratch).as_bool() {
                self.scratch
            } else {
                self.buttons[0]
            };
            let _ = SetFocus(Some(preferred));
        }
    }

    pub fn is_button(&self, hwnd: HWND) -> bool {
        self.buttons.contains(&hwnd)
            || self.home_buttons.contains(&hwnd)
            || self.source == hwnd
            || self.quick == hwnd
            || self.activity == hwnd
            || self.time == hwnd
            || self.copies == hwnd
            || self.notices == hwnd
            || self.system == hwnd
            || self.mixer == hwnd
            || self.volume_label == hwnd
            || self.music_mute == hwnd
            || self.home_weather == hwnd
    }

    pub fn sync_activity(&mut self, caption: Option<&str>, fit: bool) {
        let caption = caption.unwrap_or("");
        if self.activity_caption != caption {
            let wide: Vec<_> = caption.encode_utf16().chain(Some(0)).collect();
            let _ = unsafe { SetWindowTextW(self.activity, PCWSTR(wide.as_ptr())) };
            self.activity_caption = caption.into();
        }
        let show = fit && !caption.is_empty();
        if !show && unsafe { GetFocus() } == self.activity {
            let _ = unsafe { SetFocus(Some(self.quick)) };
        }
        visibility(self.activity, show);
    }

    pub(crate) fn handles(&self) -> [HWND; 23] {
        let [collapse, previous, play, next] = self.buttons;
        [
            collapse,
            previous,
            play,
            next,
            self.volume_label,
            self.volume,
            self.scratch,
            self.source,
            self.seek,
            self.quick,
            self.activity,
            self.time,
            self.copies,
            self.notices,
            self.system,
            self.mixer,
            self.home_volume,
            self.music_mute,
            self.home_weather,
            self.home_buttons[0],
            self.home_buttons[1],
            self.home_buttons[2],
            self.home_buttons[3],
        ]
    }

    pub fn lyrics_animating(&self) -> bool {
        self.lyric_view.as_ref().is_some_and(|view| view.active())
    }
    pub fn advance_lyrics(&self, now: std::time::Instant) -> bool {
        self.lyric_view
            .as_ref()
            .is_some_and(|view| view.advance(now))
    }
    pub fn stop_lyrics(&self) {
        if let Some(view) = &self.lyric_view {
            view.stop();
        }
    }

    pub fn select_view(&self, view: crate::panel::View) {
        visibility(self.mixer, false);
        for (handle, panel, label) in [
            (self.time, crate::panel::View::Time, "Tiempo"),
            (self.copies, crate::panel::View::Copies, "Copias"),
            (self.notices, crate::panel::View::Notices, "Notificaciones"),
            (self.system, crate::panel::View::System, "Inicio"),
        ] {
            select_tab(handle, view == panel, label);
        }
    }

    pub fn set_dock(&self, dock: dynamicbar_native_preview::dock::Dock) {
        let hwnd = self.buttons[0];
        unsafe {
            if GetPropW(hwnd, w!("Nunvi.Dock")).0 as usize == dock.code() as usize {
                return;
            }
            if dock.code() == 0 {
                let _ = RemovePropW(hwnd, w!("Nunvi.Dock"));
            } else {
                let _ = SetPropW(
                    hwnd,
                    w!("Nunvi.Dock"),
                    Some(windows::Win32::Foundation::HANDLE(
                        dock.code() as usize as *mut _
                    )),
                );
            }
            set_caption(
                hwnd,
                match dock {
                    dynamicbar_native_preview::dock::Dock::Top => w!("Replegar hacia arriba"),
                    dynamicbar_native_preview::dock::Dock::Left => {
                        w!("Replegar hacia la izquierda")
                    }
                    dynamicbar_native_preview::dock::Dock::Right => w!("Replegar hacia la derecha"),
                },
            );
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }
}

impl Drop for Controls {
    fn drop(&mut self) {
        unsafe {
            if IsWindow(Some(self.tips)).as_bool() {
                let _ = DestroyWindow(self.tips);
            }
            for handle in self.handles() {
                if IsWindow(Some(handle)).as_bool() {
                    let _ = DestroyWindow(handle);
                }
            }
            if !self.font.is_invalid() {
                let _ = DeleteObject(self.font.into());
            }
            if !self.lyric_font.is_invalid() {
                let _ = DeleteObject(self.lyric_font.into());
            }
            let brushes =
                BRUSHES.replace((HBRUSH::default(), HBRUSH::default(), HBRUSH::default()));
            for brush in [brushes.0, brushes.1, brushes.2] {
                if !brush.is_invalid() {
                    let _ = DeleteObject(brush.into());
                }
            }
        }
    }
}

pub const BACKDROP: PCWSTR = w!("DynamicBar.RenderDC");

pub(crate) fn set_caption(hwnd: HWND, caption: PCWSTR) {
    unsafe {
        let wanted = caption.as_wide();
        if GetWindowTextLengthW(hwnd).max(0) as usize == wanted.len() {
            let mut existing = vec![0u16; wanted.len() + 1];
            let len = GetWindowTextW(hwnd, &mut existing).max(0) as usize;
            if &existing[..len] == wanted {
                return;
            }
        }
        let _ = SetWindowTextW(hwnd, caption);
    }
}

pub fn add_tooltips(parent: HWND, tips: &[(HWND, PCWSTR)]) -> HWND {
    unsafe {
        let Ok(tooltip) = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            TOOLTIPS_CLASSW,
            None,
            WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX),
            0,
            0,
            0,
            0,
            Some(parent),
            None,
            None,
            None,
        ) else {
            return HWND::default();
        };
        if !crate::dialog_theme::high_contrast() {
            // Native tooltip colors are ignored while visual styles remain enabled.
            let _ = SetWindowTheme(tooltip, w!(""), w!(""));
            SendMessageW(
                tooltip,
                TTM_SETTIPBKCOLOR,
                Some(WPARAM(rgb(0x24252b).0 as usize)),
                None,
            );
            SendMessageW(
                tooltip,
                TTM_SETTIPTEXTCOLOR,
                Some(WPARAM(rgb(INK).0 as usize)),
                None,
            );
            let dpi = GetDpiForWindow(parent).max(96);
            let padding = RECT {
                left: scale(8, dpi),
                top: scale(5, dpi),
                right: scale(8, dpi),
                bottom: scale(5, dpi),
            };
            SendMessageW(
                tooltip,
                TTM_SETMARGIN,
                None,
                Some(LPARAM(&padding as *const RECT as isize)),
            );
        }
        SendMessageW(tooltip, TTM_SETMAXTIPWIDTH, None, Some(LPARAM(280)));
        for (target, caption) in tips {
            let tool = TTTOOLINFOW {
                cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
                uFlags: TTF_IDISHWND | TTF_SUBCLASS,
                hwnd: parent,
                uId: target.0 as usize,
                lpszText: windows::core::PWSTR(caption.0.cast_mut()),
                ..Default::default()
            };
            SendMessageW(
                tooltip,
                TTM_ADDTOOLW,
                None,
                Some(LPARAM(&tool as *const TTTOOLINFOW as isize)),
            );
        }
        tooltip
    }
}

pub fn paint_backdrop(hwnd: HWND, dc: HDC, rect: &RECT) {
    unsafe {
        let copied = (|| {
            let mut ancestor = GetParent(hwnd).ok();
            while let Some(parent) = ancestor {
                let source = HDC(GetPropW(parent, BACKDROP).0);
                if !source.is_invalid() {
                    if source == dc {
                        return true;
                    }
                    let mut bounds = RECT::default();
                    if GetWindowRect(hwnd, &mut bounds).is_err() {
                        return false;
                    }
                    let mut point = POINT {
                        x: bounds.left,
                        y: bounds.top,
                    };
                    if !ScreenToClient(parent, &mut point).as_bool() {
                        return false;
                    }
                    return BitBlt(
                        dc,
                        rect.left,
                        rect.top,
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                        Some(source),
                        point.x + rect.left,
                        point.y + rect.top,
                        SRCCOPY,
                    )
                    .is_ok();
                }
                if GetWindowLongPtrW(parent, GWL_STYLE) as u32 & WS_CHILD.0 == 0 {
                    break;
                }
                ancestor = GetParent(parent).ok();
            }
            false
        })();
        if !copied {
            let _ = FillRect(dc, rect, BRUSHES.get().0);
        }
    }
}

pub fn embedded_text_background(hwnd: HWND, dc: HDC) -> LRESULT {
    unsafe {
        let mut rect = RECT::default();
        let _ = GetClientRect(hwnd, &mut rect);
        paint_backdrop(hwnd, dc, &rect);
        SetBkMode(dc, TRANSPARENT);
        LRESULT(GetStockObject(NULL_BRUSH).0 as isize)
    }
}

const NATIVE_BUFFER: usize = 0xdb60;

pub fn buffer_native(hwnd: HWND) -> Result<()> {
    unsafe { SetWindowSubclass(hwnd, Some(native_buffer), NATIVE_BUFFER, 0).ok() }
}

pub fn buffer_embedded(dialog: HWND) -> Result<()> {
    unsafe {
        let mut child = GetWindow(dialog, GW_CHILD).ok();
        while let Some(control) = child {
            let mut name = [0u16; 32];
            let len = GetClassNameW(control, &mut name).max(0) as usize;
            if ["edit", "static", "listbox"].iter().any(|expected| {
                String::from_utf16_lossy(&name[..len]).eq_ignore_ascii_case(expected)
            }) {
                buffer_native(control)?;
            }
            child = GetWindow(control, GW_HWNDNEXT).ok();
        }
    }
    Ok(())
}

unsafe extern "system" fn native_buffer(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _data: usize,
) -> LRESULT {
    unsafe {
        if msg == WM_ERASEBKGND {
            return LRESULT(1);
        }
        if matches!(msg, WM_PAINT | WM_PRINTCLIENT) {
            let mut paint = PAINTSTRUCT::default();
            let dc = if msg == WM_PAINT {
                BeginPaint(hwnd, &mut paint)
            } else {
                HDC(w.0 as *mut _)
            };
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            let render = |target| {
                paint_backdrop(hwnd, target, &rect);
                DefSubclassProc(
                    hwnd,
                    WM_PRINTCLIENT,
                    WPARAM(target.0 as usize),
                    LPARAM((PRF_CLIENT | PRF_ERASEBKGND) as isize),
                );
            };
            if !crate::draw::buffered_paint(dc, rect, render) {
                render(dc);
            }
            if msg == WM_PAINT {
                let _ = EndPaint(hwnd, &paint);
            }
            return LRESULT(0);
        }
        if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(native_buffer), id);
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}

pub fn style_input(hwnd: HWND) -> Result<()> {
    text_shortcuts(hwnd)?;
    unsafe { SetWindowSubclass(hwnd, Some(input_subclass), 4, 0).ok() }
}

pub fn text_shortcuts(hwnd: HWND) -> Result<()> {
    unsafe { SetWindowSubclass(hwnd, Some(text_keys), 5, 0).ok() }
}

unsafe extern "system" fn text_keys(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        // The standard multiline Edit does not implement the Ctrl+A character.
        if message == WM_CHAR && w.0 == 1 {
            SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            return LRESULT(0);
        }
        if message == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(text_keys), id);
        }
        DefSubclassProc(hwnd, message, w, l)
    }
}
unsafe extern "system" fn input_subclass(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        if message == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(input_subclass), id);
        }
        let result = DefSubclassProc(hwnd, message, w, l);
        if (message == WM_PAINT || message == WM_PRINTCLIENT)
            && GetDlgCtrlID(hwnd) == crate::shelf_ui::INPUT as i32
            && GetWindowTextLengthW(hwnd) == 0
        {
            let dc = if message == WM_PRINTCLIENT {
                HDC(w.0 as *mut _)
            } else {
                GetDC(Some(hwnd))
            };
            if !dc.is_invalid() {
                let saved = SaveDC(dc);
                let font = SendMessageW(hwnd, WM_GETFONT, None, None);
                if font.0 != 0 {
                    let _ = SelectObject(dc, HGDIOBJ(font.0 as *mut _));
                }
                let _ = SetBkMode(dc, TRANSPARENT);
                let _ = SetTextColor(dc, rgb(MUTED));
                let mut rect = RECT::default();
                SendMessageW(
                    hwnd,
                    EM_GETRECT,
                    None,
                    Some(LPARAM(&mut rect as *mut RECT as isize)),
                );
                rect.bottom = rect.top + scale(18, GetDpiForWindow(hwnd).max(96));
                let mut text: Vec<_> = "Texto o enlace…".encode_utf16().collect();
                if !crate::draw::paint_text(
                    dc,
                    rect,
                    "Texto o enlace…",
                    scale(14, GetDpiForWindow(hwnd).max(96)),
                    MUTED,
                    false,
                ) {
                    DrawTextW(dc, &mut text, &mut rect, DT_WORDBREAK | DT_NOPREFIX);
                }
                let _ = RestoreDC(dc, saved);
                if message != WM_PRINTCLIENT {
                    let _ = ReleaseDC(Some(hwnd), dc);
                }
            }
        }
        if message == WM_SETFOCUS || message == WM_KILLFOCUS {
            let _ = InvalidateRect(Some(hwnd), None, true);
            if let Ok(parent) = GetParent(hwnd) {
                let _ = PostMessageW(Some(parent), FIELD_FOCUS, WPARAM(0), LPARAM(0));
            }
        }
        result
    }
}

pub fn style_label(hwnd: HWND) -> Result<()> {
    unsafe { SetWindowSubclass(hwnd, Some(label_subclass), 3, 0).ok() }
}
unsafe extern "system" fn label_subclass(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        if message == WM_ERASEBKGND {
            return LRESULT(1);
        }
        if message == WM_SETTEXT {
            let result = DefSubclassProc(hwnd, message, w, l);
            let _ = InvalidateRect(Some(hwnd), None, false);
            return result;
        }
        if message == WM_PAINT || message == WM_PRINTCLIENT {
            let mut paint = PAINTSTRUCT::default();
            let dc = if message == WM_PAINT {
                BeginPaint(hwnd, &mut paint)
            } else {
                HDC(w.0 as *mut _)
            };
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            if !crate::draw::buffered_paint(dc, rect, |staging| paint_label_contents(hwnd, staging))
            {
                paint_label_contents(hwnd, dc);
            }
            if message == WM_PAINT {
                let _ = EndPaint(hwnd, &paint);
            }
            return LRESULT(0);
        }
        if message == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(label_subclass), id);
        }
        DefSubclassProc(hwnd, message, w, l)
    }
}

fn paint_label_contents(hwnd: HWND, dc: HDC) {
    unsafe {
        let saved = SaveDC(dc);
        let mut rect = RECT::default();
        let _ = GetClientRect(hwnd, &mut rect);
        paint_backdrop(hwnd, dc, &rect);
        let font = SendMessageW(hwnd, WM_GETFONT, None, None);
        if font.0 != 0 {
            let _ = SelectObject(dc, HGDIOBJ(font.0 as *mut _));
        }
        let _ = SetBkMode(dc, TRANSPARENT);
        let _ = SetTextColor(dc, rgb(MUTED));
        let mut text = vec![0u16; (GetWindowTextLengthW(hwnd).max(0) as usize).min(2048) + 1];
        let len = GetWindowTextW(hwnd, &mut text).max(0) as usize;
        let multiline = rect.bottom >= scale(32, GetDpiForWindow(hwnd).max(96));
        let flags = if multiline {
            DT_WORDBREAK
        } else {
            DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS
        };
        if multiline
            || !crate::draw::paint_text(
                dc,
                rect,
                &String::from_utf16_lossy(&text[..len]),
                scale(14, GetDpiForWindow(hwnd).max(96)),
                MUTED,
                false,
            )
        {
            DrawTextW(dc, &mut text[..len], &mut rect, flags | DT_NOPREFIX);
        }
        let _ = RestoreDC(dc, saved);
    }
}

pub fn select_tab(hwnd: HWND, selected: bool, caption: &str) {
    unsafe {
        let old = !GetPropW(hwnd, w!("DynamicBar.Selected")).is_invalid();
        if old == selected {
            return;
        }
        if selected {
            let _ = SetPropW(
                hwnd,
                w!("DynamicBar.Selected"),
                Some(windows::Win32::Foundation::HANDLE(std::ptr::dangling_mut())),
            );
        } else {
            let _ = RemovePropW(hwnd, w!("DynamicBar.Selected"));
        }
        let text: Vec<_> = format!("{caption}{}", if selected { " · activa" } else { "" })
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let _ = SetWindowTextW(hwnd, PCWSTR(text.as_ptr()));
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

const FEEDBACK_TIMER: usize = 0xdb02;
const FEEDBACK_STATE: PCWSTR = w!("DynamicBar.FeedbackState");
const HOVER_VALUE: PCWSTR = w!("DynamicBar.HoverValue");
const PRESS_VALUE: PCWSTR = w!("DynamicBar.PressValue");
struct ButtonFeedback {
    epoch: std::time::Instant,
    hover: dynamicbar_native_preview::feedback::Transition,
    press: dynamicbar_native_preview::feedback::Transition,
}
pub fn feedback_value(hwnd: HWND, pressed: bool) -> f32 {
    let value =
        unsafe { GetPropW(hwnd, if pressed { PRESS_VALUE } else { HOVER_VALUE }).0 as usize };
    value.saturating_sub(1).min(1000) as f32 / 1000.0
}
pub fn blend_color(from: u32, to: u32, amount: f32) -> u32 {
    let amount = amount.clamp(0.0, 1.0);
    [0, 8, 16].into_iter().fold(0, |color, shift| {
        let a = ((from >> shift) & 255) as f32;
        let b = ((to >> shift) & 255) as f32;
        color | (((a + (b - a) * amount).round() as u32) << shift)
    })
}
pub fn style_button(hwnd: HWND) -> Result<()> {
    unsafe {
        if !GetPropW(hwnd, FEEDBACK_STATE).is_invalid() {
            return Ok(());
        }
        let state = Box::new(ButtonFeedback {
            epoch: std::time::Instant::now(),
            hover: Default::default(),
            press: Default::default(),
        });
        let state = Box::into_raw(state);
        if let Err(error) = SetPropW(
            hwnd,
            FEEDBACK_STATE,
            Some(windows::Win32::Foundation::HANDLE(state.cast())),
        ) {
            drop(Box::from_raw(state));
            return Err(error);
        }
        if let Err(error) = SetWindowSubclass(hwnd, Some(button_subclass), 2, state as usize).ok() {
            let _ = RemovePropW(hwnd, FEEDBACK_STATE);
            drop(Box::from_raw(state));
            return Err(error);
        }
        Ok(())
    }
}
unsafe extern "system" fn button_subclass(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    unsafe {
        if message == WM_ERASEBKGND {
            return LRESULT(1);
        }
        if message == WM_LBUTTONDOWN {
            SendMessageW(
                hwnd,
                WM_CHANGEUISTATE,
                Some(WPARAM((UIS_SET | (UISF_HIDEFOCUS << 16)) as usize)),
                None,
            );
        }
        if message == WM_MOUSEMOVE && GetPropW(hwnd, w!("DynamicBar.Hover")).is_invalid() {
            let _ = SetPropW(
                hwnd,
                w!("DynamicBar.Hover"),
                Some(windows::Win32::Foundation::HANDLE(std::ptr::dangling_mut())),
            );
            let mut tracking = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                ..Default::default()
            };
            let _ = TrackMouseEvent(&mut tracking);
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
        if message == WM_MOUSELEAVE || message == WM_NCDESTROY {
            let _ = RemovePropW(hwnd, w!("DynamicBar.Hover"));
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
        if message == WM_NCDESTROY {
            let _ = KillTimer(Some(hwnd), FEEDBACK_TIMER);
            let _ = RemovePropW(hwnd, HOVER_VALUE);
            let _ = RemovePropW(hwnd, PRESS_VALUE);
            let _ = RemovePropW(hwnd, FEEDBACK_STATE);
            drop(Box::from_raw(data as *mut ButtonFeedback));
            let _ = RemovePropW(hwnd, w!("DynamicBar.Selected"));
            let _ = RemoveWindowSubclass(hwnd, Some(button_subclass), id);
            return DefSubclassProc(hwnd, message, w, l);
        }
        let result = DefSubclassProc(hwnd, message, w, l);
        if GetPropW(hwnd, FEEDBACK_STATE).0 as usize != data {
            return result;
        }
        if matches!(
            message,
            WM_MOUSEMOVE
                | WM_MOUSELEAVE
                | WM_LBUTTONDOWN
                | WM_LBUTTONUP
                | WM_KEYDOWN
                | WM_KEYUP
                | WM_CAPTURECHANGED
                | WM_CANCELMODE
                | WM_ENABLE
                | WM_KILLFOCUS
                | BM_SETSTATE
                | WM_SETTINGCHANGE
        ) || message == WM_TIMER && w.0 == FEEDBACK_TIMER
        {
            let mut animate = windows::core::BOOL(1);
            let _ = SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some((&mut animate as *mut windows::core::BOOL).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS::default(),
            );
            let enabled = IsWindowEnabled(hwnd).as_bool();
            let hover = enabled && !GetPropW(hwnd, w!("DynamicBar.Hover")).is_invalid();
            let press =
                enabled && SendMessageW(hwnd, BM_GETSTATE, None, None).0 as u32 & BST_PUSHED != 0;
            let state = &mut *(data as *mut ButtonFeedback);
            let now = state.epoch.elapsed().as_millis().min(u64::MAX as u128) as u64;
            state.hover.set(
                hover,
                now,
                if enabled && animate.as_bool() && !REDUCED_MOTION.get() {
                    120
                } else {
                    0
                },
            );
            state.press.set(
                press,
                now,
                if enabled && animate.as_bool() && !REDUCED_MOTION.get() {
                    90
                } else {
                    0
                },
            );
            for (key, value) in [
                (HOVER_VALUE, state.hover.value(now)),
                (PRESS_VALUE, state.press.value(now)),
            ] {
                let _ = SetPropW(
                    hwnd,
                    key,
                    Some(windows::Win32::Foundation::HANDLE(
                        ((value * 1000.0).round() as usize + 1) as *mut _,
                    )),
                );
            }
            if state.hover.active(now) || state.press.active(now) {
                SetTimer(Some(hwnd), FEEDBACK_TIMER, 16, None);
            } else {
                let _ = KillTimer(Some(hwnd), FEEDBACK_TIMER);
            }
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
        result
    }
}

unsafe extern "system" fn seek_subclass(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if message == WM_ERASEBKGND {
        // The custom draw pass paints the full material; native erase would expose COLOR_BTNFACE.
        return LRESULT(1);
    }
    unsafe {
        match message {
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_MOUSEWHEEL => {
                notify_volume_parent(hwnd, SEEK_BEGIN)
            }
            WM_KEYDOWN if (0x21..=0x28).contains(&w.0) => notify_volume_parent(hwnd, SEEK_BEGIN),
            WM_KEYDOWN if w.0 == 0x1b => notify_volume_parent(hwnd, SEEK_CANCEL),
            WM_LBUTTONUP => notify_volume_parent(hwnd, SEEK_END),
            WM_CANCELMODE | WM_CAPTURECHANGED => notify_volume_parent(hwnd, SEEK_CANCEL),
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(hwnd, Some(seek_subclass), id);
            }
            _ => {}
        }
        let result = DefSubclassProc(hwnd, message, w, l);
        if message == WM_MOUSEWHEEL || (message == WM_KEYDOWN && (0x21..=0x28).contains(&w.0)) {
            notify_volume_parent(hwnd, SEEK_END);
        }
        result
    }
}

unsafe extern "system" fn volume_subclass(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if message == WM_ERASEBKGND {
        // The custom draw pass paints the full material; native erase would expose COLOR_BTNFACE.
        return LRESULT(1);
    }
    unsafe {
        match message {
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => notify_volume_parent(hwnd, VOLUME_BEGIN),
            WM_KEYDOWN | WM_MOUSEWHEEL | TBM_SETPOSNOTIFY if GetCapture() != hwnd => {
                notify_volume_parent(hwnd, VOLUME_END);
            }
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(hwnd, Some(volume_subclass), id);
            }
            _ => {}
        }
        let result = DefSubclassProc(hwnd, message, w, l);
        if message == WM_LBUTTONUP {
            notify_volume_parent(hwnd, VOLUME_END);
        }
        result
    }
}

fn notify_volume_parent(hwnd: HWND, message: u32) {
    unsafe {
        if let Ok(parent) = GetParent(hwnd) {
            let _ = SendMessageW(parent, message, None, Some(LPARAM(hwnd.0 as isize)));
        }
    }
}

pub fn visibility(hwnd: HWND, visible: bool) {
    unsafe {
        if CAPTURE_ONLY.get() {
            if visible {
                let _ = SetPropW(
                    hwnd,
                    w!("DynamicBar.CaptureVisible"),
                    Some(windows::Win32::Foundation::HANDLE(std::ptr::dangling_mut())),
                );
            } else {
                let _ = RemovePropW(hwnd, w!("DynamicBar.CaptureVisible"));
            }
            return;
        }
        // Child WS_VISIBLE is meaningful even before its parent is displayed.
        let is_visible = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_VISIBLE.0 != 0;
        if visible != is_visible {
            let _ = ShowWindow(hwnd, if visible { SW_SHOWNA } else { SW_HIDE });
        }
    }
}

pub fn capture_controls<T>(operation: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            CAPTURE_ONLY.set(self.0);
        }
    }
    let _restore = Restore(CAPTURE_ONLY.replace(true));
    operation()
}

pub fn capture_visible(hwnd: HWND) -> bool {
    !unsafe { GetPropW(hwnd, w!("DynamicBar.CaptureVisible")) }.is_invalid()
}

pub fn is_field(hwnd: HWND) -> bool {
    let mut name = [0u16; 8];
    let length = unsafe { GetClassNameW(hwnd, &mut name) } as usize;
    length == 4
        && name[..4]
            .iter()
            .zip(b"EDIT")
            .all(|(actual, expected)| (*actual as u8).eq_ignore_ascii_case(expected))
}

pub fn control_color(hwnd: HWND, dc: HDC) -> LRESULT {
    if unsafe { GetDlgCtrlID(hwnd) } == 108 {
        unsafe {
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            paint_backdrop(hwnd, dc, &rect);
            SetTextColor(dc, rgb(INK));
            SetBkMode(dc, TRANSPARENT);
            return LRESULT(GetStockObject(NULL_BRUSH).0 as isize);
        }
    }
    let is_edit = is_field(hwnd);
    if !is_edit {
        unsafe {
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            paint_backdrop(hwnd, dc, &rect);
            SetTextColor(dc, rgb(MUTED));
            SetBkMode(dc, TRANSPARENT);
            return LRESULT(GetStockObject(NULL_BRUSH).0 as isize);
        }
    }
    let is_input = matches!(
        unsafe { GetDlgCtrlID(hwnd) } as u32,
        crate::shelf_ui::INPUT | crate::shelf_ui::SEARCH_INPUT
    );
    let (base, field, input) = BRUSHES.get();
    unsafe {
        let _ = SetTextColor(dc, rgb(if is_edit { INK } else { MUTED }));
        let _ = SetBkColor(
            dc,
            rgb(if is_input {
                crate::draw::INPUT_FILL
            } else if is_edit {
                FIELD
            } else {
                BACK
            }),
        );
    }
    LRESULT(if is_input {
        input.0 as isize
    } else if is_edit {
        field.0 as isize
    } else {
        base.0 as isize
    })
}

pub fn draw_button(item: &DRAWITEMSTRUCT, playing: bool) -> LRESULT {
    if !crate::draw::buffered_paint(item.hDC, item.rcItem, |dc| {
        draw_button_contents(&DRAWITEMSTRUCT { hDC: dc, ..*item }, playing);
    }) {
        return draw_button_contents(item, playing);
    }
    LRESULT(1)
}

fn draw_button_contents(item: &DRAWITEMSTRUCT, playing: bool) -> LRESULT {
    let dc = item.hDC;
    let mut rect = item.rcItem;
    let cx = (rect.left + rect.right) / 2;
    let cy = (rect.top + rect.bottom) / 2;
    let dpi = unsafe { GetDpiForWindow(item.hwndItem) }.max(96);
    let p = |value| scale(value, dpi);
    let enabled = item.itemState.0 & ODS_DISABLED.0 == 0;
    let down = item.itemState.0 & ODS_SELECTED.0 != 0;
    let hover = !unsafe { GetPropW(item.hwndItem, w!("DynamicBar.Hover")) }.is_invalid();
    let hover_amount = feedback_value(item.hwndItem, false);
    let press_amount = feedback_value(item.hwndItem, true);
    let inset = ((rect.bottom - rect.top) as f32 * 0.02 * press_amount).round() as i32;
    rect.left += inset;
    rect.right -= inset;
    rect.top += inset;
    rect.bottom -= inset;
    let focused = item.itemState.0 & (ODS_FOCUS.0 | ODS_NOFOCUSRECT.0) == ODS_FOCUS.0;
    let tab = crate::panel::View::from_command(item.CtlID).is_some();
    let selected = !unsafe { GetPropW(item.hwndItem, w!("DynamicBar.Selected")) }.is_invalid();
    let primary = (item.CtlID == PLAY || item.CtlID == crate::shelf_ui::SAVE) && enabled;
    let fill = if primary {
        if down {
            0xcac7c1
        } else if hover {
            0xfaf7f0
        } else {
            ACCENT
        }
    } else if down {
        0x34353e
    } else if hover && enabled {
        0x30313b
    } else if item.CtlID == PREVIOUS || item.CtlID == NEXT {
        BACK
    } else {
        BUTTON_FILL
    };
    let ink = if primary {
        0x101113
    } else if enabled {
        if tab && !selected { 0xb7b7bf } else { INK }
    } else {
        0x73737b
    };
    unsafe {
        let saved = SaveDC(dc);
        paint_backdrop(item.hwndItem, dc, &item.rcItem);
        let _ = SelectObject(dc, GetStockObject(DC_BRUSH));
        let _ = SelectObject(dc, GetStockObject(NULL_PEN));
        let kind = if tab {
            crate::draw::ControlKind::Surface
        } else {
            match item.CtlID {
                PLAY => crate::draw::ControlKind::Play,
                PREVIOUS => crate::draw::ControlKind::Previous,
                NEXT => crate::draw::ControlKind::Next,
                SOURCE_SELECT => crate::draw::ControlKind::Menu,
                QUICK_CONTROLS => crate::draw::ControlKind::Surface,
                MUSIC_MUTE => crate::draw::ControlKind::Speaker,
                VOLUME_MIXER => crate::draw::ControlKind::Mixer,
                COLLAPSE => match GetPropW(item.hwndItem, w!("Nunvi.Dock")).0 as usize {
                    1 => crate::draw::ControlKind::ChevronLeft,
                    2 => crate::draw::ControlKind::ChevronRight,
                    _ => crate::draw::ControlKind::Chevron,
                },
                crate::shelf_ui::SEARCH => crate::draw::ControlKind::Search,
                crate::shelf_ui::SECTION => crate::draw::ControlKind::Music,
                crate::shelf_ui::SECTION_SHELF => crate::draw::ControlKind::Tray,
                _ => crate::draw::ControlKind::Surface,
            }
        };
        let quiet = matches!(item.CtlID, PREVIOUS | NEXT | SOURCE_SELECT | COLLAPSE)
            || matches!(item.CtlID, MUSIC_MUTE | HOME_WEATHER | VOLUME_MIXER)
            || item.CtlID == QUICK_CONTROLS
            || item.CtlID == crate::shelf_ui::SEARCH
            || item.CtlID == crate::shelf_ui::REMIND
            || item.CtlID == crate::shelf_ui::USE
            || item.CtlID == crate::shelf_ui::MORE
            || item.CtlID == crate::shelf_ui::TYPE_FILTER
            || (tab && !selected);
        let fill = if quiet && !down && !hover {
            None
        } else {
            Some(fill)
        };
        let fill = if quiet && !down && !hover && hover_amount == 0.0 {
            None
        } else {
            let base = if primary { ACCENT } else { BUTTON_FILL };
            let hovered = if primary { 0xfaf7f0 } else { 0x30313b };
            fill.map(|_| {
                blend_color(
                    blend_color(base, hovered, hover_amount),
                    if primary { 0xcac7c1 } else { 0x34353e },
                    press_amount,
                )
            })
            .or_else(|| Some(blend_color(BACK, hovered, hover_amount)))
        };
        let home_action = (HOME_MUTE..=HOME_OUTPUT).contains(&item.CtlID);
        let fill = if tab || home_action {
            let opacity = if home_action {
                13.0 + 12.0 * hover_amount + 10.0 * press_amount
            } else if selected {
                32.0 + 12.0 * hover_amount + 8.0 * press_amount
            } else {
                20.0 * hover_amount + 28.0 * press_amount
            };
            let _ = crate::draw::paint_control_alpha(
                dc,
                rect,
                crate::draw::ControlStyle {
                    kind: crate::draw::ControlKind::Surface,
                    fill: Some(0xffffff),
                    ink,
                    focused: false,
                    playing: false,
                },
                opacity.round() as u8,
            );
            None
        } else if quiet {
            let _ = crate::draw::paint_control_alpha(
                dc,
                rect,
                crate::draw::ControlStyle {
                    kind: crate::draw::ControlKind::Surface,
                    fill: Some(0x30313b),
                    ink,
                    focused: false,
                    playing: false,
                },
                (hover_amount.max(press_amount) * 255.0).round() as u8,
            );
            None
        } else {
            fill
        };
        let smooth = crate::draw::paint_control(
            dc,
            rect,
            crate::draw::ControlStyle {
                kind,
                fill,
                ink,
                focused,
                playing: if item.CtlID == MUSIC_MUTE {
                    enabled && GetPropW(item.hwndItem, w!("Nunvi.MusicMuted")).is_invalid()
                } else {
                    playing
                },
            },
        );
        if !smooth && let Some(fill) = fill {
            solid(dc, fill);
            let _ = RoundRect(
                dc,
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
                p(18),
                p(18),
            );
        }
        solid(dc, ink);
        match item.CtlID {
            HOME_MUTE..=HOME_OUTPUT => {
                let mut caption = [0u16; 80];
                let len = GetWindowTextW(item.hwndItem, &mut caption).max(0) as usize;
                let caption = String::from_utf16_lossy(&caption[..len]);
                let muted = caption.starts_with("Activar");
                let (title, state, kind) = match item.CtlID {
                    HOME_MUTE => (
                        "Sonido",
                        if !enabled {
                            "No disponible"
                        } else if muted {
                            "En silencio"
                        } else {
                            "Activo"
                        },
                        crate::draw::ControlKind::Speaker,
                    ),
                    HOME_MIC => (
                        "Micrófono",
                        if !enabled {
                            "No disponible"
                        } else if muted {
                            "En silencio"
                        } else {
                            "Activo"
                        },
                        crate::draw::ControlKind::Microphone,
                    ),
                    HOME_MIXER => (
                        "Mezclador",
                        "Por aplicación",
                        crate::draw::ControlKind::Mixer,
                    ),
                    _ => ("Salida", "Cambiar", crate::draw::ControlKind::Output),
                };
                let icon = RECT {
                    left: rect.left + p(7),
                    top: rect.top + p(14),
                    right: rect.left + p(29),
                    bottom: rect.top + p(36),
                };
                crate::draw::paint_control(
                    dc,
                    icon,
                    crate::draw::ControlStyle {
                        kind,
                        fill: None,
                        ink,
                        focused: false,
                        playing: enabled && !muted,
                    },
                );
                let top = RECT {
                    left: rect.left + p(34),
                    top: rect.top + p(7),
                    right: rect.right - p(5),
                    bottom: rect.top + p(26),
                };
                let bottom = RECT {
                    top: rect.top + p(26),
                    bottom: rect.bottom - p(6),
                    ..top
                };
                crate::draw::paint_text(dc, top, title, p(13), ink, false);
                crate::draw::paint_text(
                    dc,
                    bottom,
                    state,
                    p(11),
                    if enabled { 0xaeb0bb } else { ink },
                    false,
                );
            }
            ACTIVITY => {
                let mut caption = [0u16; 160];
                let len = GetWindowTextW(item.hwndItem, &mut caption).max(0) as usize;
                let caption = String::from_utf16_lossy(&caption[..len]);
                if let Some(notice) = caption.strip_prefix("Notificación · ") {
                    let (app, title) = notice.split_once(" · ").unwrap_or(("Notificación", notice));
                    let mut top = rect;
                    let icon = RECT {
                        left: rect.left + p(7),
                        top: rect.top + p(8),
                        right: rect.left + p(31),
                        bottom: rect.top + p(32),
                    };
                    crate::notification_ui::paint_preview_logo(dc, icon, app);
                    top.left += p(38);
                    top.right -= p(6);
                    top.bottom = top.top + p(17);
                    let mut bottom = top;
                    bottom.top = top.bottom;
                    bottom.bottom = rect.bottom - p(2);
                    crate::draw::paint_text(dc, top, app, p(11), 0xaeb0bb, false);
                    crate::draw::paint_text(dc, bottom, title, p(12), ink, false);
                } else {
                    let text = dynamicbar_native_preview::activity::text(&caption);
                    let activity_ink = if !enabled {
                        ink
                    } else if caption.starts_with("Descanso") {
                        0xa9d6c2
                    } else if caption.starts_with("Pomodoro") {
                        0xe6c59d
                    } else {
                        ink
                    };
                    let mut edges = rect;
                    edges.left += p(5);
                    edges.right -= p(5);
                    let font = SendMessageW(item.hwndItem, WM_GETFONT, None, None);
                    if font.0 != 0 {
                        let _ = SelectObject(dc, HGDIOBJ(font.0 as *mut _));
                    }
                    if !crate::draw::paint_text(dc, edges, &text, p(12), activity_ink, true) {
                        let mut text: Vec<_> = text.encode_utf16().collect();
                        let _ = SetTextColor(dc, rgb(activity_ink));
                        let _ = SetBkMode(dc, TRANSPARENT);
                        DrawTextW(
                            dc,
                            &mut text,
                            &mut edges,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                        );
                    }
                    if caption.contains("recordatorio") && caption.contains(" · ") {
                        solid(dc, 0xf5bc70);
                        let _ = Ellipse(
                            dc,
                            rect.right - p(9),
                            rect.top + p(4),
                            rect.right - p(5),
                            rect.top + p(8),
                        );
                    }
                }
            }
            crate::shelf_ui::SEARCH if !smooth => {
                let _ = SelectObject(dc, GetStockObject(DC_PEN));
                let _ = SelectObject(dc, GetStockObject(NULL_BRUSH));
                let _ = SetDCPenColor(dc, rgb(ink));
                let _ = Ellipse(dc, cx - p(6), cy - p(7), cx + p(4), cy + p(3));
                let _ = MoveToEx(dc, cx + p(2), cy + p(2), None);
                let _ = LineTo(dc, cx + p(7), cy + p(7));
            }
            crate::shelf_ui::SECTION..=crate::shelf_ui::REMIND
            | crate::shelf_ui::MORE
            | crate::shelf_ui::TYPE_FILTER
            | OPEN_TIME
            | OPEN_COPIES
            | OPEN_NOTICES
            | OPEN_SYSTEM
            | OPEN_MIXER
            | HOME_WEATHER
            | 1100..=1120
            | QUICK_CONTROLS
            | crate::shelf_ui::SECTION_SHELF
            | crate::shelf_ui::COMPOSE => {
                let mut label = [0u16; 80];
                let len = if let Some(view) = crate::panel::View::from_command(item.CtlID) {
                    let caption = match view {
                        crate::panel::View::Music => "Música",
                        crate::panel::View::Time => "Tiempo",
                        crate::panel::View::Copies => "Copias",
                        crate::panel::View::Shelf => "Guardados",
                        crate::panel::View::Notices => "Notificaciones",
                        crate::panel::View::System => "Inicio",
                    };
                    let text: Vec<_> = caption.encode_utf16().collect();
                    label[..text.len()].copy_from_slice(&text);
                    text.len()
                } else {
                    GetWindowTextW(item.hwndItem, &mut label) as usize
                };
                let font = SendMessageW(item.hwndItem, WM_GETFONT, None, None);
                if font.0 != 0 {
                    let _ = SelectObject(dc, HGDIOBJ(font.0 as *mut _));
                }
                let _ = SetTextColor(dc, rgb(ink));
                let _ = SetBkMode(dc, TRANSPARENT);
                let mut edges = rect;
                edges.left += p(3);
                edges.right -= p(3);
                if item.CtlID == QUICK_CONTROLS {
                    label[..1].copy_from_slice(&['⚙' as u16]);
                }
                if !crate::draw::paint_text(
                    dc,
                    edges,
                    &String::from_utf16_lossy(
                        &label[..if item.CtlID == QUICK_CONTROLS { 1 } else { len }],
                    ),
                    p(if matches!(item.CtlID, QUICK_CONTROLS | HOME_WEATHER) {
                        13
                    } else {
                        14
                    }),
                    ink,
                    true,
                ) {
                    let _ = DrawTextW(
                        dc,
                        &mut label[..len],
                        &mut edges,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                    );
                }
            }
            SOURCE_SELECT if !smooth => {
                for offset in [-1, 0, 1] {
                    let _ = Rectangle(
                        dc,
                        cx - p(5),
                        cy + offset * p(4),
                        cx + p(5),
                        cy + offset * p(4) + p(2),
                    );
                }
            }
            COLLAPSE if !smooth => {
                let points: Vec<_> = [(-6, 2), (0, -4), (6, 2), (4, 3), (0, -1), (-4, 3)]
                    .into_iter()
                    .map(|(x, y)| {
                        let (x, y) = match GetPropW(item.hwndItem, w!("Nunvi.Dock")).0 as usize {
                            1 => (y, -x),
                            2 => (-y, x),
                            _ => (x, y),
                        };
                        POINT {
                            x: cx + p(x),
                            y: cy + p(y),
                        }
                    })
                    .collect();
                let _ = Polygon(dc, &points);
            }
            PLAY | PREVIOUS | NEXT if smooth => {}
            PLAY if playing => {
                let _ = Rectangle(dc, cx - p(5), cy - p(6), cx - p(2), cy + p(6));
                let _ = Rectangle(dc, cx + p(2), cy - p(6), cx + p(5), cy + p(6));
            }
            PLAY | PREVIOUS | NEXT => {
                let direction = if item.CtlID == PREVIOUS { -1 } else { 1 };
                let _ = Polygon(
                    dc,
                    &[
                        POINT {
                            x: cx - p(4) * direction,
                            y: cy - p(6),
                        },
                        POINT {
                            x: cx + p(5) * direction,
                            y: cy,
                        },
                        POINT {
                            x: cx - p(4) * direction,
                            y: cy + p(6),
                        },
                    ],
                );
                if item.CtlID != PLAY {
                    let bar = cx + p(6) * direction;
                    let _ = Rectangle(dc, bar - p(1), cy - p(6), bar + p(1), cy + p(6));
                }
            }
            _ => {}
        }
        if focused && !smooth {
            let focus = RECT {
                left: rect.left + p(4),
                top: rect.top + p(4),
                right: rect.right - p(4),
                bottom: rect.bottom - p(4),
            };
            let _ = SelectObject(dc, GetStockObject(DC_PEN));
            let _ = SelectObject(dc, GetStockObject(NULL_BRUSH));
            let _ = SetDCPenColor(dc, rgb(INK));
            let _ = RoundRect(
                dc,
                focus.left,
                focus.top,
                focus.right,
                focus.bottom,
                p(12),
                p(12),
            );
        }
        let _ = RestoreDC(dc, saved);
    }
    LRESULT(1)
}

pub fn draw_slider(item: &NMCUSTOMDRAW) -> LRESULT {
    draw_slider_on(item, None)
}

pub fn draw_slider_on(item: &NMCUSTOMDRAW, background: Option<u32>) -> LRESULT {
    if item.dwDrawStage != CDDS_PREPAINT {
        return LRESULT(CDRF_DODEFAULT as isize);
    }
    let handle = item.hdr.hwndFrom;
    let dc = item.hdc;
    let mut channel = RECT::default();
    let mut thumb = RECT::default();
    let mut client = RECT::default();
    unsafe {
        let _ = GetClientRect(handle, &mut client);
        let _ = SendMessageW(
            handle,
            TBM_GETCHANNELRECT,
            None,
            Some(LPARAM(&mut channel as *mut RECT as isize)),
        );
        let _ = SendMessageW(
            handle,
            TBM_GETTHUMBRECT,
            None,
            Some(LPARAM(&mut thumb as *mut RECT as isize)),
        );
        let dpi = GetDpiForWindow(handle).max(96);
        let active = GetFocus() == handle || GetCapture() == handle;
        let stepped = SendMessageW(handle, TBM_GETRANGEMAX, None, None).0 == 9;
        let radius = scale(
            if stepped {
                7
            } else if active {
                5
            } else {
                4
            },
            dpi,
        );
        // The painted knob must share the native thumb's hit area.
        let y = if stepped {
            (thumb.top + thumb.bottom) / 2
        } else {
            (client.top + client.bottom) / 2
        };
        let x = (thumb.left + thumb.right) / 2;
        let enabled = IsWindowEnabled(handle).as_bool();
        let saved = SaveDC(dc);
        if let Some(background) = background {
            SetDCBrushColor(dc, rgb(background));
            FillRect(dc, &client, HBRUSH(GetStockObject(DC_BRUSH).0));
        } else {
            paint_backdrop(handle, dc, &client);
        }
        let _ = SelectObject(dc, GetStockObject(DC_BRUSH));
        let _ = SelectObject(dc, GetStockObject(NULL_PEN));
        let half = scale(2, dpi);
        let rail = RECT {
            left: channel.left,
            top: y - half,
            right: channel.right,
            bottom: y + half,
        };
        let surface = |ink| crate::draw::ControlStyle {
            kind: crate::draw::ControlKind::Surface,
            fill: Some(ink),
            ink,
            focused: false,
            playing: false,
        };
        if !crate::draw::paint_control(dc, rail, surface(0x3c3c43)) {
            solid(dc, 0x3c3c43);
            let _ = RoundRect(
                dc,
                rail.left,
                rail.top,
                rail.right,
                rail.bottom,
                half * 2,
                half * 2,
            );
        }
        if stepped {
            solid(dc, 0x666670);
            let dot = scale(1, dpi).max(1);
            for step in 0..=8 {
                let tick_x = channel.left + (channel.right - channel.left) * step / 8;
                let tick_y = y + scale(11, dpi);
                let _ = Ellipse(dc, tick_x - dot, tick_y - dot, tick_x + dot, tick_y + dot);
            }
        }
        if enabled {
            solid(dc, ACCENT);
            if x > channel.left {
                let clipped = SaveDC(dc);
                IntersectClipRect(dc, channel.left, y - half, x, y + half);
                if !crate::draw::paint_control(dc, rail, surface(ACCENT)) {
                    let _ = RoundRect(dc, channel.left, y - half, x, y + half, half * 2, half * 2);
                }
                let _ = RestoreDC(dc, clipped);
            }
            if !crate::draw::paint_control(
                dc,
                RECT {
                    left: x - radius,
                    top: y - radius,
                    right: x + radius,
                    bottom: y + radius,
                },
                crate::draw::ControlStyle {
                    kind: crate::draw::ControlKind::Dot,
                    ..surface(ACCENT)
                },
            ) {
                let _ = Ellipse(dc, x - radius, y - radius, x + radius, y + radius);
            }
        }
        if GetFocus() == handle
            && !crate::draw::paint_control(
                dc,
                client,
                crate::draw::ControlStyle {
                    fill: None,
                    focused: true,
                    ..surface(INK)
                },
            )
        {
            let _ = DrawFocusRect(dc, &client);
        }
        let _ = RestoreDC(dc, saved);
    }
    LRESULT(CDRF_SKIPDEFAULT as isize)
}

pub fn is_slider(id: usize) -> bool {
    id == HOME_VOLUME as usize || id == VOLUME_CONTROL as usize || id == SEEK_CONTROL as usize
}

fn solid(dc: HDC, color: u32) {
    unsafe { SetDCBrushColor(dc, rgb(color)) };
}

pub(crate) fn rgb(rgb: u32) -> COLORREF {
    COLORREF(((rgb & 255) << 16) | (rgb & 0xff00) | ((rgb >> 16) & 255))
}

pub fn scale(dip: i32, dpi: u32) -> i32 {
    (dip * dpi as i32 + 48) / 96
}

pub fn check_native_buffer(parent: HWND, child: HWND) -> Result<()> {
    let mut rect = RECT::default();
    unsafe {
        GetClientRect(child, &mut rect)?;
    }
    let target = crate::draw::Surface::new(rect.right.max(1), rect.bottom.max(1))?;
    unsafe {
        struct NativePaintProbe {
            destination: HDC,
            child: HWND,
            seen: u32,
            direct: bool,
        }
        unsafe extern "system" fn probe(
            hwnd: HWND,
            msg: u32,
            w: WPARAM,
            l: LPARAM,
            _id: usize,
            data: usize,
        ) -> LRESULT {
            if matches!(msg, WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC)
                && HWND(l.0 as *mut _) == unsafe { (*(data as *mut NativePaintProbe)).child }
            {
                let state = unsafe { &mut *(data as *mut NativePaintProbe) };
                state.seen += 1;
                state.direct |= HDC(w.0 as *mut _) == state.destination;
            }
            unsafe { DefSubclassProc(hwnd, msg, w, l) }
        }
        let mut probe_state = NativePaintProbe {
            destination: target.dc,
            child,
            seen: 0,
            direct: false,
        };
        SetWindowSubclass(parent, Some(probe), 98, &mut probe_state as *mut _ as usize).ok()?;
        SendMessageW(
            child,
            WM_PRINTCLIENT,
            Some(WPARAM(target.dc.0 as usize)),
            Some(LPARAM(PRF_CLIENT as isize)),
        );
        let _ = RemoveWindowSubclass(parent, Some(probe), 98);
        assert!(
            probe_state.seen > 0,
            "Probe must observe native text painting"
        );
        assert!(
            !probe_state.direct,
            "Native control paint must compose in staging rather than erase the destination directly"
        );
    }
    Ok(())
}

pub fn check_seek() -> Result<()> {
    unsafe {
        let instance = HINSTANCE(windows::Win32::System::LibraryLoader::GetModuleHandleW(None)?.0);
        let class = w!("DynamicBar.SliderRepaintCheck");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(crate::preview::preview_proc),
            hInstance: instance,
            lpszClassName: class,
            ..Default::default()
        });
        let parent = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            w!("Seek check"),
            WINDOW_STYLE::default(),
            0,
            0,
            584,
            352,
            None,
            None,
            Some(instance),
            None,
        )?;
        let result = (|| -> Result<()> {
            let mut controls = Controls::new(parent, HINSTANCE::default())?;
            if !crate::dialog_theme::high_contrast() {
                assert_eq!(
                    SendMessageW(controls.tips, TTM_GETTIPBKCOLOR, None, None).0 as u32,
                    rgb(0x24252b).0
                );
                assert_eq!(
                    SendMessageW(controls.tips, TTM_GETTIPTEXTCOLOR, None, None).0 as u32,
                    rgb(INK).0
                );
            }
            for count in [7, 20] {
                controls.notification_tip(280, 40, 96, false, count, true);
                let mut caption = vec![0u16; 256];
                let mut tool = TTTOOLINFOW {
                    cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
                    hwnd: parent,
                    uId: 42,
                    lpszText: windows::core::PWSTR(caption.as_mut_ptr()),
                    ..Default::default()
                };
                SendMessageW(
                    controls.tips,
                    TTM_GETTEXTW,
                    Some(WPARAM(caption.len())),
                    Some(LPARAM(&mut tool as *mut TTTOOLINFOW as isize)),
                );
                assert!(
                    String::from_utf16_lossy(&caption)
                        .starts_with(&format!("{count} notificaciones sin leer"))
                );
            }
            controls.notification_tip(280, 40, 96, false, 0, false);
            for width in [560, 584] {
                controls.layout(width, 352, 96);
                let (music_left, _, music_width, _) = crate::panel::View::Music.navigation_bounds();
                let mut previous_right = music_left + music_width;
                for handle in [
                    controls.time,
                    controls.copies,
                    controls.notices,
                    controls.quick,
                    controls.source,
                    controls.buttons[0],
                ] {
                    let mut bounds = RECT::default();
                    GetWindowRect(handle, &mut bounds)?;
                    assert!(
                        bounds.left >= previous_right,
                        "Header controls must not overlap at {width} DIP"
                    );
                    previous_right = bounds.right;
                }
            }
            crate::dialog_theme::check_accessible_name(
                parent,
                SEEK_CONTROL as i32,
                "Posición de la canción",
            )?;
            crate::dialog_theme::check_accessible_name(
                parent,
                VOLUME_CONTROL as i32,
                "Volumen de la música",
            )?;
            crate::dialog_theme::check_accessible_name(
                parent,
                108,
                "Letra sincronizada: anterior, actual y siguiente",
            )?;
            let mut data = Snapshot::demo();
            for dpi in [96, 120, 144] {
                let _ = SetWindowPos(
                    parent,
                    None,
                    0,
                    0,
                    scale(584, dpi),
                    scale(352, dpi),
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
                controls.layout(scale(584, dpi), scale(352, dpi), dpi);
                let bounds = |handle| -> Result<RECT> {
                    let mut rect = RECT::default();
                    GetWindowRect(handle, &mut rect)?;
                    Ok(rect)
                };
                let lyric_bounds = bounds(controls.scratch)?;
                let seek_bounds = bounds(controls.seek)?;
                assert!(
                    seek_bounds.top >= lyric_bounds.bottom,
                    "The progress control must stay below the lyrics at {dpi} DPI"
                );
                assert!(
                    bounds(controls.activity)?.right <= bounds(controls.buttons[1])?.left,
                    "Activity must not overlap the centered transport at {dpi} DPI"
                );
                assert!(
                    bounds(controls.volume_label)?.left >= bounds(controls.buttons[3])?.right,
                    "Volume must not overlap the centered transport at {dpi} DPI"
                );
                for handle in controls.handles() {
                    let mut bounds = RECT::default();
                    GetWindowRect(handle, &mut bounds)?;
                    let mut point = POINT {
                        x: bounds.right,
                        y: bounds.bottom,
                    };
                    ScreenToClient(parent, &mut point).ok()?;
                    assert!(point.x <= scale(584, dpi) && point.y <= scale(352, dpi));
                }
                controls.sync(&data, true, true, false, None, false);
                let previous = REDUCED_MOTION.replace(true);
                SendMessageW(controls.buttons[1], BM_SETSTATE, Some(WPARAM(1)), None);
                assert_eq!(feedback_value(controls.buttons[1], true), 1.0);
                SendMessageW(controls.buttons[1], BM_SETSTATE, Some(WPARAM(0)), None);
                assert_eq!(feedback_value(controls.buttons[1], true), 0.0);
                REDUCED_MOTION.set(previous);
                let mut timer = dynamicbar_native_preview::countdown::Countdown::default();
                timer.start(86400, 100)?;
                let caption = dynamicbar_native_preview::activity::caption(timer, 2, 100).unwrap();
                controls.sync_activity(Some(&caption), true);
                assert_ne!(
                    GetWindowLongPtrW(controls.activity, GWL_STYLE) as u32 & WS_VISIBLE.0,
                    0
                );
                assert_ne!(
                    GetWindowLongPtrW(controls.activity, GWL_STYLE) as u32 & WS_TABSTOP.0,
                    0
                );
                let mut activity_name = [0u16; 160];
                let len = GetWindowTextW(controls.activity, &mut activity_name).max(0) as usize;
                assert_eq!(String::from_utf16_lossy(&activity_name[..len]), caption);
                controls.sync_activity(None, true);
                assert_eq!(
                    GetWindowLongPtrW(controls.activity, GWL_STYLE) as u32 & WS_VISIBLE.0,
                    0
                );
                assert_eq!(GetWindowTextW(controls.activity, &mut activity_name), 0);
                controls.sync_activity(Some(&caption), false);
                assert_eq!(
                    GetWindowLongPtrW(controls.activity, GWL_STYLE) as u32 & WS_VISIBLE.0,
                    0
                );
                controls.sync_activity(Some(&caption), true);
                controls.sync(&data, false, true, false, None, false);
                assert_eq!(
                    GetWindowLongPtrW(controls.activity, GWL_STYLE) as u32 & WS_VISIBLE.0,
                    0
                );
                controls.sync(&data, true, true, false, None, false);
                let mut source_name = [0u16; 512];
                let name_len = GetWindowTextW(controls.source, &mut source_name) as usize;
                assert!(
                    String::from_utf16_lossy(&source_name[..name_len]).contains("Hora violeta")
                );
                assert!(
                    String::from_utf16_lossy(&controls.source_tip)
                        .contains("Audio de demostración")
                );
                assert_eq!(
                    SendMessageW(controls.seek, TBM_GETRANGEMAX, None, None).0,
                    1000
                );
                assert!(controls.seek_value() > 390 && controls.seek_value() < 410);
                SendMessageW(
                    controls.seek,
                    TBM_SETPOS,
                    Some(WPARAM(1)),
                    Some(LPARAM(800)),
                );
                controls.sync(&data, true, true, false, None, true);
                assert_eq!(controls.seek_value(), 800);
            }
            let source = crate::draw::Surface::new(900, 600)?;
            let target = crate::draw::Surface::new(900, 600)?;
            let brush = CreateSolidBrush(COLORREF(0x00463729));
            let _ = FillRect(
                source.dc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: 900,
                    bottom: 600,
                },
                brush,
            );
            SetPropW(
                parent,
                BACKDROP,
                Some(windows::Win32::Foundation::HANDLE(source.dc.0)),
            )?;
            paint_backdrop(
                controls.volume,
                target.dc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: 12,
                    bottom: 12,
                },
            );
            assert_eq!(GetPixel(target.dc, 4, 4), COLORREF(0x00463729));
            for slider in [controls.volume, controls.seek] {
                SendMessageW(
                    slider,
                    WM_ERASEBKGND,
                    Some(WPARAM(target.dc.0 as usize)),
                    None,
                );
                assert_eq!(
                    GetPixel(target.dc, 4, 4),
                    COLORREF(0x00463729),
                    "Slider erase must not expose the system background between frames"
                );
                SendMessageW(
                    slider,
                    WM_PRINTCLIENT,
                    Some(WPARAM(target.dc.0 as usize)),
                    Some(LPARAM(PRF_CLIENT as isize)),
                );
                assert_eq!(
                    GetPixel(target.dc, 4, 4),
                    COLORREF(0x00463729),
                    "Slider must paint the material before its rail, even without a parent draw callback"
                );
                let limit = SendMessageW(slider, TBM_GETRANGEMAX, None, None).0;
                for position in [0, limit / 2, limit] {
                    SendMessageW(slider, TBM_SETPOS, Some(WPARAM(1)), Some(LPARAM(position)));
                    SendMessageW(
                        slider,
                        WM_PRINTCLIENT,
                        Some(WPARAM(target.dc.0 as usize)),
                        Some(LPARAM(PRF_CLIENT as isize)),
                    );
                    assert_eq!(
                        SendMessageW(slider, TRACKBAR_POSITION, None, None).0,
                        position
                    );
                    assert_eq!(GetPixel(target.dc, 4, 4), COLORREF(0x00463729));
                    let mut channel = RECT::default();
                    SendMessageW(
                        slider,
                        TBM_GETCHANNELRECT,
                        None,
                        Some(LPARAM(&mut channel as *mut RECT as isize)),
                    );
                    let mut bounds = RECT::default();
                    GetClientRect(slider, &mut bounds)?;
                    let near_end = GetPixel(
                        target.dc,
                        channel.right - 8,
                        (bounds.top + bounds.bottom) / 2,
                    )
                    .0 & 255;
                    if position == limit {
                        assert!(
                            near_end > 180,
                            "At maximum, the filled rail must reach the end"
                        );
                    } else if position == 0 {
                        assert!(
                            near_end < 100,
                            "At minimum, the far rail must remain unfilled"
                        );
                    }
                }
                SendMessageW(slider, TBM_SETPOS, None, Some(LPARAM(limit / 2)));
                SendMessageW(slider, WM_KEYDOWN, Some(WPARAM(0x27)), None);
                assert!(
                    SendMessageW(slider, TRACKBAR_POSITION, None, None).0 > limit / 2,
                    "Custom paint must preserve the native slider keyboard behavior"
                );
            }
            let nested = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                None,
                WS_CHILD,
                20,
                40,
                100,
                80,
                Some(parent),
                None,
                None,
                None,
            )?;
            let descendant = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                None,
                WS_CHILD,
                13,
                17,
                20,
                20,
                Some(nested),
                None,
                None,
                None,
            )?;
            SetPixelV(source.dc, 37, 61, COLORREF(0x00ccbbaa)).ok()?;
            paint_backdrop(
                descendant,
                target.dc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: 12,
                    bottom: 12,
                },
            );
            assert_eq!(
                GetPixel(target.dc, 4, 4),
                COLORREF(0x00ccbbaa),
                "Embedded controls must read the published root background in root coordinates"
            );
            let _ = DestroyWindow(nested);
            paint_backdrop(
                controls.volume,
                target.dc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: 12,
                    bottom: 12,
                },
            );
            check_native_buffer(parent, controls.scratch)?;
            paint_backdrop(
                controls.volume,
                target.dc,
                &RECT {
                    right: 12,
                    bottom: 12,
                    ..Default::default()
                },
            );
            let lyric_background = control_color(controls.scratch, target.dc);
            assert_eq!(lyric_background.0, GetStockObject(NULL_BRUSH).0 as isize);
            assert_eq!(GetBkMode(target.dc), TRANSPARENT.0 as i32);
            assert_eq!(GetPixel(target.dc, 4, 4), COLORREF(0x00463729));
            {
                let label = controls.volume_label;
                assert_eq!(
                    control_color(label, target.dc).0,
                    GetStockObject(NULL_BRUSH).0 as isize
                );
                assert_eq!(GetBkMode(target.dc), TRANSPARENT.0 as i32);
            }
            for button in [controls.time, controls.copies] {
                let item = DRAWITEMSTRUCT {
                    CtlType: ODT_BUTTON,
                    CtlID: GetDlgCtrlID(button) as u32,
                    hwndItem: button,
                    hDC: target.dc,
                    rcItem: RECT {
                        right: 70,
                        bottom: 28,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                draw_button(&item, false);
                let mut changed = 0;
                for y in 0..28 {
                    for x in 0..70 {
                        if GetPixel(target.dc, x, y) != COLORREF(0x00463729) {
                            changed += 1;
                        }
                    }
                }
                assert!(changed > 20, "Navigation action must paint its caption");
                let mut pixels = Vec::new();
                for y in 0..28 {
                    for x in 0..70 {
                        pixels.push(GetPixel(target.dc, x, y));
                    }
                }
                draw_button(
                    &DRAWITEMSTRUCT {
                        itemState: ODS_FLAGS(ODS_FOCUS.0 | ODS_NOFOCUSRECT.0),
                        ..item
                    },
                    false,
                );
                for y in 0..28 {
                    for x in 0..70 {
                        assert_eq!(
                            GetPixel(target.dc, x, y),
                            pixels[(y * 70 + x) as usize],
                            "Mouse focus must not add another outline"
                        );
                    }
                }
                draw_button(
                    &DRAWITEMSTRUCT {
                        itemState: ODS_FOCUS,
                        ..item
                    },
                    false,
                );
                let mut focus_pixels = 0;
                for y in 0..28 {
                    for x in 0..70 {
                        if GetPixel(target.dc, x, y) != pixels[(y * 70 + x) as usize] {
                            focus_pixels += 1;
                        }
                    }
                }
                assert!(
                    focus_pixels > 20,
                    "Keyboard focus must keep a visible outline"
                );
            }
            let button = controls.buttons[2];
            assert_eq!(
                !GetPropW(button, w!("DynamicBar.Playing")).is_invalid(),
                controls.playing,
                "Owner draw must not depend on borrowing App during a synchronous repaint"
            );
            assert!(!GetPropW(button, FEEDBACK_STATE).is_invalid());
            SendMessageW(button, WM_MOUSEMOVE, None, None);
            assert!(!GetPropW(button, w!("DynamicBar.Hover")).is_invalid());
            SendMessageW(button, BM_SETSTATE, Some(WPARAM(1)), None);
            assert_ne!(
                SendMessageW(button, BM_GETSTATE, None, None).0 as u32 & BST_PUSHED,
                0
            );
            SendMessageW(button, BM_SETSTATE, Some(WPARAM(0)), None);
            SendMessageW(button, WM_MOUSELEAVE, None, None);
            assert!(GetPropW(button, w!("DynamicBar.Hover")).is_invalid());
            let _ = RemovePropW(parent, BACKDROP);
            let _ = DeleteObject(brush.into());
            data.track.as_mut().unwrap().can_seek = false;
            controls.sync(&data, true, true, false, None, false);
            assert_eq!(
                GetWindowLongPtrW(controls.seek, GWL_STYLE) as u32 & WS_VISIBLE.0,
                0
            );
            data.track.as_mut().unwrap().title = "Otro título completo 🎵".into();
            data.track.as_mut().unwrap().artist = "Artista invitado".into();
            controls.sync(&data, true, true, false, None, false);
            assert!(
                String::from_utf16_lossy(&controls.source_tip).contains("Otro título completo 🎵")
            );
            assert!(!String::from_utf16_lossy(&controls.source_tip).contains("Hora violeta"));
            let mut caption = vec![0u16; controls.source_tip.len() + 1];
            let mut tool = TTTOOLINFOW {
                cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
                hwnd: parent,
                uId: controls.source.0 as usize,
                lpszText: windows::core::PWSTR(caption.as_mut_ptr()),
                ..Default::default()
            };
            SendMessageW(
                controls.tips,
                TTM_GETTEXTW,
                Some(WPARAM(caption.len())),
                Some(LPARAM(&mut tool as *mut TTTOOLINFOW as isize)),
            );
            assert!(String::from_utf16_lossy(&caption).contains("Artista invitado"));
            data.track = None;
            controls.sync(&data, true, true, false, None, false);
            assert_eq!(
                String::from_utf16_lossy(&controls.source_tip[..controls.source_tip.len() - 1]),
                "Elegir el reproductor de música"
            );
            Ok(())
        })();
        let _ = DestroyWindow(parent);
        let _ = UnregisterClassW(class, Some(instance));
        result
    }
}

pub(crate) unsafe extern "system" fn reader_list_input(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    subclass_id: usize,
    command_id: usize,
) -> LRESULT {
    use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass};
    unsafe {
        if msg == WM_ERASEBKGND {
            let mut area = RECT::default();
            let _ = GetClientRect(hwnd, &mut area);
            crate::controls::paint_backdrop(
                hwnd,
                windows::Win32::Graphics::Gdi::HDC(w.0 as *mut _),
                &area,
            );
            return LRESULT(1);
        }
        if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(reader_list_input), subclass_id);
        }
        if msg == WM_GETDLGCODE && w.0 == 0x0d {
            return LRESULT(4);
        }
        if msg == WM_KEYDOWN && w.0 == 0x0d {
            if let Ok(parent) = GetParent(hwnd) {
                SendMessageW(parent, WM_COMMAND, Some(WPARAM(command_id)), None);
            }
            return LRESULT(0);
        }
        let result = DefSubclassProc(hwnd, msg, w, l);
        if msg == WM_LBUTTONUP {
            let hit = SendMessageW(hwnd, LB_ITEMFROMPOINT, None, Some(l)).0 as u32;
            if hit >> 16 == 0
                && SendMessageW(hwnd, LB_GETCURSEL, None, None).0 >= 0
                && let Ok(parent) = GetParent(hwnd)
            {
                SendMessageW(parent, WM_COMMAND, Some(WPARAM(command_id)), None);
            }
        }
        result
    }
}
