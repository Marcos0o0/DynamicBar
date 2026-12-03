use std::sync::Arc;
pub const LIMIT: usize = 50;
pub const MAX_UNITS: usize = 32768;
pub const MAX_IMAGE_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_HISTORY_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Text,
    Links,
    Images,
    Pinned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Dib,
    DibV5,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub format: ImageFormat,
    pub original: Vec<u8>,
}
impl Image {
    pub fn byte_len(width: u32, height: u32) -> Option<usize> {
        let bytes = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        (width > 0 && height > 0 && bytes <= MAX_IMAGE_BYTES).then_some(bytes)
    }
    pub fn new(
        width: u32,
        height: u32,
        pixels: Vec<u8>,
        format: ImageFormat,
        original: Vec<u8>,
    ) -> Option<Self> {
        if Self::byte_len(width, height)? != pixels.len() || original.len() > MAX_IMAGE_BYTES {
            return None;
        }
        Some(Self {
            width,
            height,
            pixels,
            format,
            original,
        })
    }
    pub fn memory_bytes(&self) -> usize {
        self.pixels.len() + self.original.len()
    }
}

pub struct DibLayout {
    pub width: u32,
    pub height: u32,
    pub offset: usize,
}
/// Validate uncompressed Windows DIBs before WIC sees them or any pixel buffer is allocated.
pub fn dib_layout(bytes: &[u8]) -> Option<DibLayout> {
    let u32_at = |i| Some(u32::from_le_bytes(bytes.get(i..i + 4)?.try_into().ok()?));
    let u16_at = |i| Some(u16::from_le_bytes(bytes.get(i..i + 2)?.try_into().ok()?));
    let header = u32_at(0)? as usize;
    if ![40, 52, 56, 108, 124].contains(&header)
        || bytes.len() < header
        || bytes.len() > MAX_IMAGE_BYTES
    {
        return None;
    }
    let width = u32_at(4)? as i32;
    let height = (u32_at(8)? as i32).checked_abs()?;
    if width <= 0 || height <= 0 || u16_at(12)? != 1 {
        return None;
    }
    Image::byte_len(width as u32, height as u32)?;
    let bits = u16_at(14)? as usize;
    let compression = u32_at(16)?;
    if ![1, 4, 8, 16, 24, 32].contains(&bits)
        || ![0, 3, 6].contains(&compression)
        || compression != 0 && ![16, 32].contains(&bits)
    {
        return None;
    }
    let colors = u32_at(32)? as usize;
    if colors > 256 || bits <= 8 && colors > (1 << bits) {
        return None;
    }
    let palette = if bits <= 8 && colors == 0 {
        1 << bits
    } else {
        colors
    };
    let masks = if header == 40 {
        match compression {
            3 => 12,
            6 => 16,
            _ => 0,
        }
    } else {
        0
    };
    let offset = header.checked_add(masks)?.checked_add(palette * 4)?;
    let stride = (width as usize).checked_mul(bits)?.checked_add(31)? / 32 * 4;
    let end = offset.checked_add(stride.checked_mul(height as usize)?)?;
    if end > bytes.len() {
        return None;
    }
    Some(DibLayout {
        width: width as u32,
        height: height as u32,
        offset,
    })
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub id: u64,
    pub revision: u64,
    pub text: String,
    pub image: Option<Arc<Image>>,
    pub pinned: bool,
}
impl Entry {
    fn memory_bytes(&self) -> usize {
        self.text.len() + self.image.as_ref().map_or(0, |i| i.memory_bytes())
    }
}
#[derive(Default)]
pub struct History {
    pub enabled: bool,
    pub entries: Vec<Entry>,
    next_id: u64,
    capture_revision: u64,
    removed: Option<(usize, Entry)>,
}
impl History {
    pub fn capture(&mut self, text: &str) -> bool {
        if text.trim().is_empty() || text.encode_utf16().count() > MAX_UNITS {
            return false;
        }
        self.insert(text.into(), None)
    }
    pub fn capture_image(&mut self, image: Arc<Image>) -> bool {
        if Image::byte_len(image.width, image.height) != Some(image.pixels.len())
            || image.original.len() > MAX_IMAGE_BYTES
        {
            return false;
        }
        self.insert(
            format!("Imagen · {}×{} px", image.width, image.height),
            Some(image),
        )
    }
    pub fn memory_bytes(&self) -> usize {
        self.entries.iter().map(Entry::memory_bytes).sum::<usize>()
            + self
                .removed
                .as_ref()
                .map_or(0, |(_, entry)| entry.memory_bytes())
    }
    fn insert(&mut self, text: String, image: Option<Arc<Image>>) -> bool {
        if !self.enabled {
            return false;
        }
        let Some(revision) = self.capture_revision.checked_add(1) else {
            return false;
        };
        if let Some(index) = self.entries.iter().position(|e| match (&e.image, &image) {
            (None, None) => e.text == text,
            (Some(a), Some(b)) => a == b,
            _ => false,
        }) {
            let mut entry = self.entries.remove(index);
            entry.revision = revision;
            self.entries.insert(0, entry);
            self.capture_revision = revision;
            self.removed = None;
            return true;
        }
        let entry = Entry {
            id: self.next_id + 1,
            revision,
            text,
            image,
            pinned: false,
        };
        // An accepted capture replaces undo; plan against live entries without evicting for it.
        let mut bytes =
            self.entries.iter().map(Entry::memory_bytes).sum::<usize>() + entry.memory_bytes();
        let mut count = self.entries.len() + 1;
        let mut evict = vec![];
        for (index, old) in self.entries.iter().enumerate().rev() {
            if bytes <= MAX_HISTORY_BYTES && count <= LIMIT {
                break;
            }
            if !old.pinned {
                bytes -= old.memory_bytes();
                count -= 1;
                evict.push(index);
            }
        }
        // Plan first: failure must preserve every existing entry, including unpinned text.
        if bytes > MAX_HISTORY_BYTES || count > LIMIT {
            return false;
        }
        for index in evict {
            self.entries.remove(index);
        }
        self.next_id += 1;
        self.capture_revision = revision;
        self.removed = None;
        self.entries.insert(0, entry);
        true
    }
    pub fn matching(&self, query: &str) -> Vec<&Entry> {
        self.filtered(query, Filter::All)
    }
    pub fn filtered(&self, query: &str, filter: Filter) -> Vec<&Entry> {
        let query = crate::search::Query::new(query);
        let mut found: Vec<_> = self
            .entries
            .iter()
            .filter(|e| {
                let included = match filter {
                    Filter::All => true,
                    Filter::Pinned => e.pinned,
                    Filter::Images => e.image.is_some(),
                    Filter::Text | Filter::Links => {
                        let link = crate::shelf::is_web_link(&e.text);
                        e.image.is_none() && link == (filter == Filter::Links)
                    }
                };
                if !included {
                    return false;
                }
                query.matches(&e.text)
            })
            .collect();
        found.sort_by_key(|e| !e.pinned);
        found
    }
    pub fn pin(&mut self, id: u64) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
            entry.pinned = !entry.pinned;
        }
    }
    pub fn remove(&mut self, id: u64) {
        if let Some(index) = self.entries.iter().position(|e| e.id == id) {
            self.removed = Some((index, self.entries.remove(index)));
        }
    }
    pub fn can_undo_remove(&self) -> bool {
        self.removed.is_some()
    }
    pub fn undo_remove(&mut self) -> Option<u64> {
        if self.entries.len() >= LIMIT {
            return None;
        }
        let (index, entry) = self.removed.take()?;
        let id = entry.id;
        self.entries.insert(index.min(self.entries.len()), entry);
        Some(id)
    }
    pub fn clear_unpinned(&mut self, snapshot: &[(u64, u64)]) -> usize {
        let before = self.entries.len();
        self.entries
            .retain(|entry| entry.pinned || !snapshot.contains(&(entry.id, entry.revision)));
        let count = before - self.entries.len();
        if count > 0 {
            self.removed = None;
        }
        count
    }
    pub fn clear_recent(&mut self) {
        self.removed = None;
        self.entries.retain(|e| e.pinned);
    }
    pub fn clear_all(&mut self) {
        self.removed = None;
        self.entries.clear();
    }
}
