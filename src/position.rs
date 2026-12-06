use crate::state::Bounds;
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
};
const MAGIC: &[u8; 8] = b"DBPOS001";
fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Posiciones guardadas no válidas",
    )
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Positions {
    entries: BTreeMap<String, u16>,
    last: Option<String>,
}
impl Positions {
    pub fn values(&self) -> impl Iterator<Item = u16> + '_ {
        self.entries.values().copied()
    }
    pub fn last(&self) -> Option<&str> {
        self.last.as_deref()
    }
    pub fn get(&self, key: &str) -> u16 {
        self.get_or(key, 500)
    }
    pub fn get_or(&self, key: &str, default: u16) -> u16 {
        self.entries.get(key).copied().unwrap_or(default)
    }
    pub fn set(&mut self, key: &str, value: u16) -> io::Result<()> {
        if key.is_empty()
            || key.len() > 128
            || key.chars().any(char::is_control)
            || value > 1000
            || !self.entries.contains_key(key) && self.entries.len() >= 32
        {
            return Err(invalid());
        }
        self.entries.insert(key.into(), value);
        self.last = Some(key.into());
        Ok(())
    }
    pub fn load(root: &Path) -> io::Result<Self> {
        let file = match File::open(root.join("positions.db")) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error),
        };
        let mut bytes = Vec::new();
        file.take(4365).read_to_end(&mut bytes)?;
        if bytes.len() < 10 || &bytes[..8] != MAGIC {
            return Err(invalid());
        }
        let count = u16::from_le_bytes(bytes[8..10].try_into().unwrap()) as usize;
        if count > 32 {
            return Err(invalid());
        }
        let mut positions = Self::default();
        let mut rest = &bytes[10..];
        for _ in 0..count {
            if rest.len() < 4 {
                return Err(invalid());
            }
            let length = u16::from_le_bytes(rest[..2].try_into().unwrap()) as usize;
            let value = u16::from_le_bytes(rest[2..4].try_into().unwrap());
            if length > 128 || rest.len() < length + 4 {
                return Err(invalid());
            }
            let key = std::str::from_utf8(&rest[4..length + 4]).map_err(|_| invalid())?;
            if positions.entries.contains_key(key) {
                return Err(invalid());
            }
            positions.set(key, value)?;
            rest = &rest[length + 4..];
        }
        if rest.len() < 2 {
            return Err(invalid());
        }
        let length = u16::from_le_bytes(rest[..2].try_into().unwrap()) as usize;
        if rest.len() != length + 2 {
            return Err(invalid());
        }
        positions.last = if length == 0 {
            None
        } else {
            let key = std::str::from_utf8(&rest[2..]).map_err(|_| invalid())?;
            if !positions.entries.contains_key(key) {
                return Err(invalid());
            }
            Some(key.into())
        };
        Ok(positions)
    }
    pub fn save(&self, root: &Path) -> io::Result<()> {
        fs::create_dir_all(root)?;
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let temp = root.join(format!("positions-{}-{nonce}.next", std::process::id()));
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp)?;
        let result = (|| {
            file.write_all(MAGIC)?;
            file.write_all(&(self.entries.len() as u16).to_le_bytes())?;
            for (key, value) in &self.entries {
                file.write_all(&(key.len() as u16).to_le_bytes())?;
                file.write_all(&value.to_le_bytes())?;
                file.write_all(key.as_bytes())?;
            }
            let last = self.last.as_deref().unwrap_or("");
            file.write_all(&(last.len() as u16).to_le_bytes())?;
            file.write_all(last.as_bytes())?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temp, root.join("positions.db"))
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
}
pub fn inset_work_area(work: Bounds, panel_width: i32, margin: i32) -> Bounds {
    let margin = margin.max(0).min((work.width - panel_width).max(0) / 2);
    Bounds {
        x: work.x + margin,
        width: work.width - margin * 2,
        ..work
    }
}

/// Keep the three compatible position files together if a later write fails.
pub fn save_layout(
    root: &Path,
    next: [&Positions; 3],
    previous: [&Positions; 3],
) -> io::Result<()> {
    let paths = [
        root.to_path_buf(),
        root.join("vertical-position"),
        root.join("dock-position"),
    ];
    for (index, path) in paths.iter().enumerate() {
        if let Err(error) = next[index].save(path) {
            for restore in (0..index).rev() {
                previous[restore].save(&paths[restore])?;
            }
            return Err(error);
        }
    }
    Ok(())
}
pub fn place(work: Bounds, width: i32, height: i32, inset: i32, fraction: u16) -> Bounds {
    let mut bounds = crate::state::placement(work, width, height, inset);
    bounds.x = (i64::from(work.x)
        + i64::from((work.width - bounds.width).max(0)) * i64::from(fraction.min(1000)) / 1000)
        .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    bounds
}
pub fn fraction(work: Bounds, width: i32, left: i32) -> u16 {
    let room = (i64::from(work.width) - i64::from(width)).max(0);
    if room == 0 {
        return 500;
    }
    (((i64::from(left) - i64::from(work.x)).clamp(0, room) * 1000 + room / 2) / room) as u16
}

pub fn vertical_inset(work: Bounds, height: i32, fraction: u16) -> i32 {
    ((i64::from(work.height) - i64::from(height)).max(0) * i64::from(fraction.min(1000)) / 1000)
        as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vertical_placement_reaches_top_and_bottom_and_clamps_small_work_areas() {
        let work = Bounds {
            x: -1920,
            y: -900,
            width: 1920,
            height: 900,
        };
        assert_eq!(vertical_inset(work, 352, 0), 0);
        assert_eq!(vertical_inset(work, 352, 1000), 548);
        assert_eq!(vertical_inset(work, 352, 500), 274);
        assert_eq!(vertical_inset(work, 352, u16::MAX), 548);
        assert_eq!(vertical_inset(work, 1200, 1000), 0);
        let positions = Positions::default();
        assert_eq!(positions.get("new"), 500);
        assert_eq!(positions.get_or("new", 0), 0);
    }
    #[test]
    fn lateral_margin_preserves_space_for_halo_without_squeezing_the_panel() {
        let work = Bounds {
            x: -1920,
            y: 24,
            width: 1920,
            height: 1000,
        };
        let safe = inset_work_area(work, 584, 32);
        assert_eq!(safe.x, -1888);
        assert_eq!(safe.width, 1856);
        for width in [232, 280, 344, 584] {
            let left = place(safe, width, 352, 72, 0);
            let right = place(safe, width, 352, 72, 1000);
            assert!(left.x - 24 >= work.x);
            assert!(right.x + right.width + 24 <= work.x + work.width);
        }
        for width in [160, 584, 600, 647] {
            let work = Bounds { width, ..work };
            let safe = inset_work_area(work, 584, 32);
            let panel = place(safe, 584, 352, 72, 1000);
            assert_eq!(panel.width, width.min(584));
            assert!(panel.x >= work.x && panel.x + panel.width <= work.x + width);
        }
        assert_eq!(inset_work_area(work, 584, -1), work);
    }
    #[test]
    fn expansion_stays_anchored_inside_negative_monitor() {
        let work = Bounds {
            x: -1920,
            y: 24,
            width: 1920,
            height: 1000,
        };
        for width in [126, 280, 584, 4000] {
            let left = place(work, width, 352, 72, 0);
            let right = place(work, width, 352, 72, 1000);
            assert_eq!(left.x, work.x);
            assert_eq!(right.x + right.width, 0);
            assert!(left.width <= work.width && right.y + right.height <= 1024);
        }
        let middle = place(work, 584, 352, 72, 500);
        assert_eq!(middle, crate::state::placement(work, 584, 352, 72));
        assert_eq!(fraction(work, 280, -1920), 0);
        assert_eq!(fraction(work, 280, -280), 1000);
        assert_eq!(fraction(work, 280, -1100), 500);
        assert_eq!(fraction(work, 280, i32::MIN), 0);
        assert_eq!(fraction(work, 280, i32::MAX), 1000);
    }
    #[test]
    fn resized_panels_stay_inside_small_and_scaled_work_areas() {
        for scale in [1, 2, 3] {
            for work_width in [160, 800, 1920] {
                let work = Bounds {
                    x: -2340,
                    y: -900,
                    width: work_width,
                    height: 600,
                };
                for width in [126 * scale, 280 * scale, 584 * scale] {
                    for anchor in [0, 175, 500, 825, 1000] {
                        let bounds = place(work, width, 352 * scale, 72 * scale, anchor);
                        assert!(
                            bounds.x >= work.x && bounds.x + bounds.width <= work.x + work.width
                        );
                        assert!(
                            bounds.y >= work.y && bounds.y + bounds.height <= work.y + work.height
                        );
                        if width < work.width {
                            let tolerance = (1000 / (work.width - width) + 1) as u16;
                            assert!(fraction(work, width, bounds.x).abs_diff(anchor) <= tolerance);
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn bounded_file_rejects_truncation_duplicates_and_unknown_last_monitor() {
        let root =
            std::env::temp_dir().join(format!("dynamicbar-position-format-{}", std::process::id()));
        assert!(!root.exists());
        let mut positions = Positions::default();
        for index in 0..32 {
            positions.set(&format!("{index:0128}"), index * 30).unwrap();
        }
        assert!(positions.set("overflow", 500).is_err());
        positions.save(&root).unwrap();
        let bytes = fs::read(root.join("positions.db")).unwrap();
        assert_eq!(bytes.len(), 4364);
        assert_eq!(Positions::load(&root).unwrap(), positions);
        for length in [0, 8, 10, 141, 4234, 4363] {
            fs::write(root.join("positions.db"), &bytes[..length]).unwrap();
            assert!(Positions::load(&root).is_err());
        }
        let mut trailing = bytes.clone();
        trailing.push(0);
        fs::write(root.join("positions.db"), trailing).unwrap();
        assert!(Positions::load(&root).is_err());
        let mut unknown = bytes.clone();
        *unknown.last_mut().unwrap() = b'x';
        fs::write(root.join("positions.db"), unknown).unwrap();
        assert!(Positions::load(&root).is_err());
        let mut duplicate = bytes.clone();
        duplicate.copy_within(14..142, 146);
        fs::write(root.join("positions.db"), duplicate).unwrap();
        assert!(Positions::load(&root).is_err());
        assert_eq!(root.parent(), Some(std::env::temp_dir().as_path()));
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn positions_are_separate_and_persist_without_overwriting_on_error() {
        let root =
            std::env::temp_dir().join(format!("dynamicbar-position-test-{}", std::process::id()));
        assert!(!root.exists());
        let mut positions = Positions::load(&root).unwrap();
        positions.set("DISPLAY1", 0).unwrap();
        positions.set("DISPLAY2", 1000).unwrap();
        assert_eq!(positions.get("DISPLAY1"), 0);
        assert_eq!(positions.get("DISPLAY2"), 1000);
        assert_eq!(positions.last(), Some("DISPLAY2"));
        assert_eq!(positions.get("new monitor"), 500);
        positions.save(&root).unwrap();
        assert_eq!(Positions::load(&root).unwrap(), positions);
        assert_eq!(
            Positions::load(&root.join("demo")).unwrap().get("DISPLAY1"),
            500
        );
        assert!(positions.set("DISPLAY1", 1001).is_err());
        assert!(positions.set("", 1).is_err());
        assert_eq!(positions.get("DISPLAY1"), 0);
        assert!(positions.save(&root.join("positions.db")).is_err());
        assert_eq!(Positions::load(&root).unwrap(), positions);
        fs::write(root.join("positions.db"), b"corrupt").unwrap();
        assert!(Positions::load(&root).is_err());
        assert_eq!(fs::read(root.join("positions.db")).unwrap(), b"corrupt");
        assert!(root.starts_with(std::env::temp_dir()));
        fs::remove_dir_all(root).unwrap();
    }
}
