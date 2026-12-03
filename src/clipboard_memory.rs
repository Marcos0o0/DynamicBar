use windows::{
    Win32::{
        Foundation::*,
        System::{DataExchange::SetClipboardData, Memory::*},
    },
    core::{Error, Result},
};

/// Frees prepared data unless SetClipboardData has transferred ownership to Windows.
pub struct Memory(Option<HGLOBAL>);
impl Memory {
    pub fn new(bytes: &[u8]) -> Result<Self> {
        unsafe {
            if bytes.is_empty() {
                return Err(Error::from_hresult(E_INVALIDARG));
            }
            let memory = Self(Some(GlobalAlloc(GMEM_MOVEABLE, bytes.len())?));
            let ptr = GlobalLock(memory.0.unwrap()).cast::<u8>();
            if ptr.is_null() {
                return Err(Error::from_thread());
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
            let _ = GlobalUnlock(memory.0.unwrap());
            Ok(memory)
        }
    }
    pub fn submit(&mut self, format: u32) -> Result<()> {
        unsafe {
            let memory = self.0.ok_or_else(|| Error::from_hresult(E_UNEXPECTED))?;
            SetClipboardData(format, Some(HANDLE(memory.0)))?;
            self.0 = None;
            Ok(())
        }
    }
}
impl Drop for Memory {
    fn drop(&mut self) {
        if let Some(memory) = self.0.take() {
            let _ = unsafe { GlobalFree(Some(memory)) };
        }
    }
}
