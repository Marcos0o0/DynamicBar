//! Deterministic previews of the real renderer and native controls, in a hidden window.
use crate::{
    controls::{self, Controls},
    draw::{Frame, Renderer},
    media::{Cover, Snapshot},
    shelf_ui::ShelfUi,
};
use dynamicbar_native_preview::shelf::{Item, Section, Shelf};
use std::{path::Path, sync::Arc};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Controls::*, WindowsAndMessaging::*},
    },
    core::{Result, w},
};

pub(crate) unsafe extern "system" fn preview_proc(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    unsafe {
        if let Some(result) = crate::window::paint_root(hwnd, message, w, l) {
            return result;
        }
        if matches!(
            message,
            WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX
        ) {
            return controls::control_color(HWND(l.0 as *mut _), HDC(w.0 as *mut _));
        }
        if message == WM_MEASUREITEM && l.0 != 0 {
            let item = &mut *(l.0 as *mut MEASUREITEMSTRUCT);
            item.itemHeight = 54;
            return LRESULT(1);
        }
        if message == WM_DRAWITEM && l.0 != 0 {
            let item = &*(l.0 as *const DRAWITEMSTRUCT);
            return if item.CtlType == ODT_LISTBOX {
                crate::shelf_ui::draw_row(item)
            } else {
                controls::draw_button(item, GetWindowLongPtrW(hwnd, GWLP_USERDATA) != 0)
            };
        }
        if message == WM_NOTIFY && l.0 != 0 {
            let header = &*(l.0 as *const NMHDR);
            if header.code == NM_CUSTOMDRAW && controls::is_slider(header.idFrom) {
                return controls::draw_slider(&*(l.0 as *const NMCUSTOMDRAW));
            }
        }
        DefWindowProcW(hwnd, message, w, l)
    }
}

fn cover() -> Arc<Cover> {
    let mut pixels = Vec::new();
    for y in 0..128i32 {
        for x in 0..128i32 {
            let disk = (x - 85).pow(2) + (y - 43).pow(2) < 29 * 29;
            let (r, g, b) = if y > 82 {
                (24 + y / 6, 24 + y / 8, 38 + x / 8)
            } else if disk {
                (245, 155 + y / 2, 122 + x / 6)
            } else {
                (48 + x / 4, 35 + y / 5, 72 + x / 3)
            };
            pixels.extend([b as u8, g as u8, r as u8, 255]);
        }
    }
    Arc::new(Cover {
        width: 128,
        height: 128,
        pixels,
    })
}

pub fn render(folder: &Path) -> Result<()> {
    render_scenes(folder, None)
}
pub fn render_home(folder: &Path) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    crate::settings_dialog::render(&folder.join("settings.bmp"))?;
    render_scenes(
        folder,
        Some(&[
            "copies-no-results",
            "notices-no-results",
            "system",
            "system-weather",
            "system-muted",
            "system-audio-unavailable",
            "music",
            "music-notice",
            "compact",
            "compact-small",
            "compact-notice-arrival",
            "compact-notice-rest",
            "compact-weather-idle",
            "compact-weather-notice-idle",
            "compact-weather-small-notice-many-idle",
            "compact-weather-cold-notice-idle",
        ]),
    )
}
fn render_scenes(folder: &Path, selected: Option<&[&str]>) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    if selected.is_none() {
        crate::mixer_ui::render(&folder.join("mixer.bmp"), false)?;
        crate::mixer_ui::render(&folder.join("mixer-empty.bmp"), true)?;
        crate::window::check_transition(Some(folder), false)?;
        crate::popup_menu::render(&folder.join("controls-menu.bmp"))?;
        crate::settings_dialog::render(&folder.join("settings.bmp"))?;
        crate::detail_dialog::render_guide(&folder.join("guide.bmp"), crate::help::TEXT)?;
        crate::notification_ui::render(&folder.join("notifications.bmp"), false)?;
        crate::notification_ui::render(&folder.join("notifications-empty.bmp"), true)?;
        crate::clipboard_ui::render(&folder.join("copies.bmp"), 3, false)?;
        crate::clipboard_ui::render(&folder.join("copies-empty.bmp"), 0, false)?;
        crate::clipboard_ui::render(&folder.join("copies-full.bmp"), 50, false)?;
        crate::clipboard_ui::render(&folder.join("copies-undo.bmp"), 3, true)?;
        crate::duration_dialog::render(&folder.join("duration.bmp"), false)?;
        crate::duration_dialog::render(&folder.join("reminder-delay.bmp"), true)?;
        crate::detail_dialog::render(&folder.join("detail.bmp"))?;
        crate::reminder_dialog::render(&folder.join("reminder.bmp"), false)?;
        crate::reminder_dialog::render(&folder.join("reminder-invalid.bmp"), true)?;
    }
    let temp_root = std::env::temp_dir();
    let fixture = temp_root.join(format!(
        "dynamicbar-render-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let result = (|| -> Result<()> {
        let mut store = Shelf::open(&fixture)?;
        let reference = fixture.join("Referencia visual.png");
        std::fs::write(&reference, [])?;
        store.add(vec![
            Item::text("Una idea para cuando vuelva a casa")?,
            Item::text("https://nock.akhileshvarute.me/")?,
            Item::file(reference)?,
        ])?;
        store.remind(
            store.items()[0].id,
            Some(dynamicbar_native_preview::reminders::unix_now() + 3600),
        )?;
        unsafe {
            let instance = HINSTANCE(GetModuleHandleW(None)?.0);
            let class = w!("DynamicBar.HiddenRender");
            let _ = RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(preview_proc),
                hInstance: instance,
                lpszClassName: class,
                ..Default::default()
            });
            let parent = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class,
                w!("Hidden render"),
                WS_POPUP,
                0,
                0,
                600,
                500,
                None,
                None,
                Some(instance),
                None,
            )?;
            let checked = (|| -> Result<()> {
                let mut controls = Controls::new(parent, instance)?;
                let mut shelf = Box::new(ShelfUi::new(parent, instance, Ok(store))?);
                let mut data = Snapshot::demo();
                data.track.as_mut().unwrap().cover = Some(cover());
                let mut renderer = Renderer::new()?;
                let mut time_panel = crate::time_panel::TimePanel::new(parent, instance)?;
                let mut copies = crate::clipboard_ui::embedded(parent, true)?;
                let mut notices = crate::notification_ui::embedded(parent, true)?;
                let mut motion = dynamicbar_native_preview::state::Motion::default();
                motion.snap(1.0);
                let (width, height) = motion.size(true);
                for scene in [
                    "music",
                    "time-idle",
                    "time-timer-running",
                    "time-timer-paused",
                    "time-pomodoro",
                    "copies-no-results",
                    "notices-no-results",
                    "copies-embedded",
                    "copies-filled",
                    "copies-reading",
                    "copies-image",
                    "notices-embedded",
                    "notices-filled",
                    "notices-reading",
                    "system",
                    "system-weather",
                    "system-muted",
                    "system-audio-unavailable",
                    "compact-notice-arrival",
                    "compact-notice-rest",
                    "music-notice",
                    "music-warm",
                    "music-color-discreet",
                    "music-color-wide",
                    "music-color-full",
                    "music-ocean",
                    "music-sand",
                    "music-neutral",
                    "music-no-glow",
                    "music-hover",
                    "music-navigation-hover",
                    "music-navigation-pressed",
                    "music-pressed",
                    "music-long",
                    "music-empty",
                    "music-lyrics-loading",
                    "music-lyrics-gap",
                    "music-lyrics-retry",
                    "music-lyrics-unavailable",
                    "music-paused",
                    "music-muted",
                    "music-quiet",
                    "music-timer",
                    "music-timer-paused",
                    "music-timer-long",
                    "music-timer-finished",
                    "music-timer-pending-quiet",
                    "music-pending",
                    "music-pomodoro",
                    "music-pomodoro-paused",
                    "music-pomodoro-ready",
                    "music-pomodoro-break",
                    "music-pomodoro-long-break",
                    "music-pomodoro-break-paused",
                    "shelf-timer",
                    "shelf",
                    "shelf-files",
                    "shelf-links",
                    "shelf-type-empty",
                    "shelf-search",
                    "shelf-focused",
                    "shelf-draft",
                    "shelf-no-selection",
                    "shelf-pending",
                    "shelf-scheduled",
                    "shelf-empty",
                    "shelf-intro",
                    "shelf-unavailable",
                    "compact",
                    "compact-metadata",
                    "compact-copy-text",
                    "compact-copy-text-idle",
                    "compact-copy-image",
                    "compact-small-copy",
                    "compact-idle",
                    "compact-weather-idle",
                    "compact-weather-small-idle",
                    "compact-weather-night-idle",
                    "compact-weather-notice-idle",
                    "compact-weather-small-notice-idle",
                    "compact-weather-notice-seven-idle",
                    "compact-weather-small-notice-many-idle",
                    "compact-weather-cold-idle",
                    "compact-weather-cold-notice-idle",
                    "compact-volume",
                    "compact-volume-idle",
                    "compact-volume-alert",
                    "compact-volume-muted",
                    "compact-small",
                    "compact-large",
                    "compact-small-idle",
                    "compact-large-idle",
                    "compact-quiet",
                    "compact-small-quiet",
                    "compact-quiet-idle",
                    "compact-quiet-reminders",
                    "compact-quiet-timer",
                    "compact-notice-private",
                    "compact-notice-title",
                    "compact-notice-logo",
                    "compact-notice-pending",
                    "compact-pomodoro-idle",
                    "compact-pomodoro-break-idle",
                    "compact-pomodoro-long-break-idle",
                    "compact-pomodoro-ready-idle",
                ] {
                    if selected.is_some_and(|scenes| !scenes.contains(&scene)) {
                        continue;
                    }
                    renderer.set_home_date("Miércoles, 16 dic".into());
                    let mut data = data.clone();
                    if scene == "system-muted" {
                        data.muted = Some(true);
                        data.microphone_muted = Some(true);
                    }
                    if scene == "system-audio-unavailable" {
                        data.volume = None;
                        data.muted = None;
                        data.microphone_muted = None;
                    }
                    renderer.set_music_volume(Some(38));
                    renderer.set_notice_attention(if scene == "compact-notice-arrival" {
                        1.0
                    } else {
                        0.0
                    });
                    use crate::panel::View;
                    let view = if scene.starts_with("shelf") {
                        View::Shelf
                    } else if scene.starts_with("time") {
                        View::Time
                    } else if scene.starts_with("copies-") {
                        View::Copies
                    } else if scene.starts_with("notices-") {
                        View::Notices
                    } else if scene.starts_with("system") {
                        View::System
                    } else {
                        View::Music
                    };
                    renderer.set_accent(match scene {
                        "music-ocean" => dynamicbar_native_preview::preferences::Accent::Ocean,
                        "music-sand" => dynamicbar_native_preview::preferences::Accent::Sand,
                        "music-neutral" => dynamicbar_native_preview::preferences::Accent::Neutral,
                        _ => dynamicbar_native_preview::preferences::Accent::Automatic,
                    });
                    renderer.set_glow_visible(scene != "music-no-glow");
                    renderer.set_color_spread(match scene {
                        "music-color-discreet" => 1,
                        "music-color-wide" => 2,
                        "music-color-full" => 3,
                        _ => 0,
                    });
                    let mut timer = dynamicbar_native_preview::countdown::Countdown::default();
                    let mut timer_now = 100;
                    if scene.contains("pomodoro") {
                        timer.start_pomodoro(timer_now)?;
                        if scene.contains("break") {
                            let rounds = if scene.contains("long") { 4 } else { 1 };
                            for round in 0..rounds {
                                timer_now += timer.remaining(timer_now);
                                timer.tick(timer_now);
                                timer.next_stage(timer_now)?;
                                if round + 1 < rounds {
                                    timer_now += timer.remaining(timer_now);
                                    timer.tick(timer_now);
                                    timer.next_stage(timer_now)?;
                                }
                            }
                        }
                        if scene.contains("ready") {
                            timer_now += timer.remaining(timer_now);
                            timer.tick(timer_now);
                        }
                        if scene.ends_with("paused") {
                            timer_now += 60;
                            timer.pause(timer_now);
                        }
                    }
                    if scene.contains("timer") && !scene.starts_with("compact") {
                        timer.start(
                            if scene == "music-timer-long" {
                                86400
                            } else {
                                299
                            },
                            100,
                        )?;
                        if scene.ends_with("paused") {
                            timer.pause(100);
                        }
                        if scene.ends_with("finished") {
                            timer.tick(1000);
                        }
                    }
                    let pending = if matches!(
                        scene,
                        "music-pending" | "music-timer-pending-quiet" | "compact-quiet-reminders"
                    ) {
                        2
                    } else {
                        usize::from(scene == "compact-volume-alert")
                    };
                    if scene == "music-warm" {
                        let track = data.track.as_mut().unwrap();
                        let mut image = (*cover()).clone();
                        for pixel in image.pixels.chunks_exact_mut(4) {
                            let old = [pixel[0], pixel[1], pixel[2]];
                            pixel[0] = old[2].saturating_sub(18);
                            pixel[1] = old[1].saturating_add(20);
                            pixel[2] = old[0].saturating_add(38);
                        }
                        track.cover = Some(Arc::new(image));
                    }
                    if scene == "music-long" {
                        let track = data.track.as_mut().unwrap();
                        track.title =
                            "Una canción con un título mucho más largo de lo habitual".into();
                        track.artist =
                            "Artista invitado, colaboración y otro nombre extenso".into();
                    }
                    if scene == "music-paused" {
                        data.track.as_mut().unwrap().playing = false;
                    }
                    if matches!(scene, "music-muted" | "compact-volume-muted") {
                        data.muted = Some(true);
                    }
                    if scene == "music-empty" || scene == "system" || scene.ends_with("idle") {
                        data.track = None;
                    }
                    let line = if scene == "music-long" {
                        "Aunque la noche se vuelva más larga, siempre encuentro el camino para volver a casa"
                    } else {
                        "Una línea que acompaña tu música"
                    };
                    SetWindowLongPtrW(
                        parent,
                        GWLP_USERDATA,
                        isize::from(data.track.as_ref().is_some_and(|track| track.playing)),
                    );
                    renderer.set_weather(scene.contains("weather").then_some(
                        dynamicbar_native_preview::weather::Reading {
                            temperature: if scene.contains("cold") { -25 } else { 18 },
                            code: if scene.contains("night") { 0 } else { 3 },
                            day: !scene.contains("night"),
                            observed: 1,
                        },
                    ));
                    let compact = scene.starts_with("compact");
                    let lyric = if scene == "compact-metadata" || scene.starts_with("music-lyrics-")
                    {
                        None
                    } else {
                        data.track.as_ref().map(|_| line)
                    };
                    let is_shelf = scene.starts_with("shelf");
                    let (width, height) = if compact {
                        use dynamicbar_native_preview::preferences::CompactSize;
                        let size = if scene.contains("small") {
                            CompactSize::Small
                        } else if scene.contains("large") {
                            CompactSize::Large
                        } else {
                            CompactSize::Medium
                        };
                        (
                            size.width(
                                data.track.is_some()
                                    || timer.phase
                                        != dynamicbar_native_preview::countdown::Phase::Idle
                                    || pending > 0
                                    || scene.contains("copy")
                                    || scene.contains("weather"),
                            ),
                            40,
                        )
                    } else {
                        (width as i32, height as i32)
                    };
                    let width = if compact
                        && data.track.is_none()
                        && scene.contains("weather")
                        && scene.contains("notice")
                    {
                        width.max(296)
                    } else {
                        width
                    };
                    let _ = SetWindowPos(
                        parent,
                        None,
                        0,
                        0,
                        width,
                        height,
                        SWP_NOACTIVATE | SWP_NOZORDER,
                    );
                    shelf.section = if is_shelf {
                        Section::Shelf
                    } else {
                        Section::Music
                    };
                    shelf.view = match scene {
                        "shelf-type-empty" => dynamicbar_native_preview::shelf::View::Pending,
                        "shelf-pending" => dynamicbar_native_preview::shelf::View::Pending,
                        "shelf-scheduled" => dynamicbar_native_preview::shelf::View::Scheduled,
                        _ => dynamicbar_native_preview::shelf::View::All,
                    };
                    shelf.kind = match scene {
                        "shelf-files" => Some(dynamicbar_native_preview::shelf::Kind::File),
                        "shelf-links" => Some(dynamicbar_native_preview::shelf::Kind::Link),
                        "shelf-type-empty" => Some(dynamicbar_native_preview::shelf::Kind::File),
                        _ => None,
                    };
                    shelf.composing = scene == "shelf-draft";
                    shelf.searching = matches!(scene, "shelf-search" | "shelf-empty");
                    SetWindowTextW(
                        shelf.input,
                        if scene == "shelf-draft" {
                            w!("Revisar el diseño mañana\r\nhttps://example.com/referencia")
                        } else {
                            w!("")
                        },
                    )?;
                    let query = if scene == "shelf-search" {
                        w!("idea")
                    } else if scene == "shelf-empty" {
                        w!("sin coincidencias")
                    } else {
                        w!("")
                    };
                    SetWindowTextW(shelf.search_input, query)?;
                    shelf.error = None;
                    let held_store = if scene == "shelf-unavailable" {
                        shelf.error =
                            Some("No se pudo abrir · Más: reintentar sin borrar datos".into());
                        shelf.store.take()
                    } else if scene == "shelf-intro" {
                        shelf
                            .store
                            .replace(Shelf::open(&fixture.join("empty-shelf"))?)
                    } else {
                        None
                    };
                    shelf.refresh(None);
                    SendMessageW(
                        shelf.list,
                        LB_SETCURSEL,
                        Some(WPARAM(if scene == "shelf-no-selection" {
                            usize::MAX
                        } else {
                            0
                        })),
                        None,
                    );
                    controls.layout(width, height, 96);
                    for handle in controls.handles() {
                        let _ = RemovePropW(handle, w!("DynamicBar.HoverValue"));
                        let _ = RemovePropW(handle, w!("DynamicBar.PressValue"));
                    }
                    if matches!(scene, "music-hover" | "music-pressed") {
                        let play = GetDlgItem(Some(parent), controls::PLAY as i32)?;
                        SetPropW(
                            play,
                            w!("DynamicBar.HoverValue"),
                            Some(HANDLE(1001usize as *mut _)),
                        )?;
                        if scene == "music-pressed" {
                            SetPropW(
                                play,
                                w!("DynamicBar.PressValue"),
                                Some(HANDLE(1001usize as *mut _)),
                            )?;
                        }
                    }
                    if matches!(scene, "music-navigation-hover" | "music-navigation-pressed") {
                        let tab =
                            GetDlgItem(Some(parent), crate::panel::View::Shelf.command() as i32)?;
                        SetPropW(
                            tab,
                            w!("DynamicBar.HoverValue"),
                            Some(HANDLE(1001usize as *mut _)),
                        )?;
                        if scene == "music-navigation-pressed" {
                            SetPropW(
                                tab,
                                w!("DynamicBar.PressValue"),
                                Some(HANDLE(1001usize as *mut _)),
                            )?;
                        }
                    }
                    shelf.layout(width, 96);
                    let lyric_panel = dynamicbar_native_preview::lyrics::panel_text(
                        lyric,
                        data.track.is_some(),
                        scene == "music-lyrics-loading",
                        scene == "music-lyrics-retry",
                        scene == "music-lyrics-gap",
                    );
                    controls.sync(
                        &data,
                        !compact,
                        true,
                        view != View::Music,
                        Some(crate::lyric_view::Content {
                            track: 1,
                            context: dynamicbar_native_preview::lyrics::Context {
                                index: lyric.map(|_| 1),
                                previous: lyric.map(|_| "Una idea que sigue sonando"),
                                current: lyric,
                                next: lyric.map(|_| "Y el día vuelve a empezar"),
                            },
                            fallback: lyric_panel,
                        }),
                        false,
                    );
                    let activity = if scene == "music-notice" {
                        Some("Notificación · Discord · ¿Nos conectamos?".to_owned())
                    } else {
                        dynamicbar_native_preview::activity::caption(timer, pending, timer_now)
                    };
                    controls.sync_activity(activity.as_deref(), !compact && view == View::Music);
                    controls.sync_home(&data, !compact && view == View::System);
                    controls.sync_weather(
                        (scene == "system-weather")
                            .then_some("Temuco · Región de la Araucanía · Chile"),
                    );
                    shelf.visibility_for(!compact, true, view == View::Shelf);
                    shelf.select_view(view);
                    controls.select_view(view);
                    time_panel.layout(width, height, 96);
                    time_panel.show(!compact && view == View::Time);
                    time_panel.sync(&timer, timer_now, false);
                    copies.show(false);
                    notices.show(false);
                    crate::clipboard_ui::preview_history(if scene == "copies-image" {
                        2
                    } else {
                        usize::from(matches!(
                            scene,
                            "copies-filled" | "copies-reading" | "copies-no-results"
                        ))
                    });
                    crate::notification_ui::preview_history(matches!(
                        scene,
                        "notices-filled" | "notices-reading" | "notices-no-results"
                    ));
                    copies.layout(width, height, 96)?;
                    copies.show(!compact && view == View::Copies);
                    if scene == "copies-no-results" {
                        SetWindowTextW(
                            GetDlgItem(Some(copies.hwnd()), 950)?,
                            w!("Una búsqueda sin coincidencias"),
                        )?;
                    }
                    if scene == "copies-image" {
                        let list = GetDlgItem(Some(copies.hwnd()), 951)?;
                        SendMessageW(list, LB_SETCURSEL, Some(WPARAM(0)), None);
                        SendMessageW(
                            copies.hwnd(),
                            WM_COMMAND,
                            Some(WPARAM((LBN_SELCHANGE as usize) << 16 | 951)),
                            Some(LPARAM(list.0 as isize)),
                        );
                    }
                    if matches!(scene, "copies-reading" | "copies-image") {
                        SendMessageW(copies.hwnd(), WM_COMMAND, Some(WPARAM(971)), None);
                    }
                    notices.set_privacy(false);
                    notices.layout(width, height, 96)?;
                    notices.show(!compact && view == View::Notices);
                    if scene == "notices-no-results" {
                        SendMessageW(notices.hwnd(), WM_COMMAND, Some(WPARAM(1113)), None);
                        SetWindowTextW(
                            GetDlgItem(Some(notices.hwnd()), 1112)?,
                            w!("Una búsqueda sin coincidencias"),
                        )?;
                    }
                    if scene == "notices-reading" {
                        SendMessageW(notices.hwnd(), WM_COMMAND, Some(WPARAM(1128)), None);
                        SendMessageW(
                            GetDlgItem(Some(notices.hwnd()), 1111)?,
                            BM_CLICK,
                            None,
                            None,
                        );
                    }
                    let _ = RemovePropW(parent, controls::BACKDROP);
                    let timer_label =
                        if timer.phase != dynamicbar_native_preview::countdown::Phase::Idle {
                            Some(timer.label(timer_now))
                        } else {
                            (scene == "compact-quiet-timer").then(|| "Tiempo cumplido".to_owned())
                        };
                    renderer.set_notice_logo(
                        if matches!(
                            scene,
                            "compact-notice-logo"
                                | "compact-notice-arrival"
                                | "compact-notice-rest"
                        ) {
                            let mut pixels = vec![0u8; 128 * 128 * 4];
                            for y in 56usize..72 {
                                for x in 56usize..72 {
                                    let distance = ((x as f32 - 63.5).powi(2)
                                        + (y as f32 - 63.5).powi(2))
                                    .sqrt();
                                    if (3.0..7.5).contains(&distance) {
                                        pixels[(y * 128 + x) * 4..(y * 128 + x) * 4 + 4]
                                            .copy_from_slice(&[235, 241, 244, 255]);
                                    }
                                }
                            }
                            let (side, pixels) =
                                dynamicbar_native_preview::visual::notification_icon(
                                    128, 128, &pixels,
                                )
                                .unwrap();
                            Some(Arc::new(Cover {
                                width: side,
                                height: side,
                                pixels,
                            }))
                        } else {
                            None
                        },
                    );
                    let surface = renderer.paint(Frame {
                        view,
                        time: timer,
                        time_remaining: if timer.phase
                            == dynamicbar_native_preview::countdown::Phase::Idle
                        {
                            1500
                        } else {
                            timer.remaining(timer_now)
                        },
                        system: (view == View::System).then_some(crate::performance::Sample {
                            cpu_percent: Some(12.0),
                            memory_percent: 43,
                            memory_used_bytes: 7_387_343_749,
                            memory_total_bytes: 17_179_869_184,
                        }),
                        transition: None,
                        notification_preview: match scene {
                            "compact-notice-private" => {
                                Some(("Correo de ejemplo", "Nueva notificación"))
                            }
                            "compact-notice-logo"
                            | "compact-notice-arrival"
                            | "compact-notice-rest" => {
                                Some(("App de ejemplo", "Icono con márgenes transparentes"))
                            }
                            "compact-notice-title" => {
                                Some(("Correo de ejemplo", "Un aviso con contenido visible"))
                            }
                            _ => None,
                        },
                        notification_count: if scene.contains("notice-many") {
                            20
                        } else if scene.contains("notice-seven") {
                            7
                        } else {
                            usize::from(scene.contains("notice"))
                        },
                        copy_feedback: match scene {
                            "compact-copy-text"
                            | "compact-copy-text-idle"
                            | "compact-small-copy" => {
                                Some(dynamicbar_native_preview::feedback::CopyKind::Text)
                            }
                            "compact-copy-image" => {
                                Some(dynamicbar_native_preview::feedback::CopyKind::Image)
                            }
                            _ => None,
                        },
                        concentration: scene.contains("quiet"),
                        shelf_unavailable: shelf.store.is_none(),
                        countdown_label: timer_label.as_deref(),
                        countdown_notice: false,
                        width,
                        height,
                        dpi: 96,
                        full: !compact,
                        data: &data,
                        clock: if scene.ends_with("idle") {
                            "02:35"
                        } else {
                            "19:24"
                        },
                        demo: true,
                        shelf: is_shelf,
                        shelf_count: shelf.visible_count(),
                        shelf_searching: shelf.searching,
                        shelf_composing: shelf.composing || shelf.is_editing(),
                        volume_hud: scene.starts_with("compact-volume"),
                        field_focus: if matches!(scene, "shelf-focused" | "shelf-draft") {
                            crate::shelf_ui::INPUT
                        } else if scene == "shelf-search" {
                            crate::shelf_ui::SEARCH_INPUT
                        } else {
                            0
                        },
                        shelf_has_query: shelf.has_query(),
                        shelf_view: shelf.view,
                        lyric_line: lyric,
                        reminder_alert: if scene == "compact-volume-alert" {
                            Some("Revisar lo guardado")
                        } else {
                            None
                        },
                        reminder_count: pending,
                        seek_preview: None,
                    })?;
                    // Native WM_PRINTCLIENT may erase its destination before owner-draw callbacks.
                    // Keep the material source immutable, as it is in the real application.
                    let backdrop = crate::draw::Surface::new(width, height)?;
                    BitBlt(
                        backdrop.dc,
                        0,
                        0,
                        width,
                        height,
                        Some(surface.dc),
                        0,
                        0,
                        SRCCOPY,
                    )?;
                    SetPropW(parent, controls::BACKDROP, Some(HANDLE(backdrop.dc.0)))?;
                    for handle in controls
                        .handles()
                        .into_iter()
                        .chain(shelf.handles())
                        .chain(time_panel.handles())
                    {
                        if GetWindowLongPtrW(handle, GWL_STYLE) as u32 & WS_VISIBLE.0 == 0 {
                            continue;
                        }
                        let mut bounds = RECT::default();
                        GetWindowRect(handle, &mut bounds)?;
                        let mut point = POINT {
                            x: bounds.left,
                            y: bounds.top,
                        };
                        let _ = ScreenToClient(parent, &mut point);
                        let saved = SaveDC(surface.dc);
                        SetViewportOrgEx(surface.dc, point.x, point.y, None).ok()?;
                        if controls.is_button(handle)
                            || shelf.is_button(handle)
                            || (1100..=1111).contains(&(GetDlgCtrlID(handle) as u32))
                        {
                            let mut item = DRAWITEMSTRUCT {
                                CtlType: ODT_BUTTON,
                                CtlID: GetDlgCtrlID(handle) as u32,
                                itemAction: ODA_DRAWENTIRE,
                                itemState:
                                    if windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(
                                        handle,
                                    )
                                    .as_bool()
                                    {
                                        ODS_DEFAULT
                                    } else {
                                        ODS_DISABLED
                                    },
                                hwndItem: handle,
                                hDC: surface.dc,
                                rcItem: RECT {
                                    left: 0,
                                    top: 0,
                                    right: bounds.right - bounds.left,
                                    bottom: bounds.bottom - bounds.top,
                                },
                                ..Default::default()
                            };
                            item.itemState =
                                if windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(
                                    handle,
                                )
                                .as_bool()
                                {
                                    ODS_DEFAULT
                                } else {
                                    ODS_DISABLED
                                };
                            controls::draw_button(
                                &item,
                                data.track.as_ref().is_some_and(|track| track.playing),
                            );
                        } else {
                            // EDIT's WM_PRINTCLIENT uses the supplied DC; match its normal paint font.
                            let font = SendMessageW(handle, WM_GETFONT, None, None);
                            if font.0 != 0 {
                                SelectObject(surface.dc, HGDIOBJ(font.0 as *mut _));
                            }
                            SendMessageW(
                                handle,
                                WM_PRINTCLIENT,
                                Some(WPARAM(surface.dc.0 as usize)),
                                Some(LPARAM((PRF_CLIENT | PRF_ERASEBKGND) as isize)),
                            );
                        }
                        RestoreDC(surface.dc, saved).ok()?;
                    }
                    let embedded = match view {
                        View::Copies => Some(copies.hwnd()),
                        View::Notices => Some(notices.hwnd()),
                        _ => None,
                    };
                    if let Some(child) = embedded {
                        let saved = SaveDC(surface.dc);
                        SetViewportOrgEx(surface.dc, 32, 64, None).ok()?;
                        SendMessageW(
                            child,
                            WM_PRINT,
                            Some(WPARAM(surface.dc.0 as usize)),
                            Some(LPARAM(
                                (PRF_CLIENT | PRF_CHILDREN | PRF_ERASEBKGND) as isize,
                            )),
                        );
                        RestoreDC(surface.dc, saved).ok()?;
                    }
                    surface.save_bmp(&folder.join(format!("{scene}.bmp")))?;
                    let _ = RemovePropW(parent, controls::BACKDROP);
                    if let Some(store) = held_store {
                        shelf.store = Some(store);
                    }
                }
                Ok(())
            })();
            let _ = DestroyWindow(parent);
            checked
        }
    })();
    assert_eq!(fixture.parent(), Some(temp_root.as_path()));
    let _ = std::fs::remove_dir_all(fixture);
    result
}
