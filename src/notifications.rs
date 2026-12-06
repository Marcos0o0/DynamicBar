use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub id: u32,
    pub created: i64,
    pub app_id: String,
    pub app: String,
    pub title: String,
    pub body: String,
}
impl Notice {
    pub fn saved_text(&self) -> String {
        format!("{}\n{}\n\n{}", self.app, self.title, self.body)
    }
    fn key(&self) -> (u32, String, i64) {
        (self.id, self.app_id.clone(), self.created)
    }
    fn bounded(mut self) -> Self {
        self.app = self
            .app
            .chars()
            .filter(|c| !c.is_control())
            .take(100)
            .collect();
        self.app_id = self.app_id.chars().take(256).collect();
        self.title = self
            .title
            .chars()
            .filter(|c| *c != '\0')
            .take(160)
            .collect();
        self.body = self.body.chars().filter(|c| *c != '\0').take(500).collect();
        self
    }
}
#[derive(Clone, Debug)]
pub struct Entry {
    pub notice: Notice,
    pub unread: bool,
}
pub struct History {
    pub entries: Vec<Entry>,
    pub private: bool,
    seen: HashSet<(u32, String, i64)>,
    initialized: bool,
    baseline: i64,
    muted: HashSet<String>,
    last: HashMap<String, Instant>,
    preview: Option<(Instant, Notice)>,
}
impl Default for History {
    fn default() -> Self {
        Self {
            entries: vec![],
            private: true,
            seen: HashSet::new(),
            initialized: false,
            baseline: i64::MIN,
            muted: HashSet::new(),
            last: HashMap::new(),
            preview: None,
        }
    }
}
impl History {
    pub fn matching(&self, query: &str, unread_only: bool) -> Vec<&Entry> {
        let query = crate::search::Query::new(query);
        self.entries
            .iter()
            .filter(|entry| {
                if unread_only && !entry.unread {
                    return false;
                }
                if query.is_empty() {
                    true
                } else if self.private {
                    query.matches(&entry.notice.app)
                } else {
                    query.matches(&entry.notice.saved_text())
                }
            })
            .collect()
    }
    pub fn mark(&mut self, id: u32, app: &str, created: i64, unread: bool) -> bool {
        let Some(entry) = self.entries.iter_mut().find(|entry| {
            entry.notice.id == id && entry.notice.app_id == app && entry.notice.created == created
        }) else {
            return false;
        };
        entry.unread = unread;
        self.preview = None;
        true
    }
    pub fn ingest(&mut self, mut items: Vec<Notice>, now: Instant, suppressed: bool) -> bool {
        items.sort_by_key(|n| std::cmp::Reverse(n.created));
        items.truncate(512);
        items = items.into_iter().map(Notice::bounded).collect();
        let current: HashSet<_> = items.iter().map(Notice::key).collect();
        if !self.initialized {
            self.baseline = items.iter().map(|n| n.created).max().unwrap_or(i64::MIN);
            self.seen = current;
            self.initialized = true;
            return false;
        }
        items.truncate(128);
        if suppressed {
            self.preview = None;
        }
        self.last
            .retain(|_, at| now.saturating_duration_since(*at) < Duration::from_secs(30));
        let mut changed = false;
        for notice in items.into_iter().rev() {
            if notice.created <= self.baseline || self.seen.contains(&notice.key()) {
                continue;
            }
            let quiet = self.last.insert(notice.app_id.clone(), now).is_none();
            if self.muted.contains(&notice.app_id) {
                continue;
            }
            self.entries.insert(
                0,
                Entry {
                    notice: notice.clone(),
                    unread: true,
                },
            );
            self.entries.truncate(20);
            changed = true;
            if !suppressed {
                if let Some((at, old)) = &mut self.preview {
                    if now.saturating_duration_since(*at) < Duration::from_secs(5) {
                        *old = notice;
                    } else if quiet {
                        self.preview = Some((now, notice));
                    }
                } else if quiet {
                    self.preview = Some((now, notice));
                }
            }
        }
        self.seen = current;
        // Bound the per-app quiet map too, including adversarial batches of unique apps.
        if self.last.len() > 256 {
            self.last.clear();
        }
        changed
    }
    pub fn preview(&self, now: Instant) -> Option<(String, String)> {
        let (at, n) = self.preview.as_ref()?;
        (now.saturating_duration_since(*at) < Duration::from_secs(5)).then(|| {
            (
                n.app.clone(),
                if self.private {
                    "Nueva notificación".into()
                } else {
                    n.title.clone()
                },
            )
        })
    }
    pub fn preview_app_id(&self, now: Instant) -> Option<&str> {
        let (at, notice) = self.preview.as_ref()?;
        (now.saturating_duration_since(*at) < Duration::from_secs(5))
            .then_some(notice.app_id.as_str())
    }
    pub fn preview_delay(&self, now: Instant) -> Option<u32> {
        let (at, _) = self.preview.as_ref()?;
        let remaining = Duration::from_secs(5).saturating_sub(now.saturating_duration_since(*at));
        (!remaining.is_zero()).then(|| (remaining.as_millis() + 1).clamp(10, 5000) as u32)
    }
    pub fn unread(&self) -> usize {
        self.entries.iter().filter(|e| e.unread).count()
    }
    pub fn dismiss(&mut self, id: u32, app: &str, created: i64) {
        self.entries.retain(|e| {
            !(e.notice.id == id && e.notice.app_id == app && e.notice.created == created)
        });
        self.preview = None;
    }
    pub fn read_all(&mut self) {
        for e in &mut self.entries {
            e.unread = false;
        }
        self.preview = None;
    }
    pub fn clear(&mut self) {
        self.entries.clear();
        self.preview = None;
    }
    pub fn dismiss_preview(&mut self) {
        self.preview = None;
    }
    pub fn mute(&mut self, app: &str) {
        if self.muted.len() < 128 {
            self.muted.insert(app.into());
        }
        self.entries.retain(|e| e.notice.app_id != app);
        self.preview = None;
    }
    pub fn unmute_all(&mut self) {
        self.muted.clear();
    }
    pub fn reset_baseline(&mut self) {
        self.baseline = i64::MIN;
        self.initialized = false;
        self.seen.clear();
        self.preview = None;
        self.last.clear();
    }
}

pub fn bounded_body(parts: impl IntoIterator<Item = String>) -> String {
    let mut body = String::new();
    let mut used = 0;
    for part in parts {
        if used >= 500 {
            break;
        }
        if !body.is_empty() {
            body.push('\n');
            used += 1;
        }
        let part: String = part
            .chars()
            .filter(|c| *c != '\0')
            .take(500usize.saturating_sub(used))
            .collect();
        used += part.chars().count();
        body.push_str(&part);
    }
    body
}
