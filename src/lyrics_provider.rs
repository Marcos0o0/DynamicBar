use dynamicbar_native_preview::lyrics::{Lyrics, Song, query, same_metadata};
use std::{
    collections::VecDeque,
    ffi::c_void,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    Data::Json::JsonObject,
    Win32::{
        Networking::WinHttp::*,
        System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    },
    core::{HSTRING, PCWSTR, w},
};
const CLIENT_NAME: &str = concat!(
    "Nunvi/",
    env!("CARGO_PKG_VERSION"),
    " (+https://marcos.is-a-good.dev/)"
);

#[derive(Clone)]
pub struct Answer {
    pub lyrics: Option<Arc<Lyrics>>,
    pub status: &'static str,
    pub retryable: bool,
}
type SongCache = VecDeque<(String, String, u32, Answer)>;
fn cached(cache: &mut SongCache, song: &Song, force: bool) -> Option<Answer> {
    let matches = |(title, artist, duration, _): &(String, String, u32, Answer)| {
        *title == song.title && *artist == song.artist && *duration == song.duration
    };
    if force {
        cache.retain(|entry| !matches(entry));
        None
    } else {
        cache
            .iter()
            .find(|entry| matches(entry))
            .map(|(_, _, _, answer)| answer.clone())
    }
}
fn remember(cache: &mut SongCache, song: &Song, answer: &Answer) {
    if answer.retryable {
        return;
    }
    cache.push_back((
        song.title.clone(),
        song.artist.clone(),
        song.duration,
        answer.clone(),
    ));
    if cache.len() > 16 {
        cache.pop_front();
    }
}

type Reply = Option<(Song, Answer)>;
struct Request {
    song: Song,
    force: bool,
    revision: u64,
}
fn current_request(stopped: &AtomicBool, latest: &AtomicU64, revision: u64) -> bool {
    !stopped.load(Ordering::Acquire) && latest.load(Ordering::Acquire) == revision
}
fn publish_current(
    output: &Mutex<Reply>,
    stopped: &AtomicBool,
    latest: &AtomicU64,
    request: Request,
    answer: Answer,
) {
    let mut output = output.lock().unwrap();
    if current_request(stopped, latest, request.revision) {
        *output = Some((request.song, answer));
    }
}
pub struct Worker {
    pending: Arc<Mutex<Option<Request>>>,
    reply: Arc<Mutex<Reply>>,
    stopped: Arc<AtomicBool>,
    latest: Arc<AtomicU64>,
    wake: mpsc::SyncSender<()>,
}
impl Worker {
    pub fn new() -> std::io::Result<Self> {
        let pending = Arc::new(Mutex::new(None::<Request>));
        let reply = Arc::new(Mutex::new(None));
        let stopped = Arc::new(AtomicBool::new(false));
        let latest = Arc::new(AtomicU64::new(0));
        let (wake, receiver) = mpsc::sync_channel(1);
        let (input, output, stop) = (pending.clone(), reply.clone(), stopped.clone());
        let revision = latest.clone();
        thread::Builder::new()
            .name("synced-lyrics".into())
            .spawn(move || {
                let apartment = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
                let mut cache: SongCache = VecDeque::new();
                let mut unavailable = false;
                let mut last_request: Option<Instant> = None;
                while receiver.recv().is_ok() && !stop.load(Ordering::Acquire) {
                    loop {
                        if stop.load(Ordering::Acquire) {
                            break;
                        }
                        let Some(request) = input.lock().unwrap().take() else {
                            break;
                        };
                        let song = &request.song;
                        let cached = cached(&mut cache, song, request.force);
                        let answer = if let Some(cached) = cached {
                            cached
                        } else if unavailable || !apartment {
                            Answer {
                                lyrics: None,
                                status: "LRCLIB no disponible en esta sesión",
                                retryable: false,
                            }
                        } else {
                            if let Some(last) = last_request {
                                let wait =
                                    Duration::from_millis(500).saturating_sub(last.elapsed());
                                thread::sleep(wait);
                            }
                            if !current_request(&stop, &revision, request.revision) {
                                continue;
                            }
                            last_request = Some(Instant::now());
                            let (answer, blocked) = fetch(song);
                            unavailable |= blocked;
                            remember(&mut cache, song, &answer);
                            answer
                        };
                        publish_current(&output, &stop, &revision, request, answer);
                    }
                }
                if apartment {
                    unsafe {
                        RoUninitialize();
                    }
                }
            })?;
        Ok(Self {
            pending,
            reply,
            stopped,
            latest,
            wake,
        })
    }
    pub fn request(&self, song: Song) {
        self.enqueue(song, false);
    }
    pub fn retry(&self, song: Song) {
        self.enqueue(song, true);
    }
    fn enqueue(&self, song: Song, force: bool) {
        let mut pending = self.pending.lock().unwrap();
        let revision = self.latest.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        *pending = Some(Request {
            song,
            force,
            revision,
        });
        *self.reply.lock().unwrap() = None;
        drop(pending);
        let _ = self.wake.try_send(());
    }
    pub fn cancel(&self) {
        let mut pending = self.pending.lock().unwrap();
        self.latest.fetch_add(1, Ordering::AcqRel);
        *pending = None;
        *self.reply.lock().unwrap() = None;
    }
    pub fn receive(&self) -> Reply {
        self.reply.lock().unwrap().take()
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        self.cancel();
        let _ = self.wake.try_send(());
        // The bounded network call may finish after close; it owns no window handles or app state.
    }
}

struct Internet(*mut c_void);
impl Internet {
    fn new(raw: *mut c_void) -> windows::core::Result<Self> {
        if raw.is_null() {
            Err(windows::core::Error::from_thread())
        } else {
            Ok(Self(raw))
        }
    }
}
impl Drop for Internet {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}
fn temporary_http_failure(status: u32) -> bool {
    status == 408 || (500..=599).contains(&status) && status != 503
}
fn json_content_type(value: &str) -> bool {
    value
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .eq_ignore_ascii_case("application/json")
}
fn response_failure() -> windows::core::Error {
    windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL)
}
fn fetch(song: &Song) -> (Answer, bool) {
    let result = (|| -> windows::core::Result<(Option<Arc<Lyrics>>, bool)> {
        unsafe {
            let client: Vec<_> = CLIENT_NAME.encode_utf16().chain(Some(0)).collect();
            let session = Internet::new(WinHttpOpen(
                PCWSTR(client.as_ptr()),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                None,
                None,
                0,
            ))?;
            WinHttpSetTimeouts(session.0, 2500, 2500, 2500, 2500)?;
            let connection = Internet::new(WinHttpConnect(session.0, w!("lrclib.net"), 443, 0))?;
            let path: Vec<_> = query(song).encode_utf16().chain(Some(0)).collect();
            let request = Internet::new(WinHttpOpenRequest(
                connection.0,
                w!("GET"),
                PCWSTR(path.as_ptr()),
                None,
                None,
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            ))?;
            WinHttpSetOption(
                Some(request.0),
                WINHTTP_OPTION_REDIRECT_POLICY,
                Some(&WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_le_bytes()),
            )?;
            WinHttpSetOption(
                Some(request.0),
                WINHTTP_OPTION_DISABLE_FEATURE,
                Some(&WINHTTP_DISABLE_COOKIES.to_le_bytes()),
            )?;
            let headers: Vec<_> = "Accept: application/json\r\n".encode_utf16().collect();
            WinHttpSendRequest(request.0, Some(&headers), None, 0, 0, 0)?;
            WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
            let mut status = 0u32;
            let mut len = 4u32;
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                None,
                Some((&mut status as *mut u32).cast()),
                &mut len,
                std::ptr::null_mut(),
            )?;
            // Stop all new network requests this session on throttling or service overload; no retry loop.
            if status == 429 || status == 503 {
                return Ok((None, true));
            }
            if temporary_http_failure(status) {
                return Err(response_failure());
            }
            if status != 200 {
                return Ok((None, false));
            }
            let mut content_type = [0u16; 128];
            let mut size = (content_type.len() * 2) as u32;
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_CONTENT_TYPE,
                None,
                Some(content_type.as_mut_ptr().cast()),
                &mut size,
                std::ptr::null_mut(),
            )?;
            let length = content_type
                .iter()
                .position(|unit| *unit == 0)
                .unwrap_or(content_type.len());
            if !json_content_type(&String::from_utf16_lossy(&content_type[..length])) {
                return Err(response_failure());
            }
            let started = Instant::now();
            let mut bytes = Vec::new();
            loop {
                if started.elapsed() > Duration::from_secs(8) {
                    return Err(response_failure());
                }
                let mut chunk = [0u8; 8192];
                let mut read = 0;
                WinHttpReadData(
                    request.0,
                    chunk.as_mut_ptr().cast(),
                    chunk.len() as u32,
                    &mut read,
                )?;
                if read == 0 {
                    break;
                }
                if bytes.len() + read as usize > 1024 * 1024 {
                    return Ok((None, false));
                }
                bytes.extend_from_slice(&chunk[..read as usize]);
            }
            let json = std::str::from_utf8(&bytes).map_err(|_| response_failure())?;
            let lyrics = parse_response(song, json)?;
            Ok((lyrics.map(Arc::new), false))
        }
    })();
    match result {
        Ok((Some(lyrics), _)) => (
            Answer {
                lyrics: Some(lyrics),
                status: "Letra sincronizada · LRCLIB",
                retryable: false,
            },
            false,
        ),
        Ok((None, blocked)) => (
            Answer {
                lyrics: None,
                status: if blocked {
                    "LRCLIB ocupado · sin reintentos esta sesión"
                } else {
                    "Sin letra sincronizada compatible"
                },
                retryable: false,
            },
            blocked,
        ),
        Err(_) => (
            Answer {
                lyrics: None,
                status: "No se pudo consultar LRCLIB",
                retryable: true,
            },
            false,
        ),
    }
}
fn parse_response(song: &Song, json: &str) -> windows::core::Result<Option<Lyrics>> {
    let object = crate::json::parse(json)?;
    Ok(parse_object(song, &object))
}
fn parse_object(song: &Song, object: &JsonObject) -> Option<Lyrics> {
    if object
        .GetNamedBoolean(&HSTRING::from("instrumental"))
        .ok()?
    {
        return None;
    }
    let title = object
        .GetNamedString(&HSTRING::from("trackName"))
        .ok()?
        .to_string();
    let artist = object
        .GetNamedString(&HSTRING::from("artistName"))
        .ok()?
        .to_string();
    let duration = object.GetNamedNumber(&HSTRING::from("duration")).ok()?;
    if !same_metadata(song, &title, &artist, duration) {
        return None;
    }
    Lyrics::parse(
        &object
            .GetNamedString(&HSTRING::from("syncedLyrics"))
            .ok()?
            .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn superseded_and_cancelled_requests_cannot_publish_a_reply() {
        let (wake, _receiver) = mpsc::sync_channel(1);
        let worker = Worker {
            pending: Arc::new(Mutex::new(None)),
            reply: Arc::new(Mutex::new(None)),
            stopped: Arc::new(AtomicBool::new(false)),
            latest: Arc::new(AtomicU64::new(0)),
            wake,
        };
        let song = |generation| Song {
            generation,
            title: format!("Tema {generation}"),
            artist: "Demo".into(),
            duration: 60,
        };
        let answer = Answer {
            lyrics: None,
            status: "Synthetic",
            retryable: false,
        };
        worker.request(song(1));
        let old = worker.pending.lock().unwrap().take().unwrap();
        worker.request(song(2));
        assert!(!current_request(
            &worker.stopped,
            &worker.latest,
            old.revision
        ));
        publish_current(
            &worker.reply,
            &worker.stopped,
            &worker.latest,
            old,
            answer.clone(),
        );
        assert!(worker.receive().is_none());
        let next = worker.pending.lock().unwrap().take().unwrap();
        assert!(current_request(
            &worker.stopped,
            &worker.latest,
            next.revision
        ));
        publish_current(
            &worker.reply,
            &worker.stopped,
            &worker.latest,
            next,
            answer.clone(),
        );
        assert_eq!(worker.receive().unwrap().0, song(2));
        worker.retry(song(3));
        let cancelled = worker.pending.lock().unwrap().take().unwrap();
        assert!(cancelled.force);
        worker.cancel();
        assert!(!current_request(
            &worker.stopped,
            &worker.latest,
            cancelled.revision
        ));
        publish_current(
            &worker.reply,
            &worker.stopped,
            &worker.latest,
            cancelled,
            answer.clone(),
        );
        assert!(worker.receive().is_none());
        worker.request(song(4));
        worker.cancel();
        assert!(worker.pending.lock().unwrap().is_none());
        worker.request(song(5));
        let valid = worker.pending.lock().unwrap().take().unwrap();
        publish_current(
            &worker.reply,
            &worker.stopped,
            &worker.latest,
            valid,
            answer.clone(),
        );
        worker.request(song(6));
        assert!(
            worker.receive().is_none(),
            "a queued reply is cleared by a newer request"
        );
        let stopped = worker.pending.lock().unwrap().take().unwrap();
        worker.stopped.store(true, Ordering::Release);
        publish_current(
            &worker.reply,
            &worker.stopped,
            &worker.latest,
            stopped,
            answer,
        );
        assert!(worker.receive().is_none());
    }
    #[test]
    fn temporary_http_failures_are_retryable_without_treating_absence_as_an_error() {
        for status in [408, 500, 502, 504, 599] {
            assert!(temporary_http_failure(status));
        }
        for status in [200, 400, 401, 403, 404, 429, 503] {
            assert!(!temporary_http_failure(status));
        }
        assert!(json_content_type("application/json"));
        assert!(json_content_type(" Application/JSON ; charset=utf-8"));
        assert!(!json_content_type("application/json-extra"));
        assert!(!json_content_type("text/html; charset=utf-8"));
        assert!(!json_content_type(""));
    }
    #[test]
    fn manual_retry_bypasses_only_the_selected_song_cache_and_version_is_current() {
        let mut cache = VecDeque::new();
        let song = Song {
            generation: 1,
            title: "Demo".into(),
            artist: "Synthetic".into(),
            duration: 60,
        };
        let answer = Answer {
            lyrics: None,
            status: "Sin letra sincronizada compatible",
            retryable: false,
        };
        remember(&mut cache, &song, &answer);
        let other = Song {
            title: "Otra".into(),
            ..song.clone()
        };
        remember(&mut cache, &other, &answer);
        assert!(cached(&mut cache, &song, false).is_some());
        assert!(cached(&mut cache, &song, true).is_none());
        assert!(cached(&mut cache, &song, false).is_none());
        assert!(cached(&mut cache, &other, false).is_some());
        let synced = Answer {
            lyrics: Some(Arc::new(Lyrics::parse("[00:01.00]Synthetic line").unwrap())),
            ..answer
        };
        remember(&mut cache, &song, &synced);
        assert!(cached(&mut cache, &song, false).unwrap().lyrics.is_some());
        assert!(cached(&mut cache, &song, true).is_none());
        assert!(cached(&mut cache, &other, false).is_some());
        assert!(CLIENT_NAME.contains(env!("CARGO_PKG_VERSION")));
        assert!(CLIENT_NAME.contains("https://marcos.is-a-good.dev/"));
    }
    #[test]
    fn failed_lookup_does_not_poison_the_song_cache() {
        let mut cache = VecDeque::new();
        let song = Song {
            generation: 1,
            title: "Demo".into(),
            artist: "Synthetic".into(),
            duration: 60,
        };
        let failure = Answer {
            lyrics: None,
            status: "No se pudo consultar LRCLIB",
            retryable: true,
        };
        remember(&mut cache, &song, &failure);
        assert!(
            cache.is_empty(),
            "A failed request must not become a cached absence of lyrics"
        );
        let absent = Answer {
            retryable: false,
            status: "Sin letra sincronizada compatible",
            ..failure
        };
        remember(&mut cache, &song, &absent);
        assert_eq!(cache.len(), 1, "Definitive absence can still be cached");
    }

    #[test]
    fn json_requires_synced_content_and_matching_metadata() {
        let _serial = crate::json::TEST_APARTMENTS.lock().unwrap();
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED).unwrap();
        }
        let song = Song {
            generation: 1,
            title: "Demo".into(),
            artist: "Synthetic".into(),
            duration: 60,
        };
        let json = r#"{"trackName":"Demo","artistName":"Synthetic","duration":60,"instrumental":false,"syncedLyrics":"[00:01.00]Synthetic line"}"#;
        assert_eq!(
            parse_response(&song, json)
                .unwrap()
                .unwrap()
                .current(10_000_000),
            Some("Synthetic line")
        );
        let encoded = json.replace(
            "[00:01.00]Synthetic line",
            "\\uFEFF[offset:+500]\\n[00:01.00]Synthetic line",
        );
        let decoded = parse_response(&song, &encoded).unwrap().unwrap();
        assert_eq!(decoded.current(4_999_999), None);
        assert_eq!(decoded.current(5_000_000), Some("Synthetic line"));
        assert!(
            parse_response(&song, &json.replace("false", "true"))
                .unwrap()
                .is_none()
        );
        assert!(
            parse_response(&song, &json.replace("Synthetic\"", "Other\""))
                .unwrap()
                .is_none()
        );
        assert!(
            parse_response(&song, &json.replace(":60", ":90"))
                .unwrap()
                .is_none()
        );
        assert!(parse_response(&song,r#"{"trackName":"Demo","artistName":"Synthetic","duration":60,"instrumental":false,"plainLyrics":"Unsynced","syncedLyrics":null}"#).unwrap().is_none());
        assert!(parse_response(&song, "<html>error</html>").is_err());
        assert!(parse_response(&song, "{\"trackName\":").is_err());
        unsafe {
            RoUninitialize();
        }
    }
    #[test]
    #[ignore = "Explicit network probe with public example metadata; not part of offline tests"]
    fn public_provider_smoke() {
        let _serial = crate::json::TEST_APARTMENTS.lock().unwrap();
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED).unwrap();
        }
        let song = Song {
            generation: 1,
            title: "Never Gonna Give You Up".into(),
            artist: "Rick Astley".into(),
            duration: 213,
        };
        let (answer, blocked) = fetch(&song);
        assert!(!blocked, "Provider throttled the probe");
        assert!(answer.lyrics.is_some(), "{}", answer.status);
        unsafe {
            RoUninitialize();
        }
    }
}
