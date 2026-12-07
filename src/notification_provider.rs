use dynamicbar_native_preview::notifications::Notice;
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    Foundation::TypedEventHandler,
    UI::Notifications::{
        KnownNotificationBindings,
        Management::{UserNotificationListener, UserNotificationListenerAccessStatus},
        NotificationKinds, UserNotificationChangedEventArgs,
    },
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
        UI::WindowsAndMessaging::{PostMessageW, WM_APP},
    },
    core::Result,
};
use windows_future::AsyncStatus;

type LogoCache = VecDeque<(String, Option<Arc<crate::media::Cover>>)>;
static LOGOS: std::sync::OnceLock<Mutex<LogoCache>> = std::sync::OnceLock::new();
pub fn logo(id: &str) -> Option<Arc<crate::media::Cover>> {
    LOGOS
        .get()?
        .lock()
        .ok()?
        .iter()
        .find(|(key, _)| key == id)?
        .1
        .clone()
}
pub fn clear_logos() {
    if let Some(cache) = LOGOS.get()
        && let Ok(mut cache) = cache.lock()
    {
        cache.clear();
    }
}
pub fn check_logo_cache() {
    let initialized = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
    let icon = unsafe {
        windows::Win32::UI::WindowsAndMessaging::LoadIconW(
            None,
            windows::Win32::UI::WindowsAndMessaging::IDI_APPLICATION,
        )
    }
    .unwrap();
    let cover = crate::media::cover_from_icon(icon).unwrap();
    assert!(
        cover.width > 0
            && cover.height > 0
            && cover.pixels.len() == (cover.width * cover.height * 4) as usize
    );
    if initialized {
        unsafe {
            RoUninitialize();
        }
    }
    clear_logos();
    let cover = Arc::new(crate::media::Cover {
        width: 2,
        height: 2,
        pixels: [0, 80, 120, 128].repeat(4),
    });
    LOGOS
        .get_or_init(|| Mutex::new(VecDeque::new()))
        .lock()
        .unwrap()
        .push_back(("synthetic-logo".into(), Some(cover.clone())));
    assert!(Arc::ptr_eq(&logo("synthetic-logo").unwrap(), &cover));
    assert!(logo("missing-app").is_none());
    clear_logos();
    assert!(logo("synthetic-logo").is_none());
}
fn shell_logo(id: &str) -> Option<crate::media::Cover> {
    use windows::Win32::{
        System::Com::CoTaskMemFree,
        UI::{Shell::*, WindowsAndMessaging::DestroyIcon},
    };
    let name: Vec<_> = format!("shell:AppsFolder\\{id}")
        .encode_utf16()
        .chain(Some(0))
        .collect();
    unsafe {
        let mut pidl = std::ptr::null_mut();
        if SHParseDisplayName(
            windows::core::PCWSTR(name.as_ptr()),
            None,
            &mut pidl,
            0,
            None,
        )
        .is_err()
        {
            return None;
        }
        let mut info = SHFILEINFOW::default();
        let found = SHGetFileInfoW(
            windows::core::PCWSTR(pidl.cast()),
            windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut info),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_PIDL | SHGFI_ICON | SHGFI_LARGEICON,
        );
        CoTaskMemFree(Some(pidl.cast()));
        if found == 0 || info.hIcon.is_invalid() {
            return None;
        }
        let result = crate::media::cover_from_icon(info.hIcon).ok();
        let _ = DestroyIcon(info.hIcon);
        result
    }
}

fn normalized_logo(cover: crate::media::Cover) -> Option<crate::media::Cover> {
    let (side, pixels) = dynamicbar_native_preview::visual::notification_icon(
        cover.width,
        cover.height,
        &cover.pixels,
    )?;
    Some(crate::media::Cover {
        width: side,
        height: side,
        pixels,
    })
}

fn remember_logo(id: &str, info: &windows::ApplicationModel::AppDisplayInfo, stop: &AtomicBool) {
    let cache = LOGOS.get_or_init(|| Mutex::new(VecDeque::new()));
    if cache.lock().unwrap().iter().any(|(key, _)| key == id) {
        return;
    }
    let loaded = (|| -> Result<crate::media::Cover> {
        use windows::{
            Foundation::Size,
            Storage::Streams::{Buffer, DataReader, InputStreamOptions},
        };
        let deadline = Instant::now() + Duration::from_millis(350);
        let timed_out = || stop.load(Ordering::Acquire) || Instant::now() >= deadline;
        let reference = info.GetLogo(Size {
            Width: 128.0,
            Height: 128.0,
        })?;
        let open = reference.OpenReadAsync()?;
        while open.Status()? == AsyncStatus::Started {
            if timed_out() {
                let _ = open.Cancel();
                return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                    0x800705b4u32 as i32,
                )));
            }
            thread::sleep(Duration::from_millis(10));
        }
        let stream = open.GetResults()?;
        let size = stream.Size()?;
        if size == 0 || size > 512 * 1024 {
            return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                0x80070057u32 as i32,
            )));
        }
        let read = stream.ReadAsync(
            &Buffer::Create(size as u32)?,
            size as u32,
            InputStreamOptions::None,
        )?;
        while read.Status()? == AsyncStatus::Started {
            if timed_out() {
                let _ = read.Cancel();
                return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                    0x800705b4u32 as i32,
                )));
            }
            thread::sleep(Duration::from_millis(10));
        }
        let buffer = read.GetResults()?;
        let mut bytes = vec![0; buffer.Length()? as usize];
        DataReader::FromBuffer(&buffer)?.ReadBytes(&mut bytes)?;
        crate::media::decode_cover(&bytes)
    })()
    .ok()
    .and_then(normalized_logo)
    .or_else(|| {
        if stop.load(Ordering::Acquire) {
            None
        } else {
            shell_logo(id).and_then(normalized_logo)
        }
    })
    .map(Arc::new);
    let mut cache = cache.lock().unwrap();
    if cache.len() == 32 {
        cache.pop_front();
    }
    cache.push_back((id.into(), loaded));
}

pub const MESSAGE: u32 = WM_APP + 60;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Installation {
    Packaged,
    Portable,
    Unavailable,
}
impl Installation {
    pub fn problem(self) -> Option<&'static str> {
        match self {
            // Unpackaged Windows may allow polling even when event registration is unavailable.
            Self::Packaged | Self::Portable => None,
            Self::Unavailable => Some("No se pudo comprobar la instalación. Vuelve a intentar."),
        }
    }
}
fn classify_installation(result: Result<()>) -> Installation {
    match result {
        Ok(()) => Installation::Packaged,
        Err(error)
            if error.code()
                == windows::core::HRESULT::from_win32(
                    windows::Win32::Foundation::APPMODEL_ERROR_NO_PACKAGE.0,
                ) =>
        {
            Installation::Portable
        }
        Err(_) => Installation::Unavailable,
    }
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentPackageFullName(length: *mut u32, name: *mut u16) -> i32;
}
pub fn installation() -> Installation {
    // Identity-only preflight works before WinRT initialization and never requests permission.
    let mut length = 0;
    let code = unsafe { GetCurrentPackageFullName(&mut length, std::ptr::null_mut()) } as u32;
    let result = if code == windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER.0 && length > 0 {
        Ok(())
    } else {
        Err(windows::core::Error::from_hresult(if code == 0 {
            windows::core::HRESULT(0x80004005u32 as i32)
        } else {
            windows::core::HRESULT::from_win32(code)
        }))
    };
    classify_installation(result)
}
pub struct Update {
    pub items: Vec<Notice>,
    pub status: &'static str,
    pub available: bool,
}
struct Subscription {
    listener: UserNotificationListener,
    token: Option<i64>,
}
impl Drop for Subscription {
    fn drop(&mut self) {
        if let Some(token) = self.token {
            let _ = self.listener.RemoveNotificationChanged(token);
        }
    }
}
pub struct Worker {
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
    update: Arc<Mutex<VecDeque<Update>>>,
    wake: mpsc::SyncSender<()>,
}
impl Worker {
    // Called only after explicit activation and Allowed on the UI thread.
    pub fn start(owner: HWND) -> std::io::Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let update = Arc::new(Mutex::new(VecDeque::new()));
        let (wake, rx) = mpsc::sync_channel(1);
        let event = wake.clone();
        let quit = stop.clone();
        let shared = update.clone();
        let hwnd = owner.0 as usize;
        let worker=thread::Builder::new().name("dynamicbar-notifications".into()).spawn(move || {
            if unsafe {RoInitialize(RO_INIT_MULTITHREADED)}.is_err() {publish(&shared,hwnd,Update{items:vec![],status:"No se pudo iniciar el acceso a Windows. Vuelve a activar para reintentar.",available:false});return;}
            let result=(|| -> Result<()> {
                let listener=UserNotificationListener::Current()?;
                let handler=TypedEventHandler::<UserNotificationListener,UserNotificationChangedEventArgs>::new(move |_,_| {let _=event.try_send(());Ok(())});
                let token=listener.NotificationChanged(&handler).ok();
                let _subscription=Subscription{listener:listener.clone(),token};
                let mut first=true;
                while !quit.load(Ordering::Acquire) {
                    if !first {
                        // Permission revocation is checked even if Windows sends no change event.
                        let wait=if token.is_some(){Duration::from_secs(30)}else{Duration::from_secs(3)};
                        let _=rx.recv_timeout(wait);
                    }
                    if quit.load(Ordering::Acquire){break;}
                    if listener.GetAccessStatus()? != UserNotificationListenerAccessStatus::Allowed {
                        publish(&shared,hwnd,Update {items:vec![],status:"Permiso revocado · activa el acceso desde Windows",available:false});break;
                    }
                    let items=fetch(&listener,&quit)?;
                    first=false;
                    publish(&shared,hwnd,Update {items,status:"Recibiendo solo avisos nuevos · historial de esta sesión",available:true});
                }
                Ok(())
            })();
            if result.is_err() && !quit.load(Ordering::Acquire) {publish(&shared,hwnd,Update {items:vec![],status:"No se pudieron consultar los avisos. Pausa y vuelve a activar para reintentar.",available:false});}
            unsafe {RoUninitialize();}
        })?;
        Ok(Self {
            stop,
            thread: Some(worker),
            update,
            wake,
        })
    }
    pub fn take(&self) -> Option<Update> {
        self.update.lock().ok()?.pop_front()
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = self.wake.try_send(());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
fn enqueue(queue: &mut VecDeque<Update>, update: Update) {
    if queue.len() == 2 {
        queue.pop_back();
    }
    queue.push_back(update);
}
fn publish(shared: &Mutex<VecDeque<Update>>, hwnd: usize, update: Update) {
    if let Ok(mut slot) = shared.lock() {
        enqueue(&mut slot, update);
    }
    let _ = unsafe { PostMessageW(Some(HWND(hwnd as *mut _)), MESSAGE, WPARAM(0), LPARAM(0)) };
}
fn fetch(listener: &UserNotificationListener, stop: &AtomicBool) -> Result<Vec<Notice>> {
    let operation = listener.GetNotificationsAsync(NotificationKinds::Toast)?;
    let until = Instant::now() + Duration::from_secs(5);
    while operation.Status()? == AsyncStatus::Started {
        if stop.load(Ordering::Acquire) || Instant::now() >= until {
            let _ = operation.Cancel();
            return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                0x800705b4u32 as i32,
            )));
        }
        thread::sleep(Duration::from_millis(40));
    }
    let items = operation.GetResults()?;
    let mut found = vec![];
    let logo_budget = Instant::now() + Duration::from_millis(700);
    for index in 0..items.Size()?.min(512) {
        if stop.load(Ordering::Acquire) {
            break;
        }
        let parsed = (|| -> Result<Notice> {
            let item = items.GetAt(index)?;
            let app = item.AppInfo()?;
            let texts = item
                .Notification()?
                .Visual()?
                .GetBinding(&KnownNotificationBindings::ToastGeneric()?)?
                .GetTextElements()?;
            let title = if texts.Size()? > 0 {
                texts
                    .GetAt(0)?
                    .Text()?
                    .to_string_lossy()
                    .chars()
                    .take(160)
                    .collect()
            } else {
                String::new()
            };
            let parts = (1..texts.Size()?.min(8))
                .filter_map(|i| texts.GetAt(i).ok()?.Text().ok())
                .map(|text| text.to_string_lossy());
            let body = dynamicbar_native_preview::notifications::bounded_body(parts);
            let app_id: String = app
                .AppUserModelId()?
                .to_string_lossy()
                .chars()
                .take(256)
                .collect();
            // Local logos only, fetched on the worker; no requests or decoding on the paint thread.
            if Instant::now() < logo_budget
                && let Ok(info) = app.DisplayInfo()
            {
                remember_logo(&app_id, &info, stop);
            }
            Ok(Notice {
                id: item.Id()?,
                created: item.CreationTime()?.UniversalTime,
                app_id,
                app: app
                    .DisplayInfo()?
                    .DisplayName()?
                    .to_string_lossy()
                    .chars()
                    .take(100)
                    .collect(),
                title,
                body,
            })
        })();
        if let Ok(notice) = parsed {
            found.push(notice);
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn installation_preflight_distinguishes_missing_identity_from_other_failures() {
        use windows::{
            Win32::Foundation::APPMODEL_ERROR_NO_PACKAGE,
            core::{Error, HRESULT},
        };
        assert_eq!(classify_installation(Ok(())), Installation::Packaged);
        assert_eq!(
            classify_installation(Err(Error::from_hresult(HRESULT::from_win32(
                APPMODEL_ERROR_NO_PACKAGE.0
            )))),
            Installation::Portable
        );
        assert_eq!(
            classify_installation(Err(Error::from_hresult(HRESULT(0x80004005u32 as i32)))),
            Installation::Unavailable
        );
        assert!(Installation::Packaged.problem().is_none());
        assert!(Installation::Portable.problem().is_none());
        assert!(Installation::Unavailable.problem().is_some());
    }
    #[test]
    fn first_snapshot_is_preserved_until_the_ui_consumes_it() {
        let mut queue = VecDeque::new();
        for status in ["baseline", "middle", "latest"] {
            enqueue(
                &mut queue,
                Update {
                    items: vec![],
                    status,
                    available: true,
                },
            );
        }
        assert_eq!(queue.len(), 2);
        assert_eq!(queue.pop_front().unwrap().status, "baseline");
        assert_eq!(queue.pop_front().unwrap().status, "latest");
    }
}
