use std::{
    collections::VecDeque,
    io,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use windows::{
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Storage::Streams::{
        Buffer, DataReader, IBuffer, IRandomAccessStreamWithContentType, InputStreamOptions,
    },
    Win32::{
        Foundation::{HWND, LPARAM, PROPERTYKEY, WPARAM},
        Graphics::Imaging::*,
        Media::Audio::{
            AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, EDataFlow, ERole,
            Endpoints::{
                IAudioEndpointVolume, IAudioEndpointVolumeCallback,
                IAudioEndpointVolumeCallback_Impl,
            },
            IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl,
            MMDeviceEnumerator, eCapture, eCommunications, eMultimedia, eRender,
        },
        System::{
            Com::{CLSCTX_ALL, CLSCTX_INPROC_SERVER, CoCreateInstance},
            WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
        },
        UI::WindowsAndMessaging::{PostMessageW, WM_APP},
    },
    core::{GUID, PCWSTR, Result},
};
use windows_core::{RuntimeType, implement};
use windows_future::{
    AsyncOperationCompletedHandler, AsyncOperationWithProgressCompletedHandler, AsyncStatus,
    IAsyncOperation, IAsyncOperationWithProgress,
};

use dynamicbar_native_preview::playback::{PlaybackClock, TimelineSample, select_source};
use dynamicbar_native_preview::state::{ManagerRetry, bounded_media_text};

pub const MEDIA_MESSAGE: u32 = WM_APP + 1;
const SESSION: u32 = 1 << 0;
const METADATA: u32 = 1 << 1;
const PLAYBACK: u32 = 1 << 2;
const TIMELINE: u32 = 1 << 3;
const DEVICE: u32 = 1 << 4;
const VOLUME: u32 = 1 << 5;
const COMPLETED: u32 = 1 << 6;
const COMMAND: u32 = 1 << 7;
const SET_VOLUME: u32 = 1 << 8;
const STOP: u32 = 1 << 9;
const SELECT_SOURCE: u32 = 1 << 10;
const SET_MUTE: u32 = 1 << 11;
const SET_MICROPHONE: u32 = 1 << 12;
const MAX_ART_BYTES: u32 = 2 * 1024 * 1024;
const ASYNC_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone, PartialEq)]
pub struct Cover {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Clone, Default, PartialEq)]
pub struct Track {
    pub generation: u64,
    pub source_id: String,
    pub title: String,
    pub artist: String,
    pub metadata_ready: bool,
    pub cover: Option<Arc<Cover>>,
    pub playing: bool,
    pub can_toggle: bool,
    pub can_previous: bool,
    pub can_next: bool,
    pub can_seek: bool,
    pub timeline: Option<PlaybackClock>,
}

impl Track {
    pub fn seek_target(&self) -> Option<dynamicbar_native_preview::seek::SeekTarget> {
        let sample = self.timeline.as_ref()?.sample;
        (self.can_seek && self.metadata_ready && sample.end > sample.start).then_some(
            dynamicbar_native_preview::seek::SeekTarget {
                generation: self.generation,
                start: sample.start,
                end: sample.end,
            },
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub id: u64,
    pub label: String,
}

#[derive(Clone, Default, PartialEq)]
pub struct Snapshot {
    pub track: Option<Track>,
    pub volume: Option<u8>,
    pub muted: Option<bool>,
    pub audio_error: bool,
    pub microphone_muted: Option<bool>,
    pub microphone_error: bool,
    pub volume_generation: u64,
    pub sources: Vec<Source>,
    pub preferred_source: Option<Source>,
}

#[derive(Clone, Copy)]
pub enum Action {
    Previous,
    Toggle,
    Next,
    Seek(dynamicbar_native_preview::seek::SeekTarget, u16),
    Skip(dynamicbar_native_preview::seek::SeekTarget, i64),
}

impl Snapshot {
    pub fn demo() -> Self {
        Self {
            track: Some(Track {
                generation: 1,
                source_id: "demo.exe".into(),
                title: "Hora violeta".into(),
                artist: "Audio de demostración".into(),
                metadata_ready: true,
                playing: true,
                can_toggle: true,
                can_previous: true,
                can_next: true,
                can_seek: true,
                timeline: demo_timeline(1_040_000_000, 2_630_000_000, true),
                ..Track::default()
            }),
            volume: Some(62),
            muted: Some(false),
            audio_error: false,
            microphone_muted: Some(false),
            microphone_error: false,
            volume_generation: 0,
            sources: vec![
                Source {
                    id: 1,
                    label: "Demo · reproductor A".into(),
                },
                Source {
                    id: 2,
                    label: "Demo · reproductor B".into(),
                },
            ],
            preferred_source: None,
        }
    }

    pub fn demo_set_microphone(&mut self, generation: u64, value: bool) -> bool {
        if generation != self.volume_generation {
            return false;
        }
        let Some(muted) = self.microphone_muted.as_mut() else {
            return false;
        };
        *muted = value;
        self.microphone_error = false;
        true
    }

    pub fn demo_set_mute(&mut self, generation: u64, value: bool) -> bool {
        if generation != self.volume_generation {
            return false;
        }
        let Some(muted) = self.muted.as_mut() else {
            return false;
        };
        *muted = value;
        self.audio_error = false;
        true
    }

    pub fn demo_action(&mut self, action: Action) {
        let Some(track) = &mut self.track else { return };
        match action {
            Action::Toggle => {
                track.playing = !track.playing;
                if let Some(clock) = &track.timeline {
                    let mut sample = clock.sample;
                    sample.playing = track.playing;
                    track.timeline = PlaybackClock::sync(Some(clock), sample, Instant::now());
                }
            }
            Action::Seek(target, step) => {
                if let Some(position) = target.finish(track.seek_target(), step) {
                    let duration = target.end - target.start;
                    track.timeline =
                        demo_timeline(position - target.start, duration, track.playing);
                }
            }
            Action::Skip(target, delta) => {
                if let Some(position) = skip_position(track, target, delta) {
                    track.timeline = demo_timeline(
                        position - target.start,
                        target.end - target.start,
                        track.playing,
                    );
                }
            }
            Action::Previous | Action::Next => {
                track.generation = track.generation.wrapping_add(1);
                let (title, total) = if track.title == "Hora violeta" {
                    ("Ruido azul", 3_100_000_000)
                } else {
                    ("Hora violeta", 2_630_000_000)
                };
                track.title = title.into();
                track.timeline = demo_timeline(0, total, track.playing);
            }
        }
    }

    pub fn demo_source(&mut self, id: Option<u64>) {
        self.preferred_source = id.and_then(|id| self.sources.iter().find(|s| s.id == id).cloned());
        self.track = Self::demo().track;
        if id == Some(2) {
            self.demo_action(Action::Next);
        }
    }
}

fn demo_timeline(position: i64, end: i64, playing: bool) -> Option<PlaybackClock> {
    PlaybackClock::sync(
        None,
        TimelineSample {
            start: 0,
            end,
            position,
            updated_utc: 1,
            observed_utc: 1,
            playing,
            rate: Some(1.0),
        },
        Instant::now(),
    )
}

struct Signal {
    flags: AtomicU32,
    tx: SyncSender<()>,
}

impl Signal {
    fn notify(&self, flags: u32) {
        self.flags.fetch_or(flags, Ordering::Release);
        let _ = self.tx.try_send(());
    }
}

#[derive(Default)]
struct Commands {
    microphone: Option<(u64, bool)>,
    mute: Option<(u64, bool)>,
    volume: Option<(u64, dynamicbar_native_preview::volume::VolumeChange)>,
    transport: VecDeque<(u64, Action)>,
    source: Option<Option<u64>>,
}

pub struct Worker {
    signal: Arc<Signal>,
    commands: Arc<Mutex<Commands>>,
    published: Arc<Mutex<(Snapshot, bool)>>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    pub fn start(hwnd: HWND) -> io::Result<Self> {
        let (tx, rx) = mpsc::sync_channel(1);
        let signal = Arc::new(Signal {
            flags: AtomicU32::new(0),
            tx,
        });
        let commands = Arc::new(Mutex::new(Commands::default()));
        let published = Arc::new(Mutex::new((Snapshot::default(), false)));
        let thread_signal = Arc::clone(&signal);
        let thread_commands = Arc::clone(&commands);
        let thread_published = Arc::clone(&published);
        // The owner joins this worker before destroying the window.
        let window = hwnd.0 as usize;
        let thread = thread::Builder::new()
            .name("windows-media".into())
            .spawn(move || {
                run_worker(window, thread_signal, rx, thread_commands, thread_published);
            })?;
        Ok(Self {
            signal,
            commands,
            published,
            thread: Some(thread),
        })
    }

    pub fn receive(&self) -> Snapshot {
        let mut published = self.published.lock().unwrap();
        published.1 = false;
        published.0.clone()
    }

    pub fn action(&self, generation: u64, action: Action) {
        let mut commands = self.commands.lock().unwrap();
        if matches!(action, Action::Seek(..)) {
            commands
                .transport
                .retain(|(_, action)| !matches!(action, Action::Seek(..)));
        }
        if commands.transport.len() < 4 {
            commands.transport.push_back((generation, action));
            self.signal.notify(COMMAND);
        }
    }

    pub fn volume(&self, generation: u64, value: u8) {
        self.commands.lock().unwrap().volume = Some((
            generation,
            dynamicbar_native_preview::volume::VolumeChange::absolute(value),
        ));
        self.signal.notify(SET_VOLUME);
    }

    pub fn adjust_volume(&self, generation: u64, delta: i16) {
        let mut commands = self.commands.lock().unwrap();
        let mut change = commands
            .volume
            .filter(|(old, _)| *old == generation)
            .map(|(_, change)| change)
            .unwrap_or_default();
        change.nudge(delta);
        commands.volume = Some((generation, change));
        drop(commands);
        self.signal.notify(SET_VOLUME);
    }

    pub fn set_mute(&self, generation: u64, value: bool) {
        self.commands.lock().unwrap().mute = Some((generation, value));
        self.signal.notify(SET_MUTE);
    }
    pub fn set_microphone(&self, generation: u64, value: bool) {
        self.commands.lock().unwrap().microphone = Some((generation, value));
        self.signal.notify(SET_MICROPHONE);
    }

    pub fn select_source(&self, source: Option<u64>) {
        self.commands.lock().unwrap().source = Some(source);
        self.signal.notify(SELECT_SOURCE);
    }

    pub fn refresh(&self) {
        self.signal.notify(SESSION | PLAYBACK | TIMELINE);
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

fn publish(window: usize, published: &Mutex<(Snapshot, bool)>, state: &Snapshot, force: bool) {
    let mut output = published.lock().unwrap();
    if output.0 != *state || force {
        output.0 = state.clone();
        if !output.1 {
            output.1 = unsafe {
                PostMessageW(
                    Some(HWND(window as *mut _)),
                    MEDIA_MESSAGE,
                    WPARAM(0),
                    LPARAM(0),
                )
                .is_ok()
            };
        }
    }
}

struct Apartment;

impl Apartment {
    fn new() -> Result<Self> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

#[implement(IAudioEndpointVolumeCallback)]
struct VolumeListener(Arc<Signal>);

impl IAudioEndpointVolumeCallback_Impl for VolumeListener_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        self.0.notify(VOLUME);
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct DeviceListener(Arc<Signal>);

impl IMMNotificationClient_Impl for DeviceListener_Impl {
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eMultimedia || flow == eCapture && role == eCommunications {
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

struct Endpoint {
    volume: IAudioEndpointVolume,
    listener: IAudioEndpointVolumeCallback,
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        let _ = unsafe { self.volume.UnregisterControlChangeNotify(&self.listener) };
    }
}

struct Audio {
    enumerator: IMMDeviceEnumerator,
    listener: IMMNotificationClient,
    endpoint: Option<Endpoint>,
    microphone: Option<Endpoint>,
}

impl Audio {
    fn new(signal: &Arc<Signal>) -> Result<Self> {
        let enumerator: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
        let listener: IMMNotificationClient = DeviceListener(Arc::clone(signal)).into();
        unsafe { enumerator.RegisterEndpointNotificationCallback(&listener)? };
        Ok(Self {
            enumerator,
            listener,
            endpoint: None,
            microphone: None,
        })
    }

    fn bind(&mut self, signal: &Arc<Signal>) {
        self.endpoint = None;
        self.microphone = None;
        self.microphone = (|| -> Result<_> {
            let device = unsafe {
                self.enumerator
                    .GetDefaultAudioEndpoint(eCapture, eCommunications)?
            };
            let volume: IAudioEndpointVolume = unsafe { device.Activate(CLSCTX_ALL, None)? };
            let listener: IAudioEndpointVolumeCallback = VolumeListener(Arc::clone(signal)).into();
            unsafe { volume.RegisterControlChangeNotify(&listener)? };
            Ok(Endpoint { volume, listener })
        })()
        .ok();
        self.endpoint = (|| -> Result<_> {
            let device = unsafe {
                self.enumerator
                    .GetDefaultAudioEndpoint(eRender, eMultimedia)?
            };
            let volume: IAudioEndpointVolume = unsafe { device.Activate(CLSCTX_ALL, None)? };
            let listener: IAudioEndpointVolumeCallback = VolumeListener(Arc::clone(signal)).into();
            unsafe { volume.RegisterControlChangeNotify(&listener)? };
            Ok(Endpoint { volume, listener })
        })()
        .ok();
    }

    fn current(&self) -> Option<u8> {
        let volume = unsafe {
            self.endpoint
                .as_ref()?
                .volume
                .GetMasterVolumeLevelScalar()
                .ok()?
        };
        volume
            .is_finite()
            .then(|| (volume.clamp(0.0, 1.0) * 100.0).round() as u8)
    }

    fn muted(&self) -> Option<bool> {
        unsafe {
            self.endpoint
                .as_ref()?
                .volume
                .GetMute()
                .ok()
                .map(|value| value.as_bool())
        }
    }

    fn set_mute(&self, value: bool) -> Result<()> {
        let endpoint = self
            .endpoint
            .as_ref()
            .ok_or_else(windows::core::Error::from_thread)?;
        unsafe { endpoint.volume.SetMute(value, &GUID::zeroed()) }
    }
    fn microphone_muted(&self) -> Option<bool> {
        unsafe {
            self.microphone
                .as_ref()?
                .volume
                .GetMute()
                .ok()
                .map(|v| v.as_bool())
        }
    }
    fn set_microphone(&self, value: bool) -> Result<()> {
        let endpoint = self
            .microphone
            .as_ref()
            .ok_or_else(windows::core::Error::from_thread)?;
        unsafe { endpoint.volume.SetMute(value, &GUID::zeroed()) }
    }

    fn set(&self, value: u8) {
        if let Some(endpoint) = &self.endpoint {
            let _ = unsafe {
                endpoint
                    .volume
                    .SetMasterVolumeLevelScalar(value.min(100) as f32 / 100.0, &GUID::zeroed())
            };
        }
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.endpoint = None;
        self.microphone = None;
        let _ = unsafe {
            self.enumerator
                .UnregisterEndpointNotificationCallback(&self.listener)
        };
    }
}

struct ManagerEvents(Manager, i64, i64);

impl ManagerEvents {
    fn new(manager: Manager, signal: Arc<Signal>) -> Result<Self> {
        let current_signal = Arc::clone(&signal);
        let token = manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            current_signal.notify(SESSION);
            Ok(())
        }))?;
        let sessions = match manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            signal.notify(SESSION);
            Ok(())
        })) {
            Ok(token) => token,
            Err(error) => {
                let _ = manager.RemoveCurrentSessionChanged(token);
                return Err(error);
            }
        };
        Ok(Self(manager, token, sessions))
    }
}

impl Drop for ManagerEvents {
    fn drop(&mut self) {
        let _ = self.0.RemoveCurrentSessionChanged(self.1);
        let _ = self.0.RemoveSessionsChanged(self.2);
    }
}

struct SessionEvents {
    session: Session,
    playback: Option<i64>,
    metadata: Option<i64>,
    timeline: Option<i64>,
}

impl SessionEvents {
    fn new(session: Session, signal: &Arc<Signal>) -> Self {
        let playback_signal = Arc::clone(signal);
        let metadata_signal = Arc::clone(signal);
        let timeline_signal = Arc::clone(signal);
        let playback = session
            .PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                playback_signal.notify(PLAYBACK);
                Ok(())
            }))
            .ok();
        let metadata = session
            .MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                metadata_signal.notify(METADATA);
                Ok(())
            }))
            .ok();
        let timeline = session
            .TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                timeline_signal.notify(TIMELINE);
                Ok(())
            }))
            .ok();
        Self {
            session,
            playback,
            metadata,
            timeline,
        }
    }
}

impl Drop for SessionEvents {
    fn drop(&mut self) {
        if let Some(token) = self.playback.take() {
            let _ = self.session.RemovePlaybackInfoChanged(token);
        }
        if let Some(token) = self.metadata.take() {
            let _ = self.session.RemoveMediaPropertiesChanged(token);
        }
        if let Some(token) = self.timeline.take() {
            let _ = self.session.RemoveTimelinePropertiesChanged(token);
        }
    }
}

struct Pending<T: RuntimeType + 'static> {
    operation: IAsyncOperation<T>,
    deadline: Option<Instant>,
}

impl<T: RuntimeType + 'static> Pending<T> {
    fn new(
        operation: IAsyncOperation<T>,
        signal: &Arc<Signal>,
        timeout: Option<Duration>,
    ) -> Result<Self> {
        let pending = Self {
            operation,
            deadline: timeout.map(|timeout| Instant::now() + timeout),
        };
        let notify = Arc::clone(signal);
        pending
            .operation
            .SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
                notify.notify(COMPLETED);
                Ok(())
            }))?;
        Ok(pending)
    }

    fn finished(&self, now: Instant) -> bool {
        self.deadline.is_some_and(|deadline| now >= deadline)
            || self.operation.Status().ok() != Some(AsyncStatus::Started)
    }

    fn result(&self) -> Option<T> {
        if self.operation.Status().ok() == Some(AsyncStatus::Completed) {
            return self.operation.GetResults().ok();
        }
        None
    }
}

impl<T: RuntimeType + 'static> Drop for Pending<T> {
    fn drop(&mut self) {
        if self.operation.Status().ok() == Some(AsyncStatus::Started) {
            let _ = self.operation.Cancel();
        }
    }
}

struct ThumbnailRead {
    operation: IAsyncOperationWithProgress<IBuffer, u32>,
    deadline: Instant,
    _stream: IRandomAccessStreamWithContentType,
}

impl ThumbnailRead {
    fn start(stream: IRandomAccessStreamWithContentType, signal: &Arc<Signal>) -> Option<Self> {
        let size = u32::try_from(stream.Size().ok()?).ok()?;
        if !(1..=MAX_ART_BYTES).contains(&size) {
            return None;
        }
        let operation = stream
            .ReadAsync(&Buffer::Create(size).ok()?, size, InputStreamOptions::None)
            .ok()?;
        let read = Self {
            operation,
            deadline: Instant::now() + ASYNC_TIMEOUT,
            _stream: stream,
        };
        let notify = Arc::clone(signal);
        read.operation
            .SetCompleted(&AsyncOperationWithProgressCompletedHandler::new(
                move |_, _| {
                    notify.notify(COMPLETED);
                    Ok(())
                },
            ))
            .ok()?;
        Some(read)
    }

    fn cover(&self) -> Option<Cover> {
        if self.operation.Status().ok()? != AsyncStatus::Completed {
            return None;
        }
        let buffer = self.operation.GetResults().ok()?;
        let len = buffer.Length().ok()?;
        if !(1..=MAX_ART_BYTES).contains(&len) {
            return None;
        }
        let mut bytes = vec![0; len as usize];
        DataReader::FromBuffer(&buffer)
            .ok()?
            .ReadBytes(&mut bytes)
            .ok()?;
        decode_cover(&bytes).ok()
    }
}

impl Drop for ThumbnailRead {
    fn drop(&mut self) {
        if self.operation.Status().ok() == Some(AsyncStatus::Started) {
            let _ = self.operation.Cancel();
        }
    }
}

pub(crate) fn cover_from_icon(
    icon: windows::Win32::UI::WindowsAndMessaging::HICON,
) -> Result<Cover> {
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let source = factory.CreateBitmapFromHICON(icon)?;
        let (mut width, mut height) = (0, 0);
        source.GetSize(&mut width, &mut height)?;
        if width == 0 || height == 0 || width.max(height) > 256 {
            return Err(windows::core::Error::from_hresult(
                windows::Win32::Foundation::E_INVALIDARG,
            ));
        }
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &source,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let mut pixels = vec![0; (width * height * 4) as usize];
        converter.CopyPixels(std::ptr::null(), width * 4, &mut pixels)?;
        Ok(Cover {
            width,
            height,
            pixels,
        })
    }
}

pub(crate) fn decode_cover(bytes: &[u8]) -> Result<Cover> {
    // WIC holds a pointer to bytes until its stream is released below.
    unsafe {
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
        let largest = width.max(height);
        if width == 0 || height == 0 || largest > 4096 {
            return Err(windows::core::Error::from_hresult(
                windows::Win32::Foundation::E_INVALIDARG,
            ));
        }
        let bound = largest.min(128);
        let width = (width * bound / largest).max(1);
        let height = (height * bound / largest).max(1);
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(&frame, width, height, WICBitmapInterpolationModeFant)?;
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let mut pixels = vec![0; (width * height * 4) as usize];
        converter.CopyPixels(std::ptr::null(), width * 4, &mut pixels)?;
        Ok(Cover {
            width,
            height,
            pixels,
        })
    }
}

fn clock_source(session: &Session) -> String {
    session
        .SourceAppUserModelId()
        .ok()
        .map(|value| {
            let mut source = bounded_media_text(&value);
            if let Some(separator) = source.find('!') {
                source.truncate(separator);
            }
            source
        })
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "Multimedia de Windows".into())
}

fn update_playback(session: &Session, track: &mut Track) {
    let Ok(info) = session.GetPlaybackInfo() else {
        track.playing = false;
        track.timeline = None;
        track.can_toggle = false;
        track.can_previous = false;
        track.can_next = false;
        track.can_seek = false;
        return;
    };
    track.playing = info.PlaybackStatus().ok() == Some(Status::Playing);
    if let Ok(controls) = info.Controls() {
        track.can_toggle = controls.IsPlayPauseToggleEnabled().unwrap_or(false)
            || if track.playing {
                controls.IsPauseEnabled()
            } else {
                controls.IsPlayEnabled()
            }
            .unwrap_or(false);
        track.can_previous = controls.IsPreviousEnabled().unwrap_or(false);
        track.can_next = controls.IsNextEnabled().unwrap_or(false);
        track.can_seek = controls.IsPlaybackPositionEnabled().unwrap_or(false);
    } else {
        track.can_toggle = false;
        track.can_previous = false;
        track.can_next = false;
        track.can_seek = false;
    }
}

fn timeline(
    session: &Session,
    previous: Option<&PlaybackClock>,
    playing: bool,
) -> Option<PlaybackClock> {
    let value = session.GetTimelineProperties().ok()?;
    let now = Instant::now();
    let utc = i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_nanos()
            / 100,
    )
    .ok()?
    .checked_add(116_444_736_000_000_000)?;
    let rate = session
        .GetPlaybackInfo()
        .ok()
        .and_then(|i| i.PlaybackRate().ok())
        .and_then(|r| r.Value().ok())
        .filter(|r| r.is_finite());
    PlaybackClock::sync(
        previous,
        TimelineSample {
            start: value.StartTime().ok()?.Duration,
            end: value.EndTime().ok()?.Duration,
            position: value.Position().ok()?.Duration,
            updated_utc: value.LastUpdatedTime().ok()?.UniversalTime,
            observed_utc: utc,
            playing,
            rate,
        },
        now,
    )
}

fn start_action(session: &Session, track: &Track, action: Action) -> Option<IAsyncOperation<bool>> {
    match action {
        Action::Skip(target, delta) => {
            session.TryChangePlaybackPositionAsync(skip_position(track, target, delta)?)
        }
        Action::Seek(target, step) => {
            session.TryChangePlaybackPositionAsync(target.finish(track.seek_target(), step)?)
        }
        Action::Previous if track.can_previous => session.TrySkipPreviousAsync(),
        Action::Next if track.can_next => session.TrySkipNextAsync(),
        Action::Toggle if track.can_toggle => {
            let controls = session.GetPlaybackInfo().ok()?.Controls().ok()?;
            if controls.IsPlayPauseToggleEnabled().unwrap_or(false) {
                session.TryTogglePlayPauseAsync()
            } else if track.playing {
                session.TryPauseAsync()
            } else {
                session.TryPlayAsync()
            }
        }
        _ => return None,
    }
    .ok()
}

fn skip_position(
    track: &Track,
    target: dynamicbar_native_preview::seek::SeekTarget,
    delta: i64,
) -> Option<i64> {
    let offset = track.timeline.as_ref()?.position(Instant::now()).0;
    let position = (i128::from(target.start) + i128::from(offset))
        .clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64;
    target.shifted(track.seek_target(), position, delta)
}

#[derive(Default)]
struct Media {
    state: Snapshot,
    generation: u64,
    manager_retry: ManagerRetry,
    manager_start: Option<Pending<Manager>>,
    manager: Option<ManagerEvents>,
    session: Option<SessionEvents>,
    metadata_requested: bool,
    metadata: Option<Pending<Properties>>,
    thumbnail_open: Option<Pending<IRandomAccessStreamWithContentType>>,
    thumbnail_read: Option<ThumbnailRead>,
    command: Option<Pending<bool>>,
    sources: Vec<(u64, Session)>,
    source_serial: u64,
}

impl Media {
    fn reconnect(&mut self, signal: &Arc<Signal>) -> u32 {
        let current = self
            .manager
            .as_ref()
            .and_then(|manager| manager.0.GetCurrentSession().ok());
        let previous = std::mem::take(&mut self.sources);
        if let Some(sessions) = self
            .manager
            .as_ref()
            .and_then(|manager| manager.0.GetSessions().ok())
        {
            for session in sessions {
                let id = previous
                    .iter()
                    .find(|(_, old)| old == &session)
                    .map(|(id, _)| *id)
                    .unwrap_or_else(|| {
                        self.source_serial = self.source_serial.wrapping_add(1).max(1);
                        self.source_serial
                    });
                self.sources.push((id, session));
            }
        }
        self.state.sources = self
            .sources
            .iter()
            .map(|(id, session)| Source {
                id: *id,
                label: clock_source(session),
            })
            .collect();
        let labels = self.state.sources.clone();
        for (index, source) in self.state.sources.iter_mut().enumerate() {
            if labels.iter().filter(|s| s.label == source.label).count() > 1 {
                source.label = format!("{} · sesión {}", source.label, index + 1);
            }
        }
        let current = current.and_then(|current| {
            self.sources
                .iter()
                .find(|(_, s)| *s == current)
                .map(|(id, _)| *id)
        });
        let available: Vec<_> = self.sources.iter().map(|(id, _)| *id).collect();
        let chosen = select_source(
            self.state.preferred_source.as_ref().map(|s| s.id),
            current,
            &available,
        );
        let next = chosen.and_then(|id| {
            self.sources
                .iter()
                .find(|(key, _)| *key == id)
                .map(|(_, s)| s.clone())
        });
        if self.session.as_ref().map(|events| &events.session) == next.as_ref() {
            return 0;
        }
        self.generation = self.generation.wrapping_add(1);
        self.metadata = None;
        self.thumbnail_open = None;
        self.thumbnail_read = None;
        self.command = None;
        self.metadata_requested = false;
        self.session = next.map(|session| SessionEvents::new(session, signal));
        self.state.track = self.session.as_ref().map(|events| Track {
            generation: self.generation,
            source_id: events
                .session
                .SourceAppUserModelId()
                .map(|id| bounded_media_text(&id))
                .unwrap_or_default(),
            title: "Reproducción actual".into(),
            artist: clock_source(&events.session),
            ..Track::default()
        });
        METADATA | PLAYBACK | TIMELINE
    }

    fn deadlines(&self) -> Option<Instant> {
        [
            self.manager_retry.deadline(),
            self.metadata.as_ref().and_then(|p| p.deadline),
            self.thumbnail_open.as_ref().and_then(|p| p.deadline),
            self.thumbnail_read.as_ref().map(|p| p.deadline),
            self.command.as_ref().and_then(|p| p.deadline),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn refresh(&mut self, mut flags: u32, signal: &Arc<Signal>, commands: &Mutex<Commands>) {
        let now = Instant::now();
        if self.manager_start.as_ref().is_some_and(|p| p.finished(now)) {
            self.manager = self
                .manager_start
                .take()
                .and_then(|p| p.result())
                .and_then(|manager| ManagerEvents::new(manager, Arc::clone(signal)).ok());
            if self.manager.is_some() {
                flags |= SESSION;
            } else {
                self.manager_retry.failed(Instant::now());
            }
        }
        if self.manager_retry.start_if_due(now) {
            // Keep a single manager request until completion or shutdown.
            self.manager_start = Manager::RequestAsync()
                .ok()
                .and_then(|operation| Pending::new(operation, signal, None).ok());
            if self.manager_start.is_none() {
                self.manager_retry.failed(Instant::now());
            }
        }
        if flags & SELECT_SOURCE != 0
            && let Some(selection) = commands.lock().unwrap().source.take()
        {
            if let Some(id) = selection {
                if let Some(source) = self.state.sources.iter().find(|s| s.id == id) {
                    self.state.preferred_source = Some(source.clone());
                }
            } else {
                self.state.preferred_source = None;
            }
            flags |= SESSION;
        }
        if flags & SESSION != 0 {
            flags |= self.reconnect(signal);
        }
        let (Some(events), Some(track)) = (&self.session, &mut self.state.track) else {
            commands.lock().unwrap().transport.clear();
            return;
        };

        if self.command.as_ref().is_some_and(|p| p.finished(now)) {
            self.command = None;
            flags |= PLAYBACK | TIMELINE;
        }
        if flags & METADATA != 0 {
            self.metadata = None;
            self.thumbnail_open = None;
            self.thumbnail_read = None;
            track.cover = None;
            track.timeline = None;
            track.title = "Reproducción actual".into();
            track.artist = clock_source(&events.session);
            track.metadata_ready = false;
            self.generation = self.generation.wrapping_add(1);
            track.generation = self.generation;
            flags |= PLAYBACK | TIMELINE;
        }
        if flags & PLAYBACK != 0 {
            update_playback(&events.session, track);
        }
        if flags & (TIMELINE | PLAYBACK) != 0 {
            track.timeline = timeline(&events.session, track.timeline.as_ref(), track.playing);
        }
        while self.command.is_none() {
            let request = commands.lock().unwrap().transport.pop_front();
            let Some((generation, action)) = request else {
                break;
            };
            if generation == track.generation
                && let Some(operation) = start_action(&events.session, track, action)
            {
                self.command = Pending::new(operation, signal, Some(ASYNC_TIMEOUT)).ok();
                break;
            }
        }

        self.metadata_requested |= flags & METADATA != 0;
        if self.metadata.as_ref().is_some_and(|p| p.finished(now))
            && let Some(properties) = self.metadata.take().and_then(|p| p.result())
        {
            let title = properties
                .Title()
                .map(|value| bounded_media_text(&value))
                .unwrap_or_default();
            let artist = properties
                .Artist()
                .map(|value| bounded_media_text(&value))
                .unwrap_or_default();
            let album = properties
                .AlbumTitle()
                .map(|value| bounded_media_text(&value))
                .unwrap_or_default();
            let artist = dynamicbar_native_preview::playback::metadata_artist(
                &title,
                &artist,
                &album,
                &clock_source(&events.session),
            )
            .to_owned();
            track.metadata_ready = !title.trim().is_empty() && !artist.trim().is_empty();
            track.title = if title.trim().is_empty() {
                "Reproducción actual".into()
            } else {
                title
            };
            track.artist = if artist.trim().is_empty() {
                clock_source(&events.session)
            } else {
                artist
            };
            track.cover = None;
            self.thumbnail_read = None;
            self.thumbnail_open = properties
                .Thumbnail()
                .ok()
                .and_then(|thumb| thumb.OpenReadAsync().ok())
                .and_then(|operation| Pending::new(operation, signal, Some(ASYNC_TIMEOUT)).ok());
        }
        if self.metadata_requested && self.metadata.is_none() {
            self.metadata_requested = false;
            self.metadata = events
                .session
                .TryGetMediaPropertiesAsync()
                .ok()
                .and_then(|operation| Pending::new(operation, signal, Some(ASYNC_TIMEOUT)).ok());
        }
        if self
            .thumbnail_open
            .as_ref()
            .is_some_and(|p| p.finished(now))
        {
            self.thumbnail_read = self
                .thumbnail_open
                .take()
                .and_then(|p| p.result())
                .and_then(|stream| ThumbnailRead::start(stream, signal));
        }
        if self.thumbnail_read.as_ref().is_some_and(|read| {
            now >= read.deadline || read.operation.Status().ok() != Some(AsyncStatus::Started)
        }) {
            track.cover = self
                .thumbnail_read
                .take()
                .and_then(|read| read.cover())
                .map(Arc::new);
        }
    }
}

fn run_worker(
    window: usize,
    signal: Arc<Signal>,
    rx: Receiver<()>,
    commands: Arc<Mutex<Commands>>,
    published: Arc<Mutex<(Snapshot, bool)>>,
) {
    let Ok(_apartment) = Apartment::new() else {
        return;
    };
    let mut audio = Audio::new(&signal).ok();
    let mut media = Media::default();
    signal.notify(DEVICE);
    loop {
        if let Some(deadline) = media.deadlines() {
            let _ = rx.recv_timeout(deadline.saturating_duration_since(Instant::now()));
        } else if rx.recv().is_err() {
            break;
        }
        let flags = signal.flags.swap(0, Ordering::AcqRel);
        if flags & STOP != 0 {
            break;
        }
        if let Some(audio) = &mut audio {
            if flags & DEVICE != 0 {
                audio.bind(&signal);
                media.state.audio_error = false;
                media.state.microphone_error = false;
                media.state.volume_generation = media.state.volume_generation.wrapping_add(1);
            }
            if flags & SET_VOLUME != 0 {
                let request = commands.lock().unwrap().volume.take();
                if let Some((generation, change)) = request
                    && generation == media.state.volume_generation
                    && let Some(current) = audio.current()
                {
                    audio.set(change.apply(current));
                }
            }
            if flags & SET_MUTE != 0 {
                let request = commands.lock().unwrap().mute.take();
                if let Some((generation, value)) = request
                    && generation == media.state.volume_generation
                {
                    media.state.audio_error = audio.set_mute(value).is_err();
                }
            }
            if flags & SET_MICROPHONE != 0
                && let Some((generation, value)) = commands.lock().unwrap().microphone.take()
                && generation == media.state.volume_generation
            {
                media.state.microphone_error = audio.set_microphone(value).is_err();
            }
            if flags & (DEVICE | SET_VOLUME | SET_MUTE | SET_MICROPHONE | VOLUME) != 0 {
                media.state.volume = audio.current();
                media.state.muted = audio.muted();
                media.state.microphone_muted = audio.microphone_muted();
            }
        }
        media.refresh(flags, &signal, &commands);
        publish(
            window,
            &published,
            &media.state,
            flags & (SET_VOLUME | SET_MUTE | SET_MICROPHONE) != 0,
        );
    }
}

#[cfg(test)]
mod seek_tests {
    use super::*;
    #[test]
    fn queued_microphone_uses_latest_intent_without_replacing_output_mute() {
        let (tx, _rx) = mpsc::sync_channel(1);
        let worker = Worker {
            signal: Arc::new(Signal {
                flags: AtomicU32::new(0),
                tx,
            }),
            commands: Arc::new(Mutex::new(Commands::default())),
            published: Arc::new(Mutex::new((Snapshot::demo(), false))),
            thread: None,
        };
        worker.set_mute(3, true);
        worker.set_microphone(3, true);
        worker.set_microphone(4, false);
        let queued = worker.commands.lock().unwrap();
        assert_eq!(queued.microphone, Some((4, false)));
        assert_eq!(queued.mute, Some((3, true)));
        assert_ne!(
            worker.signal.flags.load(Ordering::Acquire) & SET_MICROPHONE,
            0
        );
    }
    #[test]
    fn microphone_changes_are_explicit_and_do_not_touch_output_volume() {
        let mut data = Snapshot::demo();
        let volume = data.volume;
        assert!(!data.demo_set_microphone(data.volume_generation + 1, true));
        assert_eq!(data.microphone_muted, Some(false));
        assert!(data.demo_set_microphone(data.volume_generation, true));
        assert_eq!(data.microphone_muted, Some(true));
        assert_eq!(data.volume, volume);
        data.microphone_muted = None;
        assert!(!data.demo_set_microphone(data.volume_generation, false));
    }
    #[test]
    fn mute_retains_volume_and_rejects_an_old_device() {
        let mut data = Snapshot::demo();
        assert!(!data.demo_set_mute(data.volume_generation.wrapping_add(1), true));
        assert_eq!(data.muted, Some(false));
        assert!(data.demo_set_mute(data.volume_generation, true));
        assert_eq!(data.muted, Some(true));
        assert_eq!(data.volume, Some(62));
        assert!(data.demo_set_mute(data.volume_generation, false));
        assert_eq!(data.muted, Some(false));
        data.muted = None;
        assert!(!data.demo_set_mute(data.volume_generation, true));
    }

    #[test]
    fn mute_caption_intent_is_preserved_after_an_external_change() {
        let mut data = Snapshot::demo();
        data.muted = Some(true);
        assert!(data.demo_set_mute(data.volume_generation, true));
        assert_eq!(data.muted, Some(true));
        assert_eq!(data.volume, Some(62));
    }
    #[test]
    fn demo_seek_preserves_pause_and_rejects_stale_song() {
        let mut data = Snapshot::demo();
        data.demo_action(Action::Toggle);
        let target = data.track.as_ref().unwrap().seek_target().unwrap();
        data.demo_action(Action::Seek(target, 500));
        let track = data.track.as_ref().unwrap();
        assert!(!track.playing);
        assert_eq!(
            track.timeline.as_ref().unwrap().position(Instant::now()).0,
            1_315_000_000
        );
        data.demo_action(Action::Next);
        data.demo_action(Action::Seek(target, 900));
        assert_eq!(
            data.track
                .as_ref()
                .unwrap()
                .timeline
                .as_ref()
                .unwrap()
                .position(Instant::now())
                .0,
            0
        );
        data.track.as_mut().unwrap().can_seek = false;
        assert!(data.track.as_ref().unwrap().seek_target().is_none());
    }
    #[test]
    fn skip_ten_repeats_exactly_while_paused_and_rejects_replacement() {
        let mut data = Snapshot::demo();
        data.demo_action(Action::Toggle);
        let target = data.track.as_ref().unwrap().seek_target().unwrap();
        data.demo_action(Action::Seek(target, 0));
        for _ in 0..2 {
            data.demo_action(Action::Skip(target, 100_000_000));
        }
        let track = data.track.as_ref().unwrap();
        assert!(!track.playing);
        assert_eq!(
            track.timeline.as_ref().unwrap().position(Instant::now()).0,
            200_000_000
        );
        data.demo_action(Action::Skip(target, -100_000_000));
        assert_eq!(
            data.track
                .as_ref()
                .unwrap()
                .timeline
                .as_ref()
                .unwrap()
                .position(Instant::now())
                .0,
            100_000_000
        );
        data.demo_action(Action::Next);
        data.demo_action(Action::Skip(target, 100_000_000));
        assert_eq!(
            data.track
                .as_ref()
                .unwrap()
                .timeline
                .as_ref()
                .unwrap()
                .position(Instant::now())
                .0,
            0
        );
        let current = data.track.as_ref().unwrap().seek_target().unwrap();
        data.track.as_mut().unwrap().can_seek = false;
        data.demo_action(Action::Skip(current, 100_000_000));
        assert_eq!(
            data.track
                .as_ref()
                .unwrap()
                .timeline
                .as_ref()
                .unwrap()
                .position(Instant::now())
                .0,
            0
        );
    }
}
