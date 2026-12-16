use std::{cell::RefCell, time::Instant};

use windows::{
    Win32::{
        Foundation::{
            COLORREF, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
        },
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetLocalTime},
        UI::{
            Controls::{
                DRAWITEMSTRUCT, MEASUREITEMSTRUCT, NM_CUSTOMDRAW, NMCUSTOMDRAW, NMHDR, ODT_LISTBOX,
                WM_MOUSELEAVE,
            },
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::{
                GetCapture, GetFocus, GetKeyState, IsWindowEnabled, ReleaseCapture, SetCapture,
                SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_CONTROL, VK_ESCAPE,
                VK_LWIN, VK_RETURN, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB,
            },
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
    core::{BOOL, Error, Result, w},
};

use crate::panel::View;
use crate::shelf_ui::{self, ShelfUi};
use dynamicbar_native_preview::dock::Dock;
use dynamicbar_native_preview::lyrics::{Lyrics, Song};
use dynamicbar_native_preview::position::{self, Positions};
use dynamicbar_native_preview::preferences::Preferences;
use dynamicbar_native_preview::shelf::{Item, Section};
use dynamicbar_native_preview::state::{Bounds, Motion, VolumeGesture};
use std::sync::Arc;

use crate::{
    Options,
    controls::{
        self, COLLAPSE, Controls, NEXT, PLAY, PREVIOUS, SEEK_BEGIN, SEEK_CANCEL, SEEK_END,
        SOURCE_SELECT, VOLUME_BEGIN, VOLUME_END, scale,
    },
    draw::{Frame, Renderer},
    media::{Action, MEDIA_MESSAGE, Snapshot, Worker},
};

const OPENING_FRAME: windows::core::PCWSTR = w!("DynamicBar.OpeningFrame");
struct OpeningFrame(HWND);
impl Drop for OpeningFrame {
    fn drop(&mut self) {
        unsafe {
            if RemovePropW(self.0, OPENING_FRAME).is_ok_and(|value| !value.is_invalid()) {
                let _ = InvalidateRect(Some(self.0), None, false);
            }
        }
    }
}

const TITLE: windows::core::PCWSTR = w!("Nunvi");
const CLASS: windows::core::PCWSTR = w!("DynamicBar.NativePreview.Capsule");
const FRAME_TIMER: usize = 1;
const HOVER_TIMER: usize = 2;
const CLOCK_TIMER: usize = 3;
const WEATHER_TIMER: usize = 42;
const QUIT_TIMER: usize = 4;
const PLAYHEAD_TIMER: usize = 5;
const LYRIC_TIMER: usize = 6;
const REMINDER_TIMER: usize = 7;
const VOLUME_HUD_TIMER: usize = 8;
const HALO_TIMER: usize = 9;
const LYRIC_SCROLL_TIMER: usize = 40;
const VISIBILITY_TIMER: usize = 10;
const COUNTDOWN_TIMER: usize = 11;
const NOTICE_TIMER: usize = 12;
const SNOOZE_TIMER: usize = 13;
const POINTER_TIMER: usize = 14;
const SYSTEM_TIMER: usize = 15;
const COPY_FEEDBACK_TIMER: usize = 16;
const UPDATE_NOTICE_TIMER: usize = 17;
pub const PC_TOOLS_OPEN: u32 = WM_APP + 66;
const HELP_OPEN: u32 = WM_APP + 64;
const PC_HELP: u32 = 820;
const PC_HIDE: u32 = 821;
const TRAY_HELP: i32 = 216;
const TRAY_HIDE: i32 = 217;
const NOTICES_OPEN: u32 = WM_APP + 62;
const PC_NOTICES: u32 = 816;
const PC_LYRIC_EARLIER: u32 = 817;
const PC_LYRIC_LATER: u32 = 818;
const PC_LYRIC_RESET: u32 = 819;
const PC_LYRIC_RETRY: u32 = 822;
const TRAY_NOTICES: i32 = 215;
const TRAY_COUNTDOWN: i32 = 210;
const PC_COUNTDOWN: u32 = 809;
const TRAY_MESSAGE: u32 = WM_APP + 2;
const KEY_SELECT: u32 = NIN_SELECT | NINF_KEY;
const TRAY_OPEN: i32 = 201;
const TRAY_EXIT: i32 = 202;
const TRAY_CAPTURE: i32 = 203;
const TRAY_HOTKEYS: i32 = 204;
const TRAY_WHEEL: i32 = 205;
const TRAY_GLOW: i32 = 206;
const TRAY_SETTINGS: i32 = 207;
const TRAY_UPDATES: i32 = 208;
const TRAY_COPIES: i32 = 209;
const PC_COPIES: u32 = 804;
const PC_MUTE: u32 = 801;
const PC_SCREENSHOT: u32 = 802;
const PC_SETTINGS: u32 = 803;
const PC_MICROPHONE: u32 = 805;
const PC_OUTPUT: u32 = 806;
const PC_BRIGHTNESS: u32 = 807;
const PC_STARTUP: u32 = 808;
const PC_BACK_TEN: u32 = 810;
const PC_FORWARD_TEN: u32 = 811;
const PC_POSITION: u32 = 812;
const TRAY_POSITION: i32 = 211;
const POSITION_ERROR: u32 = WM_APP + 50;
const DPI_REFRESH: u32 = WM_APP + 51;
const TRAY_CONCENTRATION: i32 = 212;
const PC_CONCENTRATION: u32 = 813;
const PC_PENDING: u32 = 814;
const TRAY_PENDING: i32 = 213;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

struct Tray(NOTIFYICONDATAW);

struct WindowIcon(HICON);

impl Drop for WindowIcon {
    fn drop(&mut self) {
        let _ = unsafe { DestroyIcon(self.0) };
    }
}

impl Tray {
    fn new(hwnd: HWND, instance: HINSTANCE) -> Result<Self> {
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: TRAY_MESSAGE,
            hIcon: tray_icon(instance)?,
            ..Default::default()
        };
        for (slot, character) in data.szTip.iter_mut().zip("Nunvi".encode_utf16()) {
            *slot = character;
        }
        let tray = Self(data);
        tray.add()?;
        Ok(tray)
    }

    fn add(&self) -> Result<()> {
        unsafe {
            Shell_NotifyIconW(NIM_ADD, &self.0).ok()?;
            let mut data = self.0;
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
        }
        Ok(())
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.0);
            let _ = DestroyIcon(self.0.hIcon);
        }
    }
}

fn tray_icon(instance: HINSTANCE) -> Result<HICON> {
    let mut mask = [0xff_u8; 32 * 4];
    let mut pixels = [0_u8; 32 * 32 * 4];
    for y in 0_usize..32 {
        for x in 0_usize..32 {
            let dx = x.abs_diff(15).saturating_sub(5) as i32;
            let dy = y.abs_diff(15) as i32;
            if dx * dx + dy * dy <= 72 {
                mask[y * 4 + x / 8] &= !(0x80 >> (x % 8));
                let offset = (y * 32 + x) * 4;
                let middle = (14..=17).contains(&x);
                pixels[offset..offset + 4].copy_from_slice(
                    if (11..=20).contains(&x) && dy <= if middle { 4 } else { 2 } {
                        &[0xd7, 0xea, 0x90, 0xff]
                    } else {
                        &[0x35, 0x2b, 0x1c, 0xff]
                    },
                );
            }
        }
    }
    unsafe {
        CreateIcon(
            Some(instance),
            32,
            32,
            1,
            32,
            mask.as_ptr(),
            pixels.as_ptr(),
        )
    }
}

struct PositionDrag {
    grab: i32,
    grab_y: i32,
    original: Positions,
    original_y: Positions,
    original_docks: Positions,
    monitor: HMONITOR,
    start: POINT,
    moved: bool,
    foreground: HWND,
}

fn monitor_position(monitor: HMONITOR) -> Result<(Bounds, String)> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    unsafe {
        GetMonitorInfoW(monitor, &mut info.monitorInfo).ok()?;
    }
    let area = info.monitorInfo.rcWork;
    let len = info
        .szDevice
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(info.szDevice.len());
    Ok((
        Bounds {
            x: area.left,
            y: area.top,
            width: area.right - area.left,
            height: area.bottom - area.top,
        },
        String::from_utf16_lossy(&info.szDevice[..len]),
    ))
}

fn remembered_monitor(key: Option<&str>) -> Option<HMONITOR> {
    unsafe extern "system" fn find(monitor: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        unsafe {
            let search = &mut *(data.0 as *mut (&str, Option<HMONITOR>));
            if monitor_position(monitor).is_ok_and(|(_, key)| key == search.0) {
                search.1 = Some(monitor);
                return BOOL(0);
            }
            BOOL(1)
        }
    }
    let mut search = (key?, None);
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(find),
            LPARAM(&mut search as *mut _ as isize),
        );
    }
    search.1
}

struct App {
    view: View,
    automatic_view: bool,
    notice_animating: bool,
    time_panel: crate::time_panel::TimePanel,
    copies_panel: Option<crate::clipboard_ui::Embedded>,
    notices_panel: Option<crate::notification_ui::Embedded>,
    mixer_panel: Option<crate::mixer_ui::Embedded>,
    mixer_active: bool,
    mixer_return_focus: Option<HWND>,
    sampler: crate::performance::Sampler,
    system_sample: Option<crate::performance::Sample>,
    system_timer: bool,
    transition_panel: Option<crate::draw::Surface>,
    transition_revision: u64,
    glow_motion: dynamicbar_native_preview::glow::Motion,
    countdown: dynamicbar_native_preview::countdown::Countdown,
    countdown_problem: bool,
    countdown_notice: Option<Instant>,
    copy_feedback: dynamicbar_native_preview::feedback::CopyFeedback,
    update_checker: Option<crate::update_probe::Checker>,
    update_available: Option<String>,
    update_notice_until: Option<Instant>,
    hwnd: HWND,
    controls: Controls,
    renderer: Renderer,
    halo_timer: bool,
    preferences: Preferences,
    preferences_directory: std::path::PathBuf,
    preferences_problem: bool,
    positions: Positions,
    vertical_positions: Positions,
    docks: Positions,
    position_problem: bool,
    position_drag: Option<PositionDrag>,
    position_error: Option<String>,
    fullscreen_hidden: bool,
    snooze: dynamicbar_native_preview::snooze::Snooze,
    visibility_timer: bool,
    edge_hint: Option<crate::edge_hint::EdgeHint>,
    auto_hidden: bool,
    auto_hide_since: Option<Instant>,
    tray: Option<Tray>,
    taskbar_created: u32,
    worker: Option<Worker>,
    data: Snapshot,
    volume_gesture: VolumeGesture,
    music_audio: Option<crate::mixer_audio::Worker>,
    music_audio_state: crate::mixer_audio::MusicState,
    music_gesture: Option<(String, dynamicbar_native_preview::mixer::Target)>,
    demo_music_volume: u8,
    demo_music_muted: bool,
    wheel: dynamicbar_native_preview::volume::Wheel,
    volume_hud: bool,
    seek_gesture: Option<dynamicbar_native_preview::seek::SeekTarget>,
    demo: bool,
    interactive: bool,
    motion: Motion,
    target: f32,
    frame_at: Option<Instant>,
    compact_resize: dynamicbar_native_preview::state::CompactResize,
    resize_at: Option<Instant>,
    resize_dock: Dock,
    frame_clock: Option<crate::frame_clock::FrameClock>,
    handoff: crate::handoff::Handoff,
    pinned: bool,
    pointer_inside: bool,
    pointer_left_at: Option<Instant>,
    menu_active: bool,
    reduce_motion: bool,
    full: bool,
    focus_when_open: bool,
    layout: Option<(Bounds, u32)>,
    monitor: HMONITOR,
    dpi: u32,
    clock: String,
    weather: crate::weather_provider::Client,
    playhead_timer: bool,
    shelf: ShelfUi,
    lyric_worker: Option<crate::lyrics_provider::Worker>,
    lyric_song: Option<Song>,
    lyrics: Option<Arc<Lyrics>>,
    lyric_line: Option<String>,
    lyric_index: Option<usize>,
    lyric_status: &'static str,
    lyric_pending: bool,
    lyric_retry: dynamicbar_native_preview::lyrics::LookupRetry,
    lyric_timing: dynamicbar_native_preview::lyrics::Timing,
    lyric_timings: dynamicbar_native_preview::lyrics::TimingHistory,
    lyric_timer: bool,
    reminders: dynamicbar_native_preview::reminders::Notices,
    reminder_alert: Option<String>,
    reminder_count: usize,
    trace_motion: bool,
    traced_frames: u16,
    drop_target: Option<crate::drag_drop::Registration>,
    open_message: u32,
    hotkeys: Option<crate::hotkeys::Hotkeys>,
}

impl Drop for App {
    fn drop(&mut self) {
        self.hotkeys = None;
        self.drop_target = None;
    }
}

impl App {
    fn new(
        hwnd: HWND,
        instance: HINSTANCE,
        options: &Options,
        loaded: std::io::Result<dynamicbar_native_preview::shelf::Shelf>,
        profile: &std::path::Path,
    ) -> Result<Self> {
        let renderer = Renderer::new()?;
        let controls = Controls::new(hwnd, instance)?;
        let tray = (!options.self_check && options.render_previews.is_none())
            .then(|| Tray::new(hwnd, instance))
            .transpose()?;
        let shelf = ShelfUi::new(hwnd, instance, loaded)?;
        let view = if shelf.section == Section::Shelf {
            View::Shelf
        } else {
            View::Music
        };
        let time_panel = crate::time_panel::TimePanel::new(hwnd, instance)?;
        let drop_target = crate::drag_drop::Registration::new(
            hwnd,
            controls.handles().into_iter().chain(shelf.handles()),
        )?;
        unsafe {
            DragAcceptFiles(hwnd, true);
        }
        let worker = (!options.demo)
            .then(|| Worker::start(hwnd))
            .transpose()
            .map_err(Error::from)?;
        let loaded_preferences = Preferences::load(profile);
        let preferences_problem = loaded_preferences.is_err();
        let preferences = loaded_preferences.unwrap_or_else(|_| Preferences {
            lyrics_enabled: false,
            ..Preferences::default()
        });
        crate::controls::set_reduce_motion(
            preferences.effective_reduce_motion(prefers_reduced_motion()),
        );
        let loaded_countdown = dynamicbar_native_preview::countdown::Countdown::load(profile);
        let countdown_problem = loaded_countdown.is_err();
        let countdown = loaded_countdown.unwrap_or_default();
        let loaded_positions = Positions::load(profile);
        let loaded_vertical = Positions::load(&profile.join("vertical-position"));
        let loaded_docks = Positions::load(&profile.join("dock-position"));
        let position_problem = loaded_positions.is_err()
            || loaded_vertical.is_err()
            || match &loaded_docks {
                Ok(positions) => positions.values().any(|v| Dock::from_code(v).is_none()),
                Err(_) => true,
            };
        let positions = loaded_positions.unwrap_or_default();
        let vertical_positions = loaded_vertical.unwrap_or_default();
        let docks = loaded_docks.unwrap_or_default();
        let monitor = remembered_monitor(positions.last())
            .unwrap_or_else(|| unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) });
        Ok(Self {
            view,
            automatic_view: false,
            notice_animating: false,
            time_panel,
            copies_panel: None,
            notices_panel: None,
            mixer_panel: None,
            mixer_active: false,
            mixer_return_focus: None,
            sampler: Default::default(),
            system_sample: None,
            system_timer: false,
            transition_panel: None,
            transition_revision: 0,
            glow_motion: Default::default(),
            positions,
            vertical_positions,
            docks,
            position_problem,
            position_drag: None,
            position_error: None,
            countdown,
            countdown_problem,
            countdown_notice: None,
            copy_feedback: Default::default(),
            update_checker: None,
            update_available: None,
            update_notice_until: None,
            hwnd,
            controls,
            renderer,
            halo_timer: false,
            preferences,
            preferences_directory: profile.into(),
            preferences_problem,
            fullscreen_hidden: false,
            snooze: Default::default(),
            visibility_timer: false,
            edge_hint: None,
            auto_hidden: false,
            auto_hide_since: None,
            tray,
            taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
            worker,
            data: if options.demo {
                Snapshot::demo()
            } else {
                Snapshot::default()
            },
            volume_gesture: VolumeGesture::default(),
            music_audio: None,
            music_audio_state: Default::default(),
            music_gesture: None,
            demo_music_volume: 38,
            demo_music_muted: false,
            wheel: Default::default(),
            volume_hud: false,
            seek_gesture: None,
            demo: options.demo,
            interactive: !options.self_check && options.render_previews.is_none(),
            motion: Motion::default(),
            target: 0.0,
            frame_at: None,
            compact_resize: Default::default(),
            resize_at: None,
            resize_dock: Dock::Top,
            frame_clock: if options.self_check || options.render_previews.is_some() {
                None
            } else {
                crate::frame_clock::FrameClock::new().ok()
            },
            handoff: crate::handoff::Handoff::new(hwnd)?,
            pinned: false,
            pointer_inside: false,
            pointer_left_at: None,
            menu_active: false,
            reduce_motion: preferences.effective_reduce_motion(prefers_reduced_motion()),
            full: false,
            focus_when_open: false,
            layout: None,
            monitor,
            dpi: unsafe { GetDpiForWindow(hwnd) }.max(96),
            clock: String::new(),
            weather: crate::weather_provider::Client::new(profile),
            playhead_timer: false,
            shelf,
            lyric_worker: if options.demo {
                None
            } else {
                crate::lyrics_provider::Worker::new().ok()
            },
            lyric_song: None,
            lyrics: None,
            lyric_line: None,
            lyric_index: None,
            lyric_status: "Sin letra sincronizada",
            lyric_pending: false,
            lyric_retry: Default::default(),
            lyric_timing: Default::default(),
            lyric_timings: Default::default(),
            lyric_timer: false,
            reminders: Default::default(),
            reminder_alert: None,
            reminder_count: 0,
            trace_motion: options.trace_motion,
            traced_frames: 0,
            drop_target: Some(drop_target),
            open_message: dynamicbar_native_preview::instance::open_message(options.demo),
            hotkeys: None,
        })
    }

    fn select_view(&mut self, view: View) {
        self.automatic_view = false;
        self.mixer_active = false;
        self.mixer_return_focus = None;
        if let Some(panel) = &self.mixer_panel {
            panel.show(false);
        }
        if let Some(panel) = &self.copies_panel {
            panel.show(false);
        }
        if let Some(panel) = &self.notices_panel {
            panel.show(false);
        }
        self.view = view;
        self.configure_capture();
        self.transition_panel = None;
        if view == View::Music {
            self.shelf.set_section(Section::Music);
        }
        if view == View::Shelf {
            self.shelf.set_section(Section::Shelf);
        }
        if view == View::Copies && self.copies_panel.is_none() {
            self.copies_panel = crate::clipboard_ui::embedded(self.hwnd, self.demo).ok();
        }
        if view == View::Notices && self.notices_panel.is_none() {
            self.notices_panel = crate::notification_ui::embedded(self.hwnd, self.demo).ok();
        }
        unsafe {
            let _ = KillTimer(Some(self.hwnd), SYSTEM_TIMER);
            if view == View::System {
                self.sampler = Default::default();
                self.system_sample = self.sampler.sample().ok();
                self.system_timer = false;
            }
        }
        self.layout = None;
        self.repaint();
    }

    fn prepare_general(&mut self) {
        if self.target == 0.0 {
            let view =
                View::for_playback(self.data.track.as_ref().is_some_and(|track| track.playing));
            self.select_view(view);
            self.automatic_view = true;
        }
    }
    fn compact_view_at(&self, point: POINT) -> Option<View> {
        if self.full
            || self.target != 0.0
            || self.current_dock() != Dock::Top
            || self.data.track.is_none()
            || self.volume_hud
            || self.reminder_alert.is_some()
            || self
                .countdown_notice
                .is_some_and(|until| Instant::now() < until)
            || self.copy_feedback.current(Instant::now()).is_some()
            || self.update_hint_visible()
            || crate::notification_ui::summary().1.is_some()
        {
            return None;
        }
        let (bounds, dpi) = self.layout?;
        if point.y < scale(4, dpi) || point.y > scale(36, dpi) {
            return None;
        }
        if (scale(24, dpi)..=scale(60, dpi)).contains(&point.x) {
            return Some(View::Music);
        }
        let unread = crate::notification_ui::summary().0 > 0;
        let width = (i64::from(bounds.width) * 96 / i64::from(dpi.max(96))) as i32;
        let (left, right) = dynamicbar_native_preview::activity::clock_bounds(width, unread);
        (point.x >= scale(left, dpi) && point.x <= scale(right, dpi)).then_some(View::System)
    }
    fn open_general(&mut self, animate: bool) {
        self.prepare_general();
        self.open(animate);
    }
    fn activity_caption(&self) -> Option<String> {
        if self.view == View::Music
            && !self.mixer_active
            && let (_, Some((app, title)), _) = crate::notification_ui::summary()
        {
            return Some(format!("Notificación · {app} · {title}"));
        }
        dynamicbar_native_preview::activity::caption(
            self.countdown,
            self.reminder_count,
            dynamicbar_native_preview::reminders::unix_now(),
        )
    }

    fn notice_motion(&self) -> Option<f32> {
        if self.reduce_motion
            || self.preferences.concentration
            || self.fullscreen_hidden
            || self.full
            || self.target == 1.0
            || self.position_drag.is_some()
        {
            return None;
        }
        crate::notification_ui::preview_started().and_then(|started| {
            dynamicbar_native_preview::feedback::notice_pulse(started.elapsed())
        })
    }

    fn close_mixer(&mut self) -> bool {
        if !self.mixer_active {
            return false;
        }
        let origin = self.mixer_return_focus.take();
        self.select_view(self.view);
        if self.interactive
            && !self.fullscreen_hidden
            && unsafe { GetForegroundWindow() } == self.hwnd
        {
            if let Some(origin) = origin.filter(|origin| unsafe {
                IsChild(self.hwnd, *origin).as_bool()
                    && IsWindowVisible(*origin).as_bool()
                    && IsWindowEnabled(*origin).as_bool()
            }) {
                let _ = unsafe { SetFocus(Some(origin)) };
            } else {
                self.focus_view();
            }
        }
        true
    }
    fn open_mixer(&mut self) -> Result<()> {
        if self.mixer_active {
            self.focus_view();
            return Ok(());
        }
        if !matches!(self.view, View::Music | View::System) {
            self.select_view(View::Music);
        }
        self.music_audio = None;
        self.music_audio_state = Default::default();
        self.music_gesture = None;
        if self.mixer_panel.is_none() {
            self.mixer_panel = Some(crate::mixer_ui::embedded(self.hwnd, self.demo)?);
        }
        self.mixer_return_focus = unsafe {
            let focus = GetFocus();
            IsChild(self.hwnd, focus).as_bool().then_some(focus)
        };
        self.mixer_active = true;
        self.transition_panel = None;
        self.layout = None;
        self.open(true);
        self.repaint();
        if self.interactive
            && let Some(panel) = &self.mixer_panel
        {
            panel.focus_first();
        }
        Ok(())
    }

    fn schedule_system(&mut self) {
        let needed =
            self.view == View::System && !self.mixer_active && self.full && !self.fullscreen_hidden;
        if needed && !self.system_timer {
            self.sampler = Default::default();
            self.system_sample = self.sampler.sample().ok();
            self.system_timer = unsafe { SetTimer(Some(self.hwnd), SYSTEM_TIMER, 1000, None) } != 0;
        } else if !needed && self.system_timer {
            let _ = unsafe { KillTimer(Some(self.hwnd), SYSTEM_TIMER) };
            self.system_timer = false;
        }
    }

    fn focus_view(&self) {
        if !self.interactive
            || self.fullscreen_hidden
            || unsafe { GetForegroundWindow() } != self.hwnd
        {
            return;
        }
        if self.mixer_active
            && let Some(panel) = &self.mixer_panel
        {
            panel.focus_first();
            return;
        }
        match self.view {
            View::Shelf => self.shelf.focus(),
            View::Copies => {
                if let Some(panel) = &self.copies_panel {
                    panel.focus_search();
                }
            }
            View::Notices => {
                if let Some(panel) = &self.notices_panel {
                    panel.focus_search();
                }
            }
            View::Music => self.controls.focus_first(),
            View::System => self.controls.focus_home(),
            View::Time => self.time_panel.focus_entry(),
        }
    }

    fn current_dock(&self) -> Dock {
        monitor_position(self.monitor)
            .ok()
            .and_then(|(_, key)| Dock::from_code(self.docks.get_or(&key, 0)))
            .unwrap_or_default()
    }

    fn update_hint_visible(&self) -> bool {
        self.target == 0.0
            && self
                .update_notice_until
                .is_some_and(|until| Instant::now() < until)
            && !self.preferences.concentration
            && !self.fullscreen_hidden
            && self.reminder_alert.is_none()
            && !self.volume_hud
            && self.countdown_notice.is_none()
            && self.copy_feedback.current(Instant::now()).is_none()
            && crate::notification_ui::summary().1.is_none()
    }
    fn update_found(&mut self, version: String) {
        if self.update_available.as_ref() == Some(&version) {
            return;
        }
        crate::updates::set_available(Some(&version));
        self.update_available = Some(version.clone());
        if self.preferences.allow_notice(self.target == 1.0) && !self.fullscreen_hidden {
            self.update_notice_until = Some(Instant::now() + std::time::Duration::from_secs(5));
            if unsafe { SetTimer(Some(self.hwnd), UPDATE_NOTICE_TIMER, 5000, None) } == 0 {
                self.update_notice_until = None;
            }
        }
        let _ = crate::dialog_theme::accessible_name(
            self.hwnd,
            controls::QUICK_CONTROLS as i32,
            &format!("Ajustes · Nunvi {version} disponible"),
        );
        self.repaint();
    }

    fn expanded_size(&self) -> (i32, i32) {
        let wanted = self.preferences.compact_size.expanded();
        let available = monitor_position(self.monitor)
            .map(|(bounds, _)| {
                ((i64::from(bounds.width.max(1)) * 96 / i64::from(self.dpi.max(96))) as i32).max(1)
            })
            .unwrap_or(wanted.0);
        (wanted.0.min(available), wanted.1)
    }

    fn build_transition_panel(&mut self) -> Result<()> {
        self.renderer.set_notice_attention(0.0);
        self.renderer.set_accent(self.preferences.accent);
        self.renderer
            .set_color_spread(self.preferences.color_spread);
        self.renderer
            .set_glow_visible(self.preferences.glow_visible);
        self.renderer.set_compact_motion(
            !self.reduce_motion
                && self.motion.progress == 0.0
                && self.target == 0.0
                && !self.fullscreen_hidden
                && self.current_dock() == Dock::Top
                && self.data.track.as_ref().is_some_and(|t| t.playing),
        );
        self.renderer
            .set_corner_rounding(self.preferences.corner_rounding);
        self.renderer
            .set_notice_logo(crate::notification_ui::preview_logo());
        self.renderer.set_music_volume(self.music_snapshot().volume);
        self.renderer.set_mixer(self.mixer_active);
        let dock = self.current_dock();
        self.renderer.set_dock(dock);
        self.controls.set_dock(dock);
        let dpi = self.dpi;
        let expanded = self.expanded_size();
        let width = scale(expanded.0, dpi);
        let height = scale(expanded.1, dpi);
        let music_data = self.music_snapshot();
        let lyric = crate::lyric_view::Content::from_snapshot(
            &self.data,
            self.lyrics.as_deref(),
            self.lyric_timing,
            self.lyric_pending,
            self.lyric_retry.waiting(),
            self.lyric_status,
        );
        let activity = self.activity_caption();
        controls::capture_controls(|| {
            self.controls.layout(width, height, dpi);
            self.controls.sync(
                &music_data,
                true,
                true,
                self.view != View::Music || self.mixer_active,
                Some(lyric),
                false,
            );
            self.controls
                .sync_home(&self.data, self.view == View::System && !self.mixer_active);
            self.controls.sync_weather(self.weather.city());
            self.controls.select_view(self.view);
            self.shelf.layout(width, dpi);
            self.shelf
                .visibility_for(true, true, self.view == View::Shelf);
            self.shelf.select_view(self.view);
            self.time_panel.layout(width, height, dpi);
            self.time_panel.show(self.view == View::Time);
            self.time_panel.sync(
                &self.countdown,
                dynamicbar_native_preview::reminders::unix_now(),
                self.countdown_problem,
            );
            self.controls.sync_activity(
                activity.as_deref(),
                self.view == View::Music && !self.mixer_active,
            );
        });
        let surface = self.renderer.paint(Frame {
            view: self.view,
            time: self.countdown,
            time_remaining: if self.countdown.phase
                == dynamicbar_native_preview::countdown::Phase::Idle
            {
                self.time_panel.selected_seconds()
            } else {
                self.countdown
                    .remaining(dynamicbar_native_preview::reminders::unix_now())
            },
            system: self.system_sample,
            transition: None,
            notification_preview: None,
            notification_count: 0,
            copy_feedback: None,
            concentration: self.preferences.concentration,
            countdown_label: None,
            countdown_notice: false,
            width,
            height,
            dpi,
            full: true,
            data: &self.data,
            clock: &self.clock,
            demo: self.demo,
            shelf: self.view == View::Shelf,
            shelf_count: self.shelf.visible_count(),
            shelf_unavailable: self.shelf.store.is_none(),
            shelf_searching: self.shelf.searching,
            shelf_composing: self.shelf.composing || self.shelf.is_editing(),
            volume_hud: false,
            field_focus: 0,
            shelf_has_query: self.shelf.has_query(),
            shelf_view: self.shelf.view,
            lyric_line: self.lyric_line.as_deref(),
            reminder_alert: None,
            reminder_count: self.reminder_count,
            seek_preview: None,
        })?;
        unsafe {
            SetPropW(
                self.hwnd,
                controls::BACKDROP,
                Some(windows::Win32::Foundation::HANDLE(surface.dc.0)),
            )?;
        }
        let mut output = crate::draw::Surface::copy_of(surface)?;
        for handle in self
            .controls
            .handles()
            .into_iter()
            .chain(self.shelf.handles())
            .chain(self.time_panel.handles())
        {
            if !controls::capture_visible(handle) {
                continue;
            }
            unsafe {
                let mut rect = RECT::default();
                GetWindowRect(handle, &mut rect)?;
                let mut point = POINT {
                    x: rect.left,
                    y: rect.top,
                };
                let _ = ScreenToClient(self.hwnd, &mut point);
                let saved = SaveDC(output.dc);
                let _ = SetViewportOrgEx(output.dc, point.x, point.y, None);
                IntersectClipRect(
                    output.dc,
                    0,
                    0,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                );
                let id = GetDlgCtrlID(handle) as u32;
                if self.controls.is_button(handle)
                    || self.shelf.is_button(handle)
                    || (1100..=1111).contains(&id)
                {
                    controls::draw_button(
                        &windows::Win32::UI::Controls::DRAWITEMSTRUCT {
                            CtlType: windows::Win32::UI::Controls::ODT_BUTTON,
                            CtlID: id,
                            hwndItem: handle,
                            hDC: output.dc,
                            rcItem: RECT {
                                right: rect.right - rect.left,
                                bottom: rect.bottom - rect.top,
                                ..Default::default()
                            },
                            itemState: if IsWindowEnabled(handle).as_bool() {
                                windows::Win32::UI::Controls::ODS_DEFAULT
                            } else {
                                windows::Win32::UI::Controls::ODS_DISABLED
                            },
                            ..Default::default()
                        },
                        self.data.track.as_ref().is_some_and(|track| track.playing),
                    );
                } else {
                    let font = SendMessageW(handle, WM_GETFONT, None, None);
                    if font.0 != 0 {
                        SelectObject(output.dc, HGDIOBJ(font.0 as *mut _));
                    }
                    SendMessageW(
                        handle,
                        WM_PRINTCLIENT,
                        Some(WPARAM(output.dc.0 as usize)),
                        Some(LPARAM(PRF_CLIENT as isize)),
                    );
                }
                let _ = RestoreDC(output.dc, saved);
            }
        }
        let child = if self.mixer_active {
            self.mixer_panel.as_mut().map(|panel| {
                let _ = panel.layout(width, height, dpi);
                panel.hwnd()
            })
        } else {
            match self.view {
                View::Copies => self.copies_panel.as_mut().map(|panel| {
                    let _ = panel.layout(width, height, dpi);
                    panel.hwnd()
                }),
                View::Notices => self.notices_panel.as_mut().map(|panel| {
                    let _ = panel.layout(width, height, dpi);
                    panel.hwnd()
                }),
                _ => None,
            }
        };
        if let Some(child) = child {
            unsafe {
                let saved = SaveDC(output.dc);
                let _ = SetViewportOrgEx(
                    output.dc,
                    scale(32, dpi),
                    scale(if self.mixer_active { 62 } else { 64 }, dpi),
                    None,
                );
                SendMessageW(
                    child,
                    WM_PRINT,
                    Some(WPARAM(output.dc.0 as usize)),
                    Some(LPARAM(
                        (PRF_CLIENT | PRF_CHILDREN | PRF_ERASEBKGND) as isize,
                    )),
                );
                let _ = RestoreDC(output.dc, saved);
            }
        }
        for pixel in output.pixels_mut().chunks_exact_mut(4) {
            pixel[3] = 255;
        }
        self.transition_revision = self.transition_revision.wrapping_add(1);
        self.transition_panel = Some(output);
        self.layout = None;
        Ok(())
    }

    fn render(&mut self) -> Result<()> {
        self.renderer.set_weather(self.weather.displayed());
        self.renderer.set_compact_motion(
            !self.reduce_motion
                && self.motion.progress == 0.0
                && self.target == 0.0
                && !self.fullscreen_hidden
                && self.current_dock() == Dock::Top
                && self.data.track.as_ref().is_some_and(|t| t.playing),
        );
        self.renderer
            .set_corner_rounding(self.preferences.corner_rounding);
        self.renderer
            .set_notice_logo(crate::notification_ui::preview_logo());
        self.renderer.set_music_volume(self.music_snapshot().volume);
        self.renderer.set_mixer(self.mixer_active);
        self.renderer.set_glow_phase(self.glow_motion.seconds());
        self.renderer.set_accent(self.preferences.accent);
        self.renderer
            .set_color_spread(self.preferences.color_spread);
        self.renderer
            .set_glow_visible(self.preferences.glow_visible);
        crate::notification_ui::suppress(
            !unsafe { IsWindowEnabled(self.hwnd) }.as_bool()
                || self.fullscreen_hidden
                || self.preferences.concentration
                || self.target == 1.0 && (self.view != View::Music || self.mixer_active)
                || self.volume_hud
                || self.reminder_alert.is_some()
                || self.countdown_notice.is_some(),
        );
        let (notice_count, notice_preview, notice_delay) = crate::notification_ui::summary();
        let pulse = self.notice_motion();
        self.renderer.set_notice_attention(pulse.unwrap_or(0.0));
        if pulse.is_some() && !self.notice_animating {
            self.notice_animating = self.schedule_frame(true);
        } else if pulse.is_none() {
            self.notice_animating = false;
        }
        let now = Instant::now();
        if !self.allow_copy_feedback() || notice_preview.is_some() {
            self.copy_feedback.dismiss();
        }
        let copy_feedback = self.copy_feedback.current(now);
        let update_hint = self.update_hint_visible();
        self.renderer
            .set_update(self.update_available.as_deref(), update_hint);
        if copy_feedback.is_none() {
            self.clear_copy_feedback();
        }
        unsafe {
            let _ = KillTimer(Some(self.hwnd), NOTICE_TIMER);
            if let Some(delay) = notice_delay {
                SetTimer(Some(self.hwnd), NOTICE_TIMER, delay, None);
            }
        }
        if self.fullscreen_hidden {
            if let Some(panel) = &self.mixer_panel {
                panel.show(false);
            }
            self.handoff.finish();
            self.schedule_system();
            return Ok(());
        }
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        unsafe {
            if !GetMonitorInfoW(self.monitor, &mut info).as_bool() {
                self.monitor = MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST);
                GetMonitorInfoW(self.monitor, &mut info).ok()?;
            }
        }
        let work = Bounds {
            x: info.rcWork.left,
            y: info.rcWork.top,
            width: info.rcWork.right - info.rcWork.left,
            height: info.rcWork.bottom - info.rcWork.top,
        };
        let dock = self.current_dock();
        self.renderer.set_dock(dock);
        self.controls.set_dock(dock);
        let mut base = dock.size(
            self.data.track.is_some()
                || self.reminder_count > 0
                || self.countdown.phase != dynamicbar_native_preview::countdown::Phase::Idle
                || notice_count > 0
                || copy_feedback.is_some()
                || update_hint
                || self.weather.displayed().is_some(),
            self.preferences.compact_size,
            0.0,
        );
        if dock == Dock::Top
            && self.data.track.is_none()
            && self.weather.displayed().is_some()
            && notice_count > 0
        {
            // Keep clock/weather centered with enough room for the bell on small sizes.
            base.0 = base.0.max(296.0);
        }
        self.compact_resize.retarget(
            base,
            !self.reduce_motion
                && self.motion.progress < 1.0
                && self.position_drag.is_none()
                && self.resize_dock == dock,
        );
        self.resize_dock = dock;
        if self.compact_resize.active()
            && (self.resize_at.is_none()
                || self.frame_at.is_none()
                    && self
                        .frame_clock
                        .as_ref()
                        .and_then(|clock| clock.handle())
                        .is_none())
        {
            self.resize_at.get_or_insert_with(Instant::now);
            if !self.schedule_frame(true) {
                self.compact_resize.retarget(base, false);
                self.resize_at = None;
            }
        }
        if !self.compact_resize.active() {
            self.resize_at = None;
        }
        let compact = self.compact_resize.current();
        let p = self.motion.progress.clamp(0.0, 1.0);
        let p = p * p * (3.0 - 2.0 * p);
        let expanded = self.expanded_size();
        let (width, height) = (
            compact.0 + (expanded.0 as f32 - compact.0) * p,
            compact.1 + (expanded.1 as f32 - compact.1) * p,
        );
        let dpi = self.dpi;
        let px = |dip| scale(dip, dpi);
        let work = if dock == Dock::Top {
            position::inset_work_area(work, px(expanded.0), px(32))
        } else {
            work
        };
        let key = monitor_position(self.monitor)?.1;
        let bounds = dock.place(
            work,
            px(width.round() as i32),
            px(height.round() as i32),
            self.positions.get(&key),
            self.vertical_positions.get_or(&key, 0),
        );
        let expanded_bounds = dock.place(
            work,
            px(expanded.0),
            px(expanded.1),
            self.positions.get(&key),
            self.vertical_positions.get_or(&key, 0),
        );
        let content_offset =
            dock.content_offset(bounds, expanded_bounds, dpi, self.motion.progress);
        let full = self.target == 1.0 && self.motion.progress == 1.0;
        let layered =
            unsafe { GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) } & WS_EX_LAYERED.0 as isize != 0;
        let changed_style = self.full != full || layered == full;
        let new_geometry = changed_style || self.layout != Some((bounds, dpi));
        let countdown_label = (self.countdown.phase
            != dynamicbar_native_preview::countdown::Phase::Idle)
            .then(|| {
                self.countdown
                    .label(dynamicbar_native_preview::reminders::unix_now())
            });
        let frame = Frame {
            view: self.view,
            time: self.countdown,
            time_remaining: if self.countdown.phase
                == dynamicbar_native_preview::countdown::Phase::Idle
            {
                self.time_panel.selected_seconds()
            } else {
                self.countdown
                    .remaining(dynamicbar_native_preview::reminders::unix_now())
            },
            system: self.system_sample,
            transition: self.transition_panel.as_ref().map(|snapshot| {
                (
                    self.transition_revision,
                    snapshot,
                    self.motion.progress,
                    content_offset,
                )
            }),
            notification_preview: notice_preview
                .as_ref()
                .map(|(app, title)| (app.as_str(), title.as_str())),
            notification_count: notice_count,
            copy_feedback,
            concentration: self.preferences.concentration,
            shelf_unavailable: self.shelf.store.is_none(),
            countdown_label: countdown_label.as_deref(),
            countdown_notice: self
                .countdown_notice
                .is_some_and(|until| Instant::now() < until),
            width: bounds.width,
            height: bounds.height,
            dpi,
            full,
            data: &self.data,
            clock: &self.clock,
            demo: self.demo,
            shelf: self.view == View::Shelf,
            shelf_count: self.shelf.visible_count(),
            shelf_searching: self.shelf.searching,
            shelf_composing: self.shelf.composing || self.shelf.is_editing(),
            volume_hud: self.volume_hud,
            field_focus: unsafe { GetDlgCtrlID(GetFocus()) } as u32,
            shelf_has_query: self.shelf.has_query(),
            shelf_view: self.shelf.view,
            lyric_line: self.lyric_line.as_deref(),
            reminder_alert: self.reminder_alert.as_deref(),
            reminder_count: self.reminder_count,
            seek_preview: self.seek_gesture.and_then(|target| {
                target
                    .finish(
                        self.data.track.as_ref().and_then(|t| t.seek_target()),
                        self.controls.seek_value(),
                    )
                    .map(|absolute| (i128::from(absolute) - i128::from(target.start)) as u64)
            }),
        };
        let surface = if self.frame_at.is_some()
            || self.compact_resize.active()
            || (self.motion.progress > 0.0 && self.motion.progress < 1.0)
        {
            self.renderer
                .paint_animation(frame, px(expanded.0), px(expanded.1))?
        } else {
            self.renderer.paint(frame)?
        };

        unsafe {
            SetPropW(
                self.hwnd,
                controls::BACKDROP,
                Some(windows::Win32::Foundation::HANDLE(surface.dc.0)),
            )?;
        }
        let _opening_frame = OpeningFrame(self.hwnd);
        if full
            && changed_style
            && let Some(snapshot) = &self.transition_panel
        {
            unsafe {
                SetPropW(
                    self.hwnd,
                    OPENING_FRAME,
                    Some(windows::Win32::Foundation::HANDLE(snapshot.dc.0)),
                )?;
            }
        }
        if changed_style {
            let completed = if full {
                self.transition_panel.as_ref().unwrap_or(surface)
            } else {
                surface
            };
            self.handoff.cover(
                completed,
                bounds,
                dpi,
                dock,
                self.preferences.corner_rounding,
            )?;
        }
        if full && new_geometry {
            unsafe {
                let points: Vec<_> = dock
                    .outline_rounded(
                        bounds.width as f32 * 96.0 / dpi as f32,
                        bounds.height as f32 * 96.0 / dpi as f32,
                        self.preferences.corner_rounding,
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
                    return Err(Error::from_thread());
                }
            }
        }
        if changed_style {
            unsafe {
                let style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
                let layered = WS_EX_LAYERED.0 as isize;
                SetWindowLongPtrW(
                    self.hwnd,
                    GWL_EXSTYLE,
                    if full {
                        (style & !layered) | WS_EX_COMPOSITED.0 as isize
                    } else {
                        (style | layered) & !(WS_EX_COMPOSITED.0 as isize)
                    },
                );
                if !full {
                    self.controls
                        .sync(&self.data, false, false, false, None, false);
                    self.shelf.visibility(false, false);
                }
            }
        }
        if full {
            if new_geometry {
                unsafe {
                    SetWindowPos(
                        self.hwnd,
                        Some(HWND_TOPMOST),
                        bounds.x,
                        bounds.y,
                        bounds.width,
                        bounds.height,
                        SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_NOREDRAW,
                    )?;
                }
                self.controls.layout(bounds.width, bounds.height, dpi);
            }
            if new_geometry || self.shelf.needs_layout() {
                self.shelf.layout(bounds.width, dpi);
            }
            let music_data = self.music_snapshot();
            let lyric_panel = crate::lyric_view::Content::from_snapshot(
                &self.data,
                self.lyrics.as_deref(),
                self.lyric_timing,
                self.lyric_pending,
                self.lyric_retry.waiting(),
                self.lyric_status,
            );
            self.controls.sync(
                &music_data,
                full,
                bounds.width >= px(560) && bounds.height >= px(348),
                self.view != View::Music || self.mixer_active,
                Some(lyric_panel),
                self.seek_gesture.is_some(),
            );
            if self.controls.lyrics_animating()
                && self.frame_at.is_none()
                && self
                    .frame_clock
                    .as_ref()
                    .and_then(|clock| clock.handle())
                    .is_none()
                && !self.schedule_frame(true)
            {
                self.controls.stop_lyrics();
            }
            let activity = self.activity_caption();
            self.controls.sync_activity(
                activity.as_deref(),
                self.view == View::Music
                    && !self.mixer_active
                    && bounds.width >= px(560)
                    && bounds.height >= px(348),
            );
            self.shelf.visibility_for(
                full,
                bounds.width >= px(560) && bounds.height >= px(348),
                self.view == View::Shelf,
            );
            self.controls.sync_weather(self.weather.city());
            self.controls.select_view(self.view);
            self.shelf.select_view(self.view);
            if new_geometry {
                self.time_panel.layout(bounds.width, bounds.height, dpi);
            }
            self.time_panel.show(self.view == View::Time);
            self.time_panel.sync(
                &self.countdown,
                dynamicbar_native_preview::reminders::unix_now(),
                self.countdown_problem,
            );
            if let Some(panel) = &mut self.copies_panel {
                if new_geometry {
                    panel.layout(bounds.width, bounds.height, dpi)?;
                }
                panel.show(self.view == View::Copies);
            }
            if let Some(panel) = &mut self.notices_panel {
                if new_geometry {
                    panel.layout(bounds.width, bounds.height, dpi)?;
                }
                panel.show(self.view == View::Notices);
            }
            if let Some(panel) = &mut self.mixer_panel {
                if new_geometry {
                    panel.layout(bounds.width, bounds.height, dpi)?;
                }
                panel.show(self.mixer_active);
            }
            if self.focus_when_open {
                self.focus_when_open = false;
                self.focus_view();
            }
            unsafe {
                RedrawWindow(
                    Some(self.hwnd),
                    None,
                    None,
                    RDW_INVALIDATE
                        | RDW_ALLCHILDREN
                        | if changed_style {
                            RDW_UPDATENOW
                        } else {
                            REDRAW_WINDOW_FLAGS(0)
                        }
                        | if new_geometry {
                            RDW_ERASE
                        } else {
                            REDRAW_WINDOW_FLAGS(0)
                        },
                )
                .ok()?;
            }
        } else {
            if let Some(panel) = &self.mixer_panel {
                panel.show(false);
            }
            self.time_panel.show(false);
            if let Some(panel) = &self.copies_panel {
                panel.show(false);
            }
            if let Some(panel) = &self.notices_panel {
                panel.show(false);
            }
            let destination = POINT {
                x: bounds.x,
                y: bounds.y,
            };
            let size = SIZE {
                cx: bounds.width,
                cy: bounds.height,
            };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
                ..Default::default()
            };
            unsafe {
                UpdateLayeredWindow(
                    self.hwnd,
                    None,
                    Some(&destination),
                    Some(&size),
                    Some(surface.dc),
                    Some(&POINT::default()),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                )?;
                if changed_style {
                    let _ = SetWindowRgn(self.hwnd, None, false);
                }
            }
        }
        self.controls.notification_tip(
            bounds.width,
            bounds.height,
            dpi,
            dock != Dock::Top,
            notice_count,
            !full && (notice_count > 0 || dock != Dock::Top),
        );
        self.controls.sync_home(
            &self.data,
            full && self.view == View::System && !self.mixer_active,
        );
        self.full = full;
        self.layout = Some((bounds, dpi));
        self.schedule_system();
        self.schedule_music_audio();
        let animate = self.preferences.animate_glow(
            self.frame_at.is_some(),
            self.data.track.as_ref().is_some_and(|track| track.playing),
            self.reduce_motion,
        );
        let glow_active = animate && self.preferences.glow_visible;
        if glow_active && !self.halo_timer {
            self.halo_timer = unsafe { SetTimer(Some(self.hwnd), HALO_TIMER, 67, None) } != 0;
        } else if !glow_active && self.halo_timer {
            let _ = unsafe { KillTimer(Some(self.hwnd), HALO_TIMER) };
            self.halo_timer = false;
        }
        unsafe {
            if self.renderer.compact_scroll_active() {
                SetTimer(Some(self.hwnd), LYRIC_SCROLL_TIMER, 16, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), LYRIC_SCROLL_TIMER);
            }
        }
        self.schedule_playhead();
        self.schedule_lyrics();
        if self.trace_motion && self.frame_at.is_some() && self.traced_frames < 96 {
            self.traced_frames += 1;
            eprintln!(
                "motion frame progress={:.5} width={} height={}",
                self.motion.progress, bounds.width, bounds.height
            );
        }
        self.handoff.finish();
        Ok(())
    }

    fn configure_capture(&mut self) {
        if self.demo || !self.interactive {
            return;
        }
        let _ =
            crate::clipboard_ui::configure_capture(self.hwnd, self.preferences.clipboard_enabled);
        if self.preferences.notifications_enabled && self.notices_panel.is_none() {
            self.notices_panel = crate::notification_ui::embedded(self.hwnd, false).ok();
        }
        if let Some(panel) = &self.notices_panel {
            panel.set_privacy(self.preferences.notifications_private);
            panel.configure_capture(
                self.preferences.notifications_enabled,
                self.view == View::Notices,
            );
        }
    }

    fn apply_preferences(&mut self, preferences: Preferences) {
        self.layout = None;
        self.transition_panel = None;
        self.preferences = preferences;
        self.configure_capture();
        self.update_lyrics();
        self.reduce_motion = preferences.effective_reduce_motion(prefers_reduced_motion());
        crate::controls::set_reduce_motion(self.reduce_motion);
        if self.reduce_motion {
            self.set_target(self.target, false);
        }
        self.preferences_problem = false;
        self.clear_volume_hud();
        if !preferences.hover_preview && !self.pinned {
            let _ = unsafe { KillTimer(Some(self.hwnd), HOVER_TIMER) };
            self.set_target(0.0, true);
        }
        if preferences.concentration {
            let _ = unsafe { KillTimer(Some(self.hwnd), HOVER_TIMER) };
            self.reminders.dismiss();
            self.reminder_alert = None;
            self.countdown_notice = None;
            if !self.pinned {
                self.set_target(0.0, true);
            }
        }
        self.update_reminders(false);
        self.refresh_countdown();
        self.configure_visibility();
        self.repaint();
    }

    fn save_preferences(&mut self, preferences: Preferences) -> bool {
        if preferences.save(&self.preferences_directory).is_err() {
            return false;
        }
        self.apply_preferences(preferences);
        true
    }

    fn configure_visibility(&mut self) {
        let enabled = self.preferences.hide_fullscreen
            || self.preferences.auto_hide
            || self.interactive && !self.demo;
        if enabled {
            self.visibility_timer = unsafe {
                SetTimer(
                    Some(self.hwnd),
                    VISIBILITY_TIMER,
                    if self.preferences.auto_hide { 100 } else { 750 },
                    None,
                )
            } != 0;
        } else if self.visibility_timer {
            let _ = unsafe { KillTimer(Some(self.hwnd), VISIBILITY_TIMER) };
            self.visibility_timer = false;
        }
        self.auto_hide_since = None;
        self.refresh_visibility();
    }

    fn refresh_visibility(&mut self) {
        if self
            .snooze
            .remaining(dynamicbar_native_preview::reminders::unix_now())
            .is_some()
        {
            self.auto_hidden = false;
            self.set_suppressed(true);
            return;
        }
        let fullscreen =
            crate::window_visibility::fullscreen(self.hwnd, self.monitor) == Some(true);
        if self.preferences.hide_fullscreen && fullscreen {
            self.auto_hidden = false;
            self.set_suppressed(true);
            return;
        }
        let protected = self.pinned
            || self.menu_active
            || self.position_drag.is_some()
            || !unsafe { IsWindowEnabled(self.hwnd) }.as_bool()
            || !unsafe { GetCapture() }.0.is_null();
        if !self.preferences.auto_hide || protected {
            self.auto_hidden = false;
            self.auto_hide_since = None;
            self.set_suppressed(false);
            if fullscreen && self.interactive {
                crate::window_visibility::keep_above(self.hwnd);
            }
            return;
        }
        let mut cursor = POINT::default();
        if unsafe { GetCursorPos(&mut cursor) }.is_err() {
            return;
        }
        let Some((bounds, dpi)) = self.layout else {
            return;
        };
        if self.auto_hidden {
            if self
                .current_dock()
                .reveal_hit(bounds, (cursor.x, cursor.y), scale(4, dpi))
            {
                self.auto_hidden = false;
                self.auto_hide_since = None;
                self.set_suppressed(false);
                self.hovered();
            }
        } else {
            if self.fullscreen_hidden {
                self.set_suppressed(false);
            }
            let inside = cursor.x >= bounds.x
                && cursor.x < bounds.x.saturating_add(bounds.width)
                && cursor.y >= bounds.y
                && cursor.y < bounds.y.saturating_add(bounds.height);
            if inside || self.target > 0.0 || self.motion.progress > 0.0 {
                self.auto_hide_since = None;
            } else {
                let since = self.auto_hide_since.get_or_insert_with(Instant::now);
                if since.elapsed().as_millis() >= 650 {
                    self.auto_hidden = true;
                    self.set_suppressed(true);
                }
            }
        }
        if fullscreen && self.interactive {
            if self.auto_hidden {
                if let Some(hint) = &self.edge_hint {
                    hint.keep_above();
                }
            } else {
                crate::window_visibility::keep_above(self.hwnd);
            }
        }
    }

    fn set_suppressed(&mut self, hidden: bool) {
        if (!hidden || !self.auto_hidden)
            && let Some(hint) = &self.edge_hint
        {
            hint.hide();
        }
        if self.fullscreen_hidden == hidden {
            return;
        }
        if self.fullscreen_hidden && !hidden {
            // Consume an expiry while still hidden, so returning does not replay a notice.
            self.refresh_countdown();
        }
        self.fullscreen_hidden = hidden;
        self.clock();
        if hidden {
            if let Some(panel) = &self.mixer_panel {
                panel.show(false);
            }
            self.resize_at = None;
            self.compact_resize
                .retarget(self.compact_resize.current(), false);
            self.clear_copy_feedback();
            self.countdown_notice = None;
            crate::notification_ui::suppress(true);
            self.finish_position_drag(false);
            self.pointer_inside = false;
            self.focus_when_open = false;
            self.clear_volume_hud();
            self.music_audio = None;
            self.music_audio_state = Default::default();
            self.music_gesture = None;
            self.controls.cancel_volume_drag();
            self.volume_gesture.end();
            self.seek_gesture = None;
            self.frame_at = None;
            self.controls.stop_lyrics();
            self.motion.snap(self.target);
            self.lyric_timer = false;
            self.playhead_timer = false;
            unsafe {
                if GetCapture() == self.controls.seek {
                    let _ = SendMessageW(self.controls.seek, WM_CANCELMODE, None, None);
                    let _ = ReleaseCapture();
                }
            }
            unsafe {
                let _ = KillTimer(Some(self.hwnd), HOVER_TIMER);
                let _ = KillTimer(Some(self.hwnd), HALO_TIMER);
                let _ = KillTimer(Some(self.hwnd), LYRIC_TIMER);
                let _ = KillTimer(Some(self.hwnd), PLAYHEAD_TIMER);
                if let Some(clock) = &mut self.frame_clock {
                    clock.stop();
                }
                let _ = KillTimer(Some(self.hwnd), FRAME_TIMER);
                let _ = KillTimer(Some(self.hwnd), NOTICE_TIMER);
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.halo_timer = false;
            self.refresh_countdown();
            if self.auto_hidden && self.interactive {
                if self.edge_hint.is_none() {
                    self.edge_hint = crate::edge_hint::EdgeHint::new(self.hwnd).ok();
                }
                if let (Some(hint), Some((bounds, dpi))) = (&self.edge_hint, self.layout) {
                    let _ = hint.show(bounds, self.current_dock(), dpi);
                }
            }
        } else {
            self.refresh_countdown();
            self.check_lyrics();
            self.layout = None;
            self.update_reminders(false);
            self.repaint();
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            self.repaint();
        }
    }

    fn update_lyrics(&mut self) {
        if !self.preferences.lyrics_enabled {
            if let Some(worker) = &self.lyric_worker {
                worker.cancel();
            }
            self.lyric_song = None;
            self.lyrics = None;
            self.lyric_line = None;
            self.lyric_pending = false;
            self.lyric_retry = Default::default();
            self.lyric_status = "Consultas de letras desactivadas en Ajustes";
            self.schedule_lyrics();
            return;
        }
        let song = self.data.track.as_ref().and_then(|track| {
            let clock = track.timeline.as_ref()?;
            let duration = (clock.position(Instant::now()).1 / 10_000_000) as u32;
            (track.metadata_ready
                && (1..=3600).contains(&duration)
                && track.title.len() <= 512
                && track.artist.len() <= 512
                && clock.sample.updated_utc > 0
                && clock.sample.observed_utc >= clock.sample.updated_utc)
                .then(|| Song {
                    generation: track.generation,
                    title: track.title.clone(),
                    artist: track.artist.clone(),
                    duration,
                })
        });
        if song != self.lyric_song {
            if let Some(worker) = &self.lyric_worker {
                worker.cancel();
            }
            self.lyric_timing = song
                .as_ref()
                .map(|song| self.lyric_timings.get(song))
                .unwrap_or_default();
            self.lyric_song = song.clone();
            self.lyric_retry = Default::default();
            self.lyrics = None;
            self.lyric_line = None;
            self.lyric_pending = false;
            self.lyric_status = "Sin datos suficientes para sincronizar";
            if let Some(song) = song {
                if self.demo {
                    let mut text = String::new();
                    let lines = [
                        "Una línea que acompaña tu música",
                        "Texto fijo, sin desplazamiento",
                        "Solo la línea actual",
                    ];
                    for second in (0..song.duration).step_by(8) {
                        text.push_str(&format!(
                            "[{:02}:{:02}.00]{}\n",
                            second / 60,
                            second % 60,
                            lines[(second / 8) as usize % 3]
                        ));
                    }
                    self.lyrics = Lyrics::parse(&text).map(Arc::new);
                    self.lyric_status = "Letra sintética · demostración";
                } else if let Some(worker) = &self.lyric_worker {
                    worker.request(song);
                    self.lyric_pending = true;
                    self.lyric_status = "Buscando letra sincronizada…";
                } else {
                    self.lyric_status = "No se pudo iniciar el proveedor de letras";
                }
            }
        }
        self.check_lyrics();
    }

    fn update_reminders(&mut self, returning: bool) {
        let now = dynamicbar_native_preview::reminders::unix_now();
        let instant = Instant::now();
        let items: Vec<_> = self
            .shelf
            .store
            .as_ref()
            .map(|s| {
                s.items()
                    .iter()
                    .filter_map(|i| {
                        i.reminder.map(|due| {
                            let label = i
                                .path()
                                .and_then(|p| {
                                    p.file_name().map(|n| n.to_string_lossy().into_owned())
                                })
                                .unwrap_or_else(|| i.value.chars().take(120).collect());
                            (i.id, due, label)
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let count = items.iter().filter(|(_, due, _)| *due <= now).count();
        self.reminder_alert = self.reminders.update(
            &items,
            now,
            instant,
            self.fullscreen_hidden || !self.preferences.allow_notice(self.target == 1.0),
            returning,
        );
        if count != self.reminder_count || returning {
            self.shelf.refresh(None);
        }
        self.reminder_count = count;
        let next = items
            .iter()
            .filter(|(_, due, _)| *due > now)
            .map(|(_, due, _)| (due - now).saturating_mul(1000).min(60_000))
            .min();
        let preview = self
            .reminders
            .remaining(instant)
            .map(|d| d.as_millis().max(1) as u64);
        let delay = next.into_iter().chain(preview).min();
        unsafe {
            let _ = KillTimer(Some(self.hwnd), REMINDER_TIMER);
            if let Some(delay) = delay {
                SetTimer(
                    Some(self.hwnd),
                    REMINDER_TIMER,
                    delay.clamp(1, 60_000) as u32,
                    None,
                );
            }
        }
    }

    fn search_shelf(&mut self, open: bool) {
        if open && self.shelf.is_editing() {
            self.shelf
                .status("Guarda o cancela la edición antes de buscar");
            return;
        }
        self.shelf.searching = open;
        if open {
            self.shelf.composing = false;
        }
        if !open {
            self.shelf.clear_search();
        }
        self.shelf.refresh(None);
        self.layout = None;
        self.repaint();
        if open {
            self.shelf.focus_search();
        } else {
            self.shelf.focus();
        }
    }

    fn show_pending(&mut self) {
        self.shelf
            .show_view(dynamicbar_native_preview::shelf::View::Pending);
        self.select_view(View::Shelf);
        self.shelf
            .refresh(Some("Pendientes · Recordar: Listo o ver todo"));
        self.open(true);
    }

    fn check_lyrics(&mut self) -> bool {
        if !self.preferences.lyrics_enabled {
            return false;
        }
        let mut changed = false;
        if let Some((song, answer)) = self.lyric_worker.as_ref().and_then(|w| w.receive())
            && self.lyric_song.as_ref() == Some(&song)
        {
            self.lyrics = answer.lyrics;
            self.lyric_status = answer.status;
            self.lyric_pending = false;
            if self.lyric_retry.failed(Instant::now(), answer.retryable) {
                self.lyric_status = "Consulta fallida · reintento en 15 s";
            }
            changed = true;
        }
        if self.lyric_retry.take_due(Instant::now())
            && let (Some(song), Some(worker)) = (&self.lyric_song, &self.lyric_worker)
        {
            worker.request(song.clone());
            self.lyric_pending = true;
            self.lyric_status = "Reintentando letra sincronizada…";
            changed = true;
        }
        let context = self.lyrics.as_ref().and_then(|lyrics| {
            let clock = self.data.track.as_ref()?.timeline.as_ref()?;
            let (position, duration) = clock.position(Instant::now());
            (position < duration).then(|| lyrics.context_with_timing(position, self.lyric_timing))
        });
        let context = context.unwrap_or_default();
        let line = context.current;
        if self.lyric_line.as_deref() != line || self.lyric_index != context.index {
            self.renderer.reset_compact_scroll();
            self.lyric_index = context.index;
            self.lyric_line = line.map(str::to_owned);
            changed = true;
        }
        changed
    }

    fn retry_lyrics(&mut self) {
        if !self.preferences.lyrics_enabled {
            return;
        }
        if !self.lyric_pending
            && let (Some(song), Some(worker)) = (&self.lyric_song, &self.lyric_worker)
        {
            worker.retry(song.clone());
            self.lyric_retry = Default::default();
            self.lyric_pending = true;
            self.lyrics = None;
            self.lyric_line = None;
            self.lyric_status = "Reintentando letra sincronizada…";
            self.repaint();
        }
    }

    fn schedule_lyrics(&mut self) {
        let needed = self.lyric_pending
            || self.lyric_retry.waiting()
            || (self.lyrics.is_some()
                && self
                    .data
                    .track
                    .as_ref()
                    .and_then(|t| t.timeline.as_ref())
                    .is_some_and(|c| c.advancing(Instant::now())));
        if needed != self.lyric_timer {
            self.lyric_timer = if needed {
                unsafe { SetTimer(Some(self.hwnd), LYRIC_TIMER, 250, None) != 0 }
            } else {
                let _ = unsafe { KillTimer(Some(self.hwnd), LYRIC_TIMER) };
                false
            };
        }
    }

    fn schedule_playhead(&mut self) {
        let needed = self.full
            && self.view == View::Music
            && self
                .data
                .track
                .as_ref()
                .and_then(|t| t.timeline.as_ref())
                .is_some_and(|clock| clock.advancing(Instant::now()));
        if needed != self.playhead_timer {
            self.playhead_timer = if needed {
                unsafe { SetTimer(Some(self.hwnd), PLAYHEAD_TIMER, 500, None) != 0 }
            } else {
                let _ = unsafe { KillTimer(Some(self.hwnd), PLAYHEAD_TIMER) };
                false
            };
        }
    }

    fn repaint(&mut self) {
        if self.render().is_err() {
            self.layout = None;
            if let Ok(renderer) = Renderer::new() {
                let _ = unsafe { RemovePropW(self.hwnd, controls::BACKDROP) };
                self.renderer = renderer;
                if self.render().is_ok() {
                    return;
                }
            }
            let _ = unsafe { PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
    }

    fn configure_weather(&mut self) {
        if self.demo || !self.interactive {
            return;
        }
        self.weather.reload();
        unsafe {
            if self.weather.enabled() {
                SetTimer(Some(self.hwnd), WEATHER_TIMER, 60_000, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), WEATHER_TIMER);
            }
        }
        self.weather.tick(self.hwnd);
    }

    fn clock(&mut self) {
        let now = unsafe { GetLocalTime() };
        self.clock = format!("{:02}:{:02}", now.wHour, now.wMinute);
        self.renderer
            .set_home_date(dynamicbar_native_preview::calendar::date_label(now));
        unsafe {
            let _ = KillTimer(Some(self.hwnd), CLOCK_TIMER);
            if !self.fullscreen_hidden {
                let milliseconds =
                    (60 - u32::from(now.wSecond)) * 1000 - u32::from(now.wMilliseconds);
                SetTimer(Some(self.hwnd), CLOCK_TIMER, milliseconds.max(10), None);
            }
        }
    }

    fn apply_snapshot(&mut self) {
        let Some(worker) = &self.worker else { return };
        let next = worker.receive();
        let clock_changed = self.data.track.is_some() != next.track.is_some();
        let playing_changed = self.data.track.as_ref().is_some_and(|t| t.playing)
            != next.track.as_ref().is_some_and(|t| t.playing);
        self.data = next;
        if self.automatic_view && playing_changed {
            self.select_view(View::for_playback(
                self.data.track.as_ref().is_some_and(|t| t.playing),
            ));
            self.automatic_view = true;
        }
        if self.seek_gesture != self.data.track.as_ref().and_then(|t| t.seek_target()) {
            self.seek_gesture = None;
        }
        self.update_lyrics();
        if self
            .volume_gesture
            .for_endpoint(self.data.volume_generation)
            .is_none()
        {
            self.controls.cancel_volume_drag();
        }
        if clock_changed {
            self.clock();
        }
        self.repaint();
    }

    fn schedule_frame(&mut self, start: bool) -> bool {
        let had_clock = self.frame_clock.is_some();
        if let Some(clock) = &mut self.frame_clock {
            let scheduled = if start {
                clock.start()
            } else {
                clock.advance()
            };
            if scheduled.is_ok() {
                let _ = unsafe { KillTimer(Some(self.hwnd), FRAME_TIMER) };
                return true;
            }
            self.frame_clock = None;
        }
        if start || had_clock {
            unsafe { SetTimer(Some(self.hwnd), FRAME_TIMER, 15, None) != 0 }
        } else {
            true
        }
    }

    fn stop_frames(&mut self) {
        if let Some(clock) = &mut self.frame_clock {
            clock.stop();
        }
        let _ = unsafe { KillTimer(Some(self.hwnd), FRAME_TIMER) };
    }

    fn set_target(&mut self, target: f32, animate: bool) {
        if target == 0.0 {
            self.seek_gesture = None;
        }
        if self.trace_motion {
            eprintln!(
                "motion target={target} animate={animate} reduced={}",
                self.reduce_motion
            );
        }
        if self.target == target && (animate || self.motion.progress == target) {
            return;
        }
        if !animate || self.reduce_motion {
            self.transition_panel = None;
        }
        if animate
            && !self.reduce_motion
            && (self.transition_panel.is_none()
                || self.motion.progress == 0.0
                || self.motion.progress == 1.0)
        {
            let _ = self.build_transition_panel();
        }
        let now = Instant::now();
        if let Some(last) = self.frame_at {
            self.motion
                .update(self.target, now.duration_since(last).as_secs_f32() * 1000.0);
        }
        self.target = target;
        if animate
            && !self.reduce_motion
            && self.motion.progress != target
            && self.schedule_frame(true)
        {
            self.frame_at = Some(now);
        } else {
            self.frame_at = None;
            self.stop_frames();
            self.motion.snap(target);
        }
        self.repaint();
    }

    fn frame(&mut self) {
        let now = Instant::now();
        let interval_ms = self
            .frame_at
            .or(self.resize_at)
            .map_or(0.0, |last| now.duration_since(last).as_secs_f64() * 1000.0);
        let was_opening = self.frame_at.is_some();
        let was_notice = self.notice_animating;
        if let Some(last) = self.frame_at {
            self.frame_at = self
                .motion
                .update(self.target, now.duration_since(last).as_secs_f32() * 1000.0)
                .then_some(now);
        }
        let was_resizing = self.compact_resize.active();
        if let Some(last) = self.resize_at {
            self.resize_at = self
                .compact_resize
                .advance(now.duration_since(last).as_secs_f32() * 1000.0)
                .then_some(now);
        }
        let render_started = Instant::now();
        if was_opening || was_resizing || was_notice {
            self.repaint();
        }
        if self.trace_motion && self.traced_frames < 96 {
            eprintln!(
                "PACE target={} interval_ms={:.3} render_ms={:.3} progress={:.5}",
                self.target,
                interval_ms,
                render_started.elapsed().as_secs_f64() * 1000.0,
                self.motion.progress
            );
        }
        let lyric_active = self.controls.advance_lyrics(now);
        if (self.frame_at.is_some()
            || self.compact_resize.active()
            || lyric_active
            || self.notice_animating)
            && !self.schedule_frame(false)
        {
            self.frame_at = None;
            self.controls.stop_lyrics();
            self.notice_animating = false;
            self.stop_frames();
            self.motion.snap(self.target);
            self.compact_resize
                .retarget(self.compact_resize.current(), false);
            self.resize_at = None;
            self.repaint();
        }
        if self.frame_at.is_none()
            && !self.compact_resize.active()
            && !lyric_active
            && !self.notice_animating
        {
            self.stop_frames();
        }
    }

    fn begin_snooze(&mut self, seconds: u64) -> bool {
        let mut next = self.snooze;
        if next
            .begin(seconds, dynamicbar_native_preview::reminders::unix_now())
            .is_err()
        {
            return false;
        }
        if unsafe { SetTimer(Some(self.hwnd), SNOOZE_TIMER, 60_000, None) } == 0 {
            return false;
        }
        self.snooze = next;
        self.collapse(false);
        self.reminder_alert = None;
        self.reminders.dismiss();
        self.countdown_notice = None;
        self.refresh_visibility();
        true
    }
    fn check_snooze(&mut self) {
        if self
            .snooze
            .expire(dynamicbar_native_preview::reminders::unix_now())
        {
            let _ = unsafe { KillTimer(Some(self.hwnd), SNOOZE_TIMER) };
            self.reminder_alert = None;
            self.countdown_notice = None;
            self.refresh_visibility();
            self.repaint();
        }
    }
    fn open(&mut self, animate: bool) {
        self.auto_hidden = false;
        self.auto_hide_since = None;
        self.snooze.cancel();
        let _ = unsafe { KillTimer(Some(self.hwnd), SNOOZE_TIMER) };
        self.set_suppressed(false);
        self.clear_volume_hud();
        self.pinned = true;
        self.interacting();
        self.reminder_alert = None;
        self.reminders.dismiss();
        unsafe {
            if self.interactive {
                let _ = SetForegroundWindow(self.hwnd);
            }
            let _ = KillTimer(Some(self.hwnd), HOVER_TIMER);
        }
        if self.full {
            self.focus_view();
        } else {
            self.focus_when_open = self.interactive;
            self.set_target(1.0, animate);
        }
    }

    fn open_from_pointer(&mut self, animate: bool) {
        self.open_general(animate);
        self.pinned = !self.preferences.hover_preview || self.preferences.concentration;
        self.interacting();
    }

    fn collapse(&mut self, animate: bool) {
        let _ = unsafe { KillTimer(Some(self.hwnd), POINTER_TIMER) };
        self.pinned = false;
        self.pointer_inside = false;
        self.pointer_left_at = None;
        self.focus_when_open = false;
        unsafe {
            if self.interactive {
                let _ = SetFocus(Some(self.hwnd));
            }
            let _ = KillTimer(Some(self.hwnd), HOVER_TIMER);
        }
        self.set_target(0.0, animate);
    }

    fn hovered(&mut self) {
        let entered = !self.pointer_inside;
        self.pointer_left_at = None;
        let mut event = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.hwnd,
            dwHoverTime: 0,
        };
        self.pointer_inside = unsafe { TrackMouseEvent(&mut event) }.is_ok();
        if self.pointer_inside && self.preferences.allow_preview(self.pinned, self.volume_hud) {
            unsafe {
                SetTimer(Some(self.hwnd), POINTER_TIMER, 80, None);
            }
            if entered && self.target < 1.0 {
                unsafe {
                    SetTimer(Some(self.hwnd), HOVER_TIMER, 90, None);
                }
            }
        }
    }

    fn interacting(&mut self) {
        if !self.preferences.hover_preview || self.preferences.concentration {
            self.pinned = true;
        }
        self.pointer_left_at = None;
        unsafe {
            if self.pinned {
                let _ = KillTimer(Some(self.hwnd), POINTER_TIMER);
            } else {
                SetTimer(Some(self.hwnd), POINTER_TIMER, 80, None);
            }
        }
    }

    fn pointer_presence(&mut self, inside: bool, now: Instant) {
        if inside {
            self.pointer_left_at = None;
            return;
        }
        self.pointer_inside = false;
        self.wheel.reset();
        let _ = unsafe { KillTimer(Some(self.hwnd), HOVER_TIMER) };
        if !self.pinned && self.target > 0.0 {
            let since = *self.pointer_left_at.get_or_insert(now);
            if now.saturating_duration_since(since).as_millis() >= 160 {
                self.collapse(true);
            }
        }
    }

    fn left(&mut self) {
        // WM_MOUSELEAVE consumes tracking, including a move into one of our child controls.
        self.pointer_inside = false;
        let capture = unsafe { GetCapture() };
        if self.menu_active
            || self.position_drag.is_some()
            || !unsafe { IsWindowEnabled(self.hwnd) }.as_bool()
            || capture == self.hwnd
            || unsafe { IsChild(self.hwnd, capture) }.as_bool()
        {
            self.pointer_left_at = None;
            return;
        }
        let mut cursor = POINT::default();
        let mut bounds = RECT::default();
        if unsafe { GetCursorPos(&mut cursor) }.is_err()
            || unsafe { GetWindowRect(self.hwnd, &mut bounds) }.is_err()
        {
            return;
        }
        let inside = unsafe { PtInRect(&bounds, cursor) }.as_bool()
            && unsafe { GetAncestor(WindowFromPoint(cursor), GA_ROOT) } == self.hwnd;
        self.pointer_presence(inside, Instant::now());
    }

    fn transport(&mut self, action: Action) {
        if self.demo {
            self.data.demo_action(action);
            self.update_lyrics();
            self.repaint();
        } else if let (Some(track), Some(worker)) = (&self.data.track, &self.worker) {
            worker.action(track.generation, action);
        }
    }

    fn skip_ten(&mut self, forward: bool) {
        if self.seek_gesture.is_some() {
            return;
        }
        if let Some(target) = self
            .data
            .track
            .as_ref()
            .and_then(|track| track.seek_target())
        {
            self.transport(Action::Skip(
                target,
                if forward { 100_000_000 } else { -100_000_000 },
            ));
        }
    }

    fn select_source(&mut self, source: Option<u64>) {
        self.seek_gesture = None;
        if self.demo {
            self.data.demo_source(source);
            self.update_lyrics();
            self.repaint();
        } else if let Some(worker) = &self.worker {
            worker.select_source(source);
        }
    }

    fn allow_copy_feedback(&self) -> bool {
        self.preferences
            .allow_notice(self.target != 0.0 || self.motion.progress != 0.0)
            && !self.fullscreen_hidden
            && !self.volume_hud
            && self.reminder_alert.is_none()
            && self.countdown_notice.is_none()
            && self.position_drag.is_none()
            && !self.menu_active
            && unsafe { IsWindowEnabled(self.hwnd) }.as_bool()
    }

    fn clear_copy_feedback(&mut self) {
        self.copy_feedback.dismiss();
        let _ = unsafe { KillTimer(Some(self.hwnd), COPY_FEEDBACK_TIMER) };
    }

    fn copied(&mut self, kind: dynamicbar_native_preview::feedback::CopyKind) {
        let now = Instant::now();
        self.copy_feedback
            .notify(kind, now, self.allow_copy_feedback());
        if let Some(delay) = self.copy_feedback.delay(now)
            && unsafe { SetTimer(Some(self.hwnd), COPY_FEEDBACK_TIMER, delay, None) } == 0
        {
            self.copy_feedback.dismiss();
        }
        self.repaint();
    }

    fn clear_volume_hud(&mut self) {
        self.volume_hud = false;
        self.wheel.reset();
        let _ = unsafe { KillTimer(Some(self.hwnd), VOLUME_HUD_TIMER) };
    }

    fn can_wheel(&self, position: LPARAM) -> bool {
        if !self.preferences.volume_wheel
            || self.fullscreen_hidden
            || self.full
            || self.pinned
            || self.data.volume.is_none()
        {
            return false;
        }
        unsafe {
            if !IsWindowEnabled(self.hwnd).as_bool()
                || [VK_CONTROL, VK_SHIFT, VK_LWIN, VK_RWIN]
                    .iter()
                    .any(|key| GetKeyState(key.0 as i32) < 0)
            {
                return false;
            }
            let point = POINT {
                x: position.0 as i16 as i32,
                y: (position.0 >> 16) as i16 as i32,
            };
            let mut bounds = RECT::default();
            GetWindowRect(self.hwnd, &mut bounds).is_ok() && PtInRect(&bounds, point).as_bool()
        }
    }

    fn wheel_volume(&mut self, delta: i16) {
        let _ = unsafe { KillTimer(Some(self.hwnd), HOVER_TIMER) };
        let change = self.wheel.feed(self.data.volume_generation, delta);
        if change == 0 {
            return;
        }
        if let Some(worker) = &self.worker {
            worker.adjust_volume(self.data.volume_generation, change);
        } else if let Some(current) = self.data.volume {
            let mut adjustment = dynamicbar_native_preview::volume::VolumeChange::default();
            adjustment.nudge(change);
            self.data.volume = Some(adjustment.apply(current));
        }
        self.volume_hud = unsafe { SetTimer(Some(self.hwnd), VOLUME_HUD_TIMER, 1100, None) } != 0;
        self.set_target(0.0, true);
        self.repaint();
    }

    fn set_mute(&mut self, generation: u64, value: bool) {
        if self.data.muted.is_none() || self.data.volume_generation != generation {
            return;
        }
        if let Some(worker) = &self.worker {
            worker.set_mute(generation, value);
        } else {
            self.data.demo_set_mute(generation, value);
        }
        self.repaint();
    }

    fn music_target(&self) -> Option<dynamicbar_native_preview::mixer::Target> {
        let source = &self.data.track.as_ref()?.source_id;
        let group = dynamicbar_native_preview::mixer::music_group(
            source,
            &self.music_audio_state.snapshot.sessions,
        )?;
        Some(dynamicbar_native_preview::mixer::Target {
            generation: self.music_audio_state.snapshot.generation,
            ids: group.ids,
        })
    }
    fn music_snapshot(&self) -> Snapshot {
        let mut data = self.data.clone();
        let group = self.data.track.as_ref().and_then(|track| {
            dynamicbar_native_preview::mixer::music_group(
                &track.source_id,
                &self.music_audio_state.snapshot.sessions,
            )
        });
        data.volume = if self.demo {
            Some(self.demo_music_volume)
        } else {
            group.as_ref().map(|g| g.volume)
        };
        data.muted = if self.demo {
            Some(self.demo_music_muted)
        } else {
            group.map(|g| g.muted)
        };
        data.audio_error = false;
        data
    }
    fn schedule_music_audio(&mut self) {
        let needed = self.full
            && self.view == View::Music
            && !self.mixer_active
            && !self.fullscreen_hidden
            && !self.demo;
        if needed && self.music_audio.is_none() {
            self.music_audio_state = Default::default();
            self.music_audio = crate::mixer_audio::Worker::new(self.hwnd).ok();
        } else if !needed && self.music_audio.is_some() {
            self.music_audio = None;
            self.music_audio_state = Default::default();
            self.music_gesture = None;
            self.controls.cancel_volume_drag();
        }
    }
    fn volume_changed(&mut self) {
        let value = self.controls.volume_value();
        if self.demo {
            self.demo_music_volume = value;
            self.repaint();
            return;
        }
        let Some(current) = self.music_target() else {
            return;
        };
        if let Some((source, target)) = &self.music_gesture
            && (self
                .data
                .track
                .as_ref()
                .is_none_or(|t| t.source_id != *source)
                || target != &current)
        {
            return;
        }
        self.change_music_audio(current, crate::mixer_audio::Change::Volume(value));
    }
    fn change_music_audio(
        &mut self,
        target: dynamicbar_native_preview::mixer::Target,
        change: crate::mixer_audio::Change,
    ) {
        if let Some(worker) = &self.music_audio
            && let Some(serial) = self.music_audio_state.queue(&target, &change)
        {
            worker.change(serial, target, change);
            self.repaint();
        }
    }

    fn toggle_music_mute(&mut self) {
        let Some(muted) = self.music_snapshot().muted else {
            return;
        };
        if self.demo {
            self.demo_music_muted = !muted;
            self.repaint();
            return;
        }
        if let Some(target) = self.music_target() {
            self.change_music_audio(target, crate::mixer_audio::Change::Mute(!muted));
        }
    }

    fn home_volume_changed(&mut self) {
        if self.data.volume.is_some()
            && let Some(generation) = self
                .volume_gesture
                .for_endpoint(self.data.volume_generation)
        {
            let value = self.controls.home_volume_value();
            if let Some(worker) = &self.worker {
                worker.volume(generation, value);
            } else {
                self.data.volume = Some(value);
                self.repaint();
            }
        }
    }

    fn capture(&mut self) {
        self.shelf.prepare_capture();
        self.select_view(View::Shelf);
        self.open(true);
    }

    fn refresh_countdown(&mut self) {
        let now = dynamicbar_native_preview::reminders::unix_now();
        if self.countdown.tick(now) {
            self.countdown_problem = self.countdown.save(&self.preferences_directory).is_err();
            self.countdown_notice = self
                .preferences
                .allow_notice(self.target == 1.0 || self.fullscreen_hidden)
                .then(|| Instant::now() + std::time::Duration::from_secs(5));
        }
        if self
            .countdown_notice
            .is_some_and(|until| Instant::now() >= until)
        {
            self.countdown_notice = None;
        }
        unsafe {
            let _ = KillTimer(Some(self.hwnd), COUNTDOWN_TIMER);
            if let Some(delay) = self.countdown.wake_delay(
                now,
                !self.fullscreen_hidden,
                self.countdown_notice.is_some(),
            ) {
                SetTimer(Some(self.hwnd), COUNTDOWN_TIMER, delay, None);
            }
        }
    }

    fn position_failure(&mut self, message: &str) {
        self.position_error = Some(message.into());
        let _ = unsafe { PostMessageW(Some(self.hwnd), POSITION_ERROR, WPARAM(0), LPARAM(0)) };
    }

    fn start_position_drag(&mut self) {
        if self.position_drag.is_some() {
            return;
        }
        if self.position_problem {
            self.position_failure("No se pudieron leer las posiciones guardadas. Usa Posición de la barra para elegir una posición y confirmar su recuperación.");
            return;
        }
        let mut point = POINT::default();
        if unsafe { GetCursorPos(&mut point) }.is_err() {
            return;
        }
        let Some((bounds, _)) = self.layout else {
            return;
        };
        let grab_fraction = (point.x - bounds.x).clamp(0, bounds.width);
        self.pinned = false;
        self.set_target(0.0, false);
        let Some((compact, _)) = self.layout else {
            return;
        };
        let grab = (i64::from(grab_fraction) * i64::from(compact.width)
            / i64::from(bounds.width.max(1))) as i32;
        let original = self.positions.clone();
        let foreground = unsafe { GetForegroundWindow() };
        self.position_drag = Some(PositionDrag {
            grab,
            grab_y: (point.y - bounds.y).clamp(0, compact.height),
            original,
            original_y: self.vertical_positions.clone(),
            original_docks: self.docks.clone(),
            monitor: self.monitor,
            start: point,
            moved: false,
            foreground,
        });
        unsafe {
            let _ = KillTimer(Some(self.hwnd), HOVER_TIMER);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(Some(self.hwnd));
            let _ = KillTimer(Some(self.hwnd), POINTER_TIMER);
            SetCapture(self.hwnd);
        }
    }

    fn move_position_drag(&mut self) {
        let old_dock = self.current_dock();
        let Some(drag) = self.position_drag.as_mut() else {
            return;
        };
        let mut point = POINT::default();
        if unsafe { GetCursorPos(&mut point) }.is_err() {
            return;
        }
        if !drag.moved
            && (i64::from(point.x) - i64::from(drag.start.x)).abs() < 4
            && (i64::from(point.y) - i64::from(drag.start.y)).abs() < 4
        {
            return;
        }
        let monitor = unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) };
        let Ok((work, key)) = monitor_position(monitor) else {
            return;
        };
        let (side_width, _) = old_dock.size(
            self.data.track.is_some(),
            self.preferences.compact_size,
            0.0,
        );
        let detach = scale(side_width.round() as i32 + 32, self.dpi);
        let dock = old_dock.dragged(work, (point.x, point.y), scale(32, self.dpi), detach);
        let work = if dock == Dock::Top {
            position::inset_work_area(
                work,
                scale(self.preferences.compact_size.expanded().0, self.dpi),
                scale(32, self.dpi),
            )
        } else {
            work
        };
        let Some((bounds, _)) = self.layout else {
            return;
        };
        let (closed_width, closed_height) = dock.size(
            self.data.track.is_some(),
            self.preferences.compact_size,
            0.0,
        );
        let closed_width = scale(closed_width.round() as i32, self.dpi);
        let closed_height = scale(closed_height.round() as i32, self.dpi);
        if dock != old_dock {
            drag.grab = (i64::from(drag.grab) * i64::from(closed_width)
                / i64::from(bounds.width.max(1))) as i32;
            drag.grab_y = (i64::from(drag.grab_y) * i64::from(closed_height)
                / i64::from(bounds.height.max(1))) as i32;
        }
        let fraction = match dock {
            Dock::Left => 0,
            Dock::Right => 1000,
            Dock::Top => position::fraction(work, closed_width, point.x.saturating_sub(drag.grab)),
        };
        let y = position::fraction(
            Bounds {
                x: work.y,
                width: work.height,
                ..work
            },
            closed_height,
            point.y.saturating_sub(drag.grab_y),
        );
        let y = if dock == Dock::Top && point.y <= work.y.saturating_add(scale(32, self.dpi)) {
            0
        } else {
            y
        };
        if self.vertical_positions.set(&key, y).is_err()
            || self.docks.set(&key, dock.code()).is_err()
        {
            return;
        }
        if self.positions.set(&key, fraction).is_err() {
            return;
        }
        drag.moved = true;
        self.monitor = monitor;
        self.repaint();
    }

    fn finish_position_drag(&mut self, commit: bool) {
        let Some(drag) = self.position_drag.take() else {
            return;
        };
        let failed = commit
            && drag.moved
            && position::save_layout(
                &self.preferences_directory,
                [&self.positions, &self.vertical_positions, &self.docks],
                [&drag.original, &drag.original_y, &drag.original_docks],
            )
            .is_err();
        if !commit || failed {
            self.positions = drag.original;
            self.vertical_positions = drag.original_y;
            self.docks = drag.original_docks;
            self.monitor = drag.monitor;
        }
        if unsafe { GetCapture() } == self.hwnd {
            let _ = unsafe { ReleaseCapture() };
        }
        self.pointer_inside = false;
        self.repaint();
        unsafe {
            if drag.foreground != self.hwnd
                && IsWindow(Some(drag.foreground)).as_bool()
                && GetForegroundWindow() == self.hwnd
            {
                let _ = SetForegroundWindow(drag.foreground);
            }
        }
        if failed {
            self.position_failure(
                "No se pudo guardar la posición. Se ha recuperado la posición anterior.",
            );
        }
    }

    fn close(&mut self) {
        self.music_audio = None;
        self.edge_hint.take();
        if let Some(panel) = &self.mixer_panel {
            panel.show(false);
        }
        self.update_checker = None;
        self.frame_at = None;
        self.stop_frames();
        crate::notification_ui::stop();
        self.finish_position_drag(false);
        let _ = unsafe { RemovePropW(self.hwnd, controls::BACKDROP) };
        self.hotkeys = None;
        dynamicbar_native_preview::instance::unmark(self.hwnd, self.demo);
        self.drop_target = None;
        self.lyric_worker = None;
        self.worker = None;
        self.tray = None;
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

fn kind_menu(hwnd: HWND) -> Option<Option<dynamicbar_native_preview::shelf::Kind>> {
    use dynamicbar_native_preview::shelf::Kind;
    let current = APP.with(|slot| slot.borrow().as_ref().and_then(|app| app.shelf.kind));
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        for (index, kind, label) in [
            (0, None, w!("Todo lo guardado")),
            (1, Some(Kind::Text), w!("Solo textos")),
            (2, Some(Kind::Link), w!("Solo enlaces")),
            (3, Some(Kind::File), w!("Solo archivos")),
        ] {
            let _ = AppendMenuW(
                menu,
                MF_STRING
                    | if current == kind {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    },
                991 + index,
                label,
            );
        }
        let mut anchor = RECT::default();
        let button = GetDlgItem(Some(hwnd), shelf_ui::TYPE_FILTER as i32).ok();
        if button.is_none_or(|button| GetWindowRect(button, &mut anchor).is_err()) {
            let _ = DestroyMenu(menu);
            return None;
        }
        let _ = SetForegroundWindow(hwnd);
        let selected = crate::popup_menu::track(
            menu,
            TPM_NONOTIFY | TPM_RETURNCMD,
            anchor.left,
            anchor.bottom,
            None,
            hwnd,
            None,
        )
        .0;
        let _ = DestroyMenu(menu);
        match selected {
            991 => Some(None),
            992 => Some(Some(Kind::Text)),
            993 => Some(Some(Kind::Link)),
            994 => Some(Some(Kind::File)),
            _ => None,
        }
    }
}

fn hide_menu(hwnd: HWND) {
    if !unsafe { IsWindowEnabled(hwnd) }.as_bool() {
        return;
    }
    let remaining = APP.with(|s| {
        s.borrow().as_ref().and_then(|a| {
            a.snooze
                .remaining(dynamicbar_native_preview::reminders::unix_now())
        })
    });
    let choice = unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let label = remaining.map_or_else(
            || "Ocultar solo Nunvi · Abrir restaura antes".to_owned(),
            |s| {
                format!(
                    "Oculta · quedan {} min · Abrir restaura antes",
                    s.div_ceil(60)
                )
            },
        );
        let label: Vec<_> = label.encode_utf16().chain(Some(0)).collect();
        let _ = AppendMenuW(
            menu,
            MF_STRING | MF_GRAYED,
            0,
            windows::core::PCWSTR(label.as_ptr()),
        );
        for (id, label) in [
            (1, w!("15 minutos")),
            (2, w!("30 minutos")),
            (3, w!("1 hora")),
        ] {
            let _ = AppendMenuW(menu, MF_STRING, id, label);
        }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(hwnd);
        let result = crate::popup_menu::track(
            menu,
            TPM_NONOTIFY | TPM_RETURNCMD,
            p.x,
            p.y,
            None,
            hwnd,
            None,
        )
        .0;
        let _ = DestroyMenu(menu);
        result
    };
    if !(1..=3).contains(&choice) {
        return;
    }
    let applied = APP.with(|s| {
        s.borrow_mut()
            .as_mut()
            .is_some_and(|a| a.begin_snooze([900, 1800, 3600][choice as usize - 1]))
    });
    if !applied {
        unsafe {
            MessageBoxW(
                Some(hwnd),
                w!("No se pudo programar el regreso. No se cambió la ocultación."),
                w!("Nunvi"),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}

fn time_panel_action(hwnd: HWND, command: u32) {
    use crate::time_panel::Action as TimeAction;
    use dynamicbar_native_preview::countdown::Phase;
    let (action, snapshot, problem) = APP.with(|slot| {
        let mut slot = slot.borrow_mut();
        let app = slot.as_mut().unwrap();
        (
            app.time_panel.command(command),
            app.countdown,
            app.countdown_problem,
        )
    });
    let Some(mut action) = action else {
        APP.with(|slot| {
            if let Some(app) = slot.borrow_mut().as_mut() {
                app.repaint();
            }
        });
        return;
    };
    if action == TimeAction::Custom {
        let Ok(Some(seconds)) = crate::duration_dialog::show(hwnd) else {
            return;
        };
        action = TimeAction::Start(seconds);
    }
    let restart = action == TimeAction::Reset && snapshot.phase != Phase::Finished;
    if problem || restart {
        let answer = unsafe {
            MessageBoxW(
                Some(hwnd),
                if problem {
                    w!(
                        "¿Guardar la cuenta elegida reemplazando el archivo del temporizador que no pudo recuperarse?"
                    )
                } else {
                    w!("¿Reiniciar esta cuenta desde su duración inicial?")
                },
                w!("Nunvi · Tiempo"),
                MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
            )
        };
        if answer != IDYES {
            return;
        }
    }
    APP.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(app) = slot.as_mut() else {
            return;
        };
        if app.countdown != snapshot {
            return;
        }
        let now = dynamicbar_native_preview::reminders::unix_now();
        let mut next = app.countdown;
        let mut completed = false;
        let result = match action {
            TimeAction::Start(seconds) => next.start(seconds, now),
            TimeAction::StartPomodoro => next.start_pomodoro(now),
            TimeAction::PauseResume => {
                if next.phase == Phase::Paused {
                    next.resume(now);
                } else {
                    completed = next.pause(now);
                }
                Ok(())
            }
            TimeAction::Advance => next.next_stage(now),
            TimeAction::Reset => next.restart(now),
            TimeAction::Cancel => {
                next.cancel();
                Ok(())
            }
            TimeAction::AddMinute => next.extend(60, now),
            TimeAction::Custom => return,
        };
        if result.is_err() {
            app.refresh_countdown();
            app.repaint();
            return;
        }
        if next.save(&app.preferences_directory).is_ok() {
            app.countdown = next;
            app.countdown_problem = false;
            app.countdown_notice = (completed
                && app
                    .preferences
                    .allow_notice(app.target == 1.0 || app.fullscreen_hidden))
            .then(|| Instant::now() + std::time::Duration::from_secs(5));
            app.refresh_countdown();
        } else {
            app.countdown_problem = true;
        }
        app.repaint();
    });
}

fn countdown_menu(hwnd: HWND, anchor: Option<HWND>) {
    use dynamicbar_native_preview::countdown::{Phase, Routine};
    let Some((snapshot, problem, pending)) = APP.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|app| (app.countdown, app.countdown_problem, app.reminder_count))
    }) else {
        return;
    };
    let selection = unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let caption: Vec<_> = snapshot
            .label(dynamicbar_native_preview::reminders::unix_now())
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let _ = AppendMenuW(
            menu,
            MF_STRING | MF_GRAYED,
            0,
            windows::core::PCWSTR(caption.as_ptr()),
        );
        if snapshot.routine() != Routine::Timer {
            let rounds: Vec<_> =
                format!("Enfoques completados · {}/4", snapshot.completed_rounds())
                    .encode_utf16()
                    .chain(Some(0))
                    .collect();
            let _ = AppendMenuW(
                menu,
                MF_STRING | MF_GRAYED,
                0,
                windows::core::PCWSTR(rounds.as_ptr()),
            );
            if snapshot.phase == Phase::Finished {
                let next = match snapshot.routine() {
                    Routine::Work if snapshot.completed_rounds() == 4 => {
                        w!("Empezar descanso largo · 15 minutos")
                    }
                    Routine::Work => w!("Empezar descanso · 5 minutos"),
                    _ => w!("Empezar enfoque · 25 minutos"),
                };
                let _ = AppendMenuW(menu, MF_STRING, 992, next);
            }
        }
        if pending > 0 {
            let caption: Vec<_> = format!("Ver pendientes · {pending}")
                .encode_utf16()
                .chain(Some(0))
                .collect();
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                990,
                windows::core::PCWSTR(caption.as_ptr()),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        }
        if problem {
            let _ = AppendMenuW(
                menu,
                MF_STRING | MF_GRAYED,
                0,
                w!("No se pudo recuperar o guardar el estado"),
            );
        }
        if matches!(snapshot.phase, Phase::Running | Phase::Paused) {
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                988,
                if snapshot.phase == Phase::Paused {
                    w!("Reanudar")
                } else {
                    w!("Pausar")
                },
            );
            if snapshot.routine() == Routine::Timer {
                let now = dynamicbar_native_preview::reminders::unix_now();
                for (id, seconds, label) in [
                    (994, 60, w!("Añadir 1 minuto")),
                    (995, 300, w!("Añadir 5 minutos")),
                ] {
                    let _ = AppendMenuW(
                        menu,
                        MF_STRING
                            | if snapshot.can_extend(seconds, now) {
                                MF_ENABLED
                            } else {
                                MF_GRAYED
                            },
                        id,
                        label,
                    );
                }
            }
        }
        if snapshot.can_restart() {
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                993,
                if snapshot.phase == Phase::Finished {
                    w!("Repetir misma duración")
                } else {
                    w!("Reiniciar temporizador")
                },
            );
        }
        if snapshot.phase != Phase::Idle {
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                989,
                if snapshot.routine() != Routine::Timer {
                    w!("Finalizar Pomodoro")
                } else if snapshot.phase == Phase::Finished {
                    w!("Listo · retirar indicador")
                } else {
                    w!("Cancelar temporizador")
                },
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, w!("Nuevo temporizador"));
        }
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            991,
            w!("Pomodoro · enfoque 25 / descanso 5"),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING | MF_GRAYED,
            0,
            w!("Descanso largo de 15 min cada 4 enfoques"),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        for (id, label) in [
            (980, w!("1 minuto")),
            (981, w!("5 minutos")),
            (982, w!("15 minutos")),
            (983, w!("25 minutos")),
            (984, w!("45 minutos")),
            (985, w!("1 hora")),
            (986, w!("1 hora y media")),
        ] {
            let _ = AppendMenuW(menu, MF_STRING, id, label);
        }
        let _ = AppendMenuW(menu, MF_STRING, 987, w!("Duración personalizada…"));
        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);
        if let Some(anchor) = anchor {
            let mut bounds = RECT::default();
            if GetWindowRect(anchor, &mut bounds).is_ok() {
                point = POINT {
                    x: bounds.left,
                    y: bounds.bottom,
                };
            }
        }
        let _ = SetForegroundWindow(hwnd);
        let choice = crate::popup_menu::track(
            menu,
            TPM_NONOTIFY | TPM_RETURNCMD,
            point.x,
            point.y,
            None,
            hwnd,
            None,
        )
        .0;
        let _ = DestroyMenu(menu);
        choice
    };
    if selection == 0 {
        return;
    }
    if selection == 990 {
        APP.with(|slot| {
            if let Some(app) = slot.borrow_mut().as_mut() {
                app.show_pending();
            }
        });
        return;
    }
    let custom = if selection == 987 {
        match crate::duration_dialog::show(hwnd) {
            Ok(Some(value)) => Some(value),
            Ok(None) => return,
            Err(_) => {
                unsafe {
                    MessageBoxW(
                        Some(hwnd),
                        w!(
                            "No se pudo abrir la duración personalizada. Inténtalo otra vez o elige una duración rápida."
                        ),
                        w!("Nunvi · Temporizador"),
                        MB_OK | MB_ICONERROR,
                    );
                }
                return;
            }
        }
    } else {
        None
    };
    let replacing =
        ((980..=987).contains(&selection) || selection == 991) && snapshot.phase != Phase::Idle;
    let restarting = selection == 993 && snapshot.phase != Phase::Finished;
    if replacing || restarting || problem {
        let confirm = unsafe {
            MessageBoxW(
                Some(hwnd),
                if problem {
                    w!(
                        "No se pudo recuperar o guardar la cuenta. ¿Guardar el estado elegido reemplazando el archivo del temporizador?"
                    )
                } else if restarting {
                    w!("¿Reiniciar esta cuenta desde su duración inicial?")
                } else {
                    w!("¿Reemplazar la cuenta actual y su progreso por una nueva?")
                },
                w!("Nunvi · Temporizador"),
                MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
            )
        };
        if confirm != IDYES {
            return;
        }
    }
    let mut failed = false;
    APP.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(app) = slot.as_mut() else {
            return;
        };
        let mut next = app.countdown;
        let now = dynamicbar_native_preview::reminders::unix_now();
        let mut completed = false;
        match selection {
            987 => {
                if next.start(custom.unwrap(), now).is_err() {
                    return;
                }
            }
            980..=986 => {
                let seconds = [60, 300, 900, 1500, 2700, 3600, 5400][(selection - 980) as usize];
                if next.start(seconds, now).is_err() {
                    return;
                }
            }
            988 if snapshot == app.countdown => {
                if next.phase == Phase::Paused {
                    next.resume(now);
                } else {
                    completed = next.pause(now);
                }
            }
            989 if snapshot == app.countdown => next.cancel(),
            991 => {
                if next.start_pomodoro(now).is_err() {
                    return;
                }
            }
            992 if snapshot == app.countdown => {
                if next.next_stage(now).is_err() {
                    return;
                }
            }
            993 if snapshot == app.countdown => {
                if next.restart(now).is_err() {
                    return;
                }
            }
            994 | 995 if snapshot == app.countdown => {
                if next
                    .extend(if selection == 994 { 60 } else { 300 }, now)
                    .is_err()
                {
                    return;
                }
            }
            _ => return,
        }
        if next.save(&app.preferences_directory).is_err() {
            failed = true;
            return;
        }
        app.countdown = next;
        app.countdown_problem = false;
        app.countdown_notice = (completed
            && app
                .preferences
                .allow_notice(app.target == 1.0 || app.fullscreen_hidden))
        .then(|| Instant::now() + std::time::Duration::from_secs(5));
        app.refresh_countdown();
        app.repaint();
    });
    if failed {
        unsafe {
            MessageBoxW(
                Some(hwnd),
                w!("No se pudo guardar el temporizador. Se conserva el estado anterior."),
                w!("Nunvi"),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}

pub fn choose_position(owner: HWND) {
    let Some((current, current_dock, problem, key, original, original_y, original_docks)) = APP
        .with(|slot| {
            let app = slot.borrow();
            let app = app.as_ref()?;
            let key = monitor_position(app.monitor).ok()?.1;
            Some((
                app.positions.get(&key),
                app.current_dock(),
                app.position_problem,
                key,
                app.positions.clone(),
                app.vertical_positions.clone(),
                app.docks.clone(),
            ))
        })
    else {
        return;
    };
    let choice = unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let _ = AppendMenuW(
            menu,
            MF_STRING | MF_GRAYED,
            0,
            w!("Posición y borde · monitor actual"),
        );
        for (id, label, fraction, dock) in [
            (1, w!("Arriba · izquierda"), 0, Dock::Top),
            (2, w!("Arriba · centro"), 500, Dock::Top),
            (3, w!("Arriba · derecha"), 1000, Dock::Top),
            (4, w!("Borde izquierdo · abrir hacia dentro"), 0, Dock::Left),
            (
                5,
                w!("Borde derecho · abrir hacia dentro"),
                1000,
                Dock::Right,
            ),
        ] {
            let _ = AppendMenuW(
                menu,
                MF_STRING
                    | if current == fraction && current_dock == dock {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    },
                id,
                label,
            );
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(
            menu,
            MF_STRING | MF_GRAYED,
            0,
            w!("También puedes arrastrar la barra cerrada con el botón derecho"),
        );
        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);
        let choice = crate::popup_menu::track(
            menu,
            TPM_NONOTIFY | TPM_RETURNCMD,
            point.x,
            point.y,
            None,
            owner,
            None,
        )
        .0;
        let _ = DestroyMenu(menu);
        choice
    };
    if !(1..=5).contains(&choice) {
        return;
    }
    if problem
        && unsafe {
            MessageBoxW(
                Some(owner),
                w!(
                    "Las posiciones guardadas no se pudieron leer. ¿Reemplazarlas por esta selección? Los demás datos de Nunvi se conservan."
                ),
                w!("Recuperar posiciones"),
                MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
            )
        } != IDYES
    {
        return;
    }
    let mut next = original.clone();
    let mut next_y = if problem {
        Positions::default()
    } else {
        original_y.clone()
    };
    let mut next_docks = if problem {
        Positions::default()
    } else {
        original_docks.clone()
    };
    let dock = match choice {
        4 => Dock::Left,
        5 => Dock::Right,
        _ => Dock::Top,
    };
    let y = if dock == Dock::Top {
        0
    } else {
        let old = next_y.get_or(&key, 0);
        if current_dock == Dock::Top && old == 0 {
            500
        } else {
            old
        }
    };
    let result = next
        .set(&key, [0, 500, 1000, 0, 1000][choice as usize - 1])
        .and_then(|_| next_y.set(&key, y))
        .and_then(|_| next_docks.set(&key, dock.code()))
        .and_then(|_| {
            let root = APP.with(|slot| {
                slot.borrow()
                    .as_ref()
                    .map(|app| app.preferences_directory.clone())
            });
            let root = root.ok_or_else(|| std::io::Error::other("Perfil no disponible"))?;
            position::save_layout(
                &root,
                [&next, &next_y, &next_docks],
                [&original, &original_y, &original_docks],
            )
        });
    APP.with(|slot| {
        if let Some(app) = slot.borrow_mut().as_mut() {
            if result.is_ok() {
                app.collapse(false);
                app.positions = next;
                app.vertical_positions = next_y;
                app.docks = next_docks;
                app.transition_panel = None;
                app.position_problem = false;
                app.repaint();
            } else {
                app.position_failure("No se pudo guardar la posición. Se conserva la anterior.");
            }
        }
    });
}

fn tray_menu(hwnd: HWND, w: WPARAM) -> i32 {
    APP.with(|slot| {
        if let Ok(mut slot) = slot.try_borrow_mut()
            && let Some(app) = slot.as_mut()
            && app.fullscreen_hidden
            && app
                .snooze
                .remaining(dynamicbar_native_preview::reminders::unix_now())
                .is_none()
        {
            app.set_suppressed(false);
        }
    });
    let glow_motion = APP.with(|slot| {
        slot.try_borrow()
            .ok()
            .is_some_and(|app| app.as_ref().is_some_and(|app| app.preferences.glow_motion))
    });
    let wheel_enabled = APP.with(|slot| {
        slot.try_borrow()
            .ok()
            .is_some_and(|app| app.as_ref().is_some_and(|app| app.preferences.volume_wheel))
    });
    let (concentration, pending) = APP.with(|slot| {
        slot.try_borrow()
            .ok()
            .and_then(|app| {
                app.as_ref()
                    .map(|app| (app.preferences.concentration, app.reminder_count))
            })
            .unwrap_or_default()
    });
    let shortcuts = APP.with(|slot| {
        slot.try_borrow()
            .ok()
            .is_some_and(|app| app.as_ref().is_some_and(|app| app.hotkeys.is_some()))
    });
    unsafe {
        let mut point = POINT::default();
        let Ok(menu) = CreatePopupMenu() else {
            return 0;
        };
        let enabled = if IsWindowEnabled(hwnd).as_bool() {
            MF_STRING
        } else {
            MF_STRING | MF_GRAYED
        };
        let _ = AppendMenuW(menu, enabled, TRAY_OPEN as usize, w!("Abrir"));
        let _ = AppendMenuW(menu, enabled, TRAY_HIDE as usize, w!("Ocultar un rato…"));
        let _ = AppendMenuW(
            menu,
            enabled,
            TRAY_HELP as usize,
            w!("Gestos y atajos · F1"),
        );
        let _ = AppendMenuW(
            menu,
            enabled,
            TRAY_NOTICES as usize,
            w!("Notificaciones de Windows…"),
        );
        let pending_label: Vec<_> = format!("Ver pendientes · {pending}")
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let _ = AppendMenuW(
            menu,
            enabled | if pending == 0 { MF_GRAYED } else { MF_ENABLED },
            TRAY_PENDING as usize,
            windows::core::PCWSTR(pending_label.as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            enabled
                | if concentration {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                },
            TRAY_CONCENTRATION as usize,
            w!("Modo concentración"),
        );
        let _ = AppendMenuW(
            menu,
            enabled,
            TRAY_SETTINGS as usize,
            w!("Ajustes de Nunvi…"),
        );
        let demo = APP.with(|slot| slot.borrow().as_ref().is_none_or(|app| app.demo));
        let _ = AppendMenuW(
            menu,
            enabled | if demo { MF_GRAYED } else { MF_STRING },
            TRAY_UPDATES as usize,
            w!("Buscar actualizaciones…"),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING
                | if glow_motion {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                },
            TRAY_GLOW as usize,
            w!("Glow en movimiento · al reproducir"),
        );
        let _ = AppendMenuW(menu, MF_STRING, TRAY_CAPTURE as usize, w!("Guardar algo…"));
        let _ = AppendMenuW(
            menu,
            enabled,
            TRAY_COPIES as usize,
            w!("Copias · portapapeles…"),
        );
        let _ = AppendMenuW(menu, enabled, TRAY_COUNTDOWN as usize, w!("Temporizador…"));
        let _ = AppendMenuW(
            menu,
            enabled,
            TRAY_POSITION as usize,
            w!("Posición de la barra…"),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(
            menu,
            MF_STRING
                | if wheel_enabled {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                },
            TRAY_WHEEL as usize,
            w!("Volumen con rueda · barra cerrada"),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING | if shortcuts { MF_CHECKED } else { MF_UNCHECKED },
            TRAY_HOTKEYS as usize,
            w!("Atajos globales · Ctrl+Alt+D / Ctrl+Alt+G"),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, TRAY_EXIT as usize, w!("Salir"));
        if w.0 != 0 {
            point = POINT {
                x: w.0 as i16 as i32,
                y: (w.0 >> 16) as i16 as i32,
            };
        } else {
            let _ = GetCursorPos(&mut point);
        }
        let _ = SetForegroundWindow(hwnd);
        let selected = crate::popup_menu::track(
            menu,
            TPM_RIGHTBUTTON | TPM_NONOTIFY | TPM_RETURNCMD,
            point.x,
            point.y,
            None,
            hwnd,
            None,
        )
        .0;
        let _ = DestroyMenu(menu);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        selected
    }
}

fn edit_preferences(hwnd: HWND) -> Result<Option<Preferences>> {
    let context = APP.with(|slot| {
        let mut slot = slot.borrow_mut();
        let app = slot.as_mut()?;
        app.open(true);
        Some((
            app.preferences,
            app.preferences_directory.clone(),
            app.preferences_problem,
            app.demo,
        ))
    });
    let Some((preferences, directory, warning, demo)) = context else {
        return Ok(None);
    };
    crate::settings_dialog::show(hwnd, preferences, &directory, warning, demo)
}

fn pc_generation(action: u32, snapshot: &Snapshot) -> u64 {
    if [
        PC_BACK_TEN,
        PC_FORWARD_TEN,
        PC_LYRIC_EARLIER,
        PC_LYRIC_LATER,
        PC_LYRIC_RESET,
        PC_LYRIC_RETRY,
    ]
    .contains(&action)
    {
        snapshot.track.as_ref().map_or(0, |track| track.generation)
    } else {
        snapshot.volume_generation
    }
}

pub fn settings_pc_controls(owner: HWND) -> Result<()> {
    let Some((snapshot, demo, lyric_state)) = APP.with(|slot| {
        slot.borrow().as_ref().map(|app| {
            (
                app.data.clone(),
                app.demo,
                (
                    app.lyrics.is_some(),
                    app.lyric_timing.milliseconds(),
                    app.lyric_song.is_some() && app.lyric_worker.is_some() && !app.lyric_pending,
                ),
            )
        })
    }) else {
        return Ok(());
    };
    let choice = unsafe {
        let menu = CreatePopupMenu()?;
        for (id, caption, available) in [
            (
                PC_MUTE,
                if snapshot.muted == Some(true) {
                    w!("Activar sonido")
                } else {
                    w!("Silenciar sonido")
                },
                snapshot.muted.is_some(),
            ),
            (
                PC_MICROPHONE,
                if snapshot.microphone_muted == Some(true) {
                    w!("Activar micrófono")
                } else {
                    w!("Silenciar micrófono")
                },
                snapshot.microphone_muted.is_some(),
            ),
            (PC_BRIGHTNESS, w!("Brillo de pantalla…"), !demo),
            (PC_OUTPUT, w!("Elegir salida de audio…"), !demo),
            (PC_SCREENSHOT, w!("Recorte de Windows…"), !demo),
            (
                PC_BACK_TEN,
                w!("Retroceder 10 segundos"),
                snapshot
                    .track
                    .as_ref()
                    .and_then(|track| track.seek_target())
                    .is_some(),
            ),
            (
                PC_FORWARD_TEN,
                w!("Avanzar 10 segundos"),
                snapshot
                    .track
                    .as_ref()
                    .and_then(|track| track.seek_target())
                    .is_some(),
            ),
            (
                PC_LYRIC_EARLIER,
                w!("Adelantar letra 0,5 s"),
                lyric_state.0 && lyric_state.1 < 5000,
            ),
            (
                PC_LYRIC_LATER,
                w!("Retrasar letra 0,5 s"),
                lyric_state.0 && lyric_state.1 > -5000,
            ),
            (
                PC_LYRIC_RESET,
                w!("Restablecer sincronización"),
                lyric_state.1 != 0,
            ),
            (
                PC_LYRIC_RETRY,
                w!("Reintentar letra en LRCLIB"),
                lyric_state.2,
            ),
        ] {
            let added = AppendMenuW(
                menu,
                if available {
                    MF_STRING
                } else {
                    MF_STRING | MF_GRAYED
                },
                id as usize,
                caption,
            );
            if let Err(error) = added {
                let _ = DestroyMenu(menu);
                return Err(error);
            }
        }
        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);
        let choice = crate::popup_menu::track(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY,
            point.x,
            point.y,
            None,
            owner,
            None,
        )
        .0 as u32;
        let _ = DestroyMenu(menu);
        choice
    };
    APP.with(|slot| {
        if let Some(app) = slot.borrow_mut().as_mut() {
            match choice {
                PC_BACK_TEN | PC_FORWARD_TEN
                    if pc_generation(choice, &app.data) == pc_generation(choice, &snapshot) =>
                {
                    app.skip_ten(choice == PC_FORWARD_TEN)
                }
                PC_LYRIC_RETRY
                    if pc_generation(choice, &app.data) == pc_generation(choice, &snapshot) =>
                {
                    app.retry_lyrics()
                }
                PC_LYRIC_EARLIER | PC_LYRIC_LATER | PC_LYRIC_RESET
                    if pc_generation(choice, &app.data) == pc_generation(choice, &snapshot)
                        && app.lyric_song.is_some()
                        && (app.lyrics.is_some() || choice == PC_LYRIC_RESET) =>
                {
                    if choice == PC_LYRIC_RESET {
                        app.lyric_timing = Default::default();
                    } else {
                        app.lyric_timing.adjust(if choice == PC_LYRIC_EARLIER {
                            500
                        } else {
                            -500
                        });
                    }
                    if let Some(song) = &app.lyric_song {
                        app.lyric_timings.remember(song, app.lyric_timing);
                    }
                    app.check_lyrics();
                }
                PC_MUTE => {
                    if let Some(value) = snapshot.muted {
                        app.set_mute(pc_generation(choice, &snapshot), !value);
                    }
                }
                PC_MICROPHONE => {
                    if let Some(value) = snapshot.microphone_muted {
                        if let Some(worker) = &app.worker {
                            worker.set_microphone(pc_generation(choice, &snapshot), !value);
                        } else {
                            app.data
                                .demo_set_microphone(pc_generation(choice, &snapshot), !value);
                        }
                    }
                }
                _ => {}
            }
            app.repaint();
        }
    });
    if !demo {
        if choice == PC_BRIGHTNESS {
            crate::pc_tools::launch(false, owner).map_err(Error::from)?;
        }
        if choice == PC_OUTPUT || choice == PC_SCREENSHOT {
            unsafe {
                let result = ShellExecuteW(
                    Some(owner),
                    w!("open"),
                    if choice == PC_OUTPUT {
                        w!("ms-settings:apps-volume")
                    } else {
                        w!("ms-screenclip:")
                    },
                    None,
                    None,
                    SW_SHOWNORMAL,
                );
                if result.0 as usize <= 32 {
                    return Err(Error::from_thread());
                }
            }
        }
    }
    Ok(())
}

fn pc_menu(hwnd: HWND) -> (u32, u64, Option<bool>, Option<bool>) {
    let lyric_state = APP.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|a| {
                (
                    a.lyrics.is_some(),
                    a.lyric_timing.milliseconds(),
                    a.lyric_song.is_some() && a.lyric_worker.is_some() && !a.lyric_pending,
                    a.lyric_pending,
                )
            })
            .unwrap_or_default()
    });
    let Some((snapshot, button, concentration, pending)) = APP.with(|slot| {
        slot.try_borrow().ok().and_then(|app| {
            app.as_ref().map(|app| {
                (
                    app.data.clone(),
                    app.controls.quick,
                    app.preferences.concentration,
                    app.reminder_count,
                )
            })
        })
    }) else {
        return (0, 0, None, None);
    };
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return (0, 0, None, None);
        };
        let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, w!("Herramientas de Nunvi"));
        let _ = AppendMenuW(menu, MF_STRING, PC_HIDE as usize, w!("Ocultar un rato…"));
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            PC_HELP as usize,
            w!("Gestos y atajos · F1"),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            PC_NOTICES as usize,
            w!("Notificaciones de Windows…"),
        );
        let pending_label: Vec<_> = format!("Ver pendientes · {pending}")
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let _ = AppendMenuW(
            menu,
            MF_STRING | if pending == 0 { MF_GRAYED } else { MF_ENABLED },
            PC_PENDING as usize,
            windows::core::PCWSTR(pending_label.as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING
                | if concentration {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                },
            PC_CONCENTRATION as usize,
            w!("Modo concentración"),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let caption = match snapshot.muted {
            Some(true) => w!("Activar sonido"),
            Some(false) => w!("Silenciar sonido"),
            None => w!("Sonido no disponible"),
        };
        let offset: Vec<_> = format!(
            "Ajuste de letra · {:+.1} s · se recuerda en esta sesión",
            f64::from(lyric_state.1) / 1000.0
        )
        .encode_utf16()
        .chain(Some(0))
        .collect();
        let _ = AppendMenuW(
            menu,
            MF_STRING | MF_GRAYED,
            0,
            windows::core::PCWSTR(offset.as_ptr()),
        );
        for (id, label, enabled) in [
            (
                PC_LYRIC_EARLIER,
                w!("Adelantar letra 0,5 s"),
                lyric_state.0 && lyric_state.1 < 5000,
            ),
            (
                PC_LYRIC_LATER,
                w!("Retrasar letra 0,5 s"),
                lyric_state.0 && lyric_state.1 > -5000,
            ),
            (
                PC_LYRIC_RESET,
                w!("Restablecer sincronización"),
                lyric_state.1 != 0,
            ),
            (
                PC_LYRIC_RETRY,
                if lyric_state.3 {
                    w!("Consultando letra…")
                } else {
                    w!("Reintentar letra en LRCLIB")
                },
                lyric_state.2,
            ),
        ] {
            let _ = AppendMenuW(
                menu,
                MF_STRING | if enabled { MF_ENABLED } else { MF_GRAYED },
                id as usize,
                label,
            );
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let can_seek = snapshot
            .track
            .as_ref()
            .and_then(|track| track.seek_target())
            .is_some();
        for (id, text) in [
            (PC_BACK_TEN, w!("Retroceder 10 segundos\tCtrl+←")),
            (PC_FORWARD_TEN, w!("Avanzar 10 segundos\tCtrl+→")),
        ] {
            let _ = AppendMenuW(
                menu,
                if can_seek {
                    MF_STRING
                } else {
                    MF_STRING | MF_GRAYED
                },
                id as usize,
                text,
            );
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(
            menu,
            MF_STRING
                | if snapshot.muted.is_none() {
                    MF_GRAYED
                } else {
                    MF_ENABLED
                },
            PC_MUTE as usize,
            caption,
        );
        if snapshot.audio_error {
            let _ = AppendMenuW(
                menu,
                MF_STRING | MF_GRAYED,
                0,
                w!("No se pudo cambiar el silencio · reintenta"),
            );
        }
        let _ = AppendMenuW(
            menu,
            MF_STRING
                | if snapshot.microphone_muted.is_none() {
                    MF_GRAYED
                } else {
                    MF_ENABLED
                },
            PC_MICROPHONE as usize,
            match snapshot.microphone_muted {
                Some(true) => w!("Activar micrófono · comunicaciones"),
                Some(false) => w!("Silenciar micrófono · comunicaciones"),
                None => w!("Micrófono no disponible"),
            },
        );
        if snapshot.microphone_error {
            let _ = AppendMenuW(
                menu,
                MF_STRING | MF_GRAYED,
                0,
                w!("No se pudo cambiar el micrófono · reintenta"),
            );
        }
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            PC_OUTPUT as usize,
            w!("Elegir salida de audio en Windows…"),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            PC_BRIGHTNESS as usize,
            w!("Brillo de pantalla…"),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            PC_STARTUP as usize,
            w!("Inicio con Windows…"),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            PC_SCREENSHOT as usize,
            w!("Recorte de Windows…"),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            PC_COPIES as usize,
            w!("Copias · portapapeles…"),
        );
        let _ = AppendMenuW(menu, MF_STRING, PC_COUNTDOWN as usize, w!("Temporizador…"));
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            PC_POSITION as usize,
            w!("Posición de la barra…"),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            PC_SETTINGS as usize,
            w!("Ajustes de Nunvi…"),
        );
        let mut anchor = RECT::default();
        let _ = GetWindowRect(button, &mut anchor);
        let _ = SetForegroundWindow(hwnd);
        let selected = crate::popup_menu::track(
            menu,
            TPM_NONOTIFY | TPM_RETURNCMD,
            anchor.left,
            anchor.bottom,
            None,
            hwnd,
            None,
        )
        .0;
        let _ = DestroyMenu(menu);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        (
            selected as u32,
            pc_generation(selected as u32, &snapshot),
            snapshot.muted,
            snapshot.microphone_muted,
        )
    }
}

fn source_menu(hwnd: HWND) -> Option<Option<u64>> {
    let (snapshot, button) = APP.with(|slot| {
        slot.try_borrow().ok().and_then(|app| {
            app.as_ref()
                .map(|app| (app.data.clone(), app.controls.source))
        })
    })?;
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        let automatic = MF_STRING
            | if snapshot.preferred_source.is_none() {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            };
        let _ = AppendMenuW(menu, automatic, 300, w!("Automático · Windows"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        for (index, source) in snapshot.sources.iter().enumerate() {
            let text: Vec<_> = source.label.encode_utf16().chain(Some(0)).collect();
            let checked = if snapshot
                .preferred_source
                .as_ref()
                .is_some_and(|s| s.id == source.id)
            {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            };
            let _ = AppendMenuW(
                menu,
                MF_STRING | checked,
                301 + index,
                windows::core::PCWSTR(text.as_ptr()),
            );
        }
        if let Some(source) = &snapshot.preferred_source
            && !snapshot.sources.iter().any(|s| s.id == source.id)
        {
            let text: Vec<_> = format!("{} · cerrada; vuelve a elegir", source.label)
                .encode_utf16()
                .chain(Some(0))
                .collect();
            let _ = AppendMenuW(
                menu,
                MF_STRING | MF_GRAYED | MF_CHECKED,
                0,
                windows::core::PCWSTR(text.as_ptr()),
            );
        }
        if snapshot.sources.is_empty() {
            let _ = AppendMenuW(
                menu,
                MF_STRING | MF_GRAYED,
                0,
                w!("Sin reproductores disponibles"),
            );
        }
        let mut anchor = RECT::default();
        let _ = GetWindowRect(button, &mut anchor);
        let _ = SetForegroundWindow(hwnd);
        let selected = crate::popup_menu::track(
            menu,
            TPM_NONOTIFY | TPM_RETURNCMD,
            anchor.left,
            anchor.bottom,
            None,
            hwnd,
            None,
        )
        .0;
        let _ = DestroyMenu(menu);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        if selected == 300 {
            Some(None)
        } else {
            snapshot
                .sources
                .get(selected.checked_sub(301)? as usize)
                .map(|s| Some(s.id))
        }
    }
}

fn draft_action(hwnd: HWND, action: u32) {
    use dynamicbar_native_preview::draft;
    let Some((directory, current)) = APP.with(|slot| {
        let app = slot.borrow();
        let app = app.as_ref()?;
        (!app.shelf.is_editing())
            .then(|| (app.preferences_directory.clone(), app.shelf.input_text()))
    }) else {
        return;
    };
    let confirm = |message: &str| {
        let text: Vec<_> = message.encode_utf16().chain(Some(0)).collect();
        unsafe {
            MessageBoxW(
                Some(hwnd),
                windows::core::PCWSTR(text.as_ptr()),
                w!("Borrador de Guardados"),
                MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
            ) == IDYES
        }
    };
    let result = (|| -> std::io::Result<Option<(Option<String>, &'static str)>> {
        match action {
            shelf_ui::DRAFT_SAVE => {
                if let Some(saved) = draft::load(&directory)?
                    && saved != current
                    && !confirm(
                        "¿Reemplazar el borrador guardado por el texto actual? Solo se conserva un borrador por perfil.",
                    )
                {
                    return Ok(None);
                }
                draft::save(&directory, &current)?;
                Ok(Some((
                    None,
                    "Borrador guardado en este equipo · puedes recuperarlo desde Más",
                )))
            }
            shelf_ui::DRAFT_RESTORE => {
                let Some(saved) = draft::load(&directory)? else {
                    return Ok(Some((None, "Todavía no hay un borrador guardado")));
                };
                if !current.is_empty()
                    && current != saved
                    && !confirm(
                        "¿Reemplazar el texto que estás escribiendo por el borrador guardado? El texto actual no se guardará automáticamente.",
                    )
                {
                    return Ok(None);
                }
                Ok(Some((
                    Some(saved),
                    "Borrador recuperado · Guardar lo añade a Guardados",
                )))
            }
            shelf_ui::DRAFT_CLEAR => {
                if !confirm(
                    "¿Descartar el borrador guardado en este equipo? El texto del campo y el contenido de Guardados se conservan.",
                ) {
                    return Ok(None);
                }
                draft::clear(&directory)?;
                Ok(Some((
                    None,
                    "Borrador guardado descartado · texto actual conservado",
                )))
            }
            _ => Ok(None),
        }
    })();
    APP.with(|slot| {
        let mut slot = slot.borrow_mut();
        if let Some(app) = slot.as_mut() {
            match result {
                Ok(Some((value, status))) => {
                    if let Some(value) = value
                        && (app.shelf.input_text() != current || !app.shelf.restore_draft(&value))
                    {
                        app.shelf
                            .status("El texto cambió · vuelve a recuperar el borrador");
                        return;
                    }
                    app.shelf.status(status);
                }
                Err(error) => app
                    .shelf
                    .status(&format!("No se completó la acción del borrador: {error}")),
                Ok(None) => {}
            }
            app.repaint();
        }
    });
}

fn direct_shelf_command(action: u32) -> Option<WPARAM> {
    match action {
        shelf_ui::USE | shelf_ui::RELINK | shelf_ui::REMIND | shelf_ui::TYPE_FILTER => {
            Some(WPARAM(action as usize))
        }
        shelf_ui::DETAIL => Some(WPARAM(
            shelf_ui::LIST as usize | ((LBN_DBLCLK as usize) << 16),
        )),
        _ => None,
    }
}

fn shelf_menu_current(
    action: u32,
    captured: &Option<Item>,
    current: &Option<Item>,
    was_editing: bool,
    editing: bool,
) -> bool {
    if [
        shelf_ui::USE,
        shelf_ui::RELINK,
        shelf_ui::DETAIL,
        shelf_ui::REMIND,
        shelf_ui::EDIT,
        shelf_ui::COPY,
        shelf_ui::COPY_FILE,
        shelf_ui::OPEN_FOLDER,
        shelf_ui::REMOVE,
        crate::file_tools::ZIP,
        crate::file_tools::PNG,
        crate::file_tools::JPEG,
    ]
    .contains(&action)
    {
        captured.is_some() && captured == current && was_editing == editing
    } else {
        true
    }
}
fn shelf_more_menu(hwnd: HWND, point: Option<POINT>) -> Option<u32> {
    let (item, editing, undo, transfer, reopen, has_draft) = APP.with(|slot| {
        let app = slot.try_borrow().ok()?;
        let app = app.as_ref()?;
        Some((
            app.shelf.selected(),
            app.shelf.is_editing(),
            app.shelf
                .store
                .as_ref()
                .is_some_and(dynamicbar_native_preview::shelf::Shelf::can_undo_remove),
            app.shelf.store.is_some() && !app.demo,
            app.shelf.store.is_none(),
            !app.shelf.input_text().trim().is_empty(),
        ))
    })?;
    unsafe {
        let button = GetDlgItem(Some(hwnd), shelf_ui::MORE as i32).ok()?;
        let mut anchor = RECT::default();
        let _ = GetWindowRect(button, &mut anchor);
        if let Some(point) = point {
            anchor.left = point.x;
            anchor.bottom = point.y;
        }
        let menu = CreatePopupMenu().ok()?;
        let flag = |enabled| {
            if enabled {
                MF_STRING
            } else {
                MF_STRING | MF_GRAYED
            }
        };
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            shelf_ui::TYPE_FILTER as usize,
            w!("Filtrar por tipo…"),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        if reopen {
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                shelf_ui::REOPEN as usize,
                w!("Reintentar abrir Guardados"),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        }
        if let Some(item) = &item {
            if item.kind != dynamicbar_native_preview::shelf::Kind::Text {
                let _ = AppendMenuW(
                    menu,
                    flag(!editing),
                    shelf_ui::USE as usize,
                    if !item.available() {
                        w!("Vincular archivo original…")
                    } else if item.kind == dynamicbar_native_preview::shelf::Kind::File {
                        w!("Abrir archivo original")
                    } else {
                        w!("Abrir enlace")
                    },
                );
            }
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                shelf_ui::DETAIL as usize,
                if item.kind == dynamicbar_native_preview::shelf::Kind::File {
                    w!("Ver ruta completa")
                } else {
                    w!("Ver contenido completo")
                },
            );
            let _ = AppendMenuW(
                menu,
                flag(!editing),
                shelf_ui::REMIND as usize,
                w!("Recordatorio…"),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        }
        let _ = AppendMenuW(
            menu,
            flag(
                !editing
                    && item
                        .as_ref()
                        .is_some_and(|i| i.kind != dynamicbar_native_preview::shelf::Kind::File),
            ),
            shelf_ui::EDIT as usize,
            w!("Editar\tF2"),
        );
        let copy_label = match item.as_ref().map(|item| item.kind) {
            Some(dynamicbar_native_preview::shelf::Kind::File) => {
                w!("Copiar ruta del original\tCtrl+C")
            }
            Some(dynamicbar_native_preview::shelf::Kind::Link) => w!("Copiar enlace\tCtrl+C"),
            _ => w!("Copiar texto\tCtrl+C"),
        };
        let _ = AppendMenuW(
            menu,
            flag(item.is_some()),
            shelf_ui::COPY as usize,
            copy_label,
        );
        if let Some(item) = item
            .as_ref()
            .filter(|item| item.kind == dynamicbar_native_preview::shelf::Kind::File)
        {
            let demo = APP.with(|slot| slot.borrow().as_ref().is_none_or(|app| app.demo));
            let _ = AppendMenuW(
                menu,
                flag(!editing),
                shelf_ui::RELINK as usize,
                w!("Cambiar archivo vinculado…"),
            );
            let _ = AppendMenuW(
                menu,
                flag(!demo && item.path().is_some_and(|path| path.is_file())),
                shelf_ui::COPY_FILE as usize,
                w!("Copiar archivo para pegar"),
            );
        }
        let _ = AppendMenuW(
            menu,
            flag(
                item.as_ref()
                    .and_then(|item| item.parent_folder())
                    .is_some(),
            ),
            shelf_ui::OPEN_FOLDER as usize,
            if item.as_ref().is_some_and(|item| item.available()) {
                w!("Mostrar en carpeta")
            } else {
                w!("Abrir carpeta de origen")
            },
        );
        if editing {
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                shelf_ui::CANCEL_EDIT as usize,
                w!("Cancelar edición\tEsc"),
            );
        }
        let path = item.as_ref().and_then(|item| item.path());
        for (action, label) in [
            (crate::file_tools::ZIP, w!("Crear ZIP…")),
            (crate::file_tools::PNG, w!("Convertir a PNG…")),
            (crate::file_tools::JPEG, w!("Convertir a JPG…")),
        ] {
            let allowed = !editing
                && path
                    .as_ref()
                    .is_some_and(|path| crate::file_tools::supported(path, action));
            let _ = AppendMenuW(menu, flag(allowed), action as usize, label);
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        for (id, label, enabled) in [
            (
                shelf_ui::DRAFT_SAVE,
                w!("Guardar borrador…"),
                !editing && has_draft,
            ),
            (shelf_ui::DRAFT_RESTORE, w!("Recuperar borrador…"), !editing),
            (
                shelf_ui::DRAFT_CLEAR,
                w!("Descartar borrador guardado…"),
                !editing,
            ),
        ] {
            let _ = AppendMenuW(menu, flag(enabled), id as usize, label);
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(
            menu,
            flag(transfer && !editing),
            crate::transfer_ui::EXPORT as usize,
            w!("Exportar Guardados…"),
        );
        let _ = AppendMenuW(
            menu,
            flag(transfer && !editing),
            crate::transfer_ui::IMPORT as usize,
            w!("Importar Guardados…"),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(
            menu,
            flag(item.is_some() && !editing),
            shelf_ui::REMOVE as usize,
            w!("Retirar de Guardados\tSupr"),
        );
        let _ = AppendMenuW(
            menu,
            flag(undo && !editing),
            shelf_ui::UNDO_REMOVE as usize,
            w!("Deshacer última retirada\tCtrl+Z"),
        );
        let choice = crate::popup_menu::track(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY,
            anchor.left,
            anchor.bottom,
            None,
            hwnd,
            None,
        )
        .0 as u32;
        let _ = DestroyMenu(menu);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        if choice == 0 {
            return None;
        }
        let current = APP.with(|slot| {
            let mut slot = slot.borrow_mut();
            let Some(app) = slot.as_mut() else {
                return false;
            };
            let valid = shelf_menu_current(
                choice,
                &item,
                &app.shelf.selected(),
                editing,
                app.shelf.is_editing(),
            );
            if !valid {
                app.shelf
                    .status("La selección cambió · abre de nuevo las acciones del elemento");
            }
            valid
        });
        current.then_some(choice)
    }
}

fn change_pending_reminders(hwnd: HWND, postpone: bool) {
    let snapshot: Vec<_> = APP.with(|slot| {
        let app = slot.borrow();
        let now = dynamicbar_native_preview::reminders::unix_now();
        app.as_ref()
            .and_then(|app| app.shelf.store.as_ref())
            .map_or_else(Vec::new, |store| {
                store
                    .items()
                    .iter()
                    .filter_map(|item| {
                        item.reminder
                            .filter(|&due| due <= now)
                            .map(|due| (item.id, due))
                    })
                    .collect()
            })
    });
    if snapshot.is_empty() {
        return;
    }
    let prompt = format!(
        "¿{} {} recordatorios vencidos?\n\nIncluye los ocultos por filtros o búsqueda. El contenido seguirá guardado en Guardados. Los recordatorios futuros no cambiarán.",
        if postpone {
            "Posponer diez minutos estos"
        } else {
            "Completar estos"
        },
        snapshot.len()
    );
    let prompt: Vec<_> = prompt.encode_utf16().chain(Some(0)).collect();
    if unsafe {
        MessageBoxW(
            Some(hwnd),
            windows::core::PCWSTR(prompt.as_ptr()),
            w!("Recordatorios vencidos"),
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
        )
    } != IDYES
    {
        return;
    }
    APP.with(|slot| {
        let mut app = slot.borrow_mut();
        let Some(app) = app.as_mut() else { return };
        let due =
            postpone.then(|| dynamicbar_native_preview::reminders::unix_now().saturating_add(600));
        let result = app
            .shelf
            .store
            .as_mut()
            .ok_or_else(|| std::io::Error::other("Guardados no disponible"))
            .and_then(|store| store.remind_batch(&snapshot, due));
        app.update_reminders(false);
        match result {
            Ok(count) => {
                app.shelf.error = None;
                app.shelf.refresh(Some(&format!(
                    "{count} recordatorios {} · contenido conservado",
                    if postpone {
                        "pospuestos 10 min"
                    } else {
                        "completados"
                    }
                )));
            }
            Err(error) => {
                app.shelf.error = Some(format!("No se cambiaron los recordatorios: {error}"));
                app.shelf.refresh(None);
            }
        }
        app.repaint();
    });
}

fn reminder_action_current(
    choice: u32,
    captured: &Option<Item>,
    current: &Option<Item>,
    editing: bool,
) -> bool {
    !matches!(choice, 501..=505 | 508 | 512)
        || (!editing && captured.is_some() && captured == current)
}

fn reminder_menu(hwnd: HWND, point: Option<POINT>) -> Option<(u32, Option<Item>)> {
    let (button, item, view, pending) = APP.with(|slot| {
        slot.try_borrow().ok().and_then(|app| {
            app.as_ref().map(|app| {
                (
                    app.shelf.reminder_button,
                    app.shelf.selected().filter(|_| !app.shelf.is_editing()),
                    app.shelf.view,
                    app.shelf.store.as_ref().map_or(0, |store| {
                        store
                            .items()
                            .iter()
                            .filter(|item| {
                                item.reminder.is_some_and(|due| {
                                    due <= dynamicbar_native_preview::reminders::unix_now()
                                })
                            })
                            .count()
                    }),
                )
            })
        })
    })?;
    unsafe {
        let mut anchor = RECT::default();
        let _ = GetWindowRect(button, &mut anchor);
        if let Some(point) = point {
            anchor.left = point.x;
            anchor.bottom = point.y;
        }
        let menu = CreatePopupMenu().ok()?;
        let enabled = if item.is_some() {
            MF_STRING
        } else {
            MF_STRING | MF_GRAYED
        };
        if let Some(due) = item.as_ref().and_then(|i| i.reminder) {
            let text: Vec<_> = format!(
                "Programado: {}",
                dynamicbar_native_preview::calendar::describe_due(due)
            )
            .encode_utf16()
            .chain(Some(0))
            .collect();
            let _ = AppendMenuW(
                menu,
                MF_STRING | MF_GRAYED,
                0,
                windows::core::PCWSTR(text.as_ptr()),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        }
        let overdue = item
            .as_ref()
            .and_then(|item| item.reminder)
            .is_some_and(|due| due <= dynamicbar_native_preview::reminders::unix_now());
        let times = if overdue {
            [
                (501, w!("Posponer 1 minuto")),
                (502, w!("Posponer 10 minutos")),
                (503, w!("Posponer 30 minutos")),
                (504, w!("Posponer 1 hora")),
                (508, w!("Elegir otra fecha y hora…")),
            ]
        } else {
            [
                (501, w!("En 1 minuto")),
                (502, w!("En 10 minutos")),
                (503, w!("En 30 minutos")),
                (504, w!("En 1 hora")),
                (508, w!("Elegir fecha y hora…")),
            ]
        };
        for (id, text) in times {
            let _ = AppendMenuW(menu, enabled, id, text);
        }
        let _ = AppendMenuW(
            menu,
            enabled,
            512,
            if overdue {
                w!("Posponer un tiempo personalizado…")
            } else {
                w!("En un tiempo personalizado…")
            },
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(
            menu,
            if item.as_ref().is_some_and(|i| i.reminder.is_some()) {
                MF_STRING
            } else {
                MF_STRING | MF_GRAYED
            },
            505,
            if overdue {
                w!("Listo · completar solo el recordatorio")
            } else {
                w!("Quitar recordatorio · conservar contenido")
            },
        );
        for (id, label, target) in [
            (
                506,
                w!("Ver todos los pendientes"),
                dynamicbar_native_preview::shelf::View::Pending,
            ),
            (
                509,
                w!("Ver próximos recordatorios"),
                dynamicbar_native_preview::shelf::View::Scheduled,
            ),
            (
                507,
                w!("Ver todo lo guardado"),
                dynamicbar_native_preview::shelf::View::All,
            ),
        ] {
            let _ = AppendMenuW(
                menu,
                MF_STRING
                    | if view == target {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    },
                id,
                label,
            );
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        for (id, label) in [
            (510, "Posponer todos los vencidos 10 min…"),
            (511, "Completar todos los vencidos…"),
        ] {
            let label: Vec<_> = label.encode_utf16().chain(Some(0)).collect();
            let _ = AppendMenuW(
                menu,
                if pending > 0 {
                    MF_STRING
                } else {
                    MF_STRING | MF_GRAYED
                },
                id,
                windows::core::PCWSTR(label.as_ptr()),
            );
        }
        let choice = crate::popup_menu::track(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY,
            anchor.left,
            anchor.bottom,
            None,
            hwnd,
            None,
        )
        .0 as u32;
        let _ = DestroyMenu(menu);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        if choice == 0 {
            return None;
        }
        let current = APP.with(|slot| {
            let mut slot = slot.borrow_mut();
            let app = slot.as_mut()?;
            let valid = reminder_action_current(
                choice,
                &item,
                &app.shelf.selected(),
                app.shelf.is_editing(),
            );
            if !valid {
                app.shelf
                    .status("El elemento cambió · abre de nuevo sus recordatorios");
            }
            valid.then_some(())
        });
        current.map(|()| (choice, item))
    }
}

fn prefers_reduced_motion() -> bool {
    let mut enabled = BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut enabled as *mut BOOL).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS::default(),
        );
    }
    !enabled.as_bool()
}

pub(crate) fn paint_root(hwnd: HWND, message: u32, w: WPARAM, _l: LPARAM) -> Option<LRESULT> {
    if message == WM_ERASEBKGND {
        return Some(LRESULT(1));
    }
    if message != WM_PAINT && message != WM_PRINTCLIENT {
        return None;
    }
    unsafe {
        let mut paint = PAINTSTRUCT::default();
        let dc = if message == WM_PAINT {
            BeginPaint(hwnd, &mut paint)
        } else {
            HDC(w.0 as *mut _)
        };
        let opening = HDC(GetPropW(hwnd, OPENING_FRAME).0);
        let source = if opening.is_invalid() {
            HDC(GetPropW(hwnd, controls::BACKDROP).0)
        } else {
            opening
        };
        let mut rect = RECT::default();
        let _ = GetClientRect(hwnd, &mut rect);
        if !source.is_invalid() {
            let _ = BitBlt(
                dc,
                0,
                0,
                rect.right,
                rect.bottom,
                Some(source),
                0,
                0,
                SRCCOPY,
            );
        }
        if message == WM_PAINT {
            let _ = EndPaint(hwnd, &paint);
        }
    }
    Some(LRESULT(0))
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == PC_TOOLS_OPEN {
        let _ = unsafe {
            PostMessageW(
                Some(hwnd),
                WM_COMMAND,
                WPARAM(controls::QUICK_CONTROLS as usize),
                LPARAM(-1),
            )
        };
        return LRESULT(0);
    }
    if [
        crate::clipboard_ui::EMBED_CLOSE_MESSAGE,
        crate::notification_ui::EMBED_CLOSE_MESSAGE,
    ]
    .contains(&message)
    {
        APP.with(|slot| {
            if let Some(app) = slot.borrow_mut().as_mut() {
                app.select_view(View::Music);
            }
        });
        return LRESULT(0);
    }
    if [
        crate::clipboard_ui::EMBED_SAVE_MESSAGE,
        crate::notification_ui::EMBED_SAVE_MESSAGE,
    ]
    .contains(&message)
    {
        APP.with(|slot| {
            if let Some(app) = slot.borrow_mut().as_mut() {
                let item = if message == crate::clipboard_ui::EMBED_SAVE_MESSAGE {
                    app.copies_panel
                        .as_mut()
                        .and_then(|panel| panel.take_saved())
                } else {
                    app.notices_panel
                        .as_mut()
                        .and_then(|panel| panel.take_saved())
                };
                if let Some(item) = item {
                    app.shelf.save(Ok(vec![item]), false);
                    app.select_view(View::Shelf);
                }
            }
        });
        return LRESULT(0);
    }
    if message == WM_COMMAND && (w.0 >> 16) & 0xffff == BN_CLICKED as usize {
        let command = (w.0 & 0xffff) as u32;
        if let Some(view) = View::from_command(command) {
            APP.with(|slot| {
                if let Some(app) = slot.borrow_mut().as_mut() {
                    app.interacting();
                    app.select_view(view);
                    if l.0 == 0 {
                        app.focus_view();
                    }
                }
            });
            return LRESULT(0);
        }
        if (1100..=1111).contains(&command) {
            time_panel_action(hwnd, command);
            return LRESULT(0);
        }
    }
    if message == HELP_OPEN {
        if unsafe { IsWindowEnabled(hwnd) }.as_bool() {
            let _ = crate::help::show(hwnd);
        }
        return LRESULT(0);
    }
    if message == crate::mixer_audio::UPDATED {
        APP.with(|slot| {
            if let Some(app) = slot.borrow_mut().as_mut()
                && let Some(worker) = &app.music_audio
                && app.music_audio_state.update(worker.take())
            {
                app.repaint();
            }
        });
        return LRESULT(0);
    }
    if message == crate::notification_provider::MESSAGE {
        crate::notification_ui::receive();
        APP.with(|slot| {
            if let Ok(mut slot) = slot.try_borrow_mut()
                && let Some(app) = slot.as_mut()
            {
                app.repaint();
            }
        });
        return LRESULT(0);
    }
    if message == crate::weather_provider::CHANGED
        || message == crate::weather_provider::CONFIG_CHANGED
    {
        APP.with(|slot| {
            if let Some(app) = slot.borrow_mut().as_mut() {
                if message == crate::weather_provider::CONFIG_CHANGED {
                    app.configure_weather();
                    let settings =
                        HWND(unsafe { GetPropW(hwnd, w!("Nunvi.Settings.Dialog.v1")) }.0);
                    if !settings.is_invalid() {
                        let _ = unsafe {
                            PostMessageW(
                                Some(settings),
                                crate::weather_provider::CONFIG_CHANGED,
                                WPARAM(0),
                                LPARAM(0),
                            )
                        };
                    }
                } else {
                    app.weather.tick(hwnd);
                }
                app.repaint();
            }
        });
        return LRESULT(0);
    }
    if message == NOTICES_OPEN {
        APP.with(|slot| {
            if let Some(app) = slot.borrow_mut().as_mut() {
                app.select_view(View::Notices);
                app.open(true);
            }
        });
        return LRESULT(0);
    }
    if message == WM_DPICHANGED {
        // Moving the rendered surface can notify synchronously while App is borrowed.
        let _ = unsafe { PostMessageW(Some(hwnd), DPI_REFRESH, WPARAM(0), LPARAM(0)) };
        return LRESULT(0);
    }
    if message == POSITION_ERROR {
        let error = APP.with(|slot| {
            slot.borrow_mut()
                .as_mut()
                .and_then(|app| app.position_error.take())
        });
        if let Some(error) = error {
            let text: Vec<_> = error.encode_utf16().chain(Some(0)).collect();
            unsafe {
                MessageBoxW(
                    Some(hwnd),
                    windows::core::PCWSTR(text.as_ptr()),
                    w!("Posición de Nunvi"),
                    MB_OK | MB_ICONERROR,
                );
            }
        }
        return LRESULT(0);
    }
    if message == WM_DESTROY {
        let _ =
            unsafe { windows::Win32::System::DataExchange::RemoveClipboardFormatListener(hwnd) };
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }
    if message == WM_CLIPBOARDUPDATE {
        if let Some(kind) = crate::clipboard_ui::on_change(hwnd) {
            APP.with(|slot| {
                if let Ok(mut slot) = slot.try_borrow_mut()
                    && let Some(app) = slot.as_mut()
                {
                    app.copied(kind);
                }
            });
        }
        return LRESULT(0);
    }
    if message == crate::clipboard_ui::CAPTURE_CHANGED_MESSAGE {
        APP.with(|slot| {
            if let Some(app) = slot.borrow_mut().as_mut() {
                app.clear_copy_feedback();
                app.repaint();
            }
        });
        return LRESULT(0);
    }
    if message == WM_MENUCHAR {
        return unsafe {
            crate::popup_menu::menu_char((w.0 & 0xffff) as u16, HMENU(l.0 as *mut _))
        };
    }
    if matches!(
        message,
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX
    ) {
        return controls::control_color(HWND(l.0 as *mut _), HDC(w.0 as *mut _));
    }
    if message == WM_MEASUREITEM && l.0 != 0 {
        let item = unsafe { &mut *(l.0 as *mut MEASUREITEMSTRUCT) };
        if item.CtlType == windows::Win32::UI::Controls::ODT_MENU {
            return unsafe { crate::popup_menu::measure(item) };
        }
        if item.CtlID == shelf_ui::LIST {
            item.itemHeight = scale(54, unsafe { GetDpiForWindow(hwnd) }.max(96)) as u32;
            return LRESULT(1);
        }
    }
    if message == WM_DRAWITEM && l.0 != 0 {
        let item = unsafe { &*(l.0 as *const DRAWITEMSTRUCT) };
        if item.CtlType == windows::Win32::UI::Controls::ODT_MENU {
            return unsafe { crate::popup_menu::draw(item) };
        }
        if item.CtlType == ODT_LISTBOX {
            return shelf_ui::draw_row(item);
        }
        let playing = !unsafe { GetPropW(item.hwndItem, w!("DynamicBar.Playing")) }.is_invalid();
        return controls::draw_button(item, playing);
    }
    if message == WM_NOTIFY && l.0 != 0 {
        let header = unsafe { &*(l.0 as *const NMHDR) };
        if controls::is_slider(header.idFrom) && header.code == NM_CUSTOMDRAW {
            return controls::draw_slider(unsafe { &*(l.0 as *const NMCUSTOMDRAW) });
        }
    }
    if let Some(result) = paint_root(hwnd, message, w, l) {
        return result;
    }
    if message == WM_MOUSEACTIVATE
        && unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32 & WS_EX_LAYERED.0 != 0
    {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    let tray_action = if message == TRAY_MESSAGE {
        match l.0 as u32 & 0xffff {
            WM_RBUTTONUP | WM_CONTEXTMENU => tray_menu(hwnd, w),
            WM_LBUTTONUP | NIN_SELECT | KEY_SELECT => TRAY_OPEN,
            _ => 0,
        }
    } else {
        0
    };
    let source_choice = if message == WM_COMMAND
        && (w.0 >> 16) & 0xffff == BN_CLICKED as usize
        && w.0 & 0xffff == SOURCE_SELECT as usize
    {
        source_menu(hwnd)
    } else {
        None
    };
    // Native menus and dialogs pump messages; never hold APP borrowed while they run.
    let context = if message == WM_CONTEXTMENU {
        APP.with(|slot| {
            let mut app = slot.borrow_mut();
            let app = app.as_mut()?;
            if !app.full || app.view != View::Shelf || w.0 != app.shelf.list.0 as usize {
                return None;
            }
            let screen = (l.0 != -1).then_some(POINT {
                x: (l.0 as u16 as i16) as i32,
                y: ((l.0 as u32 >> 16) as u16 as i16) as i32,
            });
            let point = app.shelf.context_anchor(screen)?;
            if unsafe { GetForegroundWindow() } == hwnd {
                let _ = unsafe { SetFocus(Some(app.shelf.list)) };
            }
            app.repaint();
            Some(point)
        })
    } else {
        None
    };
    let message = if context.is_some() {
        WM_COMMAND
    } else {
        message
    };
    let w = if context.is_some() {
        WPARAM(shelf_ui::MORE as usize)
    } else {
        w
    };
    let command = if context.is_some() {
        shelf_ui::MORE
    } else {
        (w.0 & 0xffff) as u32
    };
    let clicked =
        context.is_some() || message == WM_COMMAND && (w.0 >> 16) & 0xffff == BN_CLICKED as usize;
    if clicked {
        APP.with(|slot| {
            if let Ok(mut slot) = slot.try_borrow_mut()
                && let Some(app) = slot.as_mut()
                && app.full
            {
                app.interacting();
            }
        });
    }
    let pc_choice = if clicked && command == controls::HOME_OUTPUT {
        (PC_OUTPUT, 0, None, None)
    } else if clicked && command == controls::QUICK_CONTROLS && l.0 == -1 {
        pc_menu(hwnd)
    } else {
        (0, 0, None, None)
    };
    if clicked
        && matches!(
            command,
            controls::OPEN_MIXER | controls::VOLUME_MIXER | controls::HOME_MIXER
        )
        && unsafe { IsWindowEnabled(hwnd) }.as_bool()
    {
        let result = APP.with(|slot| slot.borrow_mut().as_mut().map_or(Ok(()), App::open_mixer));
        if let Err(error) = result {
            let caption: Vec<_> =
                format!("No se pudo abrir el mezclador ({:08X}).", error.code().0)
                    .encode_utf16()
                    .chain(Some(0))
                    .collect();
            unsafe {
                MessageBoxW(
                    Some(hwnd),
                    windows::core::PCWSTR(caption.as_ptr()),
                    w!("Nunvi"),
                    MB_OK | MB_ICONERROR,
                );
            }
        }
        APP.with(|slot| {
            if let Some(app) = slot.borrow_mut().as_mut() {
                app.repaint();
            }
        });
        return LRESULT(0);
    }
    if clicked && command == crate::mixer_ui::BACK {
        APP.with(|slot| {
            if let Some(app) = slot.borrow_mut().as_mut() {
                app.close_mixer();
            }
        });
        return LRESULT(0);
    }
    if pc_choice.0 == PC_HELP || message == TRAY_MESSAGE && tray_action == TRAY_HELP {
        let _ = unsafe { PostMessageW(Some(hwnd), HELP_OPEN, WPARAM(0), LPARAM(0)) };
        return LRESULT(0);
    }
    if pc_choice.0 == PC_HIDE || message == TRAY_MESSAGE && tray_action == TRAY_HIDE {
        hide_menu(hwnd);
        return LRESULT(0);
    }
    if pc_choice.0 == PC_NOTICES || message == TRAY_MESSAGE && tray_action == TRAY_NOTICES {
        let _ = unsafe { PostMessageW(Some(hwnd), NOTICES_OPEN, WPARAM(0), LPARAM(0)) };
        return LRESULT(0);
    }
    if (pc_choice.0 == PC_POSITION || message == TRAY_MESSAGE && tray_action == TRAY_POSITION)
        && unsafe { IsWindowEnabled(hwnd) }.as_bool()
    {
        choose_position(hwnd);
    }
    let settings_result = if (clicked && command == controls::QUICK_CONTROLS && l.0 != -1
        || pc_choice.0 == PC_SETTINGS
        || message == TRAY_MESSAGE && tray_action == TRAY_SETTINGS)
        && unsafe { IsWindowEnabled(hwnd) }.as_bool()
    {
        Some(edit_preferences(hwnd))
    } else {
        None
    };
    if clicked && command == controls::QUICK_CONTROLS && l.0 != -1 {
        if let Some(Ok(Some(preferences))) = settings_result {
            APP.with(|slot| {
                if let Some(app) = slot.borrow_mut().as_mut() {
                    app.apply_preferences(preferences);
                    app.repaint();
                }
            });
        }
        return LRESULT(0);
    }
    let more_choice = if clicked && command == shelf_ui::MORE {
        shelf_more_menu(hwnd, context)
    } else if clicked && command == shelf_ui::COPY {
        Some(shelf_ui::COPY)
    } else {
        None
    };
    let w = more_choice.and_then(direct_shelf_command).unwrap_or(w);
    let command = (w.0 & 0xffff) as u32;
    if let Some(action) = more_choice.filter(|action| {
        [
            shelf_ui::DRAFT_SAVE,
            shelf_ui::DRAFT_RESTORE,
            shelf_ui::DRAFT_CLEAR,
        ]
        .contains(action)
    }) {
        draft_action(hwnd, action);
    }
    if clicked
        && command == shelf_ui::TYPE_FILTER
        && let Some(kind) = kind_menu(hwnd)
    {
        APP.with(|slot| {
            if let Some(app) = slot.borrow_mut().as_mut() {
                app.shelf.kind = kind;
                app.shelf.refresh(None);
                app.repaint();
            }
        });
    }
    if (pc_choice.0 == PC_COUNTDOWN
        || clicked && command == controls::OPEN_TIME
        || message == TRAY_MESSAGE && tray_action == TRAY_COUNTDOWN)
        && unsafe { IsWindowEnabled(hwnd) }.as_bool()
    {
        countdown_menu(hwnd, None);
    }
    if clicked && command == controls::HOME_WEATHER && unsafe { IsWindowEnabled(hwnd) }.as_bool() {
        let directory = APP.with(|slot| {
            slot.borrow()
                .as_ref()
                .filter(|app| !app.demo && app.interactive)
                .map(|app| app.preferences_directory.clone())
        });
        if let Some(directory) = directory
            && crate::weather_provider::configure(hwnd, &directory).is_err()
        {
            unsafe {
                MessageBoxW(
                    Some(hwnd),
                    w!("No se pudo abrir el clima. Inténtalo desde Ajustes."),
                    w!("Nunvi"),
                    MB_OK | MB_ICONERROR,
                );
            }
        }
        return LRESULT(0);
    }
    if clicked && command == controls::ACTIVITY && unsafe { IsWindowEnabled(hwnd) }.as_bool() {
        if crate::notification_ui::summary().1.is_some() {
            let _ = unsafe { PostMessageW(Some(hwnd), NOTICES_OPEN, WPARAM(0), LPARAM(0)) };
            return LRESULT(0);
        }
        let timer = APP.with(|slot| {
            slot.borrow().as_ref().map(|app| {
                (
                    app.countdown.phase != dynamicbar_native_preview::countdown::Phase::Idle,
                    app.controls.activity,
                )
            })
        });
        if let Some((active, anchor)) = timer {
            if active {
                countdown_menu(hwnd, Some(anchor));
            } else {
                APP.with(|slot| {
                    if let Some(app) = slot.borrow_mut().as_mut() {
                        if app.reminder_count > 0 {
                            app.show_pending();
                        } else {
                            app.select_view(View::System);
                        }
                    }
                });
            }
        }
        return LRESULT(0);
    }
    if let Some(action) =
        more_choice.filter(|a| [crate::transfer_ui::EXPORT, crate::transfer_ui::IMPORT].contains(a))
    {
        let allowed = APP.with(|slot| {
            slot.borrow().as_ref().is_some_and(|app| {
                !app.demo && !app.shelf.is_editing() && app.shelf.store.is_some()
            })
        });
        if allowed {
            let export = action == crate::transfer_ui::EXPORT;
            let result = (|| -> std::io::Result<Option<String>> {
                let Some(path) = crate::transfer_ui::pick(hwnd, export)? else {
                    return Ok(None);
                };
                if export {
                    let items = APP
                        .with(|slot| {
                            slot.borrow().as_ref().and_then(|app| {
                                app.shelf.store.as_ref().map(|s| s.items().to_vec())
                            })
                        })
                        .ok_or_else(|| std::io::Error::other("Guardados no disponible"))?;
                    dynamicbar_native_preview::shelf_transfer::export(&path, &items)?;
                    return Ok(Some(format!(
                        "Exportados {} elementos · los archivos originales no se incluyen",
                        items.len()
                    )));
                }
                let items = dynamicbar_native_preview::shelf_transfer::read(&path)?;
                let preview = APP.with(|slot| {
                    let slot = slot.borrow();
                    slot.as_ref()
                        .and_then(|app| app.shelf.store.as_ref())
                        .ok_or_else(|| std::io::Error::other("Guardados no disponible"))?
                        .preview_import(&items, dynamicbar_native_preview::reminders::unix_now())
                })?;
                if preview.added == 0 {
                    return Ok(Some("La copia no contiene elementos nuevos · contenido y recordatorios actuales conservados".into()));
                }
                let message:Vec<_>=format!("Se añadirán {} elementos nuevos.\n{} coincidencias repetidas se omitirán.\n\nEntre los nuevos:\n{} referencias a archivos (no incluye originales).\n{} recordatorios ya vencidos y {} futuros.\n\nEl contenido y los recordatorios actuales se conservan. ¿Importar?",preview.added,preview.duplicates,preview.files,preview.pending,preview.scheduled).encode_utf16().chain(Some(0)).collect();
                if unsafe {
                    MessageBoxW(
                        Some(hwnd),
                        windows::core::PCWSTR(message.as_ptr()),
                        w!("Importar Guardados"),
                        MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
                    )
                } != IDYES
                {
                    return Ok(None);
                }
                let added = APP.with(|slot| {
                    let mut slot = slot.borrow_mut();
                    let app = slot
                        .as_mut()
                        .ok_or_else(|| std::io::Error::other("Guardados no disponible"))?;
                    let added = app
                        .shelf
                        .store
                        .as_mut()
                        .ok_or_else(|| std::io::Error::other("Guardados no disponible"))?
                        .import(items)?;
                    app.shelf.view = dynamicbar_native_preview::shelf::View::All;
                    app.shelf.kind = None;
                    app.shelf.clear_search();
                    Ok::<_, std::io::Error>(added)
                })?;
                Ok(Some(if added == 0 {
                    "No había elementos nuevos · Guardados conservado".into()
                } else {
                    format!("Importados {added} elementos · contenido anterior conservado")
                }))
            })();
            APP.with(|slot| {
                if let Some(app) = slot.borrow_mut().as_mut() {
                    let message = match result {
                        Ok(Some(message)) => {
                            app.shelf.error = None;
                            message
                        }
                        Ok(None) => return,
                        Err(error) => format!("No se completó la transferencia: {error}"),
                    };
                    app.update_reminders(false);
                    app.shelf.refresh(Some(&message));
                    app.shelf.status(&message);
                    app.repaint();
                }
            });
        }
    }
    if (pc_choice.0 == PC_COPIES
        || clicked && command == controls::OPEN_COPIES
        || message == TRAY_MESSAGE && tray_action == TRAY_COPIES)
        && unsafe { IsWindowEnabled(hwnd) }.as_bool()
    {
        APP.with(|slot| {
            if let Some(app) = slot.borrow_mut().as_mut() {
                app.select_view(View::Copies);
                app.open(true);
            }
        });
    }
    if message == TRAY_MESSAGE
        && tray_action == TRAY_UPDATES
        && unsafe { IsWindowEnabled(hwnd) }.as_bool()
        && APP.with(|slot| slot.borrow().as_ref().is_some_and(|app| !app.demo))
        && crate::updates::launch_owned(false, hwnd).is_err()
    {
        unsafe {
            MessageBoxW(
                Some(hwnd),
                w!("No se pudo abrir el actualizador. Inténtalo otra vez."),
                w!("Nunvi"),
                MB_OK | MB_ICONERROR,
            );
        }
    }
    let copy_result = if matches!(more_choice, Some(shelf_ui::COPY | shelf_ui::COPY_FILE)) {
        let selected = APP.with(|slot| {
            slot.try_borrow().ok().and_then(|app| {
                app.as_ref().and_then(|app| {
                    if more_choice == Some(shelf_ui::COPY_FILE) && app.demo {
                        None
                    } else {
                        app.shelf.selected()
                    }
                })
            })
        });
        selected.map(|item| {
            if more_choice == Some(shelf_ui::COPY_FILE) {
                shelf_ui::copy_file(hwnd, &item)
            } else {
                shelf_ui::copy_text(hwnd, &item.value)
            }
        })
    } else {
        None
    };
    let folder_result = if more_choice == Some(shelf_ui::OPEN_FOLDER) {
        let item = APP.with(|slot| {
            slot.try_borrow()
                .ok()
                .and_then(|app| app.as_ref().and_then(|app| app.shelf.selected()))
        });
        item.map(|item| shelf_ui::open_folder(hwnd, &item))
    } else {
        None
    };
    if let Some(action) = more_choice.filter(|action| {
        [
            crate::file_tools::ZIP,
            crate::file_tools::PNG,
            crate::file_tools::JPEG,
        ]
        .contains(action)
    }) {
        let item = APP.with(|slot| {
            slot.borrow()
                .as_ref()
                .and_then(|app| if app.demo { None } else { app.shelf.selected() })
        });
        if let Some(path) = item.and_then(|item| item.path())
            && crate::file_tools::launch(&path, action).is_err()
        {
            unsafe {
                MessageBoxW(
                    Some(hwnd),
                    w!(
                        "No se pudo abrir la acción. Comprueba que el archivo original siga disponible."
                    ),
                    w!("Nunvi"),
                    MB_OK | MB_ICONERROR,
                );
            }
        }
    }
    let reminder_choice = if clicked && command == shelf_ui::REMIND {
        reminder_menu(hwnd, context)
    } else {
        None
    };
    let custom_due = if let Some((choice @ (508 | 512), Some(item))) = reminder_choice.as_ref() {
        Some(if *choice == 508 {
            crate::reminder_dialog::choose(hwnd, item.reminder)
        } else {
            crate::duration_dialog::show_reminder(hwnd)
                .map_err(std::io::Error::from)
                .and_then(|seconds| {
                    seconds
                        .map(|seconds| {
                            dynamicbar_native_preview::reminders::after_delay(
                                dynamicbar_native_preview::reminders::unix_now(),
                                seconds,
                            )
                        })
                        .transpose()
                })
        })
    } else {
        None
    };
    if let Some((choice, _)) = reminder_choice
        .as_ref()
        .filter(|(choice, _)| [510, 511].contains(choice))
    {
        change_pending_reminders(hwnd, *choice == 510);
    }
    let selected = if message == WM_COMMAND
        && [shelf_ui::USE, shelf_ui::RELINK, shelf_ui::LIST].contains(&command)
    {
        APP.with(|slot| {
            slot.try_borrow()
                .ok()
                .and_then(|a| a.as_ref().and_then(|a| a.shelf.selected()))
        })
    } else {
        None
    };
    let can_relink = selected
        .as_ref()
        .is_some_and(|item| item.kind == dynamicbar_native_preview::shelf::Kind::File)
        && APP.with(|slot| {
            slot.borrow()
                .as_ref()
                .is_some_and(|app| !app.shelf.is_editing())
        });
    let wants_file = clicked
        && (command == shelf_ui::FILE
            || (can_relink
                && (command == shelf_ui::RELINK
                    || command == shelf_ui::USE
                        && selected.as_ref().is_some_and(|i| !i.available()))));
    let picked = wants_file.then(|| shelf_ui::pick_files(hwnd, command == shelf_ui::FILE));
    let use_result = if clicked && command == shelf_ui::USE && !wants_file {
        selected
            .as_ref()
            .filter(|i| i.available())
            .map(|i| shelf_ui::use_item(hwnd, i))
    } else {
        None
    };
    let detail_error = if message == WM_COMMAND
        && command == shelf_ui::LIST
        && (w.0 >> 16) & 0xffff == LBN_DBLCLK as usize
    {
        selected
            .as_ref()
            .and_then(|item| crate::detail_dialog::show(hwnd, &item.value, item.reminder).err())
    } else {
        None
    };
    if message == WM_LBUTTONUP
        && unsafe { IsWindowEnabled(hwnd) }.as_bool()
        && APP.with(|slot| {
            slot.try_borrow()
                .ok()
                .and_then(|app| app.as_ref().map(App::update_hint_visible))
                .unwrap_or(false)
        })
    {
        APP.with(|slot| {
            if let Some(app) = slot.borrow_mut().as_mut() {
                app.update_notice_until = None;
                app.repaint();
            }
        });
        if crate::updates::launch_owned(false, hwnd).is_err() {
            unsafe {
                MessageBoxW(
                    Some(hwnd),
                    w!("No se pudo abrir el actualizador. Usa Ajustes → Buscar actualizaciones."),
                    TITLE,
                    MB_OK | MB_ICONERROR,
                );
            }
        }
        return LRESULT(0);
    }
    let mut hotkey_failed = false;
    let mut preferences_failed = false;
    let handled = APP.with(|slot| {
        let Ok(mut app) = slot.try_borrow_mut() else {
            return false;
        };
        let Some(app) = app.as_mut() else {
            return false;
        };
        match message {
            crate::update_probe::MESSAGE => {
                if let Some(version)=app.update_checker.as_ref().and_then(|checker|checker.take()) {app.update_found(version);}
            },
            MEDIA_MESSAGE => app.apply_snapshot(),
            WM_CLOSE => app.close(),
            crate::drag_drop::DROP_MESSAGE => {
                if let Some(request)=app.drop_target.as_ref().and_then(|target|target.take()) {
                    app.select_view(View::Shelf);
                    let committed=app.shelf.save(request.items,false);
                    request.committed.store(committed,std::sync::atomic::Ordering::Release);
                    app.open(true);
                    app.update_reminders(false);
                    app.repaint();
                }
            }
            WM_DROPFILES => {
                let items = shelf_ui::dropped_files(HDROP(w.0 as *mut _));
                app.select_view(View::Shelf);
                app.shelf.save(items, false);
                app.open(true);
                app.repaint();
            }
            WM_MOUSEMOVE => {
                if app.position_drag.is_some() { app.move_position_drag(); } else { app.hovered(); }
            }
            WM_RBUTTONDOWN => app.start_position_drag(),
            WM_RBUTTONUP if app.position_drag.is_some() => app.finish_position_drag(true),
            WM_CAPTURECHANGED | WM_CANCELMODE if app.position_drag.is_some() => app.finish_position_drag(false),
            WM_ACTIVATE if app.position_drag.is_some() && w.0 & 0xffff == WA_INACTIVE as usize => app.finish_position_drag(false),
            WM_ACTIVATE if w.0 & 0xffff == WA_INACTIVE as usize && unsafe { IsWindowEnabled(hwnd) }.as_bool() => {
                let next = HWND(l.0 as *mut _);
                if unsafe { GetWindow(next, GW_OWNER) }.ok() != Some(hwnd) {
                    app.collapse(true);
                }
            },
            WM_ENTERMENULOOP => { app.menu_active=true; app.pointer_left_at=None; },
            WM_EXITMENULOOP => { app.menu_active=false; app.pointer_left_at=None; },
            WM_MOUSEWHEEL if app.can_wheel(l) => app.wheel_volume((w.0 >> 16) as i16),
            WM_MOUSELEAVE if app.position_drag.is_none() => app.left(),
            WM_LBUTTONUP if !app.pinned => {
                let (unread,preview,_)=crate::notification_ui::summary();
                let notice_hit=app.layout.is_some_and(|(b,dpi)| dynamicbar_native_preview::notifications::badge_hit(b.width,b.height,dpi,app.current_dock()!=Dock::Top,(l.0&0xffff)as i32,((l.0>>16)&0xffff)as i32));
                if !app.full && (preview.is_some() || (unread>0 || app.current_dock()!=Dock::Top) && notice_hit) {
                    let _=unsafe{PostMessageW(Some(hwnd),NOTICES_OPEN,WPARAM(0),LPARAM(0))};
                    return true;
                }
                let x = (l.0 & 0xffff) as i32;
                if let Some(view) = app.compact_view_at(POINT { x, y: ((l.0 >> 16) & 0xffff) as i32 }) {
                    app.select_view(view);
                    app.open(true);
                    app.pinned = !app.preferences.hover_preview || app.preferences.concentration;
                    return true;
                }
                let indicator = app
                    .layout
                    .is_some_and(|(b, dpi)| x > b.width - scale(40, dpi));
                if app.reminder_alert.is_some() || (app.reminder_count > 0 && indicator) {
                    app.show_pending();
                } else {
                    app.open_from_pointer(true);
                }
            }
            WM_HSCROLL if l.0 == app.controls.seek.0 as isize => app.repaint(),
            SEEK_BEGIN if l.0 == app.controls.seek.0 as isize => {
                app.seek_gesture = app.data.track.as_ref().and_then(|t| t.seek_target());
            }
            SEEK_END if l.0 == app.controls.seek.0 as isize => {
                if let Some(target) = app.seek_gesture.take()
                    && target.finish(app.data.track.as_ref().and_then(|t| t.seek_target()), app.controls.seek_value()).is_some()
                {
                    app.transport(Action::Seek(target, app.controls.seek_value()));
                }
            }
            controls::FIELD_FOCUS => app.repaint(),
            SEEK_CANCEL if l.0 == app.controls.seek.0 as isize => { app.seek_gesture = None; }
            WM_HSCROLL if l.0 == app.controls.volume.0 as isize => app.volume_changed(),
            VOLUME_BEGIN if l.0 == app.controls.volume.0 as isize => {
                app.music_gesture = app.music_target().and_then(|target| app.data.track.as_ref().map(|t| (t.source_id.clone(), target)));
            }
            VOLUME_END if l.0 == app.controls.volume.0 as isize => { app.music_gesture = None; },
            WM_HSCROLL if l.0 == app.controls.home_volume.0 as isize => app.home_volume_changed(),
            VOLUME_BEGIN if l.0 == app.controls.home_volume.0 as isize => app.volume_gesture.begin(app.data.volume_generation),
            VOLUME_END if l.0 == app.controls.home_volume.0 as isize => app.volume_gesture.end(),
            WM_COMMAND if (w.0 >> 16) & 0xffff == BN_CLICKED as usize => {
                match (w.0 & 0xffff) as u32 {
                    controls::MUSIC_MUTE => app.toggle_music_mute(),
                    controls::HOME_MUTE => { if let Some(muted) = app.data.muted { app.set_mute(app.data.volume_generation, !muted); } }
                    controls::HOME_MIC => { if let Some(muted) = app.data.microphone_muted {
                        if let Some(worker) = &app.worker { worker.set_microphone(app.data.volume_generation, !muted); }
                        else { app.data.demo_set_microphone(app.data.volume_generation, !muted); }
                        app.repaint();
                    } }

                    shelf_ui::REMIND => {
                        if let Some((choice, item)) = reminder_choice {
                            if !reminder_action_current(choice, &item, &app.shelf.selected(), app.shelf.is_editing()) {
                                app.shelf.status("El elemento cambió · abre de nuevo sus recordatorios");
                                app.repaint();
                                return true;
                            }
                            let id = item.as_ref().map(|item| item.id);
                            match choice {
                                508 | 512 => {
                                    if let Some(result) = custom_due {
                                        match result {
                                            Ok(Some(due)) => {
                                                if let (Some(id), Some(store)) =
                                                    (id, &mut app.shelf.store)
                                                {
                                                    match store.remind(id, Some(due)) {
                                                        Ok(()) => app.shelf.refresh(Some(&format!("Recordatorio: {}",dynamicbar_native_preview::calendar::describe_due(due)))),
                                                        Err(e) => app
                                                            .shelf
                                                            .status(&format!("No se guardó: {e}")),
                                                    }
                                                }
                                            }
                                            Err(e) => app
                                                .shelf
                                                .status(&format!("No se programó: {e}")),
                                            _ => {}
                                        }
                                    }
                                }
                                506 => app.show_pending(),
                                509 => {
                                    app.shelf.show_view(dynamicbar_native_preview::shelf::View::Scheduled);
                                    app.select_view(View::Shelf);
                                    app.shelf.refresh(None);
                                    app.open(true);
                                }
                                507 => {
                                    app.shelf.show_view(dynamicbar_native_preview::shelf::View::All);
                                }
                                501..=505 => {
                                    if let (Some(id), Some(store)) = (id, &mut app.shelf.store) {
                                        let seconds = match choice {
                                            501 => Some(60),
                                            502 => Some(600),
                                            503 => Some(1800),
                                            504 => Some(3600),
                                            _ => None,
                                        };
                                        let result=seconds.map(|seconds|dynamicbar_native_preview::reminders::after_delay(dynamicbar_native_preview::reminders::unix_now(),seconds)).transpose().and_then(|due|store.remind(id,due).map(|_|due));
                                        match result {
                                            Ok(due) => app.shelf.refresh(Some(&due.map_or_else(||"Listo · contenido conservado".into(),|due|format!("Recordatorio: {}",dynamicbar_native_preview::calendar::describe_due(due))))),
                                            Err(e) => {
                                                app.shelf.status(&format!("No se guardó: {e}"))
                                            }
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                        app.repaint();
                    }
                    shelf_ui::SECTION | shelf_ui::SECTION_SHELF => {
                        let section = if command == shelf_ui::SECTION { Section::Music } else { Section::Shelf };
                        app.select_view(if section == Section::Music { View::Music } else { View::Shelf });
                        if section == Section::Music { app.controls.focus_first(); } else { app.shelf.focus(); }
                    }
                    shelf_ui::SEARCH => app.search_shelf(!app.shelf.searching),
                    shelf_ui::COMPOSE => { app.shelf.toggle_compose(); app.repaint(); app.shelf.focus(); }
                    shelf_ui::SAVE => { app.shelf.save_input(); app.repaint(); app.shelf.focus(); }
                    shelf_ui::EDIT => { app.shelf.begin_edit(); app.repaint(); }
                    shelf_ui::UNDO_REMOVE => { app.shelf.undo_remove(); app.repaint(); }
                    shelf_ui::MORE | shelf_ui::COPY => {
                        match more_choice {
                            Some(shelf_ui::REOPEN) => {
                                if app.shelf.reopen(&app.preferences_directory) {
                                    app.update_reminders(false);
                                }
                            }
                            Some(shelf_ui::EDIT) => app.shelf.begin_edit(),
                            Some(shelf_ui::CANCEL_EDIT) => app.shelf.cancel_edit(),
                            Some(shelf_ui::REMOVE) => app.shelf.remove(),
                            Some(shelf_ui::UNDO_REMOVE) => app.shelf.undo_remove(),
                            Some(shelf_ui::OPEN_FOLDER) => {
                                if let Some(result) = folder_result {
                                    app.shelf.status(if result.is_ok() { "Ubicación abierta en el Explorador" } else { "No se pudo abrir la ubicación del original" });
                                }
                            }
                            Some(shelf_ui::COPY|shelf_ui::COPY_FILE) => {
                                if let Some(result) = copy_result {
                                    app.shelf.status(if result.is_ok() { if more_choice==Some(shelf_ui::COPY_FILE){"Archivo preparado · pega en la aplicación de destino"}else{"Copiado al portapapeles"} } else { "No se pudo copiar · comprueba el original e inténtalo otra vez" });
                                }
                            }
                            _ => {}
                        }
                        app.repaint();
                    }
                    shelf_ui::FILE => {
                        if let Some(result) = picked {
                            match result {
                                Ok(Some(paths)) => {
                                    let count = paths.len();
                                    if app.shelf.save(paths.into_iter().map(Item::file).collect(), false) {
                                        app.shelf.composing=false;
                                        app.shelf.status(&format!("{count} {} · originales intactos", if count == 1 { "archivo añadido" } else { "archivos añadidos" }));
                                    }
                                }
                                Err(e) => app.shelf.status(&format!("No se añadió: {e}")),
                                _ => {}
                            }
                        }
                        app.repaint();
                    }
                    shelf_ui::REMOVE => {
                        app.shelf.remove();
                        app.repaint();
                    }
                    shelf_ui::USE | shelf_ui::RELINK => {
                        if let Some(result) = picked {
                            match result {
                                Ok(Some(mut paths)) => {
                                    if !shelf_menu_current(
                                        shelf_ui::RELINK,
                                        &selected,
                                        &app.shelf.selected(),
                                        false,
                                        app.shelf.is_editing(),
                                    ) {
                                        app.shelf.status("La selección cambió · vuelve a elegir el archivo vinculado");
                                    } else if let Some(item) = &selected && let Some(path) = paths.pop() {
                                        app.shelf.relink(item.id, path);
                                    }
                                }
                                Err(e) => app.shelf.status(&format!("No se vinculó: {e}")),
                                _ => {}
                            }
                        }
                        if let Some(result) = use_result {
                            app.shelf.status(match &result {
                                Ok(()) => {
                                    if selected.as_ref().is_some_and(|i| {
                                        i.kind == dynamicbar_native_preview::shelf::Kind::Text
                                    }) {
                                        "Copiado al portapapeles"
                                    } else {
                                        "Abierto con Windows"
                                    }
                                }
                                Err(_) => "Windows no pudo abrir o copiar el elemento",
                            });
                        }
                        app.repaint();
                    }
                    COLLAPSE => app.collapse(true),
                    PREVIOUS => app.transport(Action::Previous),
                    PLAY => app.transport(Action::Toggle),
                    NEXT => app.transport(Action::Next),
                    SOURCE_SELECT => {
                        if let Some(source) = source_choice {
                            app.select_source(source);
                        }
                    }
                    controls::QUICK_CONTROLS => match pc_choice.0 {
                        PC_BACK_TEN | PC_FORWARD_TEN => {
                            if app.data.track.as_ref().is_some_and(|track| track.generation == pc_choice.1) {
                                app.skip_ten(pc_choice.0 == PC_FORWARD_TEN);
                            }
                        }
                        PC_MUTE => { if let Some(muted) = pc_choice.2 { app.set_mute(pc_choice.1, !muted); } }
                        PC_MICROPHONE => {
                            if let Some(muted) = pc_choice.3 {
                                if let Some(worker) = &app.worker { worker.set_microphone(pc_choice.1, !muted); }
                                else { app.data.demo_set_microphone(pc_choice.1, !muted); }
                            }
                        }
                        PC_OUTPUT => app.collapse(false),
                        PC_SCREENSHOT => app.collapse(false),
                        PC_SETTINGS => match settings_result {
                            Some(Ok(Some(preferences))) => app.apply_preferences(preferences),
                            Some(Err(_)) => preferences_failed = true,
                            _ => {}
                        },
                        PC_CONCENTRATION => { let mut next = app.preferences; next.concentration = !next.concentration; preferences_failed = !app.save_preferences(next); }
                        PC_PENDING => app.show_pending(),
                        PC_LYRIC_RETRY if app.data.track.as_ref().is_some_and(|track|track.generation==pc_choice.1)=>app.retry_lyrics(),
                        PC_LYRIC_EARLIER | PC_LYRIC_LATER | PC_LYRIC_RESET if (app.lyrics.is_some()||pc_choice.0==PC_LYRIC_RESET) && app.lyric_song.is_some() && app.data.track.as_ref().is_some_and(|t|t.generation==pc_choice.1) => {
                                if pc_choice.0==PC_LYRIC_RESET {app.lyric_timing=Default::default();}
                                else {app.lyric_timing.adjust(if pc_choice.0==PC_LYRIC_EARLIER{500}else{-500});}
                                if let Some(song)=&app.lyric_song{app.lyric_timings.remember(song,app.lyric_timing);}
                                app.check_lyrics();app.repaint();
                        }
                        _ => {}
                    },
                    _ => return false,
                }
            }
            WM_COMMAND if command == shelf_ui::SEARCH_INPUT && (w.0 >> 16) & 0xffff == EN_CHANGE as usize => {
                app.shelf.refresh(None);
                app.repaint();
            }
            WM_COMMAND if command == shelf_ui::INPUT && (w.0 >> 16) & 0xffff == EN_CHANGE as usize => {
                app.shelf.sync_save_enabled();
            }
            WM_COMMAND if command == shelf_ui::LIST => {
                if detail_error.is_some() { app.shelf.status("No se pudo abrir el detalle"); }
                else if let Some(item) = app.shelf.selected() {
                    if let Some(due) = item.reminder {
                        app.shelf.status(&format!("Recordatorio: {}", dynamicbar_native_preview::calendar::describe_due(due)));
                    } else {
                    app.shelf.status(if item.available() {
                        "Doble clic para ver el contenido"
                    } else {
                        "Vincular recupera el archivo original"
                    });
                    }
                }
                app.repaint();
            }
            WM_HOTKEY if app.hotkeys.is_some() && unsafe { IsWindowEnabled(hwnd) }.as_bool() => {
                match crate::hotkeys::command(w.0) {
                    Some(crate::hotkeys::Command::Toggle) => {
                        if app.pinned && unsafe { GetForegroundWindow() } == hwnd { app.collapse(true); }
                        else { app.open_general(true); }
                    }
                    Some(crate::hotkeys::Command::Capture) => app.capture(),
                    None => {}
                }
            }
            TRAY_MESSAGE => match tray_action {
                TRAY_OPEN if unsafe { IsWindowEnabled(hwnd) }.as_bool() => app.open_general(true),
                TRAY_CAPTURE if unsafe { IsWindowEnabled(hwnd) }.as_bool() => app.capture(),
                TRAY_HOTKEYS if unsafe { IsWindowEnabled(hwnd) }.as_bool() => {
                    if app.hotkeys.take().is_none() {
                        match crate::hotkeys::Hotkeys::register(hwnd) {
                            Ok(hotkeys) => app.hotkeys = Some(hotkeys),
                            Err(_) => hotkey_failed = true,
                        }
                    }
                }
                TRAY_WHEEL if unsafe { IsWindowEnabled(hwnd) }.as_bool() => { let mut next = app.preferences; next.volume_wheel = !next.volume_wheel; preferences_failed = !app.save_preferences(next); }
                TRAY_GLOW if unsafe { IsWindowEnabled(hwnd) }.as_bool() => { let mut next = app.preferences; next.glow_motion = !next.glow_motion; preferences_failed = !app.save_preferences(next); }
                TRAY_CONCENTRATION if unsafe { IsWindowEnabled(hwnd) }.as_bool() => { let mut next = app.preferences; next.concentration = !next.concentration; preferences_failed = !app.save_preferences(next); }
                TRAY_PENDING if unsafe { IsWindowEnabled(hwnd) }.as_bool() => app.show_pending(),
                TRAY_SETTINGS => match settings_result {
                    Some(Ok(Some(preferences))) => app.apply_preferences(preferences),
                    Some(Err(_)) => preferences_failed = true,
                    _ => {}
                },
                TRAY_EXIT => app.close(),
                _ => {}
            },
            WM_TIMER => match w.0 {
                SYSTEM_TIMER => {
                    if app.view==View::System && !app.mixer_active && app.full && !app.fullscreen_hidden {app.system_sample=app.sampler.sample().ok();app.repaint();} else {app.schedule_system();}
                }
                POINTER_TIMER => {
                    if app.pinned || app.target==0.0 {let _=unsafe{KillTimer(Some(hwnd),POINTER_TIMER)};}
                    else {app.left();}
                },
                COUNTDOWN_TIMER => {app.refresh_countdown();if !app.fullscreen_hidden {app.repaint();}}
                NOTICE_TIMER => app.repaint(),
                COPY_FEEDBACK_TIMER => {
                    // Native timers can arrive just before the monotonic deadline.
                    if let Some(delay)=app.copy_feedback.delay(Instant::now()) {
                        unsafe { SetTimer(Some(hwnd),COPY_FEEDBACK_TIMER,delay,None); }
                    } else {
                        app.clear_copy_feedback();app.repaint();
                    }
                },
                SNOOZE_TIMER => app.check_snooze(),
                UPDATE_NOTICE_TIMER => {
                    let _=unsafe {KillTimer(Some(hwnd),UPDATE_NOTICE_TIMER)};
                    app.update_notice_until=None;app.repaint();
                },
                VISIBILITY_TIMER => app.refresh_visibility(),
                LYRIC_SCROLL_TIMER => {
                    if app.fullscreen_hidden || !app.renderer.compact_scroll_active() { let _ = unsafe { KillTimer(Some(hwnd), LYRIC_SCROLL_TIMER) }; }
                    else { app.repaint(); }
                }
                HALO_TIMER => {
                    if app.glow_motion.advance(0.067,app.preferences.glow_motion,!app.preferences.glow_visible||app.reduce_motion||app.fullscreen_hidden) {
                        if app.frame_at.is_none(){app.repaint();}
                    } else {
                        let _ = unsafe { KillTimer(Some(hwnd), HALO_TIMER) };
                        app.halo_timer = false;
                    }
                }
                VOLUME_HUD_TIMER => { app.clear_volume_hud(); app.repaint(); }
                FRAME_TIMER => {if app.frame_clock.as_ref().and_then(|clock|clock.handle()).is_none(){app.frame();}},
                HOVER_TIMER if app.position_drag.is_some() => {},
                HOVER_TIMER => {
                    let _ = unsafe { KillTimer(Some(hwnd), HOVER_TIMER) };
                    if app.pointer_inside && app.preferences.allow_preview(app.pinned, app.volume_hud) {
                        let mut cursor = POINT::default();
                        let view = if unsafe { GetCursorPos(&mut cursor) }.is_ok() {
                            let _ = unsafe { ScreenToClient(hwnd, &mut cursor) };
                            app.compact_view_at(cursor)
                        } else { None };
                        if let Some(view) = view { app.select_view(view); } else { app.prepare_general(); }
                        app.set_target(1.0, true);
                        unsafe { SetTimer(Some(hwnd), POINTER_TIMER, 80, None); }
                    }
                }
                WEATHER_TIMER => {app.weather.tick(hwnd);app.repaint();},
                CLOCK_TIMER => {
                    app.clock();
                    app.repaint();
                }
                QUIT_TIMER => app.close(),
                PLAYHEAD_TIMER => app.repaint(),
                LYRIC_TIMER => {
                    if app.check_lyrics() && (!app.full || app.view == View::Music) {
                        app.repaint();
                    } else {
                        app.schedule_lyrics();
                    }
                }
                REMINDER_TIMER => {
                    app.update_reminders(false);
                    app.repaint();
                }
                _ => return false,
            },
            DPI_REFRESH => {
                app.monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
                let next_dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
                if let Some(drag) = app.position_drag.as_mut() {
                    drag.grab = (i64::from(drag.grab) * i64::from(next_dpi) / i64::from(app.dpi.max(1))) as i32;
                    drag.grab_y = (i64::from(drag.grab_y) * i64::from(next_dpi) / i64::from(app.dpi.max(1))) as i32;
                }
                app.dpi = next_dpi;
                app.repaint();
            }
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                if message == WM_DISPLAYCHANGE { app.finish_position_drag(false); }
                app.monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
                app.dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
                app.reduce_motion = app.preferences.effective_reduce_motion(prefers_reduced_motion());
                crate::controls::set_reduce_motion(app.reduce_motion);
                if app.reduce_motion {app.set_target(app.target,false);}
                app.clock();
                app.update_reminders(false);
                app.repaint();
            }
            WM_TIMECHANGE => {
                if let Some(worker) = &app.worker {
                    worker.refresh();
                }
                app.clock();
                app.update_reminders(false);
                app.refresh_countdown();
                app.repaint();
            }
            WM_POWERBROADCAST
                if matches!(w.0 as u32, PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND) =>
            {
                app.check_snooze();app.refresh_visibility();
                if let Some(worker) = &app.worker {
                    worker.refresh();
                }
                app.update_reminders(true);
                app.refresh_countdown();
                app.repaint();
            }
            _ if message !=0 && message==app.open_message => app.open_general(true),
            _ if message != 0
                && message == crate::updates::exit_message()
                && !app.demo => {
                    if unsafe { IsWindowEnabled(app.hwnd) }.as_bool() {
                        app.close();
                    } else {
                        let settings = HWND(unsafe { GetPropW(app.hwnd, w!("Nunvi.Settings.Dialog.v1")) }.0);
                        if !settings.is_invalid() && unsafe { GetAncestor(settings, GA_ROOTOWNER) } == app.hwnd {
                            let _ = unsafe { PostMessageW(Some(settings), WM_COMMAND, WPARAM(IDCANCEL.0 as usize), LPARAM(0)) };
                        }
                    }
                },
            _ if message != 0 && message == app.taskbar_created => {
                if let Some(tray) = &app.tray {
                    let _ = tray.add();
                }
            }
            _ => return false,
        }
        if matches!(message, WM_COMMAND | WM_DROPFILES | WM_LBUTTONUP)
            && !(message == WM_COMMAND && command == shelf_ui::INPUT && (w.0 >> 16) & 0xffff == EN_CHANGE as usize) {
            app.update_reminders(false);
            app.repaint();
        }
        true
    });
    if [PC_BRIGHTNESS, PC_STARTUP].contains(&pc_choice.0) {
        let demo = APP.with(|slot| slot.borrow().as_ref().is_none_or(|app| app.demo));
        if !demo && crate::pc_tools::launch(pc_choice.0 == PC_STARTUP, hwnd).is_err() {
            unsafe {
                MessageBoxW(
                    Some(hwnd),
                    w!("No se pudo abrir el control. Inténtalo otra vez."),
                    w!("Nunvi"),
                    MB_OK | MB_ICONERROR,
                );
            }
        }
    }
    if pc_choice.0 == PC_SCREENSHOT || pc_choice.0 == PC_OUTPUT {
        let demo = APP.with(|slot| slot.borrow().as_ref().is_none_or(|app| app.demo));
        if demo {
            return LRESULT(0);
        }
        unsafe {
            let result = ShellExecuteW(
                Some(hwnd),
                w!("open"),
                if pc_choice.0 == PC_OUTPUT {
                    w!("ms-settings:sound")
                } else {
                    w!("ms-screenclip:")
                },
                None,
                None,
                SW_SHOWNORMAL,
            );
            if result.0 as isize <= 32 {
                MessageBoxW(
                    Some(hwnd),
                    w!("No se pudo abrir la herramienta de Windows. Comprueba su disponibilidad."),
                    w!("Controles de Nunvi"),
                    MB_OK | MB_ICONINFORMATION,
                );
            }
        }
    }
    if preferences_failed {
        unsafe {
            MessageBoxW(
                Some(hwnd),
                w!(
                    "No se pudieron guardar o abrir los ajustes. Se mantienen las opciones anteriores. Puedes reintentar desde Ajustes de Nunvi."
                ),
                w!("Ajustes de Nunvi"),
                MB_OK | MB_ICONINFORMATION,
            );
        }
    }
    if hotkey_failed {
        unsafe {
            MessageBoxW(
                Some(hwnd),
                w!(
                    "Windows no permitió activar los dos atajos. Comprueba si otra aplicación ya los utiliza. Nunvi sigue disponible desde su icono."
                ),
                w!("Atajos de Nunvi"),
                MB_OK | MB_ICONINFORMATION,
            );
        }
    }
    if handled {
        LRESULT(0)
    } else {
        unsafe { DefWindowProcW(hwnd, message, w, l) }
    }
}

fn shelf_list_action(key: u16, control: bool, shift: bool, system: bool) -> Option<u32> {
    if system {
        return None;
    }
    match (key, control, shift) {
        (0x71, false, false) => Some(shelf_ui::EDIT),
        (0x2e, false, false) => Some(shelf_ui::REMOVE),
        (0x5a, true, false) => Some(shelf_ui::UNDO_REMOVE),
        (0x43, true, false) => Some(shelf_ui::COPY),
        (0x79, false, true) | (0x5d, false, false) => Some(shelf_ui::MORE),
        _ => None,
    }
}

fn panel_shortcut(key: u16, control: bool, shift: bool, system: bool) -> Option<u32> {
    if shift || system {
        return None;
    }
    match (key, control) {
        (0x70, false) => Some(HELP_OPEN),
        (0x31, true) => Some(shelf_ui::SECTION),
        (0x32, true) => Some(shelf_ui::SECTION_SHELF),
        (0x33, true) => Some(controls::OPEN_TIME),
        (0x34, true) => Some(controls::OPEN_COPIES),
        (0x35, true) => Some(controls::OPEN_NOTICES),
        (0x36, true) => Some(controls::OPEN_SYSTEM),
        (0x46, true) => Some(shelf_ui::SEARCH),
        _ => None,
    }
}
fn native_button(hwnd: HWND) -> bool {
    let mut class = [0u16; 32];
    let length = unsafe { GetClassNameW(hwnd, &mut class) }.max(0) as usize;
    String::from_utf16_lossy(&class[..length]).eq_ignore_ascii_case("button")
}

fn keyboard(msg: &MSG, hwnd: HWND) -> bool {
    if msg.message != WM_KEYDOWN
        || (msg.hwnd != hwnd && !unsafe { IsChild(hwnd, msg.hwnd) }.as_bool())
    {
        return false;
    }
    let key = msg.wParam.0 as u16;
    let control = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
    let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
    let system = unsafe { [0x12, 0x5b, 0x5c].iter().any(|key| GetKeyState(*key) < 0) };
    let plain = !control && !shift && !system;
    if key == VK_TAB.0 || [0x25, 0x26, 0x27, 0x28].contains(&key) {
        unsafe {
            SendMessageW(
                hwnd,
                WM_CHANGEUISTATE,
                Some(WPARAM((UIS_CLEAR | (UISF_HIDEFOCUS << 16)) as usize)),
                None,
            );
        }
    }
    let shortcut = panel_shortcut(key, control, shift, system);
    if shortcut == Some(HELP_OPEN) {
        let _ = unsafe { PostMessageW(Some(hwnd), HELP_OPEN, WPARAM(0), LPARAM(0)) };
        return true;
    }
    APP.with(|slot| {
        let mut app = slot.borrow_mut();
        let app = app.as_mut().expect("window loop owns the app");
        if key == VK_ESCAPE.0 && plain && app.position_drag.is_some() {
            app.finish_position_drag(false);
            return true;
        }
        if app.full
            && app.view == View::Music
            && !app.mixer_active
            && [0x25, 0x27].contains(&key)
            && !controls::is_field(msg.hwnd)
            && control
            && !shift
            && !system
        {
            app.skip_ten(key == 0x27);
            return true;
        }
        if app.full && shortcut.is_some_and(|command| View::from_command(command).is_some()) {
            let command = shortcut.unwrap();
            let _ = unsafe {
                PostMessageW(Some(hwnd), WM_COMMAND, WPARAM(command as usize), LPARAM(0))
            };
            return true;
        }
        if app.full && app.view == View::Shelf && shortcut == Some(shelf_ui::SEARCH) {
            app.search_shelf(true);
            return true;
        }
        if app.full && shortcut == Some(shelf_ui::SEARCH) {
            match app.view {
                View::Copies => {
                    if let Some(panel) = &app.copies_panel {
                        panel.focus_search();
                    }
                    return true;
                }
                View::Notices => {
                    if let Some(panel) = &app.notices_panel {
                        panel.focus_search();
                    }
                    return true;
                }
                _ => {}
            }
        }
        if key == VK_ESCAPE.0 && plain {
            if app.full && app.close_mixer() {
                return true;
            }
            let cleared = match app.view {
                View::Copies if app.full => app
                    .copies_panel
                    .as_ref()
                    .is_some_and(|panel| panel.clear_search()),
                View::Notices if app.full => app
                    .notices_panel
                    .as_ref()
                    .is_some_and(|panel| panel.clear_search()),
                _ => false,
            };
            if cleared {
                return true;
            }
            if app.full && app.view == View::Shelf && app.shelf.is_editing() {
                app.shelf.cancel_edit();
                app.repaint();
                return true;
            }
            if app.full && app.view == View::Shelf && app.shelf.composing {
                app.shelf.composing = false;
                app.repaint();
                app.shelf.focus();
                return true;
            }
            if app.full && app.view == View::Shelf && app.shelf.searching {
                app.search_shelf(false);
                return true;
            }
            app.collapse(true);
            return true;
        }
        if !app.pinned
            && !app.full
            && !control
            && !system
            && (!shift || key == VK_TAB.0)
            && (key == VK_SPACE.0 || key == VK_RETURN.0 || key == VK_TAB.0)
        {
            app.open(true);
            return true;
        }
        if app.full && app.view == View::Shelf {
            let action = if msg.hwnd == app.shelf.input
                && control
                && !shift
                && !system
                && key == VK_RETURN.0
            {
                Some(shelf_ui::SAVE)
            } else if msg.hwnd == app.shelf.list {
                shelf_list_action(key, control, shift, system)
            } else {
                None
            };
            if let Some(action) = action {
                if action == shelf_ui::MORE && msg.hwnd == app.shelf.list {
                    let _ = unsafe {
                        PostMessageW(
                            Some(hwnd),
                            WM_CONTEXTMENU,
                            WPARAM(app.shelf.list.0 as usize),
                            LPARAM(-1),
                        )
                    };
                    return true;
                }
                let _ = unsafe {
                    PostMessageW(Some(hwnd), WM_COMMAND, WPARAM(action as usize), LPARAM(0))
                };
                return true;
            }
        }
        if app.full && key == VK_TAB.0 && !control && !system {
            unsafe {
                let focus = GetFocus();
                if let Ok(next) = GetNextDlgTabItem(hwnd, (focus != hwnd).then_some(focus), shift) {
                    let _ = SetFocus(Some(next));
                }
            }
            return true;
        }
        if app.full && key == VK_RETURN.0 && plain && native_button(msg.hwnd) {
            // Defer the nested WM_COMMAND until the app is available to the window procedure.
            let _ = unsafe { PostMessageW(Some(msg.hwnd), BM_CLICK, WPARAM(0), LPARAM(0)) };
            return true;
        }
        if app.full && key == VK_RETURN.0 && plain && msg.hwnd == app.shelf.list {
            let _ = unsafe {
                PostMessageW(
                    Some(hwnd),
                    WM_COMMAND,
                    WPARAM(shelf_ui::LIST as usize | ((LBN_DBLCLK as usize) << 16)),
                    LPARAM(app.shelf.list.0 as isize),
                )
            };
            return true;
        }
        false
    })
}

fn pending_frame_timer(app: Option<&App>) -> Option<HANDLE> {
    app.and_then(|app| app.frame_clock.as_ref())
        .and_then(|clock| clock.handle())
}

pub fn run(options: Options) -> Result<()> {
    use dynamicbar_native_preview::{
        instance::{self, Instance},
        shelf::Shelf,
    };
    let profile = instance::profile_path(options.demo).map_err(|error| {
        instance::explain_failure(&error);
        Error::from(error)
    })?;
    let _instance = match Instance::lock(&profile) {
        Ok(instance) => instance,
        Err(error) if instance::is_busy(&error) => {
            if instance::show_existing(options.demo) {
                return Ok(());
            }
            // The owner may have finished closing while we looked for its window.
            match Instance::lock(&profile) {
                Ok(instance) => instance,
                Err(error) if instance::is_busy(&error) => {
                    instance::explain_existing();
                    return Ok(());
                }
                Err(error) => {
                    instance::explain_failure(&error);
                    return Err(Error::from(error));
                }
            }
        }
        Err(error) => {
            instance::explain_failure(&error);
            return Err(Error::from(error));
        }
    };
    let loaded = Shelf::open(&profile);
    if loaded.as_ref().is_err_and(instance::is_busy) {
        if !instance::show_existing(options.demo) {
            instance::explain_existing();
        }
        return Ok(());
    }
    let _ole = crate::drag_drop::OleApartment::new()?;
    if !options.demo {
        let _ = crate::updates::migrate_shortcut();
    }
    let instance = HINSTANCE(unsafe { GetModuleHandleW(None)? }.0);
    unsafe { SetCurrentProcessExplicitAppUserModelID(w!("DynamicBar.NativePreview"))? };
    let icon = WindowIcon(tray_icon(instance)?);
    let class = WNDCLASSW {
        hInstance: instance,
        hIcon: icon.0,
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
        lpfnWndProc: Some(window_proc),
        lpszClassName: CLASS,
        ..Default::default()
    };
    unsafe {
        if RegisterClassW(&class) == 0 {
            return Err(Error::from_thread());
        }
    }
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            CLASS,
            TITLE,
            WS_POPUP | WS_CLIPCHILDREN,
            0,
            0,
            126,
            40,
            None,
            None,
            Some(instance),
            None,
        )?
    };
    let result = (|| -> Result<()> {
        instance::mark(hwnd, options.demo)?;
        let mut app = App::new(hwnd, instance, &options, loaded, &profile)?;
        if !options.demo && crate::update_probe::installed() {
            app.update_checker = crate::update_probe::Checker::new(hwnd).ok();
        }
        app.update_lyrics();
        app.update_reminders(true);
        app.clock();
        app.configure_weather();
        app.configure_visibility();
        app.configure_capture();
        app.refresh_countdown();
        if app.countdown.phase == dynamicbar_native_preview::countdown::Phase::Finished
            && app.preferences.allow_notice(false)
        {
            app.countdown_notice = Some(Instant::now() + std::time::Duration::from_secs(5));
            app.refresh_countdown();
        }
        app.render()?;
        let initially_hidden = app.fullscreen_hidden;
        APP.set(Some(app));
        unsafe {
            if !initially_hidden {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            if let Some(seconds) = options.quit_after
                && SetTimer(Some(hwnd), QUIT_TIMER, seconds * 1000, None) == 0
            {
                return Err(Error::from_thread());
            }
        }
        APP.with(|slot| {
            if let Some(app) = slot.borrow_mut().as_mut() {
                app.repaint();
            }
        });
        let mut msg = MSG::default();
        loop {
            let timer = APP.with(|slot| pending_frame_timer(slot.borrow().as_ref()));
            if let Some(timer) = timer {
                let wake = unsafe {
                    MsgWaitForMultipleObjectsEx(
                        Some(&[timer]),
                        u32::MAX,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    )
                };
                if wake == windows::Win32::Foundation::WAIT_OBJECT_0 {
                    APP.with(|slot| {
                        if let Some(app) = slot.borrow_mut().as_mut() {
                            app.frame();
                        }
                    });
                    continue;
                }
                if wake == windows::Win32::Foundation::WAIT_FAILED {
                    return Err(Error::from_thread());
                }
                if !unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                    continue;
                }
                if msg.message == WM_QUIT {
                    break;
                }
            } else {
                let result = unsafe { GetMessageW(&mut msg, None, 0, 0) }.0;
                if result == 0 {
                    break;
                }
                if result < 0 {
                    return Err(Error::from_thread());
                }
            }
            let handled = keyboard(&msg, hwnd);
            let embedded = APP.with(|slot| {
                let slot = slot.borrow();
                let app = slot.as_ref()?;
                if !app.full {
                    return None;
                }
                match app.view {
                    View::Copies => app.copies_panel.as_ref().map(|panel| panel.hwnd()),
                    View::Notices => app.notices_panel.as_ref().map(|panel| panel.hwnd()),
                    _ => None,
                }
            });
            let dialog_handled = !handled
                && embedded.is_some_and(|child| unsafe { IsDialogMessageW(child, &msg).as_bool() });
            if !handled && !dialog_handled {
                unsafe {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        Ok(())
    })();
    drop(APP.take());
    unsafe {
        instance::unmark(hwnd, options.demo);
        if IsWindow(Some(hwnd)).as_bool() {
            let _ = DestroyWindow(hwnd);
        }
        let _ = UnregisterClassW(CLASS, Some(instance));
    }
    result
}

fn check_opening_handoff(app: &mut App) -> Result<()> {
    struct Probe {
        old: HDC,
        changed: bool,
        unprepared: bool,
        missing_complete_frame: bool,
        missing_mask: bool,
        missing_cover: bool,
    }
    unsafe extern "system" fn probe(
        hwnd: HWND,
        msg: u32,
        w: WPARAM,
        l: LPARAM,
        _id: usize,
        data: usize,
    ) -> LRESULT {
        if msg == WM_STYLECHANGING && w.0 == GWL_EXSTYLE.0 as isize as usize {
            let style = unsafe { &*(l.0 as *const STYLESTRUCT) };
            if style.styleOld & WS_EX_LAYERED.0 != 0 && style.styleNew & WS_EX_LAYERED.0 == 0 {
                let probe = unsafe { &mut *(data as *mut Probe) };
                probe.changed = true;
                probe.missing_cover =
                    unsafe { GetPropW(hwnd, w!("DynamicBar.HandoffReady")) }.is_invalid();
                let region = unsafe { CreateRectRgn(0, 0, 0, 0) };
                probe.missing_mask = region.is_invalid()
                    || unsafe { GetWindowRgn(hwnd, region) }.0 == 0
                    || unsafe { PtInRegion(region, 0, 100) }.as_bool()
                    || !unsafe { PtInRegion(region, 200, 20) }.as_bool();
                if !region.is_invalid() {
                    let _ = unsafe { DeleteObject(region.into()) };
                }
                let source = HDC(unsafe { GetPropW(hwnd, controls::BACKDROP) }.0);
                probe.unprepared = source.is_invalid() || source == probe.old;
                probe.missing_complete_frame =
                    unsafe { GetPropW(hwnd, w!("DynamicBar.OpeningFrame")) }.is_invalid();
            }
        }
        unsafe { DefSubclassProc(hwnd, msg, w, l) }
    }
    app.build_transition_panel()?;
    app.motion.snap(0.95);
    app.target = 1.0;
    app.full = false;
    unsafe {
        SetWindowLongPtrW(
            app.hwnd,
            GWL_EXSTYLE,
            (WS_EX_LAYERED | WS_EX_TOOLWINDOW).0 as isize,
        );
        let _ = SetWindowRgn(app.hwnd, None, false);
    }
    app.render()?;
    let mut probe_state = Probe {
        old: HDC(unsafe { GetPropW(app.hwnd, controls::BACKDROP) }.0),
        changed: false,
        unprepared: false,
        missing_complete_frame: false,
        missing_mask: false,
        missing_cover: false,
    };
    unsafe {
        SetWindowSubclass(
            app.hwnd,
            Some(probe),
            97,
            &mut probe_state as *mut _ as usize,
        )
        .ok()?;
    }
    app.motion.snap(1.0);
    let result = app.render();
    unsafe {
        let _ = RemoveWindowSubclass(app.hwnd, Some(probe), 97);
    }
    result?;
    assert!(
        probe_state.changed,
        "Test must exercise the layered-to-native opening handoff"
    );
    assert!(
        !probe_state.missing_cover,
        "A complete shield must be ready before changing the root presentation mode"
    );
    assert!(
        !probe_state.missing_mask,
        "The final silhouette must exist before removing WS_EX_LAYERED"
    );
    assert!(
        !probe_state.unprepared,
        "The final background must be ready before leaving the animated window mode"
    );
    assert!(
        !probe_state.missing_complete_frame,
        "The first native paint must retain the complete composed content until all children are ready"
    );
    assert!(
        unsafe { GetPropW(app.hwnd, w!("DynamicBar.OpeningFrame")) }.is_invalid(),
        "The opening bridge must be removed after the first complete paint"
    );
    // Reversing a failed closing handoff must repair the actual window mode,
    // even when the last successfully published state is already fully open.
    unsafe {
        let style = GetWindowLongPtrW(app.hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(
            app.hwnd,
            GWL_EXSTYLE,
            (style | WS_EX_LAYERED.0 as isize) & !(WS_EX_COMPOSITED.0 as isize),
        );
    }
    app.render()?;
    assert_eq!(
        unsafe { GetWindowLongPtrW(app.hwnd, GWL_EXSTYLE) } & WS_EX_LAYERED.0 as isize,
        0,
        "Reversing an interrupted handoff must restore the native window mode"
    );
    assert!(
        unsafe { GetPropW(app.hwnd, w!("DynamicBar.HandoffReady")) }.is_invalid(),
        "The shield must be retired after the backing-store handoff"
    );
    app.target = 0.0;
    app.motion.snap(0.95);
    unsafe {
        let style = GetWindowLongPtrW(app.hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(
            app.hwnd,
            GWL_EXSTYLE,
            (style | WS_EX_LAYERED.0 as isize) & !(WS_EX_COMPOSITED.0 as isize),
        );
        // Windows rejects ULW after this API until the layered style is reset.
        SetLayeredWindowAttributes(app.hwnd, COLORREF(0), 255, LWA_ALPHA)?;
    }
    assert!(
        app.render().is_err(),
        "The injected native presentation failure must be exercised"
    );
    let pending_cover = HWND(unsafe { GetPropW(app.hwnd, w!("DynamicBar.HandoffReady")) }.0);
    assert!(
        !pending_cover.is_invalid(),
        "Presentation failure must retain the prepared shield"
    );
    assert!(
        !unsafe { IsWindowVisible(pending_cover) }.as_bool(),
        "Hidden QA must never show its shield"
    );
    assert_ne!(unsafe { GetForegroundWindow() }, pending_cover);
    unsafe {
        let style = GetWindowLongPtrW(app.hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(app.hwnd, GWL_EXSTYLE, style & !(WS_EX_LAYERED.0 as isize));
        SetWindowLongPtrW(app.hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as isize);
    }
    app.render()?;
    assert!(
        unsafe { GetPropW(app.hwnd, w!("DynamicBar.HandoffReady")) }.is_invalid(),
        "Recovery must retire the shield after successful publication"
    );
    let reduced = app.reduce_motion;
    app.set_target(0.0, false);
    app.build_transition_panel()?;
    app.reduce_motion = true;
    app.set_target(1.0, true);
    assert!(
        app.transition_panel.is_none(),
        "Instant/reduced-motion opening must not reuse a snapshot from an older transition"
    );
    app.reduce_motion = reduced;
    Ok(())
}

#[track_caller]
fn check_no_test_focus(hwnd: HWND) {
    // The user may switch between their own apps while hidden checks run.
    let foreground = unsafe { GetForegroundWindow() };
    assert!(
        foreground != hwnd && !unsafe { IsChild(hwnd, foreground) }.as_bool(),
        "Hidden checks must never activate their own window or children"
    );
}

fn check_stable_controls(app: &mut App) -> Result<()> {
    unsafe extern "system" fn count_text(
        hwnd: HWND,
        msg: u32,
        w: WPARAM,
        l: LPARAM,
        _id: usize,
        data: usize,
    ) -> LRESULT {
        if msg == WM_SETTEXT {
            let counts = unsafe { &mut *(data as *mut std::collections::BTreeMap<i32, u32>) };
            *counts.entry(unsafe { GetDlgCtrlID(hwnd) }).or_default() += 1;
        }
        unsafe { DefSubclassProc(hwnd, msg, w, l) }
    }
    app.motion.snap(1.0);
    app.target = 1.0;
    app.layout = None;
    app.render()?;
    let mut counts = std::collections::BTreeMap::<i32, u32>::new();
    let handles: Vec<_> = app
        .controls
        .handles()
        .into_iter()
        .chain(app.shelf.handles())
        .chain(app.time_panel.handles())
        .collect();
    for handle in &handles {
        unsafe {
            SetWindowSubclass(
                *handle,
                Some(count_text),
                99,
                &mut counts as *mut _ as usize,
            )
            .ok()?;
        }
    }
    let result = (|| -> Result<()> {
        for _ in 0..4 {
            app.glow_motion.advance(0.067, true, false);
            app.render()?;
        }
        Ok(())
    })();
    for handle in handles {
        unsafe {
            let _ = RemoveWindowSubclass(handle, Some(count_text), 99);
        }
    }
    result?;
    check_no_test_focus(app.hwnd);
    assert!(!unsafe { IsWindowVisible(app.hwnd) }.as_bool());
    assert!(
        counts.is_empty(),
        "Unchanged controls were rewritten during glow refresh in {:?}: {counts:?}",
        app.view
    );
    Ok(())
}

fn check_lateral(app: &mut App, folder: Option<&std::path::Path>) -> Result<()> {
    let (_, key) = monitor_position(app.monitor)?;
    for dpi in [96, 144] {
        app.dpi = dpi;
        for dock in [Dock::Left, Dock::Right] {
            app.docks.set(&key, dock.code())?;
            app.vertical_positions.set(&key, 500)?;
            app.positions
                .set(&key, if dock == Dock::Left { 0 } else { 1000 })?;
            for view in [
                View::Music,
                View::Time,
                View::Copies,
                View::Shelf,
                View::Notices,
                View::System,
            ] {
                app.view = view;
                app.motion.snap(1.0);
                app.target = 1.0;
                app.build_transition_panel()?;
                for (index, progress) in [0.0, 0.15, 0.5, 0.85, 1.0, 0.5, 0.0]
                    .into_iter()
                    .enumerate()
                {
                    app.target = if index < 4 { 1.0 } else { 0.0 };
                    if progress == 1.0 {
                        app.target = 1.0;
                    }
                    app.motion.snap(progress);
                    app.render()?;
                    assert_eq!(app.current_dock(), dock);
                    let (bounds, _) = app.layout.unwrap();
                    let work = monitor_position(app.monitor)?.0;
                    assert_eq!(
                        if dock == Dock::Left {
                            bounds.x
                        } else {
                            bounds.x + bounds.width
                        },
                        if dock == Dock::Left {
                            work.x
                        } else {
                            work.x + work.width
                        }
                    );
                    assert!(bounds.y >= work.y && bounds.y + bounds.height <= work.y + work.height);
                    assert!(!unsafe { IsWindowVisible(app.hwnd) }.as_bool());
                    if let Some(folder) = folder
                        && (view == View::Music || progress == 1.0)
                    {
                        if progress == 1.0 {
                            app.build_transition_panel()?;
                            if let Some(panel) = &app.transition_panel {
                                panel
                                    .save_bmp(&folder.join(format!(
                                        "dock-{dock:?}-{view:?}-{dpi}-composed.bmp"
                                    )))?;
                            }
                        }
                        let surface = crate::draw::Surface::new(bounds.width, bounds.height)?;
                        unsafe {
                            BitBlt(
                                surface.dc,
                                0,
                                0,
                                bounds.width,
                                bounds.height,
                                Some(HDC(GetPropW(app.hwnd, controls::BACKDROP).0)),
                                0,
                                0,
                                SRCCOPY,
                            )?;
                        }
                        surface.save_bmp(
                            &folder.join(format!("dock-{dock:?}-{view:?}-{dpi}-{index}.bmp")),
                        )?;
                    }
                }
            }
        }
    }
    app.docks.set(&key, Dock::Top.code())?;
    app.positions.set(&key, 500)?;
    app.vertical_positions.set(&key, 0)?;
    app.dpi = 96;
    app.view = View::System;
    app.motion.snap(1.0);
    app.target = 1.0;
    app.render()?;
    app.update_found("9.9.9".into());
    assert_eq!(
        app.view,
        View::System,
        "Update notice must preserve the active panel"
    );
    assert!(app.update_notice_until.is_none());
    assert!(
        app.update_checker.is_none(),
        "Hidden checks must never start the network worker"
    );
    app.motion.snap(0.0);
    app.target = 0.0;
    app.update_notice_until = Some(Instant::now() + std::time::Duration::from_secs(5));
    assert!(app.update_hint_visible());
    let track = app.data.track.take();
    app.preferences.compact_size = dynamicbar_native_preview::preferences::CompactSize::Small;
    app.render()?;
    assert!(
        app.layout.unwrap().0.width >= scale(232, app.dpi),
        "Update notices must use occupied width even without music"
    );
    if let Some(folder) = folder {
        let (bounds, _) = app.layout.unwrap();
        let surface = crate::draw::Surface::new(bounds.width, bounds.height)?;
        unsafe {
            BitBlt(
                surface.dc,
                0,
                0,
                bounds.width,
                bounds.height,
                Some(HDC(GetPropW(app.hwnd, controls::BACKDROP).0)),
                0,
                0,
                SRCCOPY,
            )?;
        }
        surface.save_bmp(&folder.join("update-notice-small.bmp"))?;
    }
    app.data.track = track;
    app.preferences.concentration = true;
    assert!(!app.update_hint_visible());
    app.preferences.concentration = false;
    app.update_available = None;
    app.update_notice_until = None;
    crate::updates::set_available(None);
    Ok(())
}

fn check_ui_refinement(app: &mut App, folder: Option<&std::path::Path>) -> Result<()> {
    use dynamicbar_native_preview::preferences::CompactSize;
    app.view = View::Music;
    app.mixer_active = false;
    app.dpi = 96;
    app.preferences.compact_size = CompactSize::Medium;
    app.motion.snap(0.0);
    app.target = 0.0;
    app.reduce_motion = false;
    app.compact_resize.retarget((280.0, 40.0), false);
    app.data = Snapshot::demo();
    assert!(app.demo);
    let master = app.data.volume;
    app.controls.layout(584, 352, 96);
    unsafe {
        SendMessageW(
            app.controls.volume,
            windows::Win32::UI::Controls::TBM_SETPOS,
            None,
            Some(LPARAM(32)),
        );
    }
    app.volume_changed();
    assert_eq!(
        app.data.volume, master,
        "Music volume must leave PC master volume untouched"
    );
    assert_eq!(app.music_snapshot().volume, Some(32));
    let master_muted = app.data.muted;
    app.toggle_music_mute();
    assert_eq!(app.music_snapshot().muted, Some(true));
    assert_eq!(
        app.data.muted, master_muted,
        "Muting music must not silence the PC"
    );
    assert_eq!(
        app.music_snapshot().volume,
        Some(32),
        "Mute must preserve the app level"
    );
    app.toggle_music_mute();
    assert_eq!(app.music_snapshot().muted, Some(false));
    unsafe {
        SendMessageW(
            app.controls.home_volume,
            windows::Win32::UI::Controls::TBM_SETPOS,
            None,
            Some(LPARAM(67)),
        );
    }
    app.home_volume_changed();
    assert_eq!(app.data.volume, Some(67));
    assert_eq!(
        app.music_snapshot().volume,
        Some(32),
        "Home master must not change the app session level"
    );
    app.data.volume = master;
    app.demo_music_volume = 38;
    app.motion.snap(1.0);
    app.target = 1.0;
    crate::notification_ui::check_music_previews(|id| {
        app.render()?;
        assert_eq!(
            app.view,
            View::Music,
            "A notice must not change the selected panel"
        );
        if id > 0 {
            assert!(
                app.activity_caption()
                    .unwrap()
                    .ends_with(&format!("Mensaje {id}"))
            );
        }
        Ok(())
    })?;
    app.motion.snap(0.0);
    app.target = 0.0;
    app.render()?;
    let track = app.data.track.take();
    app.render()?;
    assert_eq!(
        app.layout.unwrap().0.width,
        280,
        "Removing music must start at the current visible width"
    );
    assert!(app.compact_resize.active());
    app.resize_at = Some(Instant::now() - std::time::Duration::from_millis(90));
    app.frame();
    let width = app.layout.unwrap().0.width;
    assert!(
        width > 176 && width < 280,
        "Music-to-clock resize must include intermediate frames"
    );
    app.resize_at = Some(Instant::now() - std::time::Duration::from_secs(2));
    app.frame();
    assert_eq!(app.layout.unwrap().0.width, 176);
    assert!(!app.compact_resize.active());
    app.preferences.glow_visible = true;
    app.render()?;
    let light = unsafe { GetPixel(HDC(GetPropW(app.hwnd, controls::BACKDROP).0), 88, 35) };
    if let Some(folder) = folder {
        let image = crate::draw::Surface::new(176, 40)?;
        unsafe {
            BitBlt(
                image.dc,
                0,
                0,
                176,
                40,
                Some(HDC(GetPropW(app.hwnd, controls::BACKDROP).0)),
                0,
                0,
                SRCCOPY,
            )?;
        }
        image.save_bmp(&folder.join("idle-glow.bmp"))?;
    }
    app.preferences.glow_visible = false;
    app.render()?;
    let dark = unsafe { GetPixel(HDC(GetPropW(app.hwnd, controls::BACKDROP).0), 88, 35) };
    assert_ne!(light, dark, "Glow must be visible with no media session");
    app.preferences.glow_visible = true;
    app.data.track = track;
    app.reduce_motion = true;
    app.motion.snap(1.0);
    app.target = 1.0;
    app.open_mixer()?;
    app.render()?;
    assert!(app.mixer_active && app.view == View::Music);
    let panel = app.mixer_panel.as_ref().unwrap();
    assert_eq!(unsafe { GetParent(panel.hwnd()) }?, app.hwnd);
    assert_ne!(
        unsafe { GetWindowLongPtrW(panel.hwnd(), GWL_STYLE) } as u32 & WS_CHILD.0,
        0
    );
    assert_eq!(
        unsafe { GetWindowLongPtrW(app.controls.volume, GWL_STYLE) } as u32 & WS_VISIBLE.0,
        0,
        "Music sliders must not overlay mixer"
    );
    app.build_transition_panel()?;
    if let Some(folder) = folder {
        app.transition_panel
            .as_ref()
            .unwrap()
            .save_bmp(&folder.join("mixer-integrated.bmp"))?;
    }
    for origin in [View::Music, View::System] {
        app.select_view(origin);
        app.open_mixer()?;
        app.render()?;
        let target = app.target;
        assert!(
            app.close_mixer(),
            "Back/Esc must dismiss the embedded mixer first"
        );
        assert_eq!(
            app.view, origin,
            "The mixer must return to its source panel"
        );
        assert!(
            app.full && app.target == target,
            "Returning must keep the bar expanded"
        );
        assert!(
            !app.close_mixer(),
            "A second Esc must reach the normal bar handler"
        );
        check_no_test_focus(app.hwnd);
    }
    app.select_view(View::Music);
    app.open_mixer()?;
    app.render()?;
    app.set_suppressed(true);
    assert_eq!(
        unsafe { GetWindowLongPtrW(app.mixer_panel.as_ref().unwrap().hwnd(), GWL_STYLE) } as u32
            & WS_VISIBLE.0,
        0
    );
    app.fullscreen_hidden = false;
    app.select_view(View::Music);
    app.reduce_motion = false;
    let rounding = app.preferences.corner_rounding;
    for value in 0..=3 {
        app.preferences.corner_rounding = value;
        app.layout = None;
        app.transition_panel = None;
        app.render()?;
        app.build_transition_panel()?;
        if let Some(folder) = folder {
            app.transition_panel
                .as_ref()
                .unwrap()
                .save_bmp(&folder.join(format!("corners-{value}.bmp")))?;
        }
    }
    app.preferences.corner_rounding = rounding;
    for dpi in [96, 144, 192] {
        app.dpi = dpi;
        for step in [0, 2, 4, 6, 8] {
            app.preferences.compact_size = CompactSize::from_step(step);
            app.layout = None;
            app.transition_panel = None;
            app.render()?;
            let bounds = app.layout.unwrap().0;
            app.build_transition_panel()?;
            let snapshot = app.transition_panel.as_ref().unwrap();
            assert_eq!(
                (snapshot.width, snapshot.height),
                (bounds.width, bounds.height)
            );
            if let Some(folder) = folder
                && dpi == 96
                && step == 8
            {
                snapshot.save_bmp(&folder.join("size-maximum.bmp"))?;
            }
            assert!(!unsafe { IsWindowVisible(app.hwnd) }.as_bool());
        }
    }
    app.preferences.compact_size = CompactSize::Medium;
    app.dpi = 96;
    app.motion.snap(0.0);
    app.target = 0.0;
    app.data.track.as_mut().unwrap().playing = false;
    app.prepare_general();
    assert_eq!(
        app.view,
        View::System,
        "A paused media session must not hide Home"
    );
    assert!(app.automatic_view);
    app.data.track.as_mut().unwrap().playing = true;
    app.prepare_general();
    assert_eq!(app.view, View::Music);
    app.render()?;
    app.clock();
    let (bounds, dpi) = app.layout.unwrap();
    let (_, clock_right) = dynamicbar_native_preview::activity::clock_bounds(
        bounds.width,
        crate::notification_ui::summary().0 > 0,
    );
    assert_eq!(
        app.compact_view_at(POINT {
            x: scale(clock_right - 5, dpi),
            y: scale(20, dpi)
        }),
        Some(View::System)
    );
    assert_eq!(
        app.compact_view_at(POINT {
            x: scale(40, dpi),
            y: scale(20, dpi)
        }),
        Some(View::Music)
    );
    app.select_view(View::Copies);
    assert!(
        !app.automatic_view,
        "Explicit navigation must not be replaced by media changes"
    );
    app.target = 1.0;
    app.prepare_general();
    assert_eq!(app.view, View::Copies);
    app.clock();
    assert!(!app.clock.is_empty());
    assert!(app.activity_caption().is_none());
    app.select_view(View::Music);
    app.motion.snap(0.0);
    app.target = 0.0;
    app.preferences.compact_size = CompactSize::Medium;
    app.dpi = 96;
    check_no_test_focus(app.hwnd);
    Ok(())
}

/// Exercise the actual expanded composition without showing a window or using a real profile.
pub(crate) fn check_transition(
    folder: Option<&std::path::Path>,
    profile_motion: bool,
) -> Result<()> {
    let root = std::env::temp_dir().join(format!(
        "dynamicbar-panel-check-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let result = (|| -> Result<()> {
        let _ole = crate::drag_drop::OleApartment::new()?;
        let instance = HINSTANCE(unsafe { GetModuleHandleW(None)? }.0);
        let class = w!("DynamicBar.HiddenPanelCheck");
        unsafe {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(crate::preview::preview_proc),
                hInstance: instance,
                lpszClassName: class,
                ..Default::default()
            });
        }
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class,
                None,
                WS_POPUP | WS_CLIPCHILDREN,
                0,
                0,
                584,
                352,
                None,
                None,
                Some(instance),
                None,
            )?
        };
        let result = (|| -> Result<()> {
            let mut app = App::new(
                hwnd,
                instance,
                &Options {
                    demo: true,
                    self_check: true,
                    ..Default::default()
                },
                dynamicbar_native_preview::shelf::Shelf::open(&root),
                &root,
            )?;
            assert!(
                !app.interactive,
                "Automation must never request foreground activation"
            );
            assert!(app.allow_copy_feedback());
            app.preferences.lyrics_enabled = false;
            app.update_lyrics();
            app.retry_lyrics();
            assert!(app.lyric_song.is_none() && !app.lyric_pending && app.lyrics.is_none());
            assert!(!app.check_lyrics());
            app.preferences.lyrics_enabled = true;
            app.update_lyrics();
            for blocked in 0..7 {
                app.preferences.concentration = blocked == 0;
                app.volume_hud = blocked == 1;
                app.reminder_alert = (blocked == 2).then(|| "Recordatorio sintético".into());
                app.countdown_notice = (blocked == 3).then(Instant::now);
                app.fullscreen_hidden = blocked == 4;
                app.target = if blocked == 5 { 1.0 } else { 0.0 };
                app.menu_active = blocked == 6;
                assert!(
                    !app.allow_copy_feedback(),
                    "Copy feedback must yield to blocker {blocked}"
                );
            }
            app.menu_active = false;
            app.target = 0.0;
            app.motion.snap(0.5);
            assert!(
                !app.allow_copy_feedback(),
                "Copy feedback must not interrupt a closing panel"
            );
            app.motion.snap(0.0);
            assert!(app.allow_copy_feedback());
            app.copied(dynamicbar_native_preview::feedback::CopyKind::Text);
            assert_eq!(app.target, 0.0, "Copying must not open the panel");
            assert_eq!(app.view, View::Music, "Copying must not navigate");
            assert_eq!(
                app.copy_feedback.current(Instant::now()),
                Some(dynamicbar_native_preview::feedback::CopyKind::Text)
            );
            app.set_suppressed(true);
            assert!(app.copy_feedback.current(Instant::now()).is_none());
            // Simulate returning without showing the hidden QA window.
            app.fullscreen_hidden = false;
            app.render()?;
            assert!(
                app.copy_feedback.current(Instant::now()).is_none(),
                "Returning from a hidden window must not replay a copy"
            );
            app.frame_clock = Some(crate::frame_clock::FrameClock::new()?);
            assert!(app.frame_at.is_none());
            assert!(app.schedule_frame(true));
            let lyric_only_timer = pending_frame_timer(Some(&app)).expect(
                "The message pump must receive an armed frame clock while bar geometry is idle",
            );
            assert_eq!(
                unsafe {
                    windows::Win32::System::Threading::WaitForSingleObject(lyric_only_timer, 1000)
                },
                windows::Win32::Foundation::WAIT_OBJECT_0
            );
            app.frame();
            assert!(
                pending_frame_timer(Some(&app)).is_none(),
                "A completed lyric-only frame must disarm the clock"
            );
            app.frame_clock = None;
            let base_color = crate::draw::Surface::new(584, 352)?;
            let bridge_color = crate::draw::Surface::new(584, 352)?;
            let painted = crate::draw::Surface::new(8, 8)?;
            unsafe {
                for (surface, color) in [(&base_color, 0x00332211), (&bridge_color, 0x00665544)] {
                    SetDCBrushColor(surface.dc, COLORREF(color));
                    FillRect(
                        surface.dc,
                        &RECT {
                            right: 584,
                            bottom: 352,
                            ..Default::default()
                        },
                        HBRUSH(GetStockObject(DC_BRUSH).0),
                    );
                }
                SetPropW(hwnd, controls::BACKDROP, Some(HANDLE(base_color.dc.0)))?;
                SetPropW(hwnd, OPENING_FRAME, Some(HANDLE(bridge_color.dc.0)))?;
                SendMessageW(
                    hwnd,
                    WM_PRINTCLIENT,
                    Some(WPARAM(painted.dc.0 as usize)),
                    Some(LPARAM(PRF_CLIENT as isize)),
                );
                assert_eq!(
                    GetPixel(painted.dc, 4, 4),
                    COLORREF(0x00665544),
                    "The real paint path must consume the complete opening frame"
                );
                let _ = RemovePropW(hwnd, OPENING_FRAME);
                SendMessageW(
                    hwnd,
                    WM_PRINTCLIENT,
                    Some(WPARAM(painted.dc.0 as usize)),
                    Some(LPARAM(PRF_CLIENT as isize)),
                );
                assert_eq!(
                    GetPixel(painted.dc, 4, 4),
                    COLORREF(0x00332211),
                    "Normal painting must return to the published background"
                );
                let _ = RemovePropW(hwnd, controls::BACKDROP);
            }
            // Exercise repeated hover cycles without moving the user's pointer or taking focus.
            let start = Instant::now();
            app.preferences.hover_preview = true;
            app.preferences.concentration = false;
            app.reduce_motion = true;
            for cycle in 0..8 {
                let now = start + std::time::Duration::from_millis(cycle * 1000);
                app.interacting();
                assert!(!app.pinned, "A tab or button must not disable hover-close");
                app.set_target(1.0, false);
                app.pointer_presence(false, now);
                assert_eq!(app.target, 1.0, "Leaving must allow a short return margin");
                app.pointer_presence(true, now + std::time::Duration::from_millis(100));
                app.pointer_presence(false, now + std::time::Duration::from_millis(150));
                app.pointer_presence(false, now + std::time::Duration::from_millis(250));
                assert_eq!(app.target, 1.0, "Reentry must restart the leave margin");
                app.pointer_presence(false, now + std::time::Duration::from_millis(320));
                assert_eq!(
                    app.target, 0.0,
                    "Every repeated leave must close without a click"
                );
            }
            app.pinned = true;
            app.interacting();
            assert!(
                app.pinned,
                "Keyboard opening must remain pinned when buttons are used"
            );
            app.collapse(false);
            app.preferences.hover_preview = false;
            app.interacting();
            assert!(app.pinned, "Disabling hover must preserve manual opening");
            app.set_target(1.0, false);
            app.pointer_presence(false, start);
            app.pointer_presence(false, start + std::time::Duration::from_secs(1));
            assert_eq!(app.target, 1.0);
            app.collapse(false);
            app.preferences.hover_preview = true;
            app.reduce_motion = false;
            app.shelf
                .save(Ok(vec![Item::text("Edición sintética")?]), false);
            unsafe {
                SendMessageW(app.shelf.list, LB_SETCURSEL, Some(WPARAM(0)), None);
            }
            app.shelf.begin_edit();
            app.search_shelf(true);
            assert!(app.shelf.is_editing());
            assert!(
                !app.shelf.searching,
                "Search must not focus a hidden field during editing"
            );
            app.shelf.cancel_edit();
            app.shelf.composing = false;
            app.view = View::Music;
            app.capture();
            assert_eq!(
                app.view,
                View::Shelf,
                "Quick capture must open the form from every view"
            );
            assert!(app.shelf.composing && app.pinned);
            app.collapse(false);
            app.shelf.composing = false;
            app.select_view(View::Music);
            app.clock = "19:24".into();
            app.lyric_line = Some("Solo la línea actual".into());
            app.controls
                .sync(&app.data, false, false, false, None, false);
            app.shelf.visibility(false, false);
            app.time_panel.show(false);
            for view in [
                View::Music,
                View::Time,
                View::Shelf,
                View::Copies,
                View::Notices,
                View::System,
            ] {
                app.view = view;
                if view == View::Copies {
                    app.copies_panel = Some(crate::clipboard_ui::embedded(hwnd, true)?);
                }
                if view == View::Notices {
                    app.notices_panel = Some(crate::notification_ui::embedded(hwnd, true)?);
                }
                if view == View::System {
                    app.system_sample = Some(crate::performance::Sample {
                        cpu_percent: Some(12.0),
                        memory_percent: 43,
                        memory_used_bytes: 7_387_343_749,
                        memory_total_bytes: 17_179_869_184,
                    });
                }
                check_opening_handoff(&mut app)?;
                check_stable_controls(&mut app)?;
                if view == View::Time {
                    let now = dynamicbar_native_preview::reminders::unix_now();
                    app.countdown.start_pomodoro(now - 1500)?;
                    app.countdown.tick(now);
                    check_stable_controls(&mut app)?;
                    app.countdown.cancel();
                }
                for dpi in [96, 144] {
                    app.dpi = dpi;
                    let before: Vec<_> = app
                        .controls
                        .handles()
                        .into_iter()
                        .chain(app.shelf.handles())
                        .chain(app.time_panel.handles())
                        .map(|handle| unsafe {
                            GetWindowLongPtrW(handle, GWL_STYLE) as u32 & WS_VISIBLE.0
                        })
                        .collect();
                    app.build_transition_panel()?;
                    let after: Vec<_> = app
                        .controls
                        .handles()
                        .into_iter()
                        .chain(app.shelf.handles())
                        .chain(app.time_panel.handles())
                        .map(|handle| unsafe {
                            GetWindowLongPtrW(handle, GWL_STYLE) as u32 & WS_VISIBLE.0
                        })
                        .collect();
                    assert_eq!(before, after, "Snapshot must not expose native controls");
                    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
                    assert_eq!(
                        style & WS_EX_APPWINDOW.0,
                        0,
                        "Bar must stay out of taskbar and Alt+Tab"
                    );
                    assert_ne!(
                        style & WS_EX_TOOLWINDOW.0,
                        0,
                        "Animation must preserve tool-window style"
                    );
                    check_no_test_focus(hwnd);
                    assert!(!unsafe { IsWindowVisible(hwnd) }.as_bool());
                    let panel = app.transition_panel.as_ref().unwrap();
                    let (nav_x, _, nav_width, _) = view.navigation_bounds();
                    let selected_x = nav_x + nav_width / 2;
                    let selected_fill =
                        unsafe { GetPixel(panel.dc, scale(selected_x, dpi), scale(16, dpi)) }.0;
                    let backdrop = HDC(unsafe { GetPropW(hwnd, controls::BACKDROP) }.0);
                    let base =
                        unsafe { GetPixel(backdrop, scale(selected_x, dpi), scale(16, dpi)) }.0;
                    for shift in [0, 8, 16] {
                        let surface = ((selected_fill >> shift) & 255) as i32;
                        let beneath = ((base >> shift) & 255) as i32;
                        assert!(
                            (15..=70).contains(&(surface - beneath)),
                            "Selected navigation must stay visible and translucent: {view:?} at {dpi} DPI"
                        );
                    }
                    if let Some(folder) = folder {
                        panel.save_bmp(&folder.join(format!("composed-{view:?}-{dpi}.bmp")))?;
                    }
                    for (step, progress) in [0.25, 0.5, 0.75, 0.95].into_iter().enumerate() {
                        app.motion.snap(progress);
                        let (width, height) = app.motion.size(true);
                        let frame = Frame {
                            view,
                            time: app.countdown,
                            time_remaining: 1500,
                            system: app.system_sample,
                            transition: Some((
                                app.transition_revision,
                                panel,
                                progress,
                                crate::panel::content_offset(
                                    Bounds {
                                        x: (scale(584, dpi) - scale(width.round() as i32, dpi)) / 2,
                                        y: 0,
                                        width: scale(width.round() as i32, dpi),
                                        height: scale(height.round() as i32, dpi),
                                    },
                                    Bounds {
                                        x: 0,
                                        y: 0,
                                        width: scale(584, dpi),
                                        height: scale(352, dpi),
                                    },
                                    dpi,
                                    progress,
                                ),
                            )),
                            notification_preview: None,
                            notification_count: 0,
                            copy_feedback: None,
                            concentration: false,
                            countdown_label: None,
                            countdown_notice: false,
                            width: scale(width.round() as i32, dpi),
                            height: scale(height.round() as i32, dpi),
                            dpi,
                            full: false,
                            data: &app.data,
                            clock: &app.clock,
                            demo: true,
                            shelf: view == View::Shelf,
                            shelf_count: app.shelf.visible_count(),
                            shelf_unavailable: false,
                            shelf_searching: false,
                            shelf_composing: false,
                            volume_hud: false,
                            field_focus: 0,
                            shelf_has_query: false,
                            shelf_view: app.shelf.view,
                            lyric_line: app.lyric_line.as_deref(),
                            reminder_alert: None,
                            reminder_count: 0,
                            seek_preview: None,
                        };
                        let image = app.renderer.paint(frame)?;
                        assert_eq!(
                            image.alpha(0, image.height - 1),
                            0,
                            "Light must remain inside the silhouette"
                        );
                        if let Some(folder) = folder {
                            image.save_bmp(
                                &folder.join(format!("opening-{view:?}-{dpi}-{step}.bmp")),
                            )?;
                        }
                        // Compare with compact-only paint at the same geometry: the expanded controls must already contribute.
                        let composed =
                            unsafe { GetPixel(image.dc, image.width / 2, scale(28, dpi)) };
                        let compact = app.renderer.paint(Frame {
                            transition: None,
                            ..frame
                        })?;
                        if progress >= 0.5 {
                            assert_ne!(composed, unsafe {
                                GetPixel(compact.dc, compact.width / 2, scale(28, dpi))
                            });
                        }
                    }
                }
            }
            app.view = View::Music;
            app.dpi = 96;
            app.target = 1.0;
            let mut buffers = std::collections::HashSet::new();
            for progress in [0.15, 0.25, 0.35, 0.45, 0.55, 0.65] {
                app.motion.snap(progress);
                app.render()?;
                buffers.insert(unsafe { GetPropW(hwnd, controls::BACKDROP) }.0 as usize);
            }
            assert!(
                buffers.len() <= 2,
                "Animation must reuse its two published buffers instead of allocating per size"
            );
            if profile_motion {
                app.view = View::Music;
                app.dpi = 96;
                app.reduce_motion = false;
                app.collapse(false);
                let snapshot_started = Instant::now();
                app.build_transition_panel()?;
                eprintln!(
                    "PROFILE snapshot_ms={:.3}",
                    snapshot_started.elapsed().as_secs_f64() * 1000.0
                );
                for (label, target) in [("open", 1.0), ("close", 0.0)] {
                    app.target = target;
                    for step in 0..=24 {
                        let progress = if target == 1.0 {
                            step as f32 / 24.0
                        } else {
                            1.0 - step as f32 / 24.0
                        };
                        app.motion.snap(progress);
                        let started = Instant::now();
                        app.render()?;
                        eprintln!(
                            "PROFILE {label} progress={progress:.3} render_ms={:.3}",
                            started.elapsed().as_secs_f64() * 1000.0
                        );
                    }
                }
                app.frame_clock = Some(crate::frame_clock::FrameClock::new()?);
                app.trace_motion = true;
                app.traced_frames = 0;
                for target in [1.0, 0.0] {
                    app.set_target(target, true);
                    let deadline = Instant::now() + std::time::Duration::from_secs(3);
                    while app.frame_at.is_some() {
                        assert!(
                            Instant::now() < deadline,
                            "Hidden animation must settle without a stuck frame clock"
                        );
                        let timer = app
                            .frame_clock
                            .as_ref()
                            .and_then(|clock| clock.handle())
                            .unwrap();
                        let wake = unsafe {
                            MsgWaitForMultipleObjectsEx(
                                Some(&[timer]),
                                1000,
                                QS_ALLINPUT,
                                MWMO_INPUTAVAILABLE,
                            )
                        };
                        if wake == windows::Win32::Foundation::WAIT_OBJECT_0 {
                            app.frame();
                        } else {
                            assert_ne!(wake, windows::Win32::Foundation::WAIT_FAILED);
                            let mut message = MSG::default();
                            if unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }
                                .as_bool()
                            {
                                unsafe {
                                    DispatchMessageW(&message);
                                }
                            }
                        }
                    }
                    assert!(
                        app.frame_clock
                            .as_ref()
                            .and_then(|clock| clock.handle())
                            .is_none()
                    );
                }
                app.trace_motion = false;
                check_no_test_focus(hwnd);
            }
            check_lateral(&mut app, folder)?;
            check_ui_refinement(&mut app, folder)?;
            Ok(())
        })();
        unsafe {
            let _ = DestroyWindow(hwnd);
            let _ = UnregisterClassW(class, Some(instance));
        }
        result
    })();
    assert_eq!(root.parent(), Some(std::env::temp_dir().as_path()));
    let _ = std::fs::remove_dir_all(root);
    result
}

#[cfg(test)]
mod keyboard_tests {
    use super::*;
    #[test]
    fn individual_reminder_actions_require_the_captured_item_after_menu_and_dialog() {
        let mut item = Item::text("Original").unwrap();
        item.id = 7;
        item.reminder = Some(100);
        let captured = Some(item.clone());
        let mut other = item.clone();
        other.id = 8;
        let mut changed = item.clone();
        changed.reminder = Some(200);
        let mut edited = item.clone();
        edited.value = "Otro contenido".into();
        for choice in [501, 502, 503, 504, 505, 508, 512] {
            assert!(reminder_action_current(choice, &captured, &captured, false));
            assert!(!reminder_action_current(choice, &captured, &captured, true));
            for current in [
                None,
                Some(other.clone()),
                Some(changed.clone()),
                Some(edited.clone()),
            ] {
                assert!(!reminder_action_current(choice, &captured, &current, false));
            }
            assert!(!reminder_action_current(choice, &None, &None, false));
        }
        for choice in [506, 507, 509, 510, 511] {
            assert!(reminder_action_current(choice, &captured, &None, true));
        }
    }
    #[test]
    fn panel_shortcuts_leave_extra_modifiers_to_the_system_and_controls() {
        for (key, ctrl, expected) in [
            (0x70, false, HELP_OPEN),
            (0x31, true, shelf_ui::SECTION),
            (0x32, true, shelf_ui::SECTION_SHELF),
            (0x46, true, shelf_ui::SEARCH),
        ] {
            assert_eq!(panel_shortcut(key, ctrl, false, false), Some(expected));
            assert_eq!(panel_shortcut(key, ctrl, true, false), None);
            assert_eq!(panel_shortcut(key, ctrl, false, true), None);
        }
        assert_eq!(panel_shortcut(0x70, true, false, false), None);
        for key in [0x31, 0x32, 0x46, 0x09, 0x1b, 0x20, 0x0d] {
            assert_eq!(panel_shortcut(key, false, false, false), None);
        }
    }
    #[test]
    fn shelf_menu_actions_do_not_follow_a_changed_selection_or_item() {
        let mut item = dynamicbar_native_preview::shelf::Item::text("Original").unwrap();
        item.id = 7;
        let captured = Some(item.clone());
        let mut other = item.clone();
        other.id = 8;
        let mut edited = item.clone();
        edited.value = "Editado".into();
        let mut rescheduled = item.clone();
        rescheduled.reminder = Some(100);
        for action in [
            shelf_ui::USE,
            shelf_ui::RELINK,
            shelf_ui::DETAIL,
            shelf_ui::REMIND,
            shelf_ui::EDIT,
            shelf_ui::COPY,
            shelf_ui::COPY_FILE,
            shelf_ui::OPEN_FOLDER,
            shelf_ui::REMOVE,
            crate::file_tools::ZIP,
            crate::file_tools::PNG,
            crate::file_tools::JPEG,
        ] {
            assert!(shelf_menu_current(
                action, &captured, &captured, false, false
            ));
            for current in [
                None,
                Some(other.clone()),
                Some(edited.clone()),
                Some(rescheduled.clone()),
            ] {
                assert!(!shelf_menu_current(
                    action, &captured, &current, false, false
                ));
            }
            assert!(!shelf_menu_current(
                action, &captured, &captured, false, true
            ));
            assert!(!shelf_menu_current(action, &None, &None, false, false));
        }
        for action in [
            shelf_ui::UNDO_REMOVE,
            shelf_ui::DRAFT_RESTORE,
            crate::transfer_ui::IMPORT,
            crate::transfer_ui::EXPORT,
        ] {
            assert!(shelf_menu_current(action, &captured, &None, false, false));
        }
    }
    #[test]
    fn lyric_and_seek_actions_use_the_captured_song_generation_not_volume() {
        let mut snapshot = Snapshot::demo();
        snapshot.volume_generation = 73;
        snapshot.track.as_mut().unwrap().generation = 901;
        for action in [
            PC_LYRIC_EARLIER,
            PC_LYRIC_LATER,
            PC_LYRIC_RESET,
            PC_LYRIC_RETRY,
            PC_BACK_TEN,
            PC_FORWARD_TEN,
        ] {
            let captured = pc_generation(action, &snapshot);
            assert_eq!(captured, 901);
            let mut changed = snapshot.clone();
            changed.track.as_mut().unwrap().generation = 902;
            assert_ne!(captured, changed.track.as_ref().unwrap().generation);
        }
        for action in [PC_MUTE, PC_MICROPHONE] {
            assert_eq!(pc_generation(action, &snapshot), 73);
        }
        snapshot.track = None;
        assert_eq!(pc_generation(PC_LYRIC_RETRY, &snapshot), 0);
    }
    #[test]
    fn context_actions_reuse_the_native_command_routes() {
        assert_eq!(
            direct_shelf_command(shelf_ui::USE).unwrap().0,
            shelf_ui::USE as usize
        );
        assert_eq!(
            direct_shelf_command(shelf_ui::RELINK).unwrap().0,
            shelf_ui::RELINK as usize
        );
        assert_eq!(
            direct_shelf_command(shelf_ui::REMIND).unwrap().0,
            shelf_ui::REMIND as usize
        );
        assert_eq!(
            direct_shelf_command(shelf_ui::DETAIL).unwrap().0,
            shelf_ui::LIST as usize | ((LBN_DBLCLK as usize) << 16)
        );
        for action in [shelf_ui::REMOVE, shelf_ui::EDIT, shelf_ui::DRAFT_CLEAR, 0] {
            assert!(direct_shelf_command(action).is_none());
        }
    }

    #[test]
    fn shelf_list_keys_copy_and_open_actions_without_catching_system_combinations() {
        assert_eq!(
            shelf_list_action(0x43, true, false, false),
            Some(shelf_ui::COPY)
        );
        assert_eq!(
            shelf_list_action(0x79, false, true, false),
            Some(shelf_ui::MORE)
        );
        assert_eq!(
            shelf_list_action(0x5d, false, false, false),
            Some(shelf_ui::MORE)
        );
        assert_eq!(
            shelf_list_action(0x71, false, false, false),
            Some(shelf_ui::EDIT)
        );
        assert_eq!(
            shelf_list_action(0x2e, false, false, false),
            Some(shelf_ui::REMOVE)
        );
        assert_eq!(
            shelf_list_action(0x5a, true, false, false),
            Some(shelf_ui::UNDO_REMOVE)
        );
        for (key, ctrl, shift) in [
            (0x43, true, false),
            (0x79, false, true),
            (0x2e, false, false),
        ] {
            assert_eq!(shelf_list_action(key, ctrl, shift, true), None);
        }
        assert_eq!(shelf_list_action(0x43, false, false, false), None);
        assert_eq!(shelf_list_action(0x79, false, false, false), None);
        assert_eq!(shelf_list_action(0x2e, true, false, false), None);
        assert_eq!(shelf_list_action(0x2e, false, true, false), None);
    }
}
