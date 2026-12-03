use crate::shelf::{Item, Kind};
use std::io;

#[cfg(windows)]
pub fn file_drop_data(path: &std::path::Path) -> io::Result<Vec<u8>> {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<_> = path.as_os_str().encode_wide().collect();
    if !path.is_absolute() || wide.is_empty() || wide.len() > 32767 || wide.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Ruta de archivo no válida.",
        ));
    }
    let mut bytes = vec![0u8; 20];
    bytes[..4].copy_from_slice(&20u32.to_le_bytes()); // DROPFILES.pFiles
    bytes[16..20].copy_from_slice(&1u32.to_le_bytes()); // Unicode, followed by a double terminator.
    bytes.extend(wide.into_iter().chain([0, 0]).flat_map(u16::to_le_bytes));
    Ok(bytes)
}
pub fn decode_text(bytes: &[u8], url_format: bool) -> io::Result<Item> {
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "El contenido soltado no es texto Unicode válido.",
        )
    };
    if bytes.is_empty() || bytes.len() > 1024 * 1024 || !bytes.len().is_multiple_of(2) {
        return Err(invalid());
    }
    let units: Vec<_> = bytes
        .chunks_exact(2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .collect();
    let end = units.iter().position(|u| *u == 0).ok_or_else(invalid)?;
    let text = String::from_utf16(&units[..end]).map_err(|_| invalid())?;
    let item = Item::text(&text)?;
    if url_format && item.kind != Kind::Link {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Solo se aceptan enlaces web HTTP o HTTPS.",
        ));
    }
    Ok(item)
}
