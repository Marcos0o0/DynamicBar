use crate::shelf::{Item, Kind};
use std::{
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
};
const MAGIC: &[u8; 8] = b"DBXFER01";
const MAX_BYTES: usize = 8 * 1024 * 1024;
fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Copia de Guardados no válida o incompatible.",
    )
}

pub fn validated(item: &Item) -> io::Result<Item> {
    let mut valid = match item.kind {
        Kind::File => Item::file(PathBuf::from(&item.value))?,
        _ => Item::text(&item.value)?,
    };
    if item.kind == Kind::Text {
        valid.kind = Kind::Text;
    }
    if valid.kind != item.kind
        || valid.value != item.value
        || item
            .reminder
            .is_some_and(|due| due == 0 || due > 253_402_300_799)
    {
        return Err(invalid());
    }
    valid.reminder = item.reminder;
    Ok(valid)
}
pub fn export(path: &Path, items: &[Item]) -> io::Result<()> {
    if items.len() > 1000 {
        return Err(invalid());
    }
    let mut bytes = MAGIC.to_vec();
    bytes.extend((items.len() as u32).to_le_bytes());
    for item in items {
        let item = validated(item)?;
        bytes.push(match item.kind {
            Kind::Text => 0,
            Kind::Link => 1,
            Kind::File => 2,
        });
        bytes.extend(item.reminder.unwrap_or(0).to_le_bytes());
        bytes.extend((item.value.len() as u32).to_le_bytes());
        bytes.extend(item.value.as_bytes());
        if bytes.len() > MAX_BYTES {
            return Err(invalid());
        }
    }
    crate::new_file::write_new(path, &bytes)
}
pub fn read(path: &Path) -> io::Result<Vec<Item>> {
    let mut bytes = vec![];
    File::open(path)?
        .take((MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_BYTES || bytes.get(..8) != Some(MAGIC) {
        return Err(invalid());
    }
    let mut rest = &bytes[8..];
    fn take<'a>(rest: &mut &'a [u8], count: usize) -> io::Result<&'a [u8]> {
        if count > rest.len() {
            return Err(invalid());
        }
        let (value, next) = rest.split_at(count);
        *rest = next;
        Ok(value)
    }
    let count = u32::from_le_bytes(take(&mut rest, 4)?.try_into().unwrap()) as usize;
    if count > 1000 {
        return Err(invalid());
    }
    let mut items = Vec::with_capacity(count);
    for _ in 0..count {
        let kind = match take(&mut rest, 1)?[0] {
            0 => Kind::Text,
            1 => Kind::Link,
            2 => Kind::File,
            _ => return Err(invalid()),
        };
        let due = u64::from_le_bytes(take(&mut rest, 8)?.try_into().unwrap());
        let length = u32::from_le_bytes(take(&mut rest, 4)?.try_into().unwrap()) as usize;
        if length > 65536 {
            return Err(invalid());
        }
        let value = std::str::from_utf8(take(&mut rest, length)?)
            .map_err(|_| invalid())?
            .to_owned();
        let item = Item {
            id: 0,
            kind,
            value,
            reminder: (due != 0).then_some(due),
        };
        items.push(validated(&item)?);
    }
    if !rest.is_empty() {
        return Err(invalid());
    }
    Ok(items)
}
