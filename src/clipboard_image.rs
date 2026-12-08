use dynamicbar_native_preview::clipboard_memory::Memory as ClipboardMemory;
use dynamicbar_native_preview::clips::{Image, ImageFormat, MAX_IMAGE_BYTES, dib_layout};
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    sync::Arc,
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Gdi::*, Imaging::*},
        System::{
            Com::{StructuredStorage::*, *},
            DataExchange::*,
        },
        UI::Controls::{DRAWITEMSTRUCT, Dialogs::*},
    },
    core::{Error, PWSTR, Result, w},
};

fn invalid() -> Error {
    Error::from_hresult(E_INVALIDARG)
}

pub fn decode(original: Vec<u8>, format: ImageFormat) -> Result<Arc<Image>> {
    if original.is_empty() || original.len() > MAX_IMAGE_BYTES {
        return Err(invalid());
    }
    let mut bmp = vec![];
    let bytes = if format == ImageFormat::Png {
        if original.len() < 33
            || &original[..8] != b"\x89PNG\r\n\x1a\n"
            || &original[12..16] != b"IHDR"
        {
            return Err(invalid());
        }
        let width = u32::from_be_bytes(original[16..20].try_into().unwrap());
        let height = u32::from_be_bytes(original[20..24].try_into().unwrap());
        Image::byte_len(width, height).ok_or_else(invalid)?;
        original.as_slice()
    } else {
        let layout = dib_layout(&original).ok_or_else(invalid)?;
        // WIC consumes a BMP file header, while the clipboard supplies a packed DIB.
        bmp.extend(b"BM");
        bmp.extend(((original.len() + 14) as u32).to_le_bytes());
        bmp.extend([0; 4]);
        bmp.extend(((layout.offset + 14) as u32).to_le_bytes());
        bmp.extend(&original);
        &bmp
    };
    let (width, height, pixels) = unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let decoder = factory.CreateDecoderFromStream(
            &stream,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = decoder.GetFrame(0)?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height)?;
        let length = Image::byte_len(width, height).ok_or_else(invalid)?;
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let mut pixels = vec![0; length];
        converter.CopyPixels(std::ptr::null(), width * 4, &mut pixels)?;
        (width, height, pixels)
    };
    Ok(Arc::new(
        Image::new(width, height, pixels, format, original).ok_or_else(invalid)?,
    ))
}

pub fn encode_png(image: &Image) -> Result<Vec<u8>> {
    if Image::byte_len(image.width, image.height) != Some(image.pixels.len()) {
        return Err(invalid());
    }
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let (mut frame, mut options) = (None, None);
        encoder.CreateNewFrame(&mut frame, &mut options)?;
        let frame = frame.ok_or_else(invalid)?;
        frame.Initialize(options.as_ref())?;
        frame.SetSize(image.width, image.height)?;
        let mut pixel_format = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut pixel_format)?;
        if pixel_format != GUID_WICPixelFormat32bppBGRA {
            return Err(invalid());
        }
        frame.WritePixels(image.height, image.width * 4, &image.pixels)?;
        frame.Commit()?;
        encoder.Commit()?;
        let mut size = 0;
        stream.Seek(0, STREAM_SEEK_END, Some(&mut size))?;
        if size > (MAX_IMAGE_BYTES + 1024 * 1024) as u64 {
            return Err(invalid());
        }
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut bytes = vec![0; size as usize];
        let mut read = 0;
        stream
            .Read(
                bytes.as_mut_ptr().cast(),
                bytes.len() as u32,
                Some(&mut read),
            )
            .ok()?;
        if read as usize != bytes.len() {
            return Err(invalid());
        }
        Ok(bytes)
    }
}

/// This is called only after the user explicitly selects a new PNG destination.
pub fn save_new(path: &Path, image: &Image) -> std::io::Result<()> {
    let bytes = encode_png(image).map_err(|e| std::io::Error::other(e.to_string()))?;
    dynamicbar_native_preview::new_file::write_new(path, &bytes)
}

pub fn pick_save(owner: HWND) -> std::io::Result<Option<PathBuf>> {
    let mut buffer = vec![0u16; 32768];
    let now = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let name: Vec<_> = format!(
        "Copia-{:04}-{:02}-{:02}-{:02}{:02}{:02}.png",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond
    )
    .encode_utf16()
    .collect();
    buffer[..name.len()].copy_from_slice(&name);
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: w!("Imagen PNG (*.png)\0*.png\0\0"),
        nFilterIndex: 1,
        lpstrFile: PWSTR(buffer.as_mut_ptr()),
        nMaxFile: buffer.len() as u32,
        lpstrTitle: w!("Guardar imagen nueva y añadirla a Guardados"),
        lpstrDefExt: w!("png"),
        Flags: OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
        ..Default::default()
    };
    if unsafe { GetSaveFileNameW(&mut dialog) }.as_bool() {
        let len = buffer.iter().position(|v| *v == 0).unwrap_or(buffer.len());
        let path: PathBuf = OsString::from_wide(&buffer[..len]).into();
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("png"))
        {
            return Err(std::io::Error::other(
                "Elige un nombre que termine en .png.",
            ));
        }
        Ok(Some(path))
    } else if unsafe { CommDlgExtendedError() }.0 == 0 {
        Ok(None)
    } else {
        Err(std::io::Error::other(
            "No se pudo abrir el selector de archivos.",
        ))
    }
}

pub fn dibv5(image: &Image) -> Result<Vec<u8>> {
    if Image::byte_len(image.width, image.height) != Some(image.pixels.len()) {
        return Err(invalid());
    }
    let mut data = vec![0u8; 124];
    data[..4].copy_from_slice(&124u32.to_le_bytes());
    data[4..8].copy_from_slice(&(image.width as i32).to_le_bytes());
    data[8..12].copy_from_slice(&(-(image.height as i32)).to_le_bytes());
    data[12..14].copy_from_slice(&1u16.to_le_bytes());
    data[14..16].copy_from_slice(&32u16.to_le_bytes());
    data[16..20].copy_from_slice(&3u32.to_le_bytes());
    data[20..24].copy_from_slice(&(image.pixels.len() as u32).to_le_bytes());
    for (offset, mask) in [
        (40, 0x00ff0000u32),
        (44, 0x0000ff00),
        (48, 0x000000ff),
        (52, 0xff000000),
        (56, 0x73524742),
        (108, 4), // LCS_GM_IMAGES: perceptual rendering intent for the sRGB image.
    ] {
        data[offset..offset + 4].copy_from_slice(&mask.to_le_bytes());
    }
    data.extend(&image.pixels);
    Ok(data)
}
pub fn copy(owner: HWND, image: &Image) -> Result<()> {
    unsafe {
        let format = match image.format {
            ImageFormat::Png => RegisterClipboardFormatW(w!("PNG")),
            ImageFormat::Dib => 8,
            ImageFormat::DibV5 => 17,
        };
        if format == 0 || image.original.is_empty() {
            return Err(invalid());
        }
        // Allocate before clearing the clipboard, so allocation failures preserve its contents.
        let mut memory = ClipboardMemory::new(&image.original)?;
        let mut fallback = if image.format == ImageFormat::Png {
            Some(ClipboardMemory::new(&dibv5(image)?)?)
        } else {
            None
        };
        OpenClipboard(Some(owner))?;
        let result = EmptyClipboard().and_then(|_| memory.submit(format));
        if result.is_ok()
            && let Some(fallback) = fallback.as_mut()
        {
            // The original format is already valid if an application rejects the optional fallback.
            let _ = fallback.submit(17);
        }
        let _ = CloseClipboard();
        result
    }
}

pub fn paint(item: &DRAWITEMSTRUCT, image: Option<&Image>) {
    unsafe {
        let dc = item.hDC;
        let saved = SaveDC(dc);
        let rect = item.rcItem;
        let brush = CreateSolidBrush(COLORREF(0x00201e1c));
        FillRect(dc, &rect, brush);
        let _ = DeleteObject(brush.into());
        if let Some(image) = image {
            let room_w = (rect.right - rect.left - 16).max(1);
            let room_h = (rect.bottom - rect.top - 16).max(1);
            let scale =
                (room_w as f64 / image.width as f64).min(room_h as f64 / image.height as f64);
            let width = (image.width as f64 * scale).round().max(1.0) as i32;
            let height = (image.height as f64 * scale).round().max(1.0) as i32;
            let x = rect.left + (rect.right - rect.left - width) / 2;
            let y = rect.top + (rect.bottom - rect.top - height) / 2;
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: image.width as i32,
                    biHeight: -(image.height as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            // Bound preview work to 512×512; the history keeps only the original full-size pixels.
            let pw = width.min(512) as u32;
            let ph = height.min(512) as u32;
            let mut pixels = vec![0; (pw * ph * 4) as usize];
            for py in 0..ph {
                for px in 0..pw {
                    let source = ((py as u64 * image.height as u64 / ph as u64
                        * image.width as u64
                        + px as u64 * image.width as u64 / pw as u64)
                        * 4) as usize;
                    let target = ((py * pw + px) * 4) as usize;
                    let alpha = image.pixels[source + 3] as u32;
                    let base = if (px / 12 + py / 12) % 2 == 0 {
                        220u32
                    } else {
                        175
                    };
                    for c in 0..3 {
                        pixels[target + c] =
                            ((image.pixels[source + c] as u32 * alpha + base * (255 - alpha) + 127)
                                / 255) as u8;
                    }
                    pixels[target + 3] = 255;
                }
            }
            let mut info = info;
            info.bmiHeader.biWidth = pw as i32;
            info.bmiHeader.biHeight = -(ph as i32);
            SetStretchBltMode(dc, HALFTONE);
            StretchDIBits(
                dc,
                x,
                y,
                width,
                height,
                0,
                0,
                pw as i32,
                ph as i32,
                Some(pixels.as_ptr().cast()),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
        let _ = RestoreDC(dc, saved);
    }
}
