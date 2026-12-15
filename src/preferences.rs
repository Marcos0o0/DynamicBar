use crate::state::Bounds;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
};
const MAGIC: &[u8; 8] = b"DBPREFS1";
const APPEARANCE_MAGIC: &[u8; 8] = b"DBPREFS2";
const CAPTURE_MAGIC: &[u8; 8] = b"DBPREFS3";
const CURRENT_MAGIC: &[u8; 8] = b"DBPREFS4";

fn backup_legacy(directory: &Path, nonce: u128) -> io::Result<()> {
    let source = match File::open(directory.join("preferences.db")) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let mut bytes = Vec::new();
    source.take(13).read_to_end(&mut bytes)?;
    let version = if bytes.len() == 9 && bytes.get(..8) == Some(MAGIC) {
        1
    } else if bytes.len() == 10 && bytes.get(..8) == Some(APPEARANCE_MAGIC) {
        2
    } else if bytes.len() == 11 && bytes.get(..8) == Some(CAPTURE_MAGIC) {
        3
    } else {
        return Ok(());
    };
    let backups = directory.join("preferences-backups");
    fs::create_dir_all(&backups)?;
    let path = backups.join(format!(
        "preferences-v{version}-{}-{nonce}.db",
        std::process::id()
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    let result = file.write_all(&bytes).and_then(|_| file.sync_all());
    drop(file);
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Accent {
    #[default]
    Automatic = 0,
    Ocean = 1,
    Sand = 2,
    Neutral = 3,
}
impl Accent {
    pub fn resolve(self, automatic: u32) -> u32 {
        match self {
            Self::Automatic => automatic,
            Self::Ocean => 0x7fb7df,
            Self::Sand => 0xddb38c,
            Self::Neutral => 0x9da9bf,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Automatic => "Carátula",
            Self::Ocean => "Océano",
            Self::Sand => "Arena",
            Self::Neutral => "Neutro",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CompactSize {
    #[default]
    Medium,
    Small,
    Large,
    Custom(u8),
}
impl CompactSize {
    pub fn from_step(step: u8) -> Self {
        match step.min(8) {
            0 => Self::Small,
            2 => Self::Medium,
            4 => Self::Large,
            value => Self::Custom(value),
        }
    }
    pub fn step(self) -> u8 {
        match self {
            Self::Small => 0,
            Self::Medium => 2,
            Self::Large => 4,
            Self::Custom(value) => value.min(8),
        }
    }
    pub fn width(self, content: bool) -> i32 {
        let widths = if content {
            [232, 256, 280, 312, 344, 388, 432, 476, 520]
        } else {
            [156, 166, 176, 186, 196, 220, 244, 268, 292]
        };
        widths[self.step() as usize]
    }
    pub fn expanded(self) -> (i32, i32) {
        let extra = i32::from(self.step().saturating_sub(4));
        (584 + extra * 44, 352)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preferences {
    pub auto_hide: bool,
    pub volume_wheel: bool,
    pub glow_motion: bool,
    pub hide_fullscreen: bool,
    pub concentration: bool,
    pub compact_size: CompactSize,
    pub hover_preview: bool,
    pub accent: Accent,
    pub glow_visible: bool,
    pub reduce_motion: bool,
    pub lyrics_enabled: bool,
    pub clipboard_enabled: bool,
    pub notifications_enabled: bool,
    pub notifications_private: bool,
    pub corner_rounding: u8,
    pub color_spread: u8,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            auto_hide: false,
            volume_wheel: true,
            glow_motion: true,
            hide_fullscreen: false,
            concentration: false,
            compact_size: CompactSize::Medium,
            hover_preview: true,
            accent: Accent::Automatic,
            glow_visible: true,
            reduce_motion: false,
            lyrics_enabled: true,
            clipboard_enabled: true,
            notifications_enabled: true,
            notifications_private: false,
            corner_rounding: 0,
            color_spread: 0,
        }
    }
}
impl Preferences {
    pub fn effective_reduce_motion(self, system: bool) -> bool {
        self.reduce_motion || system
    }
    pub fn animate_glow(self, transitioning: bool, playing: bool, system_reduced: bool) -> bool {
        self.glow_visible
            && self.glow_motion
            && !self.concentration
            && !transitioning
            && playing
            && !self.effective_reduce_motion(system_reduced)
    }
    pub fn allow_preview(self, pinned: bool, volume_hud: bool) -> bool {
        self.hover_preview && !self.concentration && !pinned && !volume_hud
    }
    pub fn allow_notice(self, panel_open: bool) -> bool {
        !self.concentration && !panel_open
    }
    pub fn load(directory: &Path) -> io::Result<Self> {
        let file = match File::open(directory.join("preferences.db")) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error),
        };
        let mut bytes = Vec::new();
        file.take(13).read_to_end(&mut bytes)?;
        let legacy = bytes.len() == 9 && bytes.get(..8) == Some(MAGIC);
        let appearance = bytes.len() == 10 && bytes.get(..8) == Some(APPEARANCE_MAGIC);
        let stepped = bytes.len() == 12 && bytes.get(..8) == Some(CURRENT_MAGIC);
        let current = stepped || bytes.len() == 11 && bytes.get(..8) == Some(CAPTURE_MAGIC);
        if (!legacy && !appearance && !current)
            || bytes[8] & !127 != 0
            || (bytes[8] >> 4) & 3 == 3
            || appearance && bytes[9] & !15 != 0
            || current && bytes[9] & !127 != 0
            || current && bytes[10] > 63
            || stepped && bytes[11] > 8
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Ajustes no reconocidos.",
            ));
        }
        Ok(Self {
            auto_hide: current && bytes[9] & 64 != 0,
            volume_wheel: bytes[8] & 1 != 0,
            glow_motion: bytes[8] & 2 != 0,
            hide_fullscreen: bytes[8] & 4 != 0,
            concentration: bytes[8] & 8 != 0,
            compact_size: if stepped {
                CompactSize::from_step(bytes[11])
            } else {
                match (bytes[8] >> 4) & 3 {
                    1 => CompactSize::Small,
                    2 => CompactSize::Large,
                    _ => CompactSize::Medium,
                }
            },
            hover_preview: bytes[8] & 64 == 0,
            accent: if legacy {
                Accent::Automatic
            } else {
                match bytes[9] & 3 {
                    1 => Accent::Ocean,
                    2 => Accent::Sand,
                    3 => Accent::Neutral,
                    _ => Accent::Automatic,
                }
            },
            corner_rounding: if current { (bytes[9] >> 4) & 3 } else { 0 },
            glow_visible: legacy || bytes[9] & 4 == 0,
            reduce_motion: !legacy && bytes[9] & 8 != 0,
            lyrics_enabled: !current || bytes[10] & 1 != 0,
            clipboard_enabled: !current || bytes[10] & 2 == 0,
            notifications_enabled: !current || bytes[10] & 4 == 0,
            notifications_private: current && bytes[10] & 8 != 0,
            color_spread: if current { bytes[10] >> 4 } else { 0 },
        })
    }
    pub fn save(self, directory: &Path) -> io::Result<()> {
        fs::create_dir_all(directory)?;
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        backup_legacy(directory, nonce)?;
        let temporary = directory.join(format!("preferences-{}-{nonce}.next", std::process::id()));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        let result = (|| {
            file.write_all(CURRENT_MAGIC)?;
            file.write_all(&[u8::from(self.volume_wheel)
                | (u8::from(self.glow_motion) << 1)
                | (u8::from(self.hide_fullscreen) << 2)
                | (u8::from(self.concentration) << 3)
                | ((match self.compact_size {
                    CompactSize::Small => 1,
                    CompactSize::Large => 2,
                    _ => 0,
                }) << 4)
                | (u8::from(!self.hover_preview) << 6)])?;
            file.write_all(&[(self.accent as u8)
                | (u8::from(!self.glow_visible) << 2)
                | (u8::from(self.reduce_motion) << 3)
                | (self.corner_rounding.min(3) << 4)
                | (u8::from(self.auto_hide) << 6)])?;
            file.write_all(&[u8::from(self.lyrics_enabled)
                | (u8::from(!self.clipboard_enabled) << 1)
                | (u8::from(!self.notifications_enabled) << 2)
                | (u8::from(self.notifications_private) << 3)
                | (self.color_spread.min(3) << 4)])?;
            file.write_all(&[self.compact_size.step()])?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temporary, directory.join("preferences.db"))
        })();
        if result.is_err() {
            let _ = fs::remove_file(temporary);
        }
        result
    }
}

pub fn fullscreen_covers(window: Bounds, monitor: Bounds) -> bool {
    window.width > 0
        && window.height > 0
        && monitor.width > 0
        && monitor.height > 0
        && i64::from(window.x) <= i64::from(monitor.x) + 2
        && i64::from(window.y) <= i64::from(monitor.y) + 2
        && i64::from(window.x) + i64::from(window.width)
            >= i64::from(monitor.x) + i64::from(monitor.width) - 2
        && i64::from(window.y) + i64::from(window.height)
            >= i64::from(monitor.y) + i64::from(monitor.height) - 2
}
