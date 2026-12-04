#[derive(Clone, Copy, Debug, Default)]
pub struct Timing(i32);
impl Timing {
    pub fn adjust(&mut self, milliseconds: i32) {
        self.0 = self.0.saturating_add(milliseconds).clamp(-5000, 5000);
    }
    pub fn milliseconds(self) -> i32 {
        self.0
    }
    pub fn position(self, position: u64) -> u64 {
        position.saturating_add_signed(i64::from(self.0) * 10_000)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Song {
    pub generation: u64,
    pub title: String,
    pub artist: String,
    pub duration: u32,
}

/// Session-only offsets survive playback generation changes for the same song metadata.
#[derive(Default)]
pub struct TimingHistory {
    entries: std::collections::VecDeque<((String, String, u32), Timing)>,
}
impl TimingHistory {
    fn key(song: &Song) -> (String, String, u32) {
        (
            song.title.trim().to_lowercase(),
            song.artist.trim().to_lowercase(),
            song.duration,
        )
    }
    pub fn get(&mut self, song: &Song) -> Timing {
        let key = Self::key(song);
        let Some(index) = self.entries.iter().position(|(stored, _)| *stored == key) else {
            return Timing::default();
        };
        let entry = self.entries.remove(index).unwrap();
        let timing = entry.1;
        self.entries.push_back(entry);
        timing
    }
    pub fn remember(&mut self, song: &Song, timing: Timing) {
        let key = Self::key(song);
        self.entries.retain(|(stored, _)| *stored != key);
        if timing.milliseconds() != 0 {
            self.entries.push_back((key, timing));
        }
        while self.entries.len() > 16 {
            self.entries.pop_front();
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lyrics {
    lines: Vec<(u64, String)>,
    offset_ticks: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Context<'a> {
    pub index: Option<usize>,
    pub previous: Option<&'a str>,
    pub current: Option<&'a str>,
    pub next: Option<&'a str>,
}

pub fn panel_text(
    line: Option<&str>,
    has_track: bool,
    pending: bool,
    retry_waiting: bool,
    available: bool,
) -> &str {
    if !has_track {
        "Reproduce música para ver la letra"
    } else if let Some(line) = line.filter(|line| !line.is_empty()) {
        line
    } else if pending {
        "Buscando la letra sincronizada…"
    } else if retry_waiting {
        "La consulta se reintentará en unos segundos"
    } else if available {
        "Sin línea en este momento"
    } else {
        "No hay letra sincronizada disponible"
    }
}

impl Lyrics {
    pub fn context_with_timing(&self, ticks: u64, timing: Timing) -> Context<'_> {
        let position = i128::from(ticks)
            + i128::from(self.offset_ticks)
            + i128::from(timing.milliseconds()) * 10_000;
        let end = self
            .lines
            .partition_point(|(time, _)| i128::from(*time) <= position);
        let index = end.checked_sub(1);
        fn text(line: &(u64, String)) -> Option<&str> {
            (!line.1.is_empty()).then_some(line.1.as_str())
        }
        Context {
            index,
            previous: index.and_then(|i| self.lines[..i].iter().rev().find_map(text)),
            current: index.and_then(|i| text(&self.lines[i])),
            next: self.lines[end..].iter().find_map(text),
        }
    }

    pub fn parse(lrc: &str) -> Option<Self> {
        if lrc.len() > 512 * 1024 {
            return None;
        }
        let mut lines = Vec::new();
        let mut text_bytes = 0usize;
        let mut offset_ticks = None;
        for raw in lrc.strip_prefix('\u{feff}').unwrap_or(lrc).lines() {
            let mut rest = raw.trim();
            if let Some(offset) = rest.strip_prefix("[offset:") {
                let ticks = offset
                    .strip_suffix(']')?
                    .parse::<i64>()
                    .ok()?
                    .checked_mul(10_000)?;
                if offset_ticks.is_some_and(|previous| previous != ticks) {
                    return None;
                }
                offset_ticks = Some(ticks);
                continue;
            }
            let mut times = Vec::new();
            while rest.starts_with('[') {
                let end = rest.find(']')?;
                let stamp = &rest[1..end];
                if !stamp.as_bytes().first().is_some_and(u8::is_ascii_digit) {
                    break;
                }
                times.push(timestamp(stamp)?);
                if times.len() > 32 {
                    return None;
                }
                rest = &rest[end + 1..];
            }
            if times.is_empty() {
                continue;
            }
            let text = rest.trim();
            // Word-level timing needs a separate parser; never display its markup.
            if text.len() > 2048 || text.contains(['<', '\0']) {
                return None;
            }
            for time in times {
                text_bytes += text.len();
                if text_bytes > 512 * 1024 {
                    return None;
                }
                lines.push((time, text.to_owned()));
            }
            if lines.len() > 8192 {
                return None;
            }
        }
        if !lines.iter().any(|(_, text)| !text.is_empty()) {
            return None;
        }
        lines.sort_by_key(|(time, _)| *time);
        // The last entry at a timestamp is already the current-line contract.
        let mut distinct: Vec<(u64, String)> = Vec::with_capacity(lines.len());
        for line in lines {
            if let Some(last) = distinct.last_mut().filter(|last| last.0 == line.0) {
                *last = line;
            } else {
                distinct.push(line);
            }
        }
        Some(Self {
            lines: distinct,
            offset_ticks: offset_ticks.unwrap_or(0),
        })
    }
    pub fn current(&self, ticks: u64) -> Option<&str> {
        self.current_with_timing(ticks, Timing::default())
    }
    pub fn current_with_timing(&self, ticks: u64, timing: Timing) -> Option<&str> {
        self.context_with_timing(ticks, timing).current
    }
}
fn timestamp(value: &str) -> Option<u64> {
    let (minutes, seconds) = value.split_once(':')?;
    if minutes.is_empty() || minutes.len() > 3 || !minutes.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let minutes = minutes.parse::<u64>().ok()?;
    let (seconds, fraction) = seconds.split_once('.').unwrap_or((seconds, ""));
    if seconds.len() != 2
        || !seconds.bytes().all(|b| b.is_ascii_digit())
        || fraction.len() > 3
        || !fraction.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let seconds = seconds.parse::<u64>().ok()?;
    if seconds >= 60 {
        return None;
    }
    let millis = if fraction.is_empty() {
        0
    } else {
        fraction.parse::<u64>().ok()? * 10u64.pow(3 - fraction.len() as u32)
    };
    Some((minutes * 60 + seconds) * 10_000_000 + millis * 10_000)
}
pub fn same_metadata(song: &Song, title: &str, artist: &str, duration: f64) -> bool {
    song.title.trim().to_lowercase() == title.trim().to_lowercase()
        && song.artist.trim().to_lowercase() == artist.trim().to_lowercase()
        && duration.is_finite()
        && (song.duration as f64 - duration).abs() <= 2.0
}
pub fn query(song: &Song) -> String {
    fn encode(text: &str) -> String {
        text.as_bytes()
            .iter()
            .map(|b| {
                if b.is_ascii_alphanumeric() || b"-._~".contains(b) {
                    (*b as char).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect()
    }
    format!(
        "/api/get?track_name={}&artist_name={}&duration={}",
        encode(&song.title),
        encode(&song.artist),
        song.duration
    )
}

/// One deferred retry per lookup cycle; reset for a new song or an explicit retry.
#[derive(Default)]
pub struct LookupRetry {
    used: bool,
    deadline: Option<std::time::Instant>,
}

impl LookupRetry {
    pub fn failed(&mut self, now: std::time::Instant, retryable: bool) -> bool {
        self.deadline = None;
        if !retryable || self.used {
            return false;
        }
        self.used = true;
        self.deadline = Some(now + std::time::Duration::from_secs(15));
        true
    }
    pub fn waiting(&self) -> bool {
        self.deadline.is_some()
    }
    pub fn take_due(&mut self, now: std::time::Instant) -> bool {
        if self.deadline.is_some_and(|deadline| now >= deadline) {
            self.deadline = None;
            true
        } else {
            false
        }
    }
}
