use crate::state::playback_bounds;
use std::time::Instant;

/// Apple Music can append the album to the artist supplied to Windows.
pub fn metadata_artist<'a>(title: &str, artist: &'a str, album: &str, source: &str) -> &'a str {
    let source = source.to_ascii_lowercase();
    if source.contains("apple") && source.contains("music") {
        for separator in [" — ", " – "] {
            if let Some((name, suffix)) = artist.rsplit_once(separator)
                && ((!album.trim().is_empty() && suffix.trim().eq_ignore_ascii_case(album.trim()))
                    || (album.trim().is_empty()
                        && !title.trim().is_empty()
                        && [" - Single", " - EP"].iter().any(|kind| {
                            suffix
                                .trim()
                                .eq_ignore_ascii_case(&format!("{}{kind}", title.trim()))
                        })))
                && !name.trim().is_empty()
            {
                return name.trim();
            }
        }
    }
    artist.trim()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimelineSample {
    pub start: i64,
    pub end: i64,
    pub position: i64,
    pub updated_utc: i64,
    pub observed_utc: i64,
    pub playing: bool,
    pub rate: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlaybackClock {
    pub sample: TimelineSample,
    position: u64,
    duration: u64,
    rate: f64,
    observed: Instant,
}

impl PlaybackClock {
    pub fn sync(previous: Option<&Self>, sample: TimelineSample, now: Instant) -> Option<Self> {
        let (raw, duration) = playback_bounds(sample.start, sample.end, sample.position)?;
        let age = (sample.updated_utc > 0)
            .then(|| sample.observed_utc.checked_sub(sample.updated_utc))
            .flatten()
            .filter(|age| *age >= 0);
        let rate = if sample.playing && age.is_some() {
            sample
                .rate
                .filter(|r| r.is_finite() && *r > 0.0)
                .unwrap_or(0.0)
        } else {
            0.0
        };
        let unchanged = previous.filter(|p| {
            p.sample.start == sample.start
                && p.sample.end == sample.end
                && p.sample.position == sample.position
                && p.sample.updated_utc == sample.updated_utc
        });
        let position = if let Some(previous) = unchanged {
            previous.position(now).0
        } else {
            raw.saturating_add((age.unwrap_or(0) as f64 * rate) as u64)
                .min(duration)
        };
        Some(Self {
            sample,
            position,
            duration,
            rate,
            observed: now,
        })
    }

    pub fn position(&self, now: Instant) -> (u64, u64) {
        let elapsed = now.saturating_duration_since(self.observed).as_secs_f64();
        (
            self.position
                .saturating_add((elapsed * 10_000_000.0 * self.rate) as u64)
                .min(self.duration),
            self.duration,
        )
    }

    pub fn advancing(&self, now: Instant) -> bool {
        self.rate > 0.0 && self.position(now).0 < self.duration
    }
}

pub fn select_source(
    preferred: Option<u64>,
    current: Option<u64>,
    available: &[u64],
) -> Option<u64> {
    match preferred {
        Some(id) => available.contains(&id).then_some(id),
        None => current
            .filter(|id| available.contains(id))
            .or_else(|| available.first().copied()),
    }
}

pub fn format_media_time(ticks: u64) -> String {
    let seconds = ticks / 10_000_000;
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}
