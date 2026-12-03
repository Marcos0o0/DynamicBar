use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
};
const MAGIC: &[u8; 8] = b"DBDRAFT1";
const LIMIT: usize = 65536;
fn validate(text: &str) -> io::Result<()> {
    if text.trim().is_empty() || text.contains('\0') || text.len() > LIMIT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Escribe un borrador de hasta 64 KiB, sin caracteres nulos.",
        ));
    }
    Ok(())
}
pub fn load(root: &Path) -> io::Result<Option<String>> {
    let file = match File::open(root.join("draft.db")) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut bytes = Vec::new();
    file.take((LIMIT + 13) as u64).read_to_end(&mut bytes)?;
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "El borrador guardado no es válido. No se ha modificado.",
        )
    };
    if bytes.len() < 12 || bytes.len() > LIMIT + 12 || &bytes[..8] != MAGIC {
        return Err(invalid());
    }
    let length = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    if length != bytes.len() - 12 {
        return Err(invalid());
    }
    let text = String::from_utf8(bytes[12..].to_vec()).map_err(|_| invalid())?;
    validate(&text)?;
    Ok(Some(text))
}
pub fn save(root: &Path, text: &str) -> io::Result<()> {
    validate(text)?;
    fs::create_dir_all(root)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp = root.join(format!("draft-{}-{nonce}.next", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let result = (|| {
        file.write_all(MAGIC)?;
        file.write_all(&(text.len() as u32).to_le_bytes())?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, root.join("draft.db"))
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
pub fn clear(root: &Path) -> io::Result<()> {
    match fs::remove_file(root.join("draft.db")) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}
