use dynamicbar_native_preview::{drop_content::decode_text, shelf::Kind};
fn utf16(value: &str) -> Vec<u8> {
    value
        .encode_utf16()
        .chain(Some(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}
#[test]
fn browser_text_preserves_unicode_and_lines() {
    let item = decode_text(&utf16("Nota áñ 🎵\r\nOtra línea"), false).unwrap();
    assert_eq!(item.kind, Kind::Text);
    assert_eq!(item.value, "Nota áñ 🎵\r\nOtra línea");
}
#[test]
fn url_format_only_accepts_web_links_without_opening_them() {
    assert_eq!(
        decode_text(&utf16("https://example.com/a?b=ñ"), true)
            .unwrap()
            .kind,
        Kind::Link
    );
    for value in [
        "javascript:alert(1)",
        "file:///C:/secret",
        "texto común",
        "https://example.com/ con espacio",
    ] {
        assert!(decode_text(&utf16(value), true).is_err());
    }
}
#[test]
fn malformed_empty_and_oversized_payloads_are_rejected() {
    for bytes in [
        vec![],
        vec![1],
        vec![b'A', 0],
        vec![0, 0],
        vec![0, 0xd8, 0, 0],
    ] {
        assert!(decode_text(&bytes, false).is_err());
    }
    assert!(decode_text(&utf16(&"a".repeat(65537)), false).is_err());
}

#[cfg(windows)]
#[test]
fn file_copy_packet_is_unicode_and_readable_by_the_windows_shell() {
    use dynamicbar_native_preview::drop_content::file_drop_data;
    use std::path::Path;
    use windows::Win32::{
        Foundation::{GlobalFree, HGLOBAL},
        System::Memory::*,
        UI::Shell::{DragQueryFileW, HDROP},
    };
    let name = "C:\\Documentos\\diseño 🎵, versión final.pdf";
    let bytes = file_drop_data(Path::new(name)).unwrap();
    assert_eq!(&bytes[..4], &20u32.to_le_bytes());
    assert_eq!(&bytes[16..20], &1u32.to_le_bytes());
    assert_eq!(&bytes[bytes.len() - 4..], &[0; 4]);
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).unwrap();
        let pointer = GlobalLock(memory).cast::<u8>();
        assert!(!pointer.is_null());
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer, bytes.len());
        let _ = GlobalUnlock(memory);
        let drop = HDROP(memory.0);
        assert_eq!(DragQueryFileW(drop, u32::MAX, None), 1);
        let count = DragQueryFileW(drop, 0, None) as usize;
        let mut text = vec![0; count + 1];
        DragQueryFileW(drop, 0, Some(&mut text));
        let decoded = String::from_utf16(&text[..count]).unwrap();
        let _ = GlobalFree(Some(HGLOBAL(memory.0)));
        assert_eq!(decoded, name);
    }
    for value in ["", "relativo.pdf", "C:\\archivo\0oculto.txt"] {
        assert!(file_drop_data(Path::new(value)).is_err());
    }
    assert!(file_drop_data(Path::new(&format!("C:\\{}", "x".repeat(32768)))).is_err());
}
