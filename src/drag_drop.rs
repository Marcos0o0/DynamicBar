use dynamicbar_native_preview::{drop_content::decode_text, shelf::Item};
use std::{
    io,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use windows::{
    Win32::{
        Foundation::*,
        System::{
            Com::*, DataExchange::RegisterClipboardFormatW, Memory::*, Ole::*,
            SystemServices::MODIFIERKEYS_FLAGS,
        },
        UI::{Shell::HDROP, WindowsAndMessaging::*},
    },
    core::{Ref, Result, implement, w},
};

pub const DROP_MESSAGE: u32 = WM_APP + 8;
pub struct Request {
    pub items: io::Result<Vec<Item>>,
    pub committed: Arc<AtomicBool>,
}
type Queue = Arc<Mutex<Option<Request>>>;
pub struct OleApartment;
impl OleApartment {
    pub fn new() -> Result<Self> {
        unsafe { OleInitialize(None)? };
        Ok(Self)
    }
}
impl Drop for OleApartment {
    fn drop(&mut self) {
        unsafe {
            OleUninitialize();
        }
    }
}

pub struct Registration {
    windows: Vec<HWND>,
    queue: Queue,
    _target: IDropTarget,
}
impl Registration {
    pub fn new(parent: HWND, children: impl IntoIterator<Item = HWND>) -> Result<Self> {
        let queue = Arc::new(Mutex::new(None));
        let target: IDropTarget = Target {
            window: parent.0 as usize,
            queue: queue.clone(),
            url: unsafe { RegisterClipboardFormatW(w!("UniformResourceLocatorW")) } as u16,
            accepted: AtomicBool::new(false),
        }
        .into();
        let mut registration = Self {
            windows: Vec::new(),
            queue,
            _target: target.clone(),
        };
        for window in std::iter::once(parent).chain(children) {
            unsafe { RegisterDragDrop(window, &target)? };
            registration.windows.push(window);
        }
        Ok(registration)
    }
    pub fn take(&self) -> Option<Request> {
        self.queue.lock().unwrap().take()
    }
}
impl Drop for Registration {
    fn drop(&mut self) {
        for window in self.windows.drain(..).rev() {
            let _ = unsafe { RevokeDragDrop(window) };
        }
    }
}

#[implement(IDropTarget)]
struct Target {
    window: usize,
    queue: Queue,
    url: u16,
    accepted: AtomicBool,
}
fn format(id: u16) -> FORMATETC {
    FORMATETC {
        cfFormat: id,
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
        ..Default::default()
    }
}
impl Target {
    fn supported(&self, data: &IDataObject) -> bool {
        [15, self.url, 13]
            .into_iter()
            .filter(|id| *id != 0)
            .any(|id| unsafe { data.QueryGetData(&format(id)) }.is_ok())
    }
    fn items(&self, data: &IDataObject) -> io::Result<Vec<Item>> {
        for id in [15, self.url, 13].into_iter().filter(|id| *id != 0) {
            let Ok(medium) = (unsafe { data.GetData(&format(id)) }) else {
                continue;
            };
            return read_medium(medium, id == 15, id == self.url);
        }
        Err(io::Error::other(
            "Este arrastre no ofrece archivos, texto Unicode o enlaces compatibles.",
        ))
    }
}
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let accepted = data.as_ref().is_some_and(|data| self.supported(data));
        self.accepted.store(accepted, Ordering::Relaxed);
        unsafe {
            if !effect.is_null() {
                *effect = if accepted && effect.read().0 & DROPEFFECT_COPY.0 != 0 {
                    DROPEFFECT_COPY
                } else {
                    DROPEFFECT_NONE
                };
            }
        }
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            if !effect.is_null() {
                *effect = if self.accepted.load(Ordering::Relaxed)
                    && effect.read().0 & DROPEFFECT_COPY.0 != 0
                {
                    DROPEFFECT_COPY
                } else {
                    DROPEFFECT_NONE
                };
            }
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        self.accepted.store(false, Ordering::Relaxed);
        Ok(())
    }
    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        self.accepted.store(false, Ordering::Relaxed);
        if effect.is_null() {
            return Ok(());
        }
        let copy = unsafe { effect.read().0 & DROPEFFECT_COPY.0 != 0 };
        unsafe {
            *effect = DROPEFFECT_NONE;
        }
        if !copy {
            return Ok(());
        }
        let items = data
            .as_ref()
            .map(|data| self.items(data))
            .unwrap_or_else(|| Err(io::Error::other("Arrastre vacío.")));
        let committed = Arc::new(AtomicBool::new(false));
        *self.queue.lock().unwrap() = Some(Request {
            items,
            committed: committed.clone(),
        });
        unsafe {
            SendMessageW(HWND(self.window as *mut _), DROP_MESSAGE, None, None);
        }
        self.queue.lock().unwrap().take();
        if committed.load(Ordering::Acquire) {
            unsafe {
                *effect = DROPEFFECT_COPY;
            }
        }
        Ok(())
    }
}

struct Medium(STGMEDIUM);
impl Drop for Medium {
    fn drop(&mut self) {
        unsafe {
            ReleaseStgMedium(&mut self.0);
        }
    }
}
fn read_medium(medium: STGMEDIUM, files: bool, url: bool) -> io::Result<Vec<Item>> {
    let medium = Medium(medium);
    if medium.0.tymed != TYMED_HGLOBAL.0 as u32 {
        return Err(io::Error::other("Medio de arrastre no compatible."));
    }
    let global = unsafe { medium.0.u.hGlobal };
    let size = unsafe { GlobalSize(global) };
    if size == 0 || size > 1024 * 1024 {
        return Err(io::Error::other(
            "El contenido soltado supera el límite permitido.",
        ));
    }
    if files {
        return crate::shelf_ui::read_drop_files(HDROP(global.0));
    }
    let pointer = unsafe { GlobalLock(global) }.cast::<u8>();
    if pointer.is_null() {
        return Err(io::Error::last_os_error());
    }
    let bytes = unsafe { std::slice::from_raw_parts(pointer, size) }.to_vec();
    let _ = unsafe { GlobalUnlock(global) };
    decode_text(&bytes, url).map(|item| vec![item])
}

pub fn check_registration() -> Result<()> {
    struct Window(HWND);
    impl Drop for Window {
        fn drop(&mut self) {
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }
    let _ole = OleApartment::new()?;
    unsafe {
        let parent = Window(CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!(""),
            WS_POPUP,
            0,
            0,
            100,
            100,
            None,
            None,
            None,
            None,
        )?);
        let mut children = Vec::new();
        for class in [w!("EDIT"), w!("BUTTON"), w!("LISTBOX")] {
            children.push(CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class,
                w!(""),
                WS_CHILD,
                0,
                0,
                20,
                20,
                Some(parent.0),
                None,
                None,
                None,
            )?);
        }
        assert!(!IsWindowVisible(parent.0).as_bool());
        let registration = Registration::new(parent.0, children)?;
        assert!(registration.take().is_none());
        drop(registration);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn medium(bytes: &[u8]) -> STGMEDIUM {
        unsafe {
            let global = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).unwrap();
            let pointer = GlobalLock(global).cast::<u8>();
            assert!(!pointer.is_null());
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer, bytes.len());
            let _ = GlobalUnlock(global);
            STGMEDIUM {
                tymed: TYMED_HGLOBAL.0 as u32,
                u: STGMEDIUM_0 { hGlobal: global },
                ..Default::default()
            }
        }
    }
    #[test]
    fn unicode_storage_medium_becomes_a_saved_link_value() {
        let bytes: Vec<_> = "https://example.com/á"
            .encode_utf16()
            .chain(Some(0))
            .flat_map(u16::to_le_bytes)
            .collect();
        let items = read_medium(medium(&bytes), false, true).unwrap();
        assert_eq!(items[0].value, "https://example.com/á");
    }
    #[test]
    fn ole_file_medium_keeps_original_paths_without_copying_or_dragfinish() {
        let path = "C:\\DynamicBar test\\áñ.txt";
        let mut bytes = vec![0u8; 20];
        bytes[..4].copy_from_slice(&20u32.to_le_bytes());
        bytes[16..20].copy_from_slice(&1u32.to_le_bytes());
        bytes.extend(path.encode_utf16().chain([0, 0]).flat_map(u16::to_le_bytes));
        let items = read_medium(medium(&bytes), true, false).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].value, path);
    }
}
