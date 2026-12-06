//! Device-bound targets: a row never silently starts controlling a replacement session.
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    pub app: String,
    pub name: String,
    pub path: Option<PathBuf>,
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
