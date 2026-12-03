use std::{
    collections::HashSet,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn after_delay(now: u64, seconds: u64) -> std::io::Result<u64> {
    if (1..=86400).contains(&seconds)
        && let Some(due) = now
            .checked_add(seconds)
            .filter(|due| *due <= 253_402_300_799)
    {
        return Ok(due);
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::InvalidInput,
        "Usa una demora de hasta 24 horas y una fecha válida.",
    ))
}
#[derive(Default)]
pub struct Notices {
    initialized: bool,
    seen: HashSet<(u64, u64)>,
    preview: Option<(Instant, String)>,
}
impl Notices {
    pub fn dismiss(&mut self) {
        self.preview = None;
    }
    pub fn remaining(&self, now: Instant) -> Option<Duration> {
        self.preview.as_ref().map(|(start, _)| {
            Duration::from_secs(5).saturating_sub(now.saturating_duration_since(*start))
        })
    }
    pub fn update(
        &mut self,
        items: &[(u64, u64, String)],
        now: u64,
        instant: Instant,
        open: bool,
        returning: bool,
    ) -> Option<String> {
        let pending: Vec<_> = items.iter().filter(|(_, due, _)| *due <= now).collect();
        let fresh: Vec<_> = pending
            .iter()
            .filter(|(id, due, _)| !self.seen.contains(&(*id, *due)))
            .collect();
        let pending_keys: HashSet<_> = pending.iter().map(|(id, due, _)| (*id, *due)).collect();
        let changed = pending_keys != self.seen;
        let summary = !self.initialized || returning || fresh.len() > 1;
        let text = if !pending.is_empty() && (summary || !fresh.is_empty()) {
            Some(if summary {
                if pending.len() == 1 {
                    "1 recordatorio pendiente".to_owned()
                } else {
                    format!("{} recordatorios pendientes", pending.len())
                }
            } else {
                fresh[0].2.chars().take(120).collect()
            })
        } else {
            None
        };
        self.initialized = true;
        self.seen = pending_keys;
        if open {
            self.preview = None;
        } else if let Some(text) = text {
            self.preview = Some((instant, text));
        } else if changed {
            self.preview = None;
        }
        if self.preview.as_ref().is_some_and(|(start, _)| {
            instant.saturating_duration_since(*start) >= Duration::from_secs(5)
        }) {
            self.preview = None;
        }
        self.preview.as_ref().map(|(_, text)| text.clone())
    }
}
