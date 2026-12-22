//! The recovery's pages mirrored into a computer's browser: an HTTP server
//! that hands out the last frame the panel showed as a PNG, and takes back
//! the clicks and keys typed on the page it serves.
//!
//! Nothing is handed out and nothing acts without the token the server was
//! started with: the recovery's own controls are behind this page, and the
//! network it is reached over is one the phone joined with others on it.
//! The token goes into the URL the advanced page shows, and every request
//! carries it back.
//!
//! A picture is made only while a browser waits for one: drawing a whole
//! screen as a PNG takes long, so the pages are told to draw one through
//! [`Server::wanted`] alone, and nothing at all is done while nobody looks.

use anyhow::{Context, Result};
use std::fs::File;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How long a browser waits for the next picture before it is told the
/// pages have not drawn one.
const FRAME_WAIT: Duration = Duration::from_secs(5);

/// How long after its last request a browser is still taken to be looking,
/// which keeps the phone awake.
const WATCHING: Duration = Duration::from_secs(5);

/// The longest body a request may carry; nothing reads one, it is only
/// taken off the connection so that the browser is not left writing.
const BODY_MAX: usize = 8192;

/// How long the page's shell is waited on for something to say before the
/// page is told it has nothing.
const SHELL_WAIT: Duration = Duration::from_millis(1200);

/// A button of the page, as the phone's own keys are named.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Back,
    Power,
    VolumeUp,
    VolumeDown,
}

/// What a finger on the picture does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Down,
    Move,
    Up,
}

/// What a browser asked the pages to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    /// A finger at `(x, y)`, in the screen's own pixels.
    Touch { phase: Phase, x: f32, y: f32 },
    Button(Button),
    /// Text typed on the browser's keyboard: a line feed is return, a
    /// backspace takes one character away.
    Type(String),
}

/// A token for one run: eight small letters, taken from the kernel's random
/// source, to be typed into a browser by hand.
pub fn token() -> String {
    let mut bytes = [0u8; 4];
    if File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes)).is_err() {
        // A phone whose random source is not there falls back on the clock,
        // which is another run's by the time it is asked again.
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.subsec_nanos() ^ d.as_secs() as u32).unwrap_or(0);
        bytes = nanos.to_le_bytes();
    }
    hex::encode(bytes)
}

/// A server running on `port` up, taking requests that carry `token`.
pub struct Server {
    port: u16,
    stop: Arc<AtomicBool>,
    shared: Arc<Shared>,
    /// Readable while a browser asked for something, drained by
    /// [`Server::take`] wherever the loop is woken by it.
    wake: UnixStream,
}

impl Server {
    /// Take the first free port from `port` up, and listen on it.
    pub fn start(token: impl Into<String>, port: u16) -> Result<Server> {
        let mut chosen = None;
        for port in port..port.saturating_add(16) {
            match TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)) {
                Ok(listener) => {
                    chosen = Some(listener);
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => continue,
                Err(e) => return Err(e).with_context(|| format!("listen on port {port}")),
            }
        }
        let listener = chosen.context("no free port to listen on")?;
        let port = listener.local_addr()?.port();
        let (wake, waker) = UnixStream::pair().context("open the mirror's wake channel")?;
        wake.set_nonblocking(true).context("make the mirror's wake channel not block")?;
        let stop = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Shared {
            token: token.into(),
            frame: Mutex::new(Shot::default()),
            shown: Condvar::new(),
            input: Mutex::new(Vec::new()),
            waiting: AtomicUsize::new(0),
            heard: Mutex::new(None),
            waker: Mutex::new(waker),
            term: Mutex::new(None),
        });
        {
            let (stop, shared) = (stop.clone(), shared.clone());
            let listener = listener.try_clone().context("clone the listener")?;
            thread::Builder::new()
                .name("mirror".into())
                .spawn(move || accept_loop(listener, shared, stop))
                .context("start the mirror thread")?;
        }
        Ok(Server { port, stop, shared, wake })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// The token every request is held to.
    pub fn token(&self) -> &str {
        &self.shared.token
    }

    /// Readable while a browser asked for something, so that the loop
    /// answers it at once rather than when the next of its own wakes come.
    pub fn fd(&self) -> RawFd {
        self.wake.as_raw_fd()
    }

    /// What browsers asked the pages to do since the last call, in the
    /// order they asked.
    pub fn take(&self) -> Vec<Input> {
        let mut buf = [0u8; 64];
        // Emptied before the queue is read: a byte written after this stays
        // for the next wait, and one emptied here was written after its
        // input was queued.
        let mut wake = &self.wake;
        while wake.read(&mut buf).is_ok() {}
        std::mem::take(&mut lock(&self.shared.input))
    }

    /// Whether a browser waits for a picture now.
    pub fn wanted(&self) -> bool {
        self.shared.waiting.load(Ordering::Acquire) > 0
    }

    /// Whether a picture was handed out yet.
    pub fn has_frame(&self) -> bool {
        lock(&self.shared.frame).png.is_some()
    }

    /// Hand the browsers waiting for a picture the one already handed out,
    /// or `png` where the pages have been drawn again since.
    pub fn show(&self, png: Option<Vec<u8>>) {
        let mut shot = lock(&self.shared.frame);
        if let Some(png) = png {
            shot.png = Some(png);
        }
        shot.seq += 1;
        drop(shot);
        self.shared.shown.notify_all();
    }

    /// Whether a browser was heard from lately: the phone is kept awake
    /// while it is looked at, as it is kept awake by a computer on its USB
    /// port.
    pub fn watching(&self) -> bool {
        lock(&self.shared.heard).is_some_and(|at| at.elapsed() < WATCHING)
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        // A connection of its own wakes the accept loop, which then sees
        // the flag and ends.
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop();
    }
}

/// What the browsers take, as the server and its connections share it.
struct Shared {
    token: String,
    /// The picture last handed out, and how many were handed out.
    frame: Mutex<Shot>,
    /// Notified when a picture is handed out.
    shown: Condvar,
    /// What browsers asked the pages to do, in the order they asked.
    input: Mutex<Vec<Input>>,
    /// How many browsers wait for a picture now.
    waiting: AtomicUsize,
    /// When a browser last asked for anything.
    heard: Mutex<Option<Instant>>,
    /// The end of the wake channel the connections write to.
    waker: Mutex<UnixStream>,
    /// The shell the page's terminal tab is on, started the first time it
    /// is asked for and started again once it ends.
    term: Mutex<Option<crate::shell::Session>>,
}

impl Shared {
    /// Have the loop waiting on [`Server::fd`] come at once.
    fn wake(&self) {
        let mut waker = lock(&self.waker);
        let _ = waker.write(&[1u8]);
    }
}

#[derive(Default)]
struct Shot {
    png: Option<Vec<u8>>,
    seq: u64,
}

/// A lock whose holder panicked, taken as it was left: what it guards is
/// one request's worth of state, and a panic in one browser's connection
/// leaves nothing half written in it.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn accept_loop(listener: TcpListener, shared: Arc<Shared>, stop: Arc<AtomicBool>) {
    for stream in listener.incoming() {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let Ok(stream) = stream else { continue };
        let shared = shared.clone();
        thread::Builder::new()
            .name("mirror-conn".into())
            .spawn(move || {
                let _ = serve(stream, &shared);
            })
            .ok();
    }
}

/// One request, answered and the connection let go: the page asks for the
/// next picture on a connection of its own anyway.
fn serve(mut stream: TcpStream, shared: &Shared) -> Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(30))).ok();
    *lock(&shared.heard) = Some(Instant::now());
    let (head, rest) = read_head(&mut stream)?;
    let Some((method, target, length)) = request_of(&head) else {
        return send(&mut stream, "400 Bad Request", "text/plain; charset=utf-8", b"what?");
    };
    // Taken off the connection whether or not anything reads it, so that
    // the browser is not left writing a body to a closed socket.
    let mut body = vec![0u8; length.min(BODY_MAX)];
    let mut got = rest.len().min(body.len());
    body[..got].copy_from_slice(&rest[..got]);
    while got < body.len() {
        match stream.read(&mut body[got..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => got += n,
        }
    }
    match route(&method, &target, &shared.token) {
        Route::Page => send(&mut stream, "200 OK", "text/html; charset=utf-8", page().as_bytes()),
        Route::Frame => match wait_for_frame(shared) {
            Some(png) => send(&mut stream, "200 OK", "image/png", &png),
            None => send(&mut stream, "503 Service Unavailable", "text/plain; charset=utf-8", b"the pages have not drawn one yet"),
        },
        Route::Act(input) => {
            lock(&shared.input).push(input);
            shared.wake();
            send(&mut stream, "204 No Content", "text/plain; charset=utf-8", b"")
        }
        Route::Type => {
            let text = String::from_utf8_lossy(&body[..got]).into_owned();
            if !text.is_empty() {
                lock(&shared.input).push(Input::Type(text));
                shared.wake();
            }
            send(&mut stream, "204 No Content", "text/plain; charset=utf-8", b"")
        }
        Route::ShellOpen => {
            let mut term = lock(&shared.term);
            match shell_on(&mut term) {
                Ok(()) => send(&mut stream, "204 No Content", "text/plain; charset=utf-8", b""),
                Err(e) => send(&mut stream, "500 Internal Server Error", "text/plain; charset=utf-8", format!("{e:#}").as_bytes()),
            }
        }
        Route::ShellWrite => {
            let mut term = lock(&shared.term);
            match shell_on(&mut term).and_then(|()| {
                term.as_mut().context("no shell to write to")?.write(&body[..got])
            }) {
                Ok(()) => send(&mut stream, "204 No Content", "text/plain; charset=utf-8", b""),
                Err(e) => send(&mut stream, "500 Internal Server Error", "text/plain; charset=utf-8", format!("{e:#}").as_bytes()),
            }
        }
        Route::ShellRead => {
            let mut term = lock(&shared.term);
            // A shell with nothing to say and no shell at all are told apart
            // by the answer: the page starts another are only in the second.
            let Some(shell) = term.as_mut() else {
                return send(&mut stream, "204 No Content", "text/plain; charset=utf-8", b"");
            };
            let out = shell.read(SHELL_WAIT);
            if shell.gone() {
                *term = None;
            }
            send(&mut stream, "200 OK", "text/plain; charset=utf-8", &out)
        }
        Route::ShellClose => {
            *lock(&shared.term) = None;
            send(&mut stream, "204 No Content", "text/plain; charset=utf-8", b"")
        }
        Route::ShellResize { rows, cols } => {
            let mut term = lock(&shared.term);
            let done = match term.as_mut() {
                Some(shell) => shell.resize(rows.max(1), cols.max(1)),
                None => Ok(()),
            };
            match done {
                Ok(()) => send(&mut stream, "204 No Content", "text/plain; charset=utf-8", b""),
                Err(e) => send(&mut stream, "500 Internal Server Error", "text/plain; charset=utf-8", format!("{e:#}").as_bytes()),
            }
        }
        Route::Forbidden => send(&mut stream, "403 Forbidden", "text/plain; charset=utf-8", b"the token is missing or wrong"),
        Route::Elsewhere => send(&mut stream, "404 Not Found", "text/plain; charset=utf-8", b"nothing here"),
    }
}

/// Have the page's shell running: started where there is none, and started
/// again where the one there has ended.
fn shell_on(term: &mut Option<crate::shell::Session>) -> Result<()> {
    if term.as_mut().is_some_and(|shell| !shell.gone()) {
        return Ok(());
    }
    *term = Some(crate::shell::Session::start()?);
    Ok(())
}

/// The next picture handed out: one drawn after the browser asked, or the
/// one handed out before while the pages draw nothing new.
fn wait_for_frame(shared: &Shared) -> Option<Vec<u8>> {
    let mut shot = lock(&shared.frame);
    let from = shot.seq;
    shared.waiting.fetch_add(1, Ordering::AcqRel);
    shared.wake();
    let until = Instant::now() + FRAME_WAIT;
    while shot.seq == from {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let (held, _) = shared.shown.wait_timeout(shot, left).unwrap_or_else(|e| e.into_inner());
        shot = held;
    }
    shared.waiting.fetch_sub(1, Ordering::AcqRel);
    shot.png.clone()
}

/// The head of a request, as it comes: every byte up to the empty line that
/// ends it, and nothing after.
/// The head, and whatever came in the same read after the empty line that
/// ends it — a body would be lost if that were read and thrown away with
/// the head.
fn read_head(stream: &mut TcpStream) -> Result<(String, Vec<u8>)> {
    let mut seen: Vec<u8> = Vec::new();
    let mut buf = [0u8; 1024];
    while !seen.windows(4).any(|w| w == b"\r\n\r\n") && seen.len() <= BODY_MAX {
        let n = stream.read(&mut buf).context("read a request")?;
        if n == 0 {
            break;
        }
        seen.extend_from_slice(&buf[..n]);
    }
    let split = seen.windows(4).position(|w| w == b"\r\n\r\n").map_or(seen.len(), |at| at + 4);
    let (head, rest) = seen.split_at(split);
    Ok((String::from_utf8_lossy(head).into_owned(), rest.to_vec()))
}

/// A request's method and target, and how long the body after its head is,
/// as the head it sent says.
fn request_of(head: &str) -> Option<(String, String, usize)> {
    let mut lines = head.lines();
    let mut start = lines.next()?.split(' ');
    let method = start.next()?.to_string();
    let target = start.next()?.to_string();
    let mut length = 0;
    for line in lines {
        if let Some((name, value)) = line.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().unwrap_or(0);
        }
    }
    Some((method, target, length))
}

/// What a request asks for, once its token has been looked at.
#[derive(Clone, Debug, PartialEq)]
enum Route {
    /// The page a browser shows.
    Page,
    /// The last frame, as a PNG.
    Frame,
    /// A touch or a button for the pages to act on.
    Act(Input),
    /// Text typed on the browser's keyboard, in the request's body.
    Type,
    /// Have the page's shell started, or kept on if it already runs.
    ShellOpen,
    /// A command for the page's shell, in the request's body.
    ShellWrite,
    /// What the page's shell wrote since the last time it was asked.
    ShellRead,
    /// Have the page's shell ended.
    ShellClose,
    /// Have the page's terminal reshaped to the browser's own size.
    ShellResize { rows: u16, cols: u16 },
    /// A request without the token, or with another.
    Forbidden,
    /// Nothing this server answers.
    Elsewhere,
}

fn route(method: &str, target: &str, token: &str) -> Route {
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    // The token is looked at before the path is: what lies behind a path is
    // no business of whoever did not come with one.
    if value_of(query, "k") != Some(token) {
        return Route::Forbidden;
    }
    match (method, path) {
        ("GET", "/") => Route::Page,
        ("GET", "/frame.png") => Route::Frame,
        ("POST", "/touch") => touch_of(query).map_or(Route::Elsewhere, Route::Act),
        ("POST", "/key") => key_of(query).map_or(Route::Elsewhere, Route::Act),
        ("POST", "/type") => Route::Type,
        ("POST", "/sh/open") => Route::ShellOpen,
        ("POST", "/sh/write") => Route::ShellWrite,
        ("GET", "/sh/read") => Route::ShellRead,
        ("POST", "/sh/close") => Route::ShellClose,
        ("POST", "/sh/resize") => match (
            value_of(query, "r").and_then(|v| v.parse().ok()),
            value_of(query, "c").and_then(|v| v.parse().ok()),
        ) {
            (Some(rows), Some(cols)) => Route::ShellResize { rows, cols },
            _ => Route::Elsewhere,
        },
        _ => Route::Elsewhere,
    }
}

/// The value a name has in a query, as the page writes it.
fn value_of<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == name).then_some(value)
    })
}

/// A finger's place on the screen, as the page sends it.
fn touch_of(query: &str) -> Option<Input> {
    let phase = match value_of(query, "a")? {
        "down" => Phase::Down,
        "move" => Phase::Move,
        "up" => Phase::Up,
        _ => return None,
    };
    let at = |name| value_of(query, name)?.parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.0);
    Some(Input::Touch { phase, x: at("x")?, y: at("y")? })
}

/// A button of the page, as the page names it.
fn key_of(query: &str) -> Option<Input> {
    let button = match value_of(query, "b")? {
        "back" => Button::Back,
        "power" => Button::Power,
        "volup" => Button::VolumeUp,
        "voldown" => Button::VolumeDown,
        _ => return None,
    };
    Some(Input::Button(button))
}

fn send(stream: &mut TcpStream, status: &str, kind: &str, body: &[u8]) -> Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()?;
    Ok(())
}

/// xterm.js, a terminal to write the shell's answers into so that colours,
/// the cursor and the full-screen programs look in the browser as they look
/// on the phone: MIT, the npm package's own files, kept here so that the
/// page needs nothing off the network.
const XTERM_JS: &str = include_str!("../assets/xterm.min.js");
const XTERM_CSS: &str = include_str!("../assets/xterm.css");
const XTERM_FIT_JS: &str = include_str!("../assets/xterm-addon-fit.min.js");

/// The page a browser shows: the picture, asked for again and again while
/// it is looked at, and the clicks, buttons and typing sent back. The
/// picture is the screen itself, one pixel of it for one pixel of the
/// screen, so a point on the picture is a point on the screen.
///
/// Beside it hangs the panel: a terminal on the phone's own shell, and the
/// keys of the phone under it.
///
/// Two misses in a row read as the pages having gone — the recovery was
/// left — so the picture dims, the controls go dead and the page says so,
/// rather than keeping the last picture up as though it were live.
const PAGE_HEAD: &str = r#"<!doctype html>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Skyward</title>
<style>
:root{color-scheme:dark}
*{box-sizing:border-box}
body{margin:0;height:100vh;padding:16px;display:flex;align-items:stretch;justify-content:center;gap:18px;
 background:radial-gradient(115% 85% at 50% 0,#16191e 0,#08090b 72%);color:#e7e9ee;
 font:14px/1.45 system-ui,-apple-system,"Segoe UI",Roboto,sans-serif}
/* The picture is the screen itself, one pixel of it for one pixel of the
   screen, so a point on the picture is a point on the screen. */
#screen{flex:none;height:100%;max-width:100%;width:auto;object-fit:contain;display:block;border-radius:20px;background:#000;
 box-shadow:0 0 0 1px #2b2f36,0 20px 55px -14px #000;touch-action:none;user-select:none;cursor:crosshair;-webkit-user-drag:none;
 transition:opacity .25s,filter .25s}
/* The terminal and the keys share one panel, as tall as the picture. */
#panel{flex:none;width:520px;display:flex;flex-direction:column;background:#0d1013;border:1px solid #23272e;border-radius:16px;
 overflow:hidden;box-shadow:0 20px 55px -22px #000}
#bar{display:flex;align-items:center;padding:9px 13px;background:#14181d;border-bottom:1px solid #23272e;
 font:12px/1 ui-monospace,SFMono-Regular,Menlo,monospace;color:#8b93a1}
#bar b{font-weight:600;color:#c9d1dc}
#bar button{margin-left:auto;font:11.5px system-ui;padding:4px 11px;border-radius:8px}
#state{margin-left:10px;color:#4fd67a}
#state.bad{color:#ff9090}
#term{flex:1;min-height:0;padding:6px 4px 6px 8px;background:#0d1013;overflow:hidden}
#term .xterm{height:100%}
input{font:inherit;color:#e7e9ee;background:#12151a;border:1px solid #2d323b;border-radius:11px;padding:10px 13px;
 min-width:0;outline:none;transition:border-color .15s,box-shadow .15s}
input::placeholder{color:#6c7482}
input:focus{border-color:#4c8dff;box-shadow:0 0 0 3px #4c8dff26}
#cmd{display:flex;gap:8px;padding:10px;border-top:1px solid #23272e;background:#14181d}
#line{flex:1;font:12.5px ui-monospace,SFMono-Regular,Menlo,monospace}
button{font:inherit;color:#e7e9ee;background:#1b1f25;border:1px solid #2d323b;border-radius:11px;
 padding:9px 15px;cursor:pointer;transition:background .15s,border-color .15s,transform .05s}
button:hover{background:#242a32;border-color:#3c434e}
button:active{transform:translateY(1px)}
#keys{display:flex;flex-direction:column;gap:9px;padding:0 10px 10px}
#keys button{width:100%}
body.gone #screen{opacity:.16;filter:grayscale(1)}
body.gone #panel{opacity:.45;pointer-events:none}
/* A narrow window puts the panel under the picture. */
@media (max-width:900px){
 body{flex-direction:column;align-items:center;height:auto}
 #screen{height:auto;max-height:70vh}
 #panel{width:min(520px,100%);height:70vh}
}
</style>
"#;

const PAGE_MARKUP: &str = r#"<img id="screen" alt="" width="1216" height="2640">
<div id="panel">
<div id="bar"><b>root@skyward</b><button id="save">&#23548;&#20986;</button><span id="state">&#24050;&#36830;&#25509;</span></div>
<div id="term"></div>
<div id="cmd">
<input id="line" placeholder="command&hellip;" autocomplete="off" spellcheck="false">
<button id="send">&#21457;&#36865;</button>
</div>
<div id="keys">
<button id="back">&#9664; Back</button>
<button id="power">&#9211; Power</button>
<button id="voldown">Vol &#8722;</button>
<button id="volup">Vol +</button>
<input id="type" placeholder="type here &mdash; Enter sends, Backspace deletes" autocomplete="off" spellcheck="false">
</div>
</div>
"#;

const PAGE_SCRIPT: &str = r#"<script>
const k = new URLSearchParams(location.search).get('k');
const f = document.getElementById('screen');
const st = document.getElementById('state');
const t = document.getElementById('type');
const line = document.getElementById('line');
let misses = 0;
function gone(why) {
  document.body.classList.add('gone'); st.className = 'bad'; st.textContent = why;
}
function back() {
  document.body.classList.remove('gone'); st.className = ''; st.textContent = '\u5df2\u8fde\u63a5';
}
// One picture is asked for after the one before it has come, so the phone
// is only ever drawing for a browser that is looking at it.
// A picture is waited for two seconds at most: a phone that left the
// recovery leaves the connection hanging, and an Image keeps trying for a
// minute before it says so. Two misses in a row read as gone, so leaving is
// seen within a few seconds.
const PATIENCE = 2000;
async function look() {
  const ctl = new AbortController();
  const timer = setTimeout(() => ctl.abort(), PATIENCE);
  try {
    const answer = await fetch('/frame.png?k=' + k + '&t=' + Date.now(), {signal: ctl.signal, cache: 'no-store'});
    if (!answer.ok) throw new Error(answer.status);
    const url = URL.createObjectURL(await answer.blob());
    const had = f.src;
    f.src = url;
    if (had.startsWith('blob:')) URL.revokeObjectURL(had);
    misses = 0; back();
    setTimeout(look, 20);
  } catch (e) {
    if (++misses === 2) gone('the phone left the recovery \u2014 go back in and open this page again');
    setTimeout(look, 400);
  } finally {
    clearTimeout(timer);
  }
}
function point(e) {
  const r = f.getBoundingClientRect();
  return [Math.round((e.clientX - r.left) * f.naturalWidth / r.width),
          Math.round((e.clientY - r.top) * f.naturalHeight / r.height)];
}
function touch(a, x, y) {
  return fetch('/touch?k=' + k + '&a=' + a + '&x=' + x + '&y=' + y, {method: 'POST'});
}
function type(text) {
  return fetch('/type?k=' + k, {method: 'POST', body: text});
}
let down = false;
f.addEventListener('pointerdown', e => { f.setPointerCapture(e.pointerId); down = true; touch('down', ...point(e)); e.preventDefault(); });
f.addEventListener('pointermove', e => { if (down) touch('move', ...point(e)); });
f.addEventListener('pointerup', e => { if (down) { down = false; touch('up', ...point(e)); } });
f.addEventListener('pointercancel', e => { if (down) { down = false; touch('up', ...point(e)); } });
f.draggable = false;
for (const b of ['back', 'power', 'voldown', 'volup']) {
  document.getElementById(b).onclick = () => fetch('/key?k=' + k + '&b=' + b, {method: 'POST'});
}
// What is typed goes to the phone as it is typed, so the box empties at
// once; return and backspace are keys of their own rather than text.
t.addEventListener('keydown', e => {
  if (e.key === 'Enter') { e.preventDefault(); type('\n'); }
  else if (e.key === 'Backspace' && t.value === '') { e.preventDefault(); type('\b'); }
});
t.addEventListener('input', () => { const v = t.value; t.value = ''; if (v) type(v); });
// Keys typed anywhere on the page go to the terminal, but not while a word
// is being put together by an input method: taking the focus then breaks the
// word, and Chinese is typed by putting words together.
let composing = false;
let word = '';
document.addEventListener('compositionstart', () => { composing = true; word = ''; }, true);
document.addEventListener('compositionupdate', e => { word = e.data || ''; }, true);
document.addEventListener('keydown', e => {
  if (composing || e.isComposing) return;
  if (e.metaKey || e.ctrlKey) return;
  if (e.target.tagName === 'INPUT' || e.target.tagName === 'TEXTAREA') return;
  term.focus();
});
// The word an input method put together goes to the shell from here, once,
// wherever on the page it was typed: the boxes of their own take care of
// theirs, and the terminal's hidden box is not always the one that is given
// the word.
document.addEventListener('compositionend', e => {
  composing = false;
  const text = e.data || word;
  word = '';
  if (!text || e.target === t || e.target === line) return;
  e.stopPropagation();
  if (e.target.value) e.target.value = '';
  raw += text;
  fetch('/sh/write?k=' + k, {method: 'POST', body: text}).catch(() => {});
  term.focus();
}, true);
// The terminal: xterm.js draws what the shell writes, so colours, the
// cursor and the full-screen programs are the ones the phone's own
// terminal draws. Every key goes in as it is pressed, and what the shell
// has written is asked for again and again.
const term = new Terminal({
  fontSize: 12.5,
  fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Consolas, monospace',
  cursorBlink: true,
  scrollback: 5000,
  theme: {background: '#0d1013', foreground: '#b8c0cd', cursor: '#4c8dff', selectionBackground: '#2b3750'},
});
term.open(document.getElementById('term'));
const fit = new FitAddon.FitAddon();
term.loadAddon(fit);
// Everything the terminal has been given, kept as it came for the export.
let raw = '';
async function shell(path, body) {
  const ctl = new AbortController();
  const timer = setTimeout(() => ctl.abort(), 4000);
  try {
    const answer = await fetch(path + '?k=' + k, {method: body === undefined ? 'GET' : 'POST', body, signal: ctl.signal, cache: 'no-store'});
    if (answer.status === 204) return null;
    if (!answer.ok) throw new Error(answer.status);
    return await answer.text();
  } finally {
    clearTimeout(timer);
  }
}
// The terminal is told how wide it is drawn: what the shell prints for
// that width is what fits.
function reshape() {
  if (!term.element.clientHeight) return;
  fit.fit();
  fetch('/sh/resize?k=' + k + '&r=' + term.rows + '&c=' + term.cols, {method: 'POST'}).catch(() => {});
}
new ResizeObserver(reshape).observe(document.getElementById('term'));
term.onData(d => {
  raw += d;
  fetch('/sh/write?k=' + k, {method: 'POST', body: d}).catch(() => {});
});
async function read() {
  try {
    const answer = await shell('/sh/read');
    if (answer === null) { await shell('/sh/open', ''); reshape(); }
    else if (answer) { raw += answer; term.write(answer); }
    setTimeout(read, answer ? 20 : 200);
  } catch (e) {
    setTimeout(read, 1000);
  }
}
async function send() {
  const text = line.value;
  line.value = '';
  if (!text) return;
  try { await shell('/sh/write', text + '\n'); } catch (e) {}
}
line.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); send(); } });
document.getElementById('send').onclick = send;
// Everything the terminal has been told goes out as one file of its own,
// with what is left of the terminal's own marks taken out of it.
document.getElementById('save').onclick = () => {
  const p = n => String(n).padStart(2, '0');
  const d = new Date();
  const text = raw.replace(/\u001b\[[0-9;?]*[a-zA-Z]/g, '').replace(/\u001b[]()[\w;]*[\u0007\u001b\\]?/g, '');
  const blob = new Blob([text], {type: 'text/plain;charset=utf-8'});
  const a = document.createElement('a');
  a.href = URL.createObjectURL(blob);
  a.download = 'skyward-shell-' + d.getFullYear() + p(d.getMonth() + 1) + p(d.getDate()) +
   '-' + p(d.getHours()) + p(d.getMinutes()) + p(d.getSeconds()) + '.txt';
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
};
term.focus();
read();
look();
</script>"#;

/// The page, put together once: xterm.js and its styles go in beside the
/// page's own, so that the page asks nothing of the network.
fn page() -> &'static str {
    static PAGE: LazyLock<String> = LazyLock::new(|| {
        format!(
            "{PAGE_HEAD}<style>{XTERM_CSS}</style>{PAGE_MARKUP}<script>{XTERM_JS}</script><script>{XTERM_FIT_JS}</script>{PAGE_SCRIPT}"
        )
    });
    &PAGE
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A browser's side of one request: what it writes, and what it reads.
    fn ask(port: u16, request: &str) -> String {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        stream.flush().unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    #[test]
    fn a_request_carries_its_method_target_and_body_length() {
        let head = "POST /touch?k=abc HTTP/1.1\r\nHost: x\r\nContent-Length: 12\r\n\r\n";
        assert_eq!(request_of(head), Some(("POST".into(), "/touch?k=abc".into(), 12)));
        assert_eq!(request_of("nonsense"), None);
    }

    #[test]
    fn a_request_without_the_token_is_turned_away() {
        assert_eq!(route("GET", "/", "abcd1234"), Route::Forbidden);
        assert_eq!(route("GET", "/?k=wrong123", "abcd1234"), Route::Forbidden);
        assert_eq!(route("GET", "/frame.png", "abcd1234"), Route::Forbidden);
        assert_eq!(route("POST", "/touch?k=wrong&a=down&x=1&y=2", "abcd1234"), Route::Forbidden);
        // A path nobody asked for is not told apart from one that is there
        // without the token.
        assert_eq!(route("GET", "/nope", "abcd1234"), Route::Forbidden);
    }

    #[test]
    fn the_page_the_frame_and_what_is_clicked_are_told_apart() {
        let t = "abcd1234";
        assert_eq!(route("GET", "/?k=abcd1234", t), Route::Page);
        assert_eq!(route("GET", "/frame.png?k=abcd1234", t), Route::Frame);
        assert_eq!(route("POST", "/touch?k=abcd1234&a=down&x=10&y=20.5", t), Route::Act(Input::Touch { phase: Phase::Down, x: 10.0, y: 20.5 }));
        assert_eq!(route("POST", "/touch?k=abcd1234&a=up&x=0&y=0", t), Route::Act(Input::Touch { phase: Phase::Up, x: 0.0, y: 0.0 }));
        assert_eq!(route("POST", "/key?k=abcd1234&b=back", t), Route::Act(Input::Button(Button::Back)));
        assert_eq!(route("POST", "/key?k=abcd1234&b=voldown", t), Route::Act(Input::Button(Button::VolumeDown)));
        assert_eq!(route("POST", "/type?k=abcd1234", t), Route::Type, "typing comes back in the body");
        assert_eq!(route("GET", "/type?k=abcd1234", t), Route::Elsewhere, "typing arrives as a POST");
        assert_eq!(route("POST", "/type", t), Route::Forbidden);
        assert_eq!(route("POST", "/sh/open?k=abcd1234", t), Route::ShellOpen);
        assert_eq!(route("POST", "/sh/write?k=abcd1234", t), Route::ShellWrite, "the command comes in the body");
        assert_eq!(route("GET", "/sh/read?k=abcd1234", t), Route::ShellRead);
        assert_eq!(route("POST", "/sh/close?k=abcd1234", t), Route::ShellClose);
        assert_eq!(route("POST", "/sh/resize?k=abcd1234&r=34&c=66", t), Route::ShellResize { rows: 34, cols: 66 });
        assert_eq!(route("POST", "/sh/resize?k=abcd1234&r=34", t), Route::Elsewhere, "a reshape names both sides");
        assert_eq!(route("GET", "/sh/resize?k=abcd1234&r=34&c=66", t), Route::Elsewhere);
        assert_eq!(route("GET", "/sh/open?k=abcd1234", t), Route::Elsewhere, "the shell is started as a POST");
        assert_eq!(route("POST", "/sh?k=abcd1234", t), Route::Elsewhere);
        assert_eq!(route("GET", "/other?k=abcd1234", t), Route::Elsewhere);
        assert_eq!(route("GET", "/touch?k=abcd1234&a=down&x=1&y=2", t), Route::Elsewhere, "a click arrives as a POST");
    }

    #[test]
    fn a_click_off_the_screen_or_named_wrong_is_nothing() {
        let t = "abcd1234";
        assert_eq!(route("POST", "/touch?k=abcd1234&a=down&x=-1&y=2", t), Route::Elsewhere);
        assert_eq!(route("POST", "/touch?k=abcd1234&a=tap&x=1&y=2", t), Route::Elsewhere);
        assert_eq!(route("POST", "/touch?k=abcd1234&a=down&y=2", t), Route::Elsewhere);
        assert_eq!(route("POST", "/touch?k=abcd1234&a=down&x=lots&y=2", t), Route::Elsewhere);
        assert_eq!(route("POST", "/key?k=abcd1234&b=menu", t), Route::Elsewhere);
    }

    #[test]
    fn a_token_is_eight_letters_of_a_run() {
        let (one, other) = (token(), token());
        assert_eq!(one.len(), 8, "{one}");
        assert!(one.chars().all(|c| c.is_ascii_hexdigit()), "{one}");
        assert_ne!(one, other);
    }

    #[test]
    fn a_browser_fetches_the_page_a_picture_and_sends_a_click() {
        let server = Server::start("abcd1234", 0).expect("the server starts");
        let port = server.port();

        let page = ask(port, "GET /?k=abcd1234 HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(page.starts_with("HTTP/1.1 200 OK"), "{page}");
        assert!(page.contains("<img id=\"screen\""), "{page}");
        assert!(page.contains("/frame.png?k="), "{page}");
        assert!(page.contains("<input id=\"type\""), "the page takes typing: {page}");

        let away = ask(port, "GET /frame.png HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(away.starts_with("HTTP/1.1 403 Forbidden"), "{away}");

        let clicked = ask(port, "POST /touch?k=abcd1234&a=down&x=100&y=200 HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\n\r\n");
        assert!(clicked.starts_with("HTTP/1.1 204"), "{clicked}");
        assert_eq!(server.take(), vec![Input::Touch { phase: Phase::Down, x: 100.0, y: 200.0 }]);
        assert!(server.take().is_empty(), "a click is taken once");

        let keyed = ask(port, "POST /key?k=abcd1234&b=power HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(keyed.starts_with("HTTP/1.1 204"), "{keyed}");
        assert_eq!(server.take(), vec![Input::Button(Button::Power)]);

        let typed = ask(port, "POST /type?k=abcd1234 HTTP/1.1\r\nHost: x\r\nContent-Length: 2\r\n\r\nhi");
        assert!(typed.starts_with("HTTP/1.1 204"), "{typed}");
        assert_eq!(server.take(), vec![Input::Type("hi".into())]);
        let empty = ask(port, "POST /type?k=abcd1234 HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\n\r\n");
        assert!(empty.starts_with("HTTP/1.1 204"), "{empty}");
        assert!(server.take().is_empty(), "an empty typing is nothing to act on");

        let nothing = ask(port, "GET /nope?k=abcd1234 HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(nothing.starts_with("HTTP/1.1 404"), "{nothing}");
        server.stop();
    }

    #[test]
    fn a_picture_is_handed_out_only_while_it_is_waited_for() {
        let server = Arc::new(Server::start("abcd1234", 0).expect("the server starts"));
        assert!(!server.wanted(), "nobody is looking");

        let asking = {
            let server = server.clone();
            thread::spawn(move || ask(server.port(), "GET /frame.png?k=abcd1234 HTTP/1.1\r\nHost: x\r\n\r\n"))
        };
        // The pages draw one only once a browser waits for it.
        let until = Instant::now() + Duration::from_secs(5);
        while !server.wanted() && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(server.wanted(), "a browser waits for a picture");
        assert!(!server.has_frame());
        server.show(Some(b"not really a png".to_vec()));
        let answer = asking.join().unwrap();
        assert!(answer.starts_with("HTTP/1.1 200 OK"), "{answer}");
        assert!(answer.contains("Content-Type: image/png"), "{answer}");
        assert!(answer.ends_with("not really a png"), "{answer}");

        // And one asking again while the pages draw nothing new gets the
        // same picture, handed out again as it stands.
        assert!(server.has_frame());
        let again = {
            let server = server.clone();
            thread::spawn(move || ask(server.port(), "GET /frame.png?k=abcd1234 HTTP/1.1\r\nHost: x\r\n\r\n"))
        };
        let until = Instant::now() + Duration::from_secs(5);
        while !server.wanted() && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
        server.show(None);
        let again = again.join().unwrap();
        assert!(again.ends_with("not really a png"), "{again}");
        server.stop();
    }

    #[test]
    fn a_browser_hearing_nothing_lets_the_phone_rest() {
        let server = Server::start("abcd1234", 0).expect("the server starts");
        assert!(!server.watching(), "nobody was heard from yet");
        ask(server.port(), "GET /?k=abcd1234 HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(server.watching());
        server.stop();
    }
}
