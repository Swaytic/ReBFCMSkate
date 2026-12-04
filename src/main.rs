// ReBFCM Skate - licensed under the GNU General Public License v3.0 (see LICENSE.txt).
// The bundled Firefox runtime (assets/firefox.tar.xz) is Mozilla Firefox, licensed under the
// Mozilla Public License 2.0 (see LICENSE-Firefox.txt).

// No console window in release builds (only has an effect on Windows).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Self-contained launcher for the archived Shopify BFCM 2026 skate game.
//! Everything is inside this binary: the game files and a trimmed Firefox runtime.
//! On first run Firefox is unpacked to bfcm-skate-data/ next to the exe; the game is
//! served from memory on 127.0.0.1 and shown in a single game window (a tiny Gecko app
//! started with `firefox.exe -app`, no browser UI) that is blocked from reaching the internet.
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::OnceLock;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;

include!(concat!(env!("OUT_DIR"), "/files.rs"));

/// The only online server this game uses (fixed, no setting can change it).
const SERVER: &str = "https://server.rebfcmskate.workers.dev";
const SERVER_HOST: &str = "server.rebfcmskate.workers.dev";

/// The unpacked Firefox folder this copy runs (its game window belongs to a firefox.exe in there).
static FIREFOX_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Keys while tabbed out: while another window has focus, only the riding keys (W A S D, the arrows, Space,
/// Backspace) are read and streamed to this copy's own game page, so the skater still rides. Nothing else is read.
#[cfg(windows)]
mod tabbed_out_keys {
    use std::os::windows::ffi::OsStringExt;
    type Handle = *mut std::ffi::c_void;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetAsyncKeyState(vkey: i32) -> i16;
        fn GetForegroundWindow() -> Handle;
        fn GetWindowThreadProcessId(hwnd: Handle, pid: *mut u32) -> u32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn QueryFullProcessImageNameW(process: Handle, flags: u32, name: *mut u16, len: *mut u32) -> i32;
        fn CloseHandle(h: Handle) -> i32;
    }
    /// Same order as the page's list (bgkeys.js): W A S D, Up Down Left Right, Space, Backspace.
    const VKEYS: [i32; 10] = [0x57, 0x41, 0x53, 0x44, 0x26, 0x28, 0x25, 0x27, 0x20, 0x08];

    fn process_path(pid: u32) -> Option<String> {
        unsafe {
            let h = OpenProcess(0x1000, 0, pid); // PROCESS_QUERY_LIMITED_INFORMATION
            if h.is_null() { return None; }
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
            CloseHandle(h);
            if ok == 0 { return None; }
            Some(std::ffi::OsString::from_wide(&buf[..len as usize]).to_string_lossy().to_lowercase())
        }
    }

    pub struct Watch { dirs: Vec<String>, pid: u32, ours: bool }
    impl Watch {
        pub fn new(dir: Option<&std::path::PathBuf>) -> Self {
            let mut dirs = Vec::new();
            if let Some(d) = dir {
                let canon = std::fs::canonicalize(d).map(|c| c.to_string_lossy().trim_start_matches(r"\\?\").to_string());
                for p in [Ok(d.to_string_lossy().to_string()), canon].into_iter().flatten() {
                    dirs.push(format!("{}\\", p.trim_end_matches('\\').to_lowercase()));
                }
            }
            Watch { dirs, pid: u32::MAX, ours: true }
        }
        /// "f" while this copy's game window has focus (or nothing has), otherwise the held riding keys as a bit mask.
        pub fn state(&mut self) -> String {
            let pid = unsafe {
                let w = GetForegroundWindow();
                let mut p = 0u32;
                if !w.is_null() { GetWindowThreadProcessId(w, &mut p); }
                p
            };
            if pid != self.pid {
                self.pid = pid;
                self.ours = self.dirs.is_empty() || process_path(pid).map_or(false, |p| self.dirs.iter().any(|d| p.starts_with(d.as_str())));
            }
            if pid == 0 || self.ours { return "f".into(); }
            let mut m = 0u32;
            for (i, vk) in VKEYS.iter().enumerate() {
                if unsafe { GetAsyncKeyState(*vk) } as u16 & 0x8000 != 0 { m |= 1 << i; }
            }
            m.to_string()
        }
    }
}
#[cfg(not(windows))]
mod tabbed_out_keys {
    pub struct Watch;
    impl Watch {
        pub fn new(_: Option<&std::path::PathBuf>) -> Self { Watch }
        pub fn state(&mut self) -> String { "f".into() }
    }
}

fn table() -> &'static HashMap<&'static str, &'static [u8]> {
    static T: OnceLock<HashMap<&str, &[u8]>> = OnceLock::new();
    T.get_or_init(|| FILES.iter().copied().collect())
}

fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript",
        "css" => "text/css",
        "json" => "application/json",
        "wasm" => "application/wasm",
        "glb" => "model/gltf-binary",
        "ktx2" => "image/ktx2",
        "webp" => "image/webp",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "webm" => "audio/webm",
        "m4a" => "audio/mp4",
        "mp4" => "video/mp4",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn handle(mut s: TcpStream) -> std::io::Result<()> {
    let mut reader = BufReader::new(s.try_clone()?);
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 { return Ok(()); }
        let mut parts = line.split_whitespace();
        let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
        let mut range: Option<String> = None;
        let mut content_len = 0usize;
        let mut host = String::new();
        loop {
            let mut h = String::new();
            if reader.read_line(&mut h)? == 0 || h == "\r\n" || h == "\n" { break; }
            if let Some((k, v)) = h.split_once(':') {
                if k.eq_ignore_ascii_case("range") { range = Some(v.trim().to_string()); }
                if k.eq_ignore_ascii_case("content-length") { content_len = v.trim().parse().unwrap_or(0); }
                if k.eq_ignore_ascii_case("host") { host = v.trim().to_string(); }
            }
        }
        let path = target.split(['?', '#']).next().unwrap_or("/");
        // Local JSON save: GET returns it, POST replaces it.
        if path == "/__save" {
            let save = save_path();
            let (status, body): (&str, Vec<u8>) = match method {
                "POST" if content_len <= 16 << 20 => {
                    let mut buf = vec![0u8; content_len];
                    reader.read_exact(&mut buf)?;
                    if looks_like_json_object(&buf) && write_atomic(&save, &buf).is_ok() { ("204 No Content", vec![]) } else { ("400 Bad Request", vec![]) }
                }
                "GET" | "HEAD" => match fs::read(&save) {
                    Ok(b) => ("200 OK", b),
                    Err(_) => ("404 Not Found", vec![]),
                },
                _ => ("405 Method Not Allowed", vec![]),
            };
            write!(s, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\r\n", body.len())?;
            if method != "HEAD" { s.write_all(&body)?; }
            s.flush()?;
            continue;
        }
        // Keys while tabbed out, streamed to this copy's own page only (event stream; ends when the page goes).
        if path == "/__keys" {
            if host != format!("127.0.0.1:{}", s.local_addr()?.port()) {
                write!(s, "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
                s.flush()?;
                return Ok(());
            }
            write!(s, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\n\r\nretry: 1000\n\n")?;
            s.flush()?;
            let mut watch = tabbed_out_keys::Watch::new(FIREFOX_DIR.get());
            let (mut last, mut sent) = (String::new(), std::time::Instant::now());
            loop {
                let st = watch.state();
                if st != last || sent.elapsed() >= std::time::Duration::from_secs(10) {
                    write!(s, "data: {st}\n\n")?;
                    s.flush()?;
                    last = st;
                    sent = std::time::Instant::now();
                }
                std::thread::sleep(std::time::Duration::from_millis(8));
            }
        }
        // "Create multiplayer room": rooms always run on the fixed server.
        if path == "/__host" {
            let (status, body) = match method {
                "POST" => match {
                    let mut buf = vec![0u8; content_len.min(64)];
                    reader.read_exact(&mut buf)?;
                    let code: String = String::from_utf8_lossy(&buf).chars().filter(|c| c.is_ascii_alphanumeric()).take(16).collect();
                    host_start(&code)
                } {
                    Ok(j) => ("200 OK", j),
                    Err(e) => ("500 Internal Server Error", format!("{{\"error\":{:?}}}", e)),
                },
                _ => ("405 Method Not Allowed", String::new()),
            };
            write!(s, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\r\n", body.len())?;
            s.write_all(body.as_bytes())?;
            s.flush()?;
            continue;
        }
        // Server browser: the page asks where the Cloudflare lobby is.
        if path == "/__cloud" {
            let (status, body) = ("200 OK", SERVER.to_string());
            write!(s, "HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\r\n{body}", body.len())?;
            s.flush()?;
            continue;
        }
        // A join link opened while this copy runs: the new process hands it over here; the page picks it up.
        if path == "/__join" {
            if method == "POST" && content_len <= 1024 {
                let mut buf = vec![0u8; content_len];
                reader.read_exact(&mut buf)?;
                let q = String::from_utf8_lossy(&buf).to_string();
                if q.starts_with(&format!("?server=wss://{SERVER_HOST}/ws")) { *PENDING_JOIN.lock().unwrap() = Some(q); }
                write!(s, "HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nCache-Control: no-store\r\n\r\n")?;
            } else {
                let q = PENDING_JOIN.lock().unwrap().take().unwrap_or_default();
                write!(s, "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\r\n{q}", q.len())?;
            }
            s.flush()?;
            continue;
        }
        // Host pressed Leave: nothing runs on this PC, the server closes empty rooms itself.
        if path == "/__leave" && method == "POST" {
            write!(s, "HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nCache-Control: no-store\r\n\r\n")?;
            s.flush()?;
            continue;
        }
        // SPA fallback: /skate and any unknown route get the page itself.
        let (key, body) = match table().get_key_value(path) {
            Some((k, b)) => (*k, *b),
            None => ("/index.html", table()["/index.html"]),
        };
        // Minimal single-range support so media elements can seek.
        let (status, slice, extra) = match range.as_deref().and_then(|r| r.strip_prefix("bytes=")).and_then(|r| r.split_once('-')) {
            Some((a, b)) if !body.is_empty() => {
                let len = body.len();
                let start: usize = a.parse().unwrap_or(0).min(len - 1);
                let end: usize = b.parse().unwrap_or(len - 1).min(len - 1).max(start);
                ("206 Partial Content", &body[start..=end], format!("Content-Range: bytes {start}-{end}/{len}\r\n"))
            }
            _ => ("200 OK", body, String::new()),
        };
        write!(s, "HTTP/1.1 {status}\r\nContent-Type: {}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\n{extra}Cache-Control: no-cache\r\n\r\n", mime(key), slice.len())?;
        if method != "HEAD" { s.write_all(slice)?; }
        s.flush()?;
    }
}


// Fixed ports so the game's saves (stored per origin) survive restarts.
const PORTS: [u16; 4] = [48765, 48766, 48767, 48768];

const FIREFOX_EXE: &str = "firefox.exe";

/// Everything the launcher writes (unpacked Chromium, its profile, the JSON save)
/// lives in bfcm-skate-data/ next to the executable, so the game is portable.
/// Falls back to the temp folder if the executable's folder isn't writable.
fn app_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let beside = std::env::current_exe().ok()
            .and_then(|p| p.parent().map(|d| d.join("bfcm-skate-data")));
        if let Some(d) = beside {
            let probe = d.join(".write-test");
            if fs::create_dir_all(&d).is_ok() && fs::write(&probe, b"").is_ok() {
                let _ = fs::remove_file(probe);
                return d;
            }
        }
        std::env::temp_dir().join("bfcm-skate-data")
    }).clone()
}

fn save_path() -> PathBuf { app_dir().join("save.json") }

/// Cheap sanity check that the body is a JSON object (no JSON crate needed).
fn looks_like_json_object(b: &[u8]) -> bool {
    let t = std::str::from_utf8(b).map(str::trim).unwrap_or("");
    t.starts_with('{') && t.ends_with('}')
}

fn write_atomic(path: &PathBuf, data: &[u8]) -> std::io::Result<()> {
    if let Some(d) = path.parent() { fs::create_dir_all(d)?; }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, data)?;
    fs::rename(&tmp, path)
}

/// Unpack the embedded Firefox runtime once per build of it; reuse it afterwards.
fn ensure_firefox() -> std::io::Result<PathBuf> {
    let dir = app_dir().join(format!("firefox-{FIREFOX_ID}"));
    if dir.join(".complete").exists() && dir.join(FIREFOX_EXE).exists() {
        return Ok(dir);
    }
    let tmp = app_dir().join(format!("firefox-{FIREFOX_ID}.partial"));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp)?;
    tar::Archive::new(xz2::read::XzDecoder::new(FIREFOX)).unpack(&tmp)?;
    fs::write(tmp.join(".complete"), b"")?;
    let _ = fs::remove_dir_all(&dir);
    fs::rename(&tmp, &dir)?;
    // Drop unpacked copies left by older builds.
    if let Ok(entries) = fs::read_dir(app_dir()) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with("firefox-") && e.path() != dir {
                let _ = fs::remove_dir_all(e.path());
            }
        }
    }
    Ok(dir)
}

#[cfg(windows)]
fn hidden(c: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    c.creation_flags(0x0800_0000) // CREATE_NO_WINDOW
}
#[cfg(not(windows))]
fn hidden(c: &mut Command) -> &mut Command { c }

static PENDING_JOIN: Mutex<Option<String>> = Mutex::new(None);

/// If this copy is already running (its port is in running-port.txt), give it the join link and return true.
fn forward_join(query: &str) -> bool {
    let Ok(port) = fs::read_to_string(app_dir().join("running-port.txt")) else { return false };
    let Ok(port) = port.trim().parse::<u16>() else { return false };
    let Ok(mut c) = TcpStream::connect(("127.0.0.1", port)) else { return false };
    let _ = c.set_read_timeout(Some(std::time::Duration::from_secs(3)));
    if write!(c, "POST /__join HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{query}", query.len()).is_err() { return false; }
    let mut r = String::new();
    let _ = c.read_to_string(&mut r);
    r.starts_with("HTTP/1.1 204")
}

fn host_start(code: &str) -> Result<String, String> {
    let server = format!("wss://{SERVER_HOST}/ws");
    Ok(format!("{{\"server\":\"{server}\",\"share\":\"{SERVER}\",\"code\":\"{code}\"}}"))
}

/// bfcm-skate://join?host=server.rebfcmskate.workers.dev&code=ABC  ->  game URL query (only the fixed server is accepted).
fn join_query(arg: &str) -> Option<String> {
    let q = arg.strip_prefix("bfcm-skate://")?.split_once('?')?.1;
    let mut host = String::new();
    let mut code = String::new();
    for kv in q.split('&') {
        match kv.split_once('=') {
            Some(("host", v)) => host = v.chars().filter(|c| c.is_ascii_alphanumeric() || ".-:".contains(*c)).collect(),
            Some(("code", v)) => code = v.chars().filter(|c| c.is_ascii_alphanumeric()).take(16).collect(),
            _ => {}
        }
    }
    if host != SERVER_HOST { return None; }
    Some(format!("?server=wss://{SERVER_HOST}/ws&share={SERVER}{}", if code.is_empty() { String::new() } else { format!("&code={code}") }))
}

/// So a friend's "Open in BFCM Skate" button opens this exe (per user, no admin rights needed).
fn register_link_type() {
    let Ok(exe) = std::env::current_exe() else { return };
    let cmd = format!("\"{}\" \"%1\"", exe.display());
    let k = r"HKCU\Software\Classes\bfcm-skate";
    for args in [
        vec!["add", k, "/ve", "/d", "URL:ReBFCM Skate", "/f"],
        vec!["add", k, "/v", "URL Protocol", "/d", "", "/f"],
        vec!["add", &format!(r"{k}\shell\open\command"), "/ve", "/d", &cmd, "/f"],
    ] {
        let _ = hidden(Command::new("reg.exe").args(&args).stdout(Stdio::null()).stderr(Stdio::null())).status();
    }
}

fn fail(msg: &str) -> ! {
    eprintln!("{msg}");
    let _ = fs::create_dir_all(app_dir());
    let _ = fs::write(app_dir().join("last-error.txt"), msg);
    std::process::exit(1);
}

fn main() {
    let listener = PORTS.iter().find_map(|p| TcpListener::bind(("127.0.0.1", *p)).ok())
        .unwrap_or_else(|| fail("could not open a local port (48765-48768 all in use)"));
    let query = std::env::args().nth(1).and_then(|a| join_query(&a)).unwrap_or_default();
    if !query.is_empty() && forward_join(&query) { return; }
    let url = format!("http://127.0.0.1:{}/skate{query}", listener.local_addr().unwrap().port());
    std::thread::spawn(register_link_type);
    let port_file = app_dir().join("running-port.txt");
    let _ = fs::create_dir_all(app_dir());
    let _ = fs::write(&port_file, listener.local_addr().unwrap().port().to_string());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || { let _ = handle(stream); });
        }
    });

    let firefox = ensure_firefox().unwrap_or_else(|e| fail(&format!("could not unpack the bundled Firefox: {e}")));
    let _ = FIREFOX_DIR.set(firefox.clone());
    let profile = app_dir().join("profile-firefox");
    let _ = fs::create_dir_all(&profile);
    // Online play goes only to the fixed server (everything else stays blocked); WebSocket only.
    // A covered or unfocused game window keeps running at full speed (keys while tabbed out).
    let _ = fs::write(profile.join("user.js"), "user_pref(\"network.proxy.no_proxies_on\", \"127.0.0.1,server.rebfcmskate.workers.dev\");\nuser_pref(\"network.webtransport.enabled\", false);\nuser_pref(\"network.http.http3.enable\", false);\nuser_pref(\"dom.events.testing.asyncClipboard\", true);\nuser_pref(\"widget.windows.window_occlusion_tracking.enabled\", false);\nuser_pref(\"dom.ipc.processPriorityManager.backgroundUsesEcoQoS\", false);\n");

    // `-app` must come first. The game window, its prefs (offline lockdown, no browser input)
    // and its only key (F11) live in firefox/skate/. `-wait-for-browser` keeps this process
    // alive until the window closes (firefox.exe otherwise hands off to a child and returns).
    let status = Command::new(firefox.join(FIREFOX_EXE))
        .arg("-app")
        .arg(firefox.join("skate").join("application.ini"))
        .args(["-wait-for-browser", "-no-remote", "-profile"])
        .arg(&profile)
        .arg(&url)
        .env("MOZ_CRASHREPORTER_DISABLE", "1")
        .env_remove("MOZ_FORCE_DISABLE_E10S")
        .status()
        .unwrap_or_else(|e| fail(&format!("could not start the bundled Firefox: {e}")));
    let _ = fs::remove_file(&port_file);
    std::process::exit(status.code().unwrap_or(0));
}
