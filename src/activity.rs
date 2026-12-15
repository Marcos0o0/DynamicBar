use crate::countdown::{Countdown, Phase};

pub fn caption(timer: Countdown, pending: usize, now: u64) -> Option<String> {
    let reminder = match pending {
        0 => None,
        1 => Some("1 recordatorio pendiente".to_owned()),
        count => Some(format!("{count} recordatorios pendientes")),
    };
    match (timer.phase, reminder) {
        (Phase::Idle, reminder) => reminder,
        (_, Some(reminder)) => Some(format!("{} · {reminder}", timer.label(now))),
        (_, None) => Some(timer.label(now)),
    }
}

// The native button keeps the full generated caption for accessibility; paint only its short value.
pub fn text(caption: &str) -> String {
    if let Some(value) = caption.strip_prefix("Inicio · ") {
        value.to_owned()
    } else if [
        "Temporizador terminado",
        "Pomodoro completado",
        "Descanso completado",
        "Descanso largo completado",
    ]
    .iter()
    .any(|prefix| caption.starts_with(prefix))
    {
        "Terminado".into()
    } else if let Some((state, rest)) = caption.split_once(" · ") {
        let time = rest.split(" · ").next().unwrap_or(rest);
        if state.ends_with("pausa") {
            format!("Ⅱ {time}")
        } else {
            time.into()
        }
    } else {
        format!("{} pend.", caption.split_whitespace().next().unwrap_or("0"))
    }
}

/// Clock and notification hit regions share these DIPs with the compact painter.
pub fn clock_bounds(width: i32, unread: bool) -> (i32, i32) {
    let right = width - if unread { 72 } else { 25 };
    (right - 48, right)
}
