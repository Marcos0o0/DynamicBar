use dynamicbar_native_preview::update_watch::{FIRST_CHECK, NEXT_CHECK, Watch};
use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Condvar, Mutex, mpsc},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

pub const MESSAGE: u32 = WM_APP + 90;
const CORE: &str = include_str!("../updates/core.ps1");
const PROBE: &str = include_str!("../updates/probe.ps1");
const POLL: Duration = Duration::from_millis(100);
// The HTTP request has its own 15-second deadline; allow PowerShell startup too.
const PROCESS_TIMEOUT: Duration = Duration::from_secs(20);

pub fn installed() -> bool {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        return false;
    };
    let target = PathBuf::from(local).join("Programs/DynamicBarNative/DynamicBar.exe");
    std::env::current_exe()
        .is_ok_and(|exe| exe.as_os_str().eq_ignore_ascii_case(target.as_os_str()))
}

#[derive(Default)]
struct State {
    stop: bool,
    pending: Option<String>,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    child: Mutex<Option<Child>>,
    wake: Condvar,
}

impl Shared {
    fn stopped(&self) -> bool {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).stop
    }

    fn wait(&self, delay: Duration) -> bool {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let (state, _) = self
            .wake
            .wait_timeout_while(guard, delay, |s| !s.stop)
            .unwrap_or_else(|e| e.into_inner());
        !state.stop
    }
}

pub struct Checker {
    shared: Arc<Shared>,
    done: mpsc::Receiver<()>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Checker {
    // The UI starts this only for the installed app, outside demo/self-check modes.
    pub fn new(hwnd: HWND) -> io::Result<Self> {
        let root = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LocalAppData unavailable"))?
            .join("DynamicBarNativePreview/updates");
        let powershell = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Windows unavailable"))?
            .join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let shared = Arc::new(Shared::default());
        let worker = shared.clone();
        let owner = hwnd.0 as usize;
        let (finished, done) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("nunvi-update-check".into())
            .spawn(move || {
                let mut watch = Watch::new(env!("CARGO_PKG_VERSION"));
                let mut delay = FIRST_CHECK;
                while worker.wait(delay) {
                    if let Some(output) = probe(&root, &powershell, &worker)
                        && let Some(version) = watch.accept(&output)
                    {
                        let mut state = worker.state.lock().unwrap_or_else(|e| e.into_inner());
                        if state.stop {
                            break;
                        }
                        state.pending = Some(version);
                        // Holding the short state lock prevents posting after Checker::drop.
                        let _ = unsafe {
                            PostMessageW(Some(HWND(owner as *mut _)), MESSAGE, WPARAM(0), LPARAM(0))
                        };
                    }
                    delay = NEXT_CHECK;
                }
                let _ = finished.send(());
            })?;
        Ok(Self {
            shared,
            done,
            thread: Some(thread),
        })
    }

    pub fn take(&self) -> Option<String> {
        self.shared
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pending
            .take()
    }
}

impl Drop for Checker {
    fn drop(&mut self) {
        {
            let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            state.stop = true;
            state.pending = None;
        }
        if let Some(child) = self
            .shared
            .child
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_mut()
        {
            let _ = child.kill();
        }
        self.shared.wake.notify_all();
        // Allow prompt cleanup, but never wait indefinitely for process exit or disk IO.
        let _ = self.done.recv_timeout(Duration::from_millis(100));
        if self
            .thread
            .as_ref()
            .is_some_and(|thread| thread.is_finished())
        {
            let _ = self.thread.take().unwrap().join();
        }
    }
}

struct Helper {
    path: PathBuf,
    files: Vec<&'static str>,
}

impl Helper {
    fn new(root: &Path) -> io::Result<Self> {
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos();
        let path = root.join(format!("probe-{}-{suffix}", std::process::id()));
        fs::create_dir_all(root)?;
        fs::create_dir(&path)?;
        let mut helper = Self {
            path,
            files: Vec::new(),
        };
        helper.write("core.ps1", CORE)?;
        helper.write("probe.ps1", PROBE)?;
        Ok(helper)
    }

    fn write(&mut self, name: &'static str, text: &str) -> io::Result<()> {
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(self.path.join(name))?;
        self.files.push(name);
        // Windows PowerShell 5.1 needs a UTF-8 BOM.
        file.write_all(b"\xef\xbb\xbf")?;
        file.write_all(text.as_bytes())
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        for name in &self.files {
            let _ = fs::remove_file(self.path.join(name));
        }
        let _ = fs::remove_dir(&self.path);
    }
}

fn probe(root: &Path, powershell: &Path, shared: &Shared) -> Option<String> {
    // Metadata only: the secret is decrypted solely inside the short-lived helper.
    let metadata = fs::metadata(root.join("access.bin")).ok()?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > 4096 || shared.stopped() {
        return None;
    }
    let helper = Helper::new(root).ok()?;
    if shared.stopped() {
        return None;
    }
    {
        // Serialize creation with Drop so no child can be launched after cancellation.
        let mut child = shared.child.lock().unwrap_or_else(|e| e.into_inner());
        if shared.stopped() {
            return None;
        }
        *child = Some(
            Command::new(powershell)
                .args([
                    "-NoLogo",
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-WindowStyle",
                    "Hidden",
                    "-File",
                ])
                .arg(helper.path.join("probe.ps1"))
                .arg("-CurrentVersion")
                .arg(env!("CARGO_PKG_VERSION"))
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .creation_flags(0x08000000) // CREATE_NO_WINDOW
                .spawn()
                .ok()?,
        );
    }
    let started = Instant::now();
    loop {
        if shared.stopped() || started.elapsed() >= PROCESS_TIMEOUT {
            stop_child(shared);
            return None;
        }
        let status = {
            let mut child = shared.child.lock().unwrap_or_else(|e| e.into_inner());
            child.as_mut()?.try_wait()
        };
        match status {
            Ok(Some(status)) => {
                let mut child = shared
                    .child
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .take()?;
                if !status.success() {
                    return None;
                }
                let mut bytes = Vec::with_capacity(64);
                child.stdout.take()?.take(64).read_to_end(&mut bytes).ok()?;
                if bytes.len() == 64 || !bytes.is_ascii() {
                    return None;
                }
                return String::from_utf8(bytes).ok();
            }
            Ok(None) => {
                shared.wait(POLL);
            }
            Err(_) => {
                stop_child(shared);
                return None;
            }
        }
    }
}

fn stop_child(shared: &Shared) {
    let child = shared
        .child
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    if let Some(mut child) = child {
        let _ = child.kill();
        let _ = child.wait();
    }
}
