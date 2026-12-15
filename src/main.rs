#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

#[cfg(windows)]
mod clipboard_ui;
#[cfg(windows)]
mod controls;
#[cfg(windows)]
mod detail_dialog;
#[cfg(windows)]
mod dialog_theme;
#[cfg(windows)]
mod drag_drop;
#[cfg(windows)]
mod draw;
#[cfg(windows)]
mod duration_dialog;
#[cfg(windows)]
mod edge_hint;
#[cfg(windows)]
mod file_tools;
#[cfg(windows)]
mod frame_clock;
#[cfg(windows)]
mod handoff;
#[cfg(windows)]
mod help;
#[cfg(windows)]
mod hotkeys;
#[cfg(windows)]
mod json;
#[cfg(windows)]
mod lyric_view;
#[cfg(windows)]
mod lyrics_provider;
#[cfg(windows)]
mod media;
#[cfg(windows)]
mod mixer_audio;
#[cfg(windows)]
mod mixer_ui;
#[cfg(windows)]
mod notification_provider;
#[cfg(windows)]
mod notification_ui;
#[cfg(windows)]
mod panel;
#[cfg(windows)]
mod pc_tools;
#[cfg(windows)]
mod performance;
#[cfg(windows)]
mod popup_menu;
#[cfg(windows)]
mod preview;
#[cfg(windows)]
mod reminder_dialog;
#[cfg(windows)]
mod settings_dialog;
#[cfg(windows)]
mod shelf_ui;
#[cfg(windows)]
mod time_panel;
#[cfg(windows)]
mod transfer_ui;
#[cfg(windows)]
mod transition;
#[cfg(windows)]
mod update_probe;
#[cfg(windows)]
mod updates;
#[cfg(windows)]
mod weather_provider;
#[cfg(windows)]
mod window;
#[cfg(windows)]
mod window_visibility;

#[cfg(windows)]
#[derive(Default)]
struct Options {
    render_previews: Option<std::path::PathBuf>,
    demo: bool,
    self_check: bool,
    trace_motion: bool,
    quit_after: Option<u32>,
    install: bool,
    updates: bool,
    version: bool,
    home_previews: bool,
}

#[cfg(windows)]
impl Options {
    fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, &'static str> {
        let mut options = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--render-home" if options.render_previews.is_none() => {
                    options.render_previews =
                        Some(args.next().ok_or("--render-home requires a folder")?.into());
                    options.home_previews = true;
                }
                "--render-previews" if options.render_previews.is_none() => {
                    options.render_previews = Some(
                        args.next()
                            .ok_or("--render-previews requires a folder")?
                            .into(),
                    );
                }
                "--demo" if !options.demo => options.demo = true,
                "--install" if !options.install => options.install = true,
                "--updates" if !options.updates => options.updates = true,
                "--version" if !options.version => options.version = true,
                "--self-check" if !options.self_check => options.self_check = true,
                "--trace-motion" if !options.trace_motion => options.trace_motion = true,
                "--quit-after" if options.quit_after.is_none() => {
                    options.quit_after = Some(
                        args.next()
                            .and_then(|value| value.parse::<u32>().ok())
                            .filter(|seconds| (1..=86_400).contains(seconds))
                            .ok_or("--quit-after requires seconds from 1 to 86400")?,
                    );
                }
                _ => {
                    return Err(
                        "usage: dynamicbar-native-preview [--demo] [--quit-after <seconds>] | --self-check",
                    );
                }
            }
        }
        if (options.install || options.updates || options.version)
            && (u8::from(options.install) + u8::from(options.updates) + u8::from(options.version)
                > 1
                || options.demo
                || options.self_check
                || options.render_previews.is_some()
                || options.quit_after.is_some()
                || options.trace_motion)
        {
            return Err("--install, --updates and --version run by themselves");
        }
        if options.self_check && (options.demo || options.quit_after.is_some()) {
            return Err("--self-check only accepts --trace-motion");
        }
        if options.render_previews.is_some()
            && (options.demo
                || options.self_check
                || options.quit_after.is_some()
                || options.trace_motion)
        {
            return Err("--render-previews runs by itself");
        }
        Ok(options)
    }
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    let options = match Options::parse(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("{error}");
            return std::process::ExitCode::from(2);
        }
    };
    let result = if options.version {
        println!("{}", updates::VERSION);
        Ok(())
    } else if options.install || options.updates {
        updates::launch(options.install).map_err(windows::core::Error::from)
    } else if let Some(folder) = &options.render_previews {
        if options.home_previews {
            preview::render_home(folder)
        } else {
            preview::render(folder)
        }
    } else if options.self_check {
        check(options.trace_motion)
    } else {
        window::run(options)
    };
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Nunvi: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn check(trace_motion: bool) -> windows::core::Result<()> {
    use dynamicbar_native_preview::state::{Motion, playback_bounds};

    let mut motion = Motion::default();
    assert!(motion.update(0.28, 16.0));
    assert!(!motion.update(0.28, 600.0));
    let peek = motion.size(false);
    assert!(peek.0 > 176.0 && peek.0 < 584.0 && peek.1 > 40.0 && peek.1 < 352.0);
    assert!(!motion.update(0.0, 400.0));
    assert_eq!(motion.size(false), (176.0, 40.0));
    assert_eq!(playback_bounds(10, 50, 90), Some((40, 40)));
    let mut demo = media::Snapshot::demo();
    demo.demo_action(media::Action::Toggle);
    assert!(!demo.track.as_ref().unwrap().playing);
    assert_eq!(demo.volume, Some(62));
    frame_clock::check()?;
    window_visibility::check()?;
    edge_hint::check()?;
    draw::check()?;
    draw::check_control_art()?;
    lyric_view::check()?;
    controls::check_seek()?;
    shelf_ui::check_search()?;
    reminder_dialog::check_template()?;
    detail_dialog::check_template()?;
    duration_dialog::check()?;
    mixer_ui::check()?;
    settings_dialog::check()?;
    clipboard_ui::check()?;
    notification_provider::check_logo_cache();
    notification_ui::check()?;
    drag_drop::check_registration()?;
    window::check_transition(None, trace_motion)?;
    popup_menu::check()?;
    dynamicbar_native_preview::instance::check_marker()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Nunvi requires Windows.");
}

#[cfg(all(windows, test))]
mod option_tests {
    use super::Options;

    #[test]
    fn self_check_motion_trace_keeps_automation_isolated() {
        let opts = Options::parse(["--self-check".into(), "--trace-motion".into()]).unwrap();
        assert!(opts.self_check && opts.trace_motion && !opts.demo);
        assert!(Options::parse(["--self-check".into(), "--demo".into()]).is_err());
    }

    #[test]
    fn focused_home_previews_stay_isolated_from_the_live_app() {
        let options = Options::parse(["--render-home".into(), "fixture".into()]).unwrap();
        assert!(options.home_previews && options.render_previews.is_some());
        assert!(
            Options::parse(["--render-home".into(), "fixture".into(), "--demo".into()]).is_err()
        );
        assert!(
            Options::parse([
                "--render-home".into(),
                "fixture".into(),
                "--self-check".into()
            ])
            .is_err()
        );
    }

    #[test]
    fn installer_and_updater_are_standalone() {
        for flag in ["--install", "--updates", "--version"] {
            let parsed = Options::parse([flag.to_owned()]).unwrap();
            assert_eq!(parsed.install, flag == "--install");
            assert_eq!(parsed.updates, flag == "--updates");
            assert_eq!(parsed.version, flag == "--version");
            for extra in ["--demo", "--self-check", "--trace-motion", flag] {
                assert!(Options::parse([flag.to_owned(), extra.to_owned()]).is_err());
            }
        }
        assert!(Options::parse(["--install".into(), "--updates".into()]).is_err());
    }
}
