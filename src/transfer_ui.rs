use std::{ffi::OsString, io, os::windows::ffi::OsStringExt, path::PathBuf};
use windows::{
    Win32::{Foundation::HWND, UI::Controls::Dialogs::*},
    core::{PWSTR, w},
};
pub const EXPORT: u32 = 975;
pub const IMPORT: u32 = 976;

pub fn pick(owner: HWND, export: bool) -> io::Result<Option<PathBuf>> {
    let mut buffer = vec![0u16; 32768];
    if export {
        let now = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        let name: Vec<_> = format!(
            "Guardados-{:04}-{:02}-{:02}-{:02}{:02}{:02}.dynamicbar",
            now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond
        )
        .encode_utf16()
        .collect();
        buffer[..name.len()].copy_from_slice(&name);
    }
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: w!("Copia de Guardados (*.dynamicbar)\0*.dynamicbar\0\0"),
        nFilterIndex: 1,
        lpstrFile: PWSTR(buffer.as_mut_ptr()),
        nMaxFile: buffer.len() as u32,
        lpstrTitle: if export {
            w!("Exportar Guardados · solo referencias, no archivos originales")
        } else {
            w!("Importar Guardados · añadir sin reemplazar lo actual")
        },
        lpstrDefExt: w!("dynamicbar"),
        Flags: OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_EXPLORER
            | if export {
                OPEN_FILENAME_FLAGS(0)
            } else {
                OFN_FILEMUSTEXIST
            },
        ..Default::default()
    };
    let accepted = unsafe {
        if export {
            GetSaveFileNameW(&mut dialog)
        } else {
            GetOpenFileNameW(&mut dialog)
        }
    };
    if accepted.as_bool() {
        let length = buffer.iter().position(|v| *v == 0).unwrap_or(buffer.len());
        Ok(Some(OsString::from_wide(&buffer[..length]).into()))
    } else {
        let error = unsafe { CommDlgExtendedError() }.0;
        if error == 0 {
            Ok(None)
        } else {
            Err(io::Error::other(format!(
                "No se pudo abrir el selector: {error}"
            )))
        }
    }
}
