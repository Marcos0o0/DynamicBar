//! Device-bound targets: a row never silently starts controlling a replacement session.
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    pub app: String,
    pub name: String,
    pub path: Option<PathBuf>,
    pub source_id: Option<String>,
    pub volume: u8,
    pub muted: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub path: Option<PathBuf>,
    pub ids: Vec<String>,
    pub volume: u8,
    pub muted: bool,
    pub mixed: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub generation: u64,
    /// Empty means master volume on this device generation.
    pub ids: Vec<String>,
}
pub fn valid_target(target: &Target, generation: u64, live: &[String]) -> bool {
    target.generation == generation && target.ids.iter().all(|id| live.contains(id))
}
pub fn groups(sessions: &[Session]) -> Vec<Group> {
    let mut apps: BTreeMap<&str, Vec<&Session>> = BTreeMap::new();
    for session in sessions {
        apps.entry(&session.app).or_default().push(session);
    }
    let mut rows: Vec<_> = apps
        .values()
        .map(|sessions| {
            let first = sessions[0];
            let mut ids: Vec<_> = sessions.iter().map(|s| s.id.clone()).collect();
            ids.sort();
            ids.dedup();
            Group {
                name: first.name.clone(),
                path: first.path.clone(),
                ids,
                volume: sessions
                    .iter()
                    .map(|s| s.volume.min(100))
                    .max()
                    .unwrap_or(0),
                muted: sessions.iter().all(|s| s.muted),
                mixed: sessions
                    .iter()
                    .any(|s| s.volume != first.volume || s.muted != first.muted),
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then(a.ids.cmp(&b.ids))
    });
    rows
}

/// A music slider must never fall back to master volume or an ambiguous application.
pub fn music_group(source: &str, sessions: &[Session]) -> Option<Group> {
    let source = source.trim();
    if source.is_empty() {
        return None;
    }
    let desktop = !source.contains(['!', '\\', '/']);
    let lower = source.to_ascii_lowercase();
    let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
    let candidates: Vec<_> = sessions
        .iter()
        .filter(|session| {
            session
                .source_id
                .as_deref()
                .is_some_and(|id| id.eq_ignore_ascii_case(source))
                || desktop
                    && session
                        .path
                        .as_ref()
                        .and_then(|p| p.file_stem())
                        .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(stem))
        })
        .collect();
    let app = &candidates.first()?.app;
    if candidates.iter().any(|s| &s.app != app) {
        return None;
    }
    let selected: Vec<_> = sessions.iter().filter(|s| &s.app == app).cloned().collect();
    if selected.iter().any(|s| s.id.is_empty()) {
        return None;
    }
    groups(&selected)
        .into_iter()
        .next()
        .filter(|g| !g.ids.is_empty())
}
