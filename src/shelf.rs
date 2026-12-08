use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const MAGIC: &[u8; 8] = b"DBSHELF1";
const MAX_ITEMS: usize = 1000;
const MAX_TEXT: usize = 64 * 1024;
const MAX_STORE: u64 = 8 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    Music,
    Shelf,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    All,
    Pending,
    Scheduled,
}

pub fn visible_items<'a>(items: &'a [Item], view: View, query: &str, now: u64) -> Vec<&'a Item> {
    visible_items_with_kind(items, view, query, now, None)
}
pub fn visible_items_with_kind<'a>(
    items: &'a [Item],
    view: View,
    query: &str,
    now: u64,
    kind: Option<Kind>,
) -> Vec<&'a Item> {
    let query = crate::search::Query::new(query);
    let mut visible: Vec<_> = items
        .iter()
        .filter(|item| {
            let included = match view {
                View::All => true,
                View::Pending => item.reminder.is_some_and(|due| due <= now),
                View::Scheduled => item.reminder.is_some_and(|due| due > now),
            };
            included && kind.is_none_or(|kind| item.kind == kind) && query.matches(&item.value)
        })
        .collect();
    if view != View::All {
        visible.sort_by_key(|item| item.reminder);
    }
    visible
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Link,
    File,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: u64,
    pub kind: Kind,
    pub value: String,
    pub reminder: Option<u64>,
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

pub fn is_web_link(value: &str) -> bool {
    let value = value.trim();
    (value
        .get(..8)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("https://"))
        || value
            .get(..7)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("http://")))
        && !value.contains('\0')
        && !value.chars().any(char::is_whitespace)
        && value
            .split_once("://")
            .is_some_and(|(_, host)| !host.is_empty())
}

impl Item {
    pub fn matches_query(&self, query: &str) -> bool {
        crate::search::Query::new(query).matches(&self.value)
    }

    pub fn text(value: &str) -> io::Result<Self> {
        let value = value.trim();
        if value.is_empty() || value.len() > MAX_TEXT || value.contains('\0') {
            return Err(invalid(
                "Escribe contenido de hasta 64 KiB, sin caracteres nulos.",
            ));
        }
        let link = is_web_link(value);
        Ok(Self {
            id: 0,
            kind: if link { Kind::Link } else { Kind::Text },
            value: value.into(),
            reminder: None,
        })
    }

    pub fn file(path: PathBuf) -> io::Result<Self> {
        if !path.is_absolute() {
            return Err(invalid("Elige una ruta absoluta."));
        }
        let value = path
            .to_str()
            .ok_or_else(|| invalid("La ruta no puede representarse como texto Unicode."))?;
        if value.len() > MAX_TEXT || value.contains('\0') {
            return Err(invalid("Ruta no válida."));
        }
        Ok(Self {
            id: 0,
            kind: Kind::File,
            value: value.into(),
            reminder: None,
        })
    }
    pub fn path(&self) -> Option<PathBuf> {
        (self.kind == Kind::File).then(|| PathBuf::from(&self.value))
    }
    pub fn parent_folder(&self) -> Option<PathBuf> {
        self.path()?.parent().map(Path::to_path_buf)
    }
    pub fn available(&self) -> bool {
        self.path().is_none_or(|p| p.exists())
    }
    pub fn label(&self) -> String {
        let prefix = match self.kind {
            Kind::Text => "Texto",
            Kind::Link => "Enlace",
            Kind::File => "Archivo",
        };
        let value = self
            .path()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| self.value.clone());
        format!(
            "{prefix} · {}{}{}",
            value.replace(['\r', '\n', '\t'], " "),
            if self.available() {
                ""
            } else {
                " · no disponible"
            },
            if self
                .reminder
                .is_some_and(|due| due <= crate::reminders::unix_now())
            {
                " · pendiente"
            } else if self.reminder.is_some() {
                " · recordatorio"
            } else {
                ""
            }
        )
    }
}

pub struct Shelf {
    directory: PathBuf,
    _lock: File,
    items: Vec<Item>,
    section: Section,
    next_id: u64,
    removed: Option<(usize, Item)>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ImportPreview {
    pub added: usize,
    pub duplicates: usize,
    pub files: usize,
    pub pending: usize,
    pub scheduled: usize,
}

impl Shelf {
    pub fn open(directory: &Path) -> io::Result<Self> {
        fs::create_dir_all(directory)?;
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(0);
        }
        let lock = options.open(directory.join("shelf.lock"))?;
        let mut shelf = Self {
            directory: directory.into(),
            _lock: lock,
            items: Vec::new(),
            section: Section::Music,
            next_id: 1,
            removed: None,
        };
        match File::open(directory.join("shelf.db")) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
            Ok(file) => {
                let mut bytes = Vec::new();
                file.take(MAX_STORE + 1).read_to_end(&mut bytes)?;
                if bytes.len() as u64 > MAX_STORE {
                    return Err(invalid("El contenido guardado supera 8 MiB."));
                }
                shelf.decode(&bytes)?;
            }
        }
        shelf.load_reminders()?;
        Ok(shelf)
    }
    pub fn items(&self) -> &[Item] {
        &self.items
    }
    pub fn selected_section(&self) -> Section {
        self.section
    }
    pub fn section(&mut self, section: Section) -> io::Result<()> {
        if section != self.section {
            self.save(&self.items, section, self.next_id)?;
            self.section = section;
        }
        Ok(())
    }
    pub fn add(&mut self, items: Vec<Item>) -> io::Result<()> {
        if self.items.len() + items.len() > MAX_ITEMS {
            return Err(invalid(
                "Guardados admite 1000 elementos. Retira alguno antes de añadir más.",
            ));
        }
        let mut next = self.items.clone();
        let mut id = self.next_id;
        for mut item in items {
            item = match item.kind {
                Kind::File => Item::file(PathBuf::from(item.value))?,
                _ => Item::text(&item.value)?,
            };
            item.id = id;
            id = id
                .checked_add(1)
                .ok_or_else(|| invalid("No quedan identificadores disponibles."))?;
            next.push(item);
        }
        self.save(&next, self.section, id)?;
        self.items = next;
        self.next_id = id;
        Ok(())
    }
    pub fn remove(&mut self, id: u64) -> io::Result<()> {
        let mut next = self.items.clone();
        let index = next
            .iter()
            .position(|i| i.id == id)
            .ok_or_else(|| invalid("El elemento ya no está en Guardados."))?;
        let removed = next.remove(index);
        self.save(&next, self.section, self.next_id)?;
        self.items = next;
        self.removed = Some((index, removed));
        Ok(())
    }
    fn prepare_import(&self, items: &[Item]) -> io::Result<(Vec<Item>, u64)> {
        if items.len() > MAX_ITEMS {
            return Err(invalid("La copia supera 1000 elementos."));
        }
        let mut next = self.items.clone();
        let mut id = self.next_id;
        for item in items {
            let mut item = crate::shelf_transfer::validated(item)?;
            if next
                .iter()
                .any(|old| old.kind == item.kind && old.value == item.value)
            {
                continue;
            }
            if next.len() == MAX_ITEMS {
                return Err(invalid(
                    "No hay espacio para importar toda la copia. No se añadió ningún elemento.",
                ));
            }
            item.id = id;
            id = id
                .checked_add(1)
                .ok_or_else(|| invalid("No quedan identificadores disponibles."))?;
            next.push(item);
        }
        if 21 + next.iter().map(|item| 13 + item.value.len()).sum::<usize>() > MAX_STORE as usize {
            return Err(invalid(
                "El contenido guardado supera 8 MiB. Retira contenido antes de añadir más.",
            ));
        }
        Ok((next, id))
    }
    pub fn preview_import(&self, items: &[Item], now: u64) -> io::Result<ImportPreview> {
        let (next, _) = self.prepare_import(items)?;
        let new = &next[self.items.len()..];
        Ok(ImportPreview {
            added: new.len(),
            duplicates: items.len() - new.len(),
            files: new.iter().filter(|item| item.kind == Kind::File).count(),
            pending: new
                .iter()
                .filter(|item| item.reminder.is_some_and(|due| due <= now))
                .count(),
            scheduled: new
                .iter()
                .filter(|item| item.reminder.is_some_and(|due| due > now))
                .count(),
        })
    }
    pub fn import(&mut self, items: Vec<Item>) -> io::Result<usize> {
        let (next, id) = self.prepare_import(&items)?;
        let added = next.len() - self.items.len();
        if added == 0 {
            return Ok(0);
        }
        self.save_reminders(&next)?;
        if let Err(error) = self.save(&next, self.section, id) {
            // Failed imports must not leave dates attached to IDs that a later addition could reuse.
            self.save_reminders(&self.items).map_err(|rollback| {
                io::Error::other(format!(
                    "No se pudo importar ni recuperar los recordatorios anteriores: {rollback}"
                ))
            })?;
            return Err(error);
        }
        self.items = next;
        self.next_id = id;
        Ok(added)
    }
    pub fn can_undo_remove(&self) -> bool {
        self.removed.is_some()
    }
    pub fn undo_remove(&mut self) -> io::Result<u64> {
        let (index, item) = self
            .removed
            .as_ref()
            .ok_or_else(|| invalid("No hay una retirada para deshacer."))?;
        if self.items.len() >= MAX_ITEMS {
            return Err(invalid(
                "Guardados está lleno. No se retirará otro elemento para restaurar este.",
            ));
        }
        let id = item.id;
        let mut next = self.items.clone();
        next.insert((*index).min(next.len()), item.clone());
        // Prepare the sidecar first: an orphan reminder is ignored if the main commit fails.
        self.save_reminders(&next)?;
        self.save(&next, self.section, self.next_id)?;
        self.items = next;
        self.removed = None;
        Ok(id)
    }
    pub fn edit_text(&mut self, id: u64, value: &str) -> io::Result<()> {
        let replacement = Item::text(value)?;
        let mut next = self.items.clone();
        let item = next
            .iter_mut()
            .find(|item| item.id == id && item.kind != Kind::File)
            .ok_or_else(|| invalid("Elige un texto o enlace guardado."))?;
        *item = Item {
            id,
            reminder: item.reminder,
            ..replacement
        };
        self.save(&next, self.section, self.next_id)?;
        self.items = next;
        Ok(())
    }
    pub fn relink(&mut self, id: u64, path: PathBuf) -> io::Result<()> {
        let mut next = self.items.clone();
        let item = next
            .iter_mut()
            .find(|i| i.id == id && i.kind == Kind::File)
            .ok_or_else(|| invalid("Elige un archivo de Guardados."))?;
        *item = Item {
            id,
            reminder: item.reminder,
            ..Item::file(path)?
        };
        self.save(&next, self.section, self.next_id)?;
        self.items = next;
        Ok(())
    }
    pub fn remind(&mut self, id: u64, due: Option<u64>) -> io::Result<()> {
        if due.is_some_and(|due| due == 0 || due > 253_402_300_799) {
            return Err(invalid("Fecha de recordatorio no válida."));
        }
        let mut next = self.items.clone();
        next.iter_mut()
            .find(|i| i.id == id)
            .ok_or_else(|| invalid("El elemento ya no existe."))?
            .reminder = due;
        self.save_reminders(&next)?;
        self.items = next;
        Ok(())
    }
    pub fn remind_batch(&mut self, snapshot: &[(u64, u64)], due: Option<u64>) -> io::Result<usize> {
        if due.is_some_and(|due| due == 0 || due > 253_402_300_799) {
            return Err(invalid("Fecha de recordatorio no válida."));
        }
        if snapshot.is_empty() {
            return Ok(0);
        }
        if snapshot.len() > MAX_ITEMS {
            return Err(invalid("Demasiados recordatorios."));
        }
        let mut ids = std::collections::HashSet::new();
        let mut next = self.items.clone();
        for &(id, expected) in snapshot {
            if !ids.insert(id) {
                return Err(invalid("La selección contiene un recordatorio repetido."));
            }
            let item = next
                .iter_mut()
                .find(|item| item.id == id && item.reminder == Some(expected))
                .ok_or_else(|| {
                    invalid(
                        "Los recordatorios cambiaron. Revisa los pendientes y vuelve a intentarlo.",
                    )
                })?;
            item.reminder = due;
        }
        self.save_reminders(&next)?;
        self.items = next;
        Ok(snapshot.len())
    }
    fn save_reminders(&self, items: &[Item]) -> io::Result<()> {
        let reminders: Vec<_> = items
            .iter()
            .filter_map(|i| i.reminder.map(|due| (i.id, due)))
            .collect();
        let mut bytes = b"DBREMND1".to_vec();
        bytes.extend((reminders.len() as u32).to_le_bytes());
        for (id, due) in reminders {
            bytes.extend(id.to_le_bytes());
            bytes.extend(due.to_le_bytes());
        }
        let temp = self.directory.join("reminders.next");
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(temp, self.directory.join("reminders.db"))
    }
    fn load_reminders(&mut self) -> io::Result<()> {
        let file = match File::open(self.directory.join("reminders.db")) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            result => result?,
        };
        let mut bytes = Vec::new();
        file.take(16013).read_to_end(&mut bytes)?;
        if bytes.len() < 12 || &bytes[..8] != b"DBREMND1" {
            return Err(invalid(
                "Formato de recordatorios no válido; no se sobrescribirá.",
            ));
        }
        let count = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        if count > 1000 || bytes.len() != 12 + count * 16 {
            return Err(invalid("Recordatorios incompletos; no se sobrescribirán."));
        }
        let mut seen = std::collections::HashSet::new();
        for row in bytes[12..].chunks_exact(16) {
            let id = u64::from_le_bytes(row[..8].try_into().unwrap());
            let due = u64::from_le_bytes(row[8..].try_into().unwrap());
            if id == 0 || !seen.insert(id) || due == 0 || due > 253_402_300_799 {
                return Err(invalid("Recordatorio no válido."));
            }
            if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
                item.reminder = Some(due);
            }
        }
        Ok(())
    }
    fn save(&self, items: &[Item], section: Section, next_id: u64) -> io::Result<()> {
        let mut bytes = MAGIC.to_vec();
        bytes.push(u8::from(section == Section::Shelf));
        bytes.extend(next_id.to_le_bytes());
        bytes.extend((items.len() as u32).to_le_bytes());
        for item in items {
            bytes.extend(item.id.to_le_bytes());
            bytes.push(match item.kind {
                Kind::Text => 0,
                Kind::Link => 1,
                Kind::File => 2,
            });
            bytes.extend((item.value.len() as u32).to_le_bytes());
            bytes.extend(item.value.as_bytes());
        }
        if bytes.len() as u64 > MAX_STORE {
            return Err(invalid(
                "El contenido guardado supera 8 MiB. Retira contenido antes de añadir más.",
            ));
        }
        let temp = self.directory.join("shelf.next");
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(temp, self.directory.join("shelf.db"))
    }
    fn decode(&mut self, mut bytes: &[u8]) -> io::Result<()> {
        fn take<'a>(bytes: &mut &'a [u8], n: usize) -> io::Result<&'a [u8]> {
            if bytes.len() < n {
                return Err(invalid(
                    "Archivo de Guardados incompleto; no se sobrescribirá.",
                ));
            }
            let (value, rest) = bytes.split_at(n);
            *bytes = rest;
            Ok(value)
        }
        if take(&mut bytes, 8)? != MAGIC {
            return Err(invalid(
                "Formato de Guardados desconocido; no se sobrescribirá.",
            ));
        }
        self.section = match take(&mut bytes, 1)?[0] {
            0 => Section::Music,
            1 => Section::Shelf,
            _ => return Err(invalid("Sección no válida.")),
        };
        self.next_id = u64::from_le_bytes(take(&mut bytes, 8)?.try_into().unwrap());
        let count = u32::from_le_bytes(take(&mut bytes, 4)?.try_into().unwrap()) as usize;
        if count > MAX_ITEMS || self.next_id == 0 {
            return Err(invalid("Índice de Guardados no válido."));
        }
        for _ in 0..count {
            let id = u64::from_le_bytes(take(&mut bytes, 8)?.try_into().unwrap());
            let kind = take(&mut bytes, 1)?[0];
            let len = u32::from_le_bytes(take(&mut bytes, 4)?.try_into().unwrap()) as usize;
            if len > MAX_TEXT {
                return Err(invalid("Elemento demasiado largo."));
            }
            let value = std::str::from_utf8(take(&mut bytes, len)?)
                .map_err(|_| invalid("Texto de Guardados no válido."))?;
            let mut item = match kind {
                0 | 1 => Item::text(value)?,
                2 => Item::file(value.into())?,
                _ => return Err(invalid("Tipo de elemento desconocido.")),
            };
            // Preserve explicitly stored text, including URLs from earlier profiles.
            if kind == 0 {
                item.kind = Kind::Text;
            }
            if id == 0
                || id >= self.next_id
                || self.items.iter().any(|i| i.id == id)
                || item.value != value
                || (kind == 1 && item.kind != Kind::Link)
            {
                return Err(invalid("Elemento de Guardados no válido."));
            }
            item.id = id;
            self.items.push(item);
        }
        if !bytes.is_empty() {
            return Err(invalid("Datos inesperados al final de Guardados."));
        }
        Ok(())
    }
}
