use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{Controls::*, HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
    },
    core::{BOOL, Result},
};

struct Item {
    caption: Vec<u16>,
    dpi: u32,
    separator: bool,
    original: MENUITEMINFOW,
    index: u32,
}

// Keep native selection, Escape and command routing; only paint the menu's surface.
pub unsafe fn track(
    menu: HMENU,
    flags: TRACK_POPUP_MENU_FLAGS,
    x: i32,
    y: i32,
    reserved: Option<i32>,
    owner: HWND,
    bounds: Option<*const RECT>,
) -> BOOL {
    unsafe {
        let dpi = GetDpiForWindow(owner).max(96);
        use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
        let mut contrast = HIGHCONTRASTW {
            cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        if SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            Some((&mut contrast as *mut HIGHCONTRASTW).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
            && contrast.dwFlags.0 & HCF_HIGHCONTRASTON.0 != 0
        {
            return TrackPopupMenu(menu, flags, x, y, reserved, owner, bounds);
        }
        #[allow(clippy::vec_box)] // Windows retains each address while the menu runs.
        let mut items: Vec<Box<Item>> = Vec::new();
        let mut info = MENUINFO {
            cbSize: std::mem::size_of::<MENUINFO>() as u32,
            fMask: MIM_BACKGROUND,
            ..Default::default()
        };
        let _ = GetMenuInfo(menu, &mut info);
        let original_brush = info.hbrBack;
        let brush = CreateSolidBrush(crate::controls::rgb(0x202126));
        info.hbrBack = brush;
        let _ = SetMenuInfo(menu, &info);
        for index in 0..GetMenuItemCount(Some(menu)).max(0) as u32 {
            let mut caption = vec![0u16; 2049];
            let len =
                GetMenuStringW(menu, index, Some(&mut caption), MF_BYPOSITION).max(0) as usize;
            caption.truncate(len);
            let mut original = MENUITEMINFOW {
                cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_FTYPE | MIIM_DATA,
                ..Default::default()
            };
            if GetMenuItemInfoW(menu, index, true, &mut original).is_err() {
                continue;
            }
            let item = Box::new(Item {
                caption,
                dpi,
                separator: original.fType.0 & MFT_SEPARATOR.0 != 0,
                original,
                index,
            });
            let mut styled = original;
            styled.fType |= MFT_OWNERDRAW;
            styled.dwItemData = (&*item as *const Item) as usize;
            if SetMenuItemInfoW(menu, index, true, &styled).is_ok() {
                items.push(item);
            }
        }
        let result = TrackPopupMenu(menu, flags, x, y, reserved, owner, bounds);
        for item in &items {
            let _ = SetMenuItemInfoW(menu, item.index, true, &item.original);
        }
        info.hbrBack = original_brush;
        let _ = SetMenuInfo(menu, &info);
        let _ = DeleteObject(brush.into());
        result
    }
}

pub unsafe fn measure(measure: &mut MEASUREITEMSTRUCT) -> LRESULT {
    unsafe {
        if measure.itemData == 0 {
            return LRESULT(0);
        }
        let item = &*(measure.itemData as *const Item);
        let p = |v| crate::controls::scale(v, item.dpi);
        measure.itemWidth = p(350) as u32;
        measure.itemHeight = p(if item.separator { 9 } else { 30 }) as u32;
        LRESULT(1)
    }
}

pub unsafe fn menu_char(character: u16, menu: HMENU) -> LRESULT {
    unsafe {
        let Some(character) = char::from_u32(u32::from(character)) else {
            return LRESULT(0);
        };
        let mut matches = Vec::new();
        let mut selected = None;
        for index in 0..GetMenuItemCount(Some(menu)).max(0) as u32 {
            let state = GetMenuState(menu, index, MF_BYPOSITION);
            if state & MF_HILITE.0 != 0 {
                selected = Some(index);
            }
            if state & (MF_DISABLED.0 | MF_GRAYED.0 | MF_SEPARATOR.0) != 0 {
                continue;
            }
            let mut text = [0u16; 2049];
            let len = GetMenuStringW(menu, index, Some(&mut text), MF_BYPOSITION).max(0) as usize;
            if String::from_utf16_lossy(&text[..len])
                .trim_start()
                .to_lowercase()
                .starts_with(&character.to_lowercase().to_string())
            {
                matches.push(index);
            }
        }
        let Some(index) = matches
            .iter()
            .find(|index| selected.is_some_and(|selected| **index > selected))
            .or_else(|| matches.first())
        else {
            return LRESULT(0);
        };
        LRESULT(
            (*index as usize
                | ((if matches.len() == 1 {
                    MNC_EXECUTE
                } else {
                    MNC_SELECT
                }) << 16) as usize) as isize,
        )
    }
}

pub unsafe fn draw(draw: &DRAWITEMSTRUCT) -> LRESULT {
    unsafe {
        if draw.itemData == 0 {
            return LRESULT(0);
        }
        let item = &*(draw.itemData as *const Item);
        let saved = SaveDC(draw.hDC);
        let p = |v| crate::controls::scale(v, item.dpi);
        let selected = draw.itemState.0 & ODS_SELECTED.0 != 0;
        let disabled = draw.itemState.0 & (ODS_DISABLED.0 | ODS_GRAYED.0) != 0;
        let _ = SetDCBrushColor(
            draw.hDC,
            crate::controls::rgb(if selected && !disabled {
                0x343640
            } else {
                0x202126
            }),
        );
        let _ = FillRect(draw.hDC, &draw.rcItem, HBRUSH(GetStockObject(DC_BRUSH).0));
        if item.separator {
            let mut line = draw.rcItem;
            line.left += p(14);
            line.right -= p(14);
            line.top += (line.bottom - line.top) / 2;
            line.bottom = line.top + 1;
            SetDCBrushColor(draw.hDC, crate::controls::rgb(0x34353e));
            FillRect(draw.hDC, &line, HBRUSH(GetStockObject(DC_BRUSH).0));
        } else {
            let mut area = draw.rcItem;
            area.left += p(28);
            area.right -= p(14);
            let caption = String::from_utf16_lossy(&item.caption).replace('\t', "   ");
            crate::draw::paint_text(
                draw.hDC,
                area,
                &caption,
                p(13),
                if disabled { 0x85858f } else { 0xeae8e3 },
                false,
            );
            if draw.itemState.0 & ODS_CHECKED.0 != 0 {
                let mut mark = draw.rcItem;
                mark.left += p(9);
                mark.right = mark.left + p(14);
                crate::draw::paint_text(draw.hDC, mark, "✓", p(13), 0xeae8e3, false);
            }
        }
        let _ = RestoreDC(draw.hDC, saved);
        LRESULT(1)
    }
}

pub fn check() -> Result<()> {
    let item = Item {
        caption: "Tiempo".encode_utf16().collect(),
        dpi: 144,
        separator: false,
        original: MENUITEMINFOW::default(),
        index: 0,
    };
    let mut measure_item = MEASUREITEMSTRUCT {
        CtlType: ODT_MENU,
        itemData: (&item as *const Item) as usize,
        ..Default::default()
    };
    unsafe {
        assert_eq!(measure(&mut measure_item).0, 1);
    }
    assert_eq!(measure_item.itemHeight, 45);
    let surface = crate::draw::Surface::new(measure_item.itemWidth as i32, 45)?;
    let draw_item = DRAWITEMSTRUCT {
        CtlType: ODT_MENU,
        hDC: surface.dc,
        itemData: measure_item.itemData,
        rcItem: RECT {
            right: surface.width,
            bottom: 45,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        assert_eq!(draw(&draw_item).0, 1);
        assert_eq!(GetPixel(surface.dc, 1, 1), crate::controls::rgb(0x202126));
        let menu = CreatePopupMenu()?;
        AppendMenuW(menu, MF_STRING, 1, windows::core::w!("Tiempo"))?;
        AppendMenuW(
            menu,
            MF_STRING | MF_GRAYED,
            2,
            windows::core::w!("Texto desactivado"),
        )?;
        AppendMenuW(menu, MF_STRING, 3, windows::core::w!("Copias"))?;
        assert_eq!((menu_char('t' as u16, menu).0 as u32) >> 16, MNC_EXECUTE);
        assert_eq!((menu_char('c' as u16, menu).0 as u32) & 0xffff, 2);
        assert_eq!(menu_char('z' as u16, menu).0, 0);
        DestroyMenu(menu)?;
    }
    Ok(())
}

pub fn render(path: &std::path::Path) -> Result<()> {
    let captions = [
        "Controles del PC",
        "Silenciar sonido",
        "Silenciar micrófono",
        "Brillo de pantalla…",
        "",
        "Ocultar un rato…",
        "Ajustes de DynamicBar…",
    ];
    let height: i32 = captions
        .iter()
        .map(|text| if text.is_empty() { 9 } else { 30 })
        .sum();
    let surface = crate::draw::Surface::new(350, height)?;
    let mut top = 0;
    for (index, text) in captions.iter().enumerate() {
        let item = Item {
            caption: text.encode_utf16().collect(),
            dpi: 96,
            separator: text.is_empty(),
            original: MENUITEMINFOW::default(),
            index: index as u32,
        };
        let height = if item.separator { 9 } else { 30 };
        let draw_item = DRAWITEMSTRUCT {
            CtlType: ODT_MENU,
            hDC: surface.dc,
            itemData: (&item as *const Item) as usize,
            rcItem: RECT {
                left: 0,
                top,
                right: 350,
                bottom: top + height,
            },
            itemState: if index == 0 {
                ODS_DISABLED
            } else if index == 1 {
                ODS_SELECTED
            } else {
                ODS_FLAGS(0)
            },
            ..Default::default()
        };
        unsafe {
            draw(&draw_item);
        }
        top += height;
    }
    surface.save_bmp(path)
}
