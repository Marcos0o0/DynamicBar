use std::cell::Cell;

use dynamicbar_native_preview::countdown::{Countdown, Phase, Routine};
use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, WPARAM},
        Graphics::Gdi::*,
        UI::{
            Input::KeyboardAndMouse::{EnableWindow, IsWindowEnabled, SetFocus},
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, Result, w},
};

use crate::controls::{scale, style_button, style_label};

const FIRST: u32 = 1100;
const PRESETS: [u64; 4] = [300, 900, 1500, 3600];
const START: usize = 4;
const POMODORO: usize = 5;
const CUSTOM: usize = 6;
const PAUSE: usize = 7;
const RESET: usize = 8;
const CANCEL: usize = 9;
const ADD_MINUTE: usize = 10;
const ADVANCE: usize = 11;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Start(u64),
    StartPomodoro,
    PauseResume,
    Advance,
    Reset,
    Cancel,
    AddMinute,
    Custom,
}

pub struct TimePanel {
    buttons: [HWND; 12],
    problem_label: HWND,
    visible: Cell<bool>,
    available: [bool; 12],
    extend_enabled: bool,
    problem: bool,
    selected: usize,
    phase: Phase,
    font: HFONT,
    dpi: u32,
    width: i32,
    height: i32,
}

impl TimePanel {
    pub fn new(parent: HWND, instance: HINSTANCE) -> Result<Self> {
        let mut panel = Self {
            buttons: [HWND::default(); 12],
            problem_label: HWND::default(),
            visible: Cell::new(false),
            available: available(&Countdown::default()),
            extend_enabled: false,
            problem: false,
            selected: 2,
            phase: Phase::Idle,
            font: HFONT::default(),
            dpi: 0,
            width: 584,
            height: 352,
        };
        let captions = [
            w!("5 min"),
            w!("15 min"),
            w!("✓ 25 min"),
            w!("60 min"),
            w!("Iniciar · 25 min"),
            w!("Pomodoro"),
            w!("Otra duración…"),
            w!("Pausar"),
            w!("Reiniciar"),
            w!("Cancelar"),
            w!("+1 minuto"),
            w!("Continuar"),
        ];
        unsafe {
            for index in [
                0, 1, 2, 3, START, POMODORO, CUSTOM, PAUSE, ADD_MINUTE, RESET, ADVANCE, CANCEL,
            ] {
                let caption = captions[index];
                let handle = CreateWindowExW(
                    WINDOW_EX_STYLE::default(),
                    w!("BUTTON"),
                    caption,
                    WS_CHILD | WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32),
                    0,
                    0,
                    1,
                    1,
                    Some(parent),
                    Some(HMENU((FIRST as usize + index) as *mut _)),
                    Some(instance),
                    None,
                )?;
                panel.buttons[index] = handle;
                style_button(handle)?;
            }
            panel.problem_label = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("No se pudo recuperar o guardar el temporizador."),
                WS_CHILD,
                0,
                0,
                1,
                1,
                Some(parent),
                Some(HMENU(1112usize as *mut _)),
                Some(instance),
                None,
            )?;
            style_label(panel.problem_label)?;
        }
        panel.layout(584, 352, 96);
        Ok(panel)
    }

    pub fn focus_entry(&self) {
        unsafe {
            let entry = [self.selected, START, PAUSE, ADVANCE]
                .into_iter()
                .map(|index| self.buttons[index])
                .find(|handle| {
                    IsWindowVisible(*handle).as_bool() && IsWindowEnabled(*handle).as_bool()
                });
            if let Some(entry) = entry {
                let _ = SetFocus(Some(entry));
            }
        }
    }
    pub fn selected_seconds(&self) -> u64 {
        PRESETS[self.selected]
    }

    pub fn handles(&self) -> Vec<HWND> {
        self.buttons
            .iter()
            .copied()
            .chain([self.problem_label])
            .collect()
    }

    pub fn layout(&mut self, width: i32, height: i32, dpi: u32) {
        let dpi = dpi.max(96);
        self.width = width;
        self.height = height;
        if self.dpi != dpi {
            let font = unsafe {
                CreateFontW(
                    -scale(14, dpi),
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
                self.dpi = dpi;
            }
        }
        let px = |dip| scale(dip, dpi);
        let margin = px(36);
        let gap = px(10);
        let span = (width - margin * 2).max(1);
        let offset = height - px(352);
        let place = |handle, x, y, width| unsafe {
            let _ = SetWindowPos(
                handle,
                None,
                x,
                (px(y) + offset).max(0),
                width,
                px(36),
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
        };
        let preset_width = ((span - gap * 3) / 4).max(1);
        for (index, handle) in self.buttons[..4].iter().enumerate() {
            place(
                *handle,
                margin + index as i32 * (preset_width + gap),
                212,
                preset_width,
            );
        }
        let action_width = ((span - gap * 2) / 3).max(1);
        for index in START..=CUSTOM {
            place(
                self.buttons[index],
                margin + (index - START) as i32 * (action_width + gap),
                260,
                action_width,
            );
        }
        let half = ((span - gap) / 2).max(1);
        place(
            self.buttons[PAUSE],
            margin,
            212,
            if self.available[ADD_MINUTE] {
                half
            } else {
                span
            },
        );
        place(self.buttons[ADD_MINUTE], margin + half + gap, 212, half);
        let bottom_y = if self.phase == Phase::Finished {
            244
        } else {
            260
        };
        place(self.buttons[RESET], margin, bottom_y, half);
        place(self.buttons[ADVANCE], margin, bottom_y, half);
        place(
            self.buttons[CANCEL],
            if self.available[RESET] || self.available[ADVANCE] {
                margin + half + gap
            } else {
                margin
            },
            bottom_y,
            if self.available[RESET] || self.available[ADVANCE] {
                half
            } else {
                span
            },
        );
        unsafe {
            let _ = SetWindowPos(
                self.problem_label,
                None,
                margin,
                (px(308) + offset).max(0),
                span,
                px(24),
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
    }

    pub fn show(&self, visible: bool) {
        self.visible.set(visible);
        self.apply_visibility();
    }

    pub fn sync(&mut self, countdown: &Countdown, now: u64, problem: bool) {
        let previous_phase = self.phase;
        let previous_available = self.available;
        self.phase = countdown.phase;
        self.problem = problem;
        self.available = available(countdown);
        self.extend_enabled = countdown.can_extend(60, now);
        unsafe {
            let _ = EnableWindow(self.buttons[ADD_MINUTE], self.extend_enabled);
        }
        if previous_phase != self.phase {
            let _ = unsafe {
                SetWindowTextW(
                    self.buttons[PAUSE],
                    if self.phase == Phase::Paused {
                        w!("Reanudar")
                    } else {
                        w!("Pausar")
                    },
                )
            };
        }
        if previous_phase != self.phase || previous_available != self.available {
            self.layout(self.width, self.height, self.dpi.max(96));
        }
        if countdown.phase == Phase::Finished && countdown.routine() != Routine::Timer {
            let caption = match countdown.routine() {
                Routine::Work if countdown.completed_rounds() == 4 => w!("Descanso largo · 15 min"),
                Routine::Work => w!("Descansar · 5 min"),
                _ => w!("Enfocar · 25 min"),
            };
            crate::controls::set_caption(self.buttons[ADVANCE], caption);
        }
        self.apply_visibility();
    }

    pub fn command(&mut self, id: u32) -> Option<Action> {
        let index = usize::try_from(id.checked_sub(FIRST)?).ok()?;
        if !self.visible.get() || !self.available.get(index).copied().unwrap_or(false) {
            return None;
        }
        match index {
            0..=3 => {
                self.selected = index;
                for (index, seconds) in PRESETS.into_iter().enumerate() {
                    let caption = format!(
                        "{}{} min",
                        if index == self.selected { "✓ " } else { "" },
                        seconds / 60
                    );
                    set_text(self.buttons[index], &caption);
                }
                set_text(
                    self.buttons[START],
                    &format!("Iniciar · {} min", PRESETS[self.selected] / 60),
                );
                None
            }
            START => Some(Action::Start(PRESETS[self.selected])),
            POMODORO => Some(Action::StartPomodoro),
            CUSTOM => Some(Action::Custom),
            PAUSE => Some(Action::PauseResume),
            RESET => Some(Action::Reset),
            CANCEL => Some(Action::Cancel),
            ADD_MINUTE if self.extend_enabled => Some(Action::AddMinute),
            ADVANCE => Some(Action::Advance),
            _ => None,
        }
    }

    fn apply_visibility(&self) {
        for (index, handle) in self.buttons.into_iter().enumerate() {
            crate::controls::visibility(handle, self.visible.get() && self.available[index]);
        }
        crate::controls::visibility(self.problem_label, self.visible.get() && self.problem);
    }
}
impl Drop for TimePanel {
    fn drop(&mut self) {
        for handle in self.handles() {
            if !handle.is_invalid() {
                let _ = unsafe { DestroyWindow(handle) };
            }
        }
        if !self.font.is_invalid() {
            let _ = unsafe { DeleteObject(self.font.into()) };
        }
    }
}

fn available(countdown: &Countdown) -> [bool; 12] {
    let mut buttons = [false; 12];
    if countdown.phase == Phase::Idle {
        buttons[..=CUSTOM].fill(true);
    } else {
        buttons[PAUSE] = matches!(countdown.phase, Phase::Running | Phase::Paused);
        buttons[RESET] = countdown.can_restart();
        buttons[CANCEL] = true;
        buttons[ADD_MINUTE] = buttons[PAUSE] && countdown.routine() == Routine::Timer;
        buttons[ADVANCE] =
            countdown.phase == Phase::Finished && countdown.routine() != Routine::Timer;
    }
    buttons
}

fn set_text(handle: HWND, value: &str) {
    let text: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
    crate::controls::set_caption(handle, PCWSTR(text.as_ptr()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_timer_exposes_only_account_actions() {
        let mut timer = Countdown::default();
        timer.start(300, 100).unwrap();
        let state = available(&timer);
        assert_eq!(state.iter().filter(|&&value| value).count(), 4);
        assert!(state[PAUSE] && state[RESET] && state[CANCEL] && state[ADD_MINUTE]);
        assert!(!state[START] && !state[POMODORO] && !state[CUSTOM] && !state[ADVANCE]);
    }

    #[test]
    fn finished_pomodoro_exposes_advance_and_cancel() {
        let mut timer = Countdown::default();
        timer.start_pomodoro(100).unwrap();
        timer.tick(1600);
        let state = available(&timer);
        assert_eq!(state.iter().filter(|&&value| value).count(), 2);
        assert!(state[ADVANCE] && state[CANCEL]);
    }

    #[test]
    fn idle_exposes_presets_and_new_timer_actions() {
        let state = available(&Countdown::default());
        assert!(state[..=CUSTOM].iter().all(|&value| value));
        assert!(state[PAUSE..].iter().all(|&value| !value));
    }
}
