//! Core Audio lives on one MTA worker, only while the mixer is open.
use dynamicbar_native_preview::mixer::{Session, Target, valid_target};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::*,
        Media::Audio::{Endpoints::*, *},
        System::{Com::*, Threading::*},
        UI::WindowsAndMessaging::*,
    },
    core::{AgileReference, BOOL, GUID, Interface, PCWSTR, PWSTR, Result, implement},
};

pub const UPDATED: u32 = WM_APP + 86;
const DIRTY: u32 = 1;
const DEVICE: u32 = 2;
const STOP: u32 = 4;
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub generation: u64,
    pub revision: u64,
    pub device: String,
    pub volume: Option<u8>,
    pub muted: bool,
    pub sessions: Vec<Session>,
    pub error: Option<String>,
}
#[derive(Clone)]
pub enum Change {
    Volume(u8),
    Mute(bool),
}
struct Signal {
    flags: AtomicU32,
    wake: mpsc::SyncSender<()>,
}
impl Signal {
    fn notify(&self, flags: u32) {
        self.flags.fetch_or(flags, Ordering::Release);
        let _ = self.wake.try_send(());
    }
}
pub struct Worker {
    signal: Arc<Signal>,
    commands: Arc<Mutex<Vec<(u64, Target, Change)>>>,
    published: Arc<Mutex<(Snapshot, bool)>>,
    thread: Option<thread::JoinHandle<()>>,
}
impl Worker {
    pub fn new(hwnd: HWND) -> std::io::Result<Self> {
        let (tx, rx) = mpsc::sync_channel(1);
        let signal = Arc::new(Signal {
            flags: AtomicU32::new(0),
            wake: tx,
        });
        let commands = Arc::new(Mutex::new(Vec::new()));
        let published = Arc::new(Mutex::new((Snapshot::default(), false)));
        let (s, c, p) = (signal.clone(), commands.clone(), published.clone());
        let window = hwnd.0 as usize;
        let thread = thread::Builder::new().name("Nunvi mixer".into()).spawn(move || {
            let apartment = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            if apartment.is_err() {
                publish(window, &p, Snapshot {error: Some("No se pudo iniciar el audio de Windows.".into()), ..Default::default()});
                return;
            }
            {
                let mut audio = Audio::new(s.clone()).ok();
                let mut last_error = None;
                let mut revision = 0;
                loop {
                    let flags = s.flags.swap(0, Ordering::AcqRel);
                    if flags & STOP != 0 { break; }
                    if let Some(audio) = audio.as_mut() {
                        audio.refresh(flags & DEVICE != 0);
                        let commands = std::mem::take(&mut *c.lock().unwrap());
                        for (serial, target, change) in commands {
                            if let Err(error) = audio.change(&target, change) { last_error = Some(format!("No se pudo aplicar el cambio ({:08X}). Inténtalo de nuevo.", error.code().0)); }
                            revision = revision.max(serial);
                        }
                        let mut snapshot = audio.snapshot();
                        snapshot.revision = revision;
                        if snapshot.error.is_none() { snapshot.error = last_error.take(); }
                        publish(window, &p, snapshot);
                    } else {
                        publish(window, &p, Snapshot {error: Some("No se pudo conectar con el audio de Windows.".into()), ..Default::default()});
                        audio = Audio::new(s.clone()).ok();
                    }
                    // Safety rescan when an audio driver misses a callback; no idle worker after closing.
                    let _ = rx.recv_timeout(Duration::from_secs(30));
                }
            }
            unsafe { CoUninitialize(); }
        })?;
        Ok(Self {
            signal,
            commands,
            published,
            thread: Some(thread),
        })
    }
    pub fn take(&self) -> Snapshot {
        let mut value = self.published.lock().unwrap();
        value.1 = false;
        value.0.clone()
    }
    pub fn change(&self, serial: u64, target: Target, change: Change) {
        let mut commands = self.commands.lock().unwrap();
        commands.retain(|(_, t, c)| {
            *t != target || std::mem::discriminant(c) != std::mem::discriminant(&change)
        });
        commands.push((serial, target, change));
        drop(commands);
        self.signal.notify(DIRTY);
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.signal.notify(STOP);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
fn publish(window: usize, published: &Mutex<(Snapshot, bool)>, value: Snapshot) {
    let mut state = published.lock().unwrap();
    if state.0 != value {
        state.0 = value;
        if !state.1 {
            state.1 = unsafe {
                PostMessageW(Some(HWND(window as *mut _)), UPDATED, WPARAM(0), LPARAM(0)).is_ok()
            };
        }
    }
}
#[implement(IAudioEndpointVolumeCallback)]
struct VolumeListener(Arc<Signal>);
impl IAudioEndpointVolumeCallback_Impl for VolumeListener_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        self.0.notify(DIRTY);
        Ok(())
    }
}
#[implement(IMMNotificationClient)]
struct DeviceListener(Arc<Signal>);
impl IMMNotificationClient_Impl for DeviceListener_Impl {
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eMultimedia {
            self.0.notify(DEVICE);
        }
        Ok(())
    }
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.0.notify(DEVICE);
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        self.0.notify(DEVICE);
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        self.0.notify(DEVICE);
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}
#[implement(IAudioSessionEvents)]
struct SessionListener(Arc<Signal>);
impl IAudioSessionEvents_Impl for SessionListener_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        self.0.notify(DIRTY);
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> {
        self.0.notify(DIRTY);
        Ok(())
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnStateChanged(&self, _: AudioSessionState) -> Result<()> {
        self.0.notify(DIRTY);
        Ok(())
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> {
        self.0.notify(DIRTY);
        Ok(())
    }
}
type Pending = Arc<Mutex<Vec<AgileReference<IAudioSessionControl>>>>;
#[implement(IAudioSessionNotification)]
struct Created(Arc<Signal>, Pending);
impl IAudioSessionNotification_Impl for Created_Impl {
    fn OnSessionCreated(&self, session: windows_core::Ref<IAudioSessionControl>) -> Result<()> {
        if let Some(session) = session.as_ref() {
            self.1.lock().unwrap().push(AgileReference::new(session)?);
        }
        self.0.notify(DIRTY);
        Ok(())
    }
}
struct LiveSession {
    control: IAudioSessionControl2,
    volume: ISimpleAudioVolume,
    listener: IAudioSessionEvents,
    info: Session,
}
impl Drop for LiveSession {
    fn drop(&mut self) {
        let _ = unsafe {
            self.control
                .UnregisterAudioSessionNotification(&self.listener)
        };
    }
}
struct Endpoint {
    id: String,
    name: String,
    master: IAudioEndpointVolume,
    volume_listener: IAudioEndpointVolumeCallback,
    manager: IAudioSessionManager2,
    created: IAudioSessionNotification,
    pending: Pending,
    sessions: Vec<LiveSession>,
}
impl Drop for Endpoint {
    fn drop(&mut self) {
        unsafe {
            let _ = self
                .master
                .UnregisterControlChangeNotify(&self.volume_listener);
            let _ = self.manager.UnregisterSessionNotification(&self.created);
        }
    }
}
struct Audio {
    enumerator: IMMDeviceEnumerator,
    listener: IMMNotificationClient,
    signal: Arc<Signal>,
    endpoint: Option<Endpoint>,
    generation: u64,
}
impl Drop for Audio {
    fn drop(&mut self) {
        self.endpoint = None;
        let _ = unsafe {
            self.enumerator
                .UnregisterEndpointNotificationCallback(&self.listener)
        };
    }
}
impl Audio {
    fn new(signal: Arc<Signal>) -> Result<Self> {
        let enumerator: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
        let listener: IMMNotificationClient = DeviceListener(signal.clone()).into();
        unsafe {
            enumerator.RegisterEndpointNotificationCallback(&listener)?;
        }
        Ok(Self {
            enumerator,
            listener,
            signal,
            endpoint: None,
            generation: 0,
        })
    }
    fn refresh(&mut self, device_event: bool) {
        let device = unsafe {
            self.enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
        }
        .ok();
        let id = device
            .as_ref()
            .and_then(|d| unsafe { d.GetId() }.ok())
            .map(owned_string);
        if device_event
            || id.as_deref() != self.endpoint.as_ref().map(|e| e.id.as_str())
            || self.endpoint.is_none()
        {
            self.generation = self.generation.wrapping_add(1);
            self.endpoint = None;
            self.endpoint = (|| -> Result<_> {
                let device = device.ok_or_else(windows::core::Error::from_thread)?;
                let master: IAudioEndpointVolume = unsafe { device.Activate(CLSCTX_ALL, None)? };
                let manager: IAudioSessionManager2 = unsafe { device.Activate(CLSCTX_ALL, None)? };
                let pending: Pending = Arc::default();
                let created: IAudioSessionNotification =
                    Created(self.signal.clone(), pending.clone()).into();
                let volume_listener: IAudioEndpointVolumeCallback =
                    VolumeListener(self.signal.clone()).into();
                // Build the guard before registering, so partial initialization unregisters too.
                let endpoint = Endpoint {
                    id: id.unwrap_or_default(),
                    name: device_name(&device)
                        .unwrap_or_else(|| "Salida predeterminada de Windows".into()),
                    master,
                    manager,
                    created,
                    volume_listener,
                    pending,
                    sessions: vec![],
                };
                unsafe {
                    endpoint
                        .master
                        .RegisterControlChangeNotify(&endpoint.volume_listener)?;
                    endpoint
                        .manager
                        .RegisterSessionNotification(&endpoint.created)?;
                }
                Ok(endpoint)
            })()
            .ok();
        }
        if let Some(endpoint) = &mut self.endpoint {
            // The enumerator alone can miss sessions delivered by OnSessionCreated.
            let pending = std::mem::take(&mut *endpoint.pending.lock().unwrap());
            let mut controls: Vec<_> = pending
                .into_iter()
                .filter_map(|v| v.resolve().ok())
                .collect();
            if let Ok(enumerator) = unsafe { endpoint.manager.GetSessionEnumerator() } {
                for i in 0..unsafe { enumerator.GetCount() }.unwrap_or(0) {
                    if let Ok(session) = unsafe { enumerator.GetSession(i) } {
                        controls.push(session);
                    }
                }
            }
            endpoint.sessions.retain(|s| {
                unsafe { s.control.GetState() }.is_ok_and(|state| state != AudioSessionStateExpired)
            });
            for control in controls {
                let _ = (|| -> Result<()> {
                    let control: IAudioSessionControl2 = control.cast()?;
                    if unsafe { control.GetState()? } == AudioSessionStateExpired {
                        return Ok(());
                    }
                    let id = owned_string(unsafe { control.GetSessionInstanceIdentifier()? });
                    if endpoint.sessions.iter().any(|s| s.info.id == id) {
                        return Ok(());
                    }
                    let volume = control.cast::<ISimpleAudioVolume>()?;
                    let listener: IAudioSessionEvents = SessionListener(self.signal.clone()).into();
                    let info = describe(&control, id)?;
                    unsafe {
                        control.RegisterAudioSessionNotification(&listener)?;
                    }
                    endpoint.sessions.push(LiveSession {
                        control,
                        volume,
                        listener,
                        info,
                    });
                    Ok(())
                })();
            }
        }
    }
    fn snapshot(&self) -> Snapshot {
        let mut snapshot = Snapshot {
            generation: self.generation,
            ..Default::default()
        };
        let Some(endpoint) = &self.endpoint else {
            snapshot.error = Some(
                "No hay una salida de audio disponible. Conecta tus altavoces o auriculares."
                    .into(),
            );
            return snapshot;
        };
        snapshot.volume = unsafe { endpoint.master.GetMasterVolumeLevelScalar() }
            .ok()
            .and_then(percent);
        snapshot.device = endpoint.name.clone();
        snapshot.muted = unsafe { endpoint.master.GetMute() }.is_ok_and(|v| v.as_bool());
        for session in &endpoint.sessions {
            if let (Ok(level), Ok(muted)) =
                unsafe { (session.volume.GetMasterVolume(), session.volume.GetMute()) }
                && let Some(volume) = percent(level)
            {
                let mut info = session.info.clone();
                info.volume = volume;
                info.muted = muted.as_bool();
                snapshot.sessions.push(info);
            }
        }
        snapshot
    }
    fn change(&self, target: &Target, change: Change) -> Result<()> {
        let Some(endpoint) = &self.endpoint else {
            return Ok(());
        };
        let live: Vec<_> = endpoint
            .sessions
            .iter()
            .map(|s| s.info.id.clone())
            .collect();
        if !valid_target(target, self.generation, &live) {
            return Ok(());
        }
        unsafe {
            if target.ids.is_empty() {
                return match change {
                    Change::Volume(v) => endpoint
                        .master
                        .SetMasterVolumeLevelScalar(v.min(100) as f32 / 100.0, &GUID::zeroed()),
                    Change::Mute(v) => endpoint.master.SetMute(v, &GUID::zeroed()),
                };
            }
            for session in endpoint
                .sessions
                .iter()
                .filter(|s| target.ids.contains(&s.info.id))
            {
                match change {
                    Change::Volume(v) => session
                        .volume
                        .SetMasterVolume(v.min(100) as f32 / 100.0, &GUID::zeroed())?,
                    Change::Mute(v) => session.volume.SetMute(v, &GUID::zeroed())?,
                }
            }
        }
        Ok(())
    }
}
fn percent(value: f32) -> Option<u8> {
    value
        .is_finite()
        .then(|| (value.clamp(0.0, 1.0) * 100.0).round() as u8)
}
fn owned_string(value: PWSTR) -> String {
    let result = unsafe { value.to_string() }.unwrap_or_default();
    unsafe {
        CoTaskMemFree(Some(value.0.cast()));
    }
    result
}
fn describe(control: &IAudioSessionControl2, id: String) -> Result<Session> {
    let pid = unsafe { control.GetProcessId()? };
    let system = unsafe { control.IsSystemSoundsSession() }.0 == 0;
    let path = if !system { process_path(pid) } else { None };
    let display = unsafe { control.GetDisplayName() }
        .ok()
        .map(owned_string)
        .unwrap_or_default();
    let stem = path
        .as_ref()
        .and_then(|p| p.file_stem())
        .map(|s| s.to_string_lossy().into_owned());
    let name = if system {
        "Sonidos del sistema".into()
    } else {
        match stem.as_deref().map(str::to_lowercase).as_deref() {
            Some("msedge") => "Microsoft Edge".into(),
            Some("chrome") => "Google Chrome".into(),
            Some("firefox") => "Firefox".into(),
            Some("spotify") => "Spotify".into(),
            Some("discord") => "Discord".into(),
            _ if !display.is_empty() && !display.starts_with('@') => display
                .chars()
                .filter(|c| !c.is_control())
                .take(120)
                .collect(),
            _ => stem.unwrap_or_else(|| format!("Aplicación {pid}")),
        }
    };
    let app = if system {
        "system".into()
    } else {
        path.as_ref()
            .map(|p| p.to_string_lossy().to_lowercase())
            .unwrap_or_else(|| format!("pid:{pid}"))
    };
    Ok(Session {
        id,
        app,
        name,
        path,
        volume: 0,
        muted: false,
    })
}
fn process_path(pid: u32) -> Option<PathBuf> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut value = vec![0u16; 32768];
        let mut len = value.len() as u32;
        let result = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(value.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        result
            .ok()
            .map(|_| PathBuf::from(String::from_utf16_lossy(&value[..len as usize])))
    }
}

fn device_name(device: &IMMDevice) -> Option<String> {
    use windows::Win32::System::Com::StructuredStorage::{
        PropVariantClear, PropVariantToStringAlloc,
    };
    let key = PROPERTYKEY {
        fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
        pid: 14,
    };
    unsafe {
        let store = device.OpenPropertyStore(STGM_READ).ok()?;
        let mut value = store.GetValue(&key).ok()?;
        let text = PropVariantToStringAlloc(&value).ok().map(owned_string);
        let _ = PropVariantClear(&mut value);
        text.filter(|s| !s.is_empty())
    }
}
