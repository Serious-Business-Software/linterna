//! The development lobby and relay server: `netplay::lobby::rooms::Rooms` behind a `Mutex`, over plain `ws://` on a
//! `TcpListener`, one thread per connection and a ticker for timeouts and expiry. For local play and tests; it has no
//! TLS (the guide says so).

use crate::MAX_MESSAGE;
use netplay::lobby::rooms::{ConnId, Intent, Out, Rooms};
use std::collections::BTreeMap;
use std::io;
use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};
use tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Error, Message, WebSocket};

/// How long a connection thread waits for a frame before it drains its outbox.
const READ_SLICE: Duration = Duration::from_millis(5);
/// How long the WebSocket handshake, and any one write, may take.
const IO_TIMEOUT: Duration = Duration::from_secs(5);
/// Frames waiting for one connection before relayed frames are dropped (and a text frame closes it).
pub const MAX_OUTBOX: usize = 1024;
/// Open connections; more are closed at once.
pub const MAX_CONNECTIONS: usize = 256;

struct State {
    rooms: Rooms,
    outboxes: BTreeMap<ConnId, SyncSender<Out>>,
    next: u64,
    started: Instant,
}

impl State {
    fn now_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// Hands each output to its connection's bounded outbox. A full outbox drops relayed frames (the relay is
    /// unreliable anyway); a member too far behind to take a text frame is disconnected.
    fn route(&mut self) {
        for (conn, out) in self.rooms.drain() {
            let Some(tx) = self.outboxes.get(&conn) else {
                continue;
            };
            match tx.try_send(out) {
                Ok(()) | Err(TrySendError::Full(Out::Binary(_))) => {}
                Err(_) => _ = self.outboxes.remove(&conn),
            }
        }
    }
}

type Shared = Arc<Mutex<State>>;

fn lock(shared: &Shared) -> MutexGuard<'_, State> {
    shared
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A bound development server.
pub struct DevServer {
    listener: TcpListener,
    state: Shared,
}

impl DevServer {
    /// Binds `addr` (`127.0.0.1:9300`, or port 0 for any free port).
    pub fn bind(addr: impl ToSocketAddrs) -> io::Result<DevServer> {
        let listener = TcpListener::bind(addr)?;
        let mut seed = std::hash::BuildHasher::hash_one(&std::hash::RandomState::new(), 0u8);
        let random = Box::new(move || {
            seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let z = (seed ^ (seed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        });
        let state = State {
            rooms: Rooms::new(random),
            outboxes: BTreeMap::new(),
            next: 1,
            started: Instant::now(),
        };
        Ok(DevServer {
            listener,
            state: Arc::new(Mutex::new(state)),
        })
    }

    /// The address it listens on.
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    /// Serves on background threads and returns the address.
    pub fn spawn(self) -> io::Result<SocketAddr> {
        let addr = self.local_addr()?;
        thread::spawn(move || self.run());
        Ok(addr)
    }

    /// Serves until the listener fails.
    pub fn run(self) {
        let ticker = Arc::clone(&self.state);
        thread::spawn(move || {
            loop {
                thread::sleep(Duration::from_millis(100));
                let mut s = lock(&ticker);
                let now = s.now_ms();
                s.rooms.tick(now);
                s.route();
            }
        });
        let open = Arc::new(AtomicUsize::new(0));
        for stream in self.listener.incoming() {
            let Ok(stream) = stream else {
                // Out of descriptors or a transient error: back off instead of spinning.
                thread::sleep(Duration::from_millis(50));
                continue;
            };
            if open.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                open.fetch_sub(1, Ordering::SeqCst);
                continue;
            }
            let (state, open) = (Arc::clone(&self.state), Arc::clone(&open));
            thread::spawn(move || {
                serve(stream, &state);
                open.fetch_sub(1, Ordering::SeqCst);
            });
        }
    }
}

/// The intent a request path asks for: `/v1/rooms/new` or `/v1/rooms/<code>` (percent-decoded).
pub fn intent_for_path(path: &str) -> Option<Intent> {
    let rest = path.split(['?', '#']).next()?.strip_prefix("/v1/rooms/")?;
    if rest == "new" {
        return Some(Intent::Create);
    }
    let bytes = rest.as_bytes();
    let mut code = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            code.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            code.push(bytes[i]);
            i += 1;
        }
    }
    (!code.is_empty() && !code.contains(&b'/'))
        .then(|| String::from_utf8(code).ok().map(Intent::Join))
        .flatten()
}

fn config() -> WebSocketConfig {
    WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE))
        .max_frame_size(Some(MAX_MESSAGE))
}

fn serve(stream: TcpStream, state: &Shared) {
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    let mut intent = None;
    let callback = |req: &Request, resp: Response| -> Result<Response, ErrorResponse> {
        intent = intent_for_path(req.uri().path());
        match intent {
            Some(_) => Ok(resp),
            None => {
                let mut not_found = ErrorResponse::new(Some("no such path".into()));
                *not_found.status_mut() = tungstenite::http::StatusCode::NOT_FOUND;
                Err(not_found)
            }
        }
    };
    let Ok(mut ws) = tungstenite::accept_hdr_with_config(stream, callback, Some(config())) else {
        return;
    };
    let Some(intent) = intent else {
        return;
    };
    let _ = ws.get_ref().set_read_timeout(Some(READ_SLICE));
    let (tx, rx) = sync_channel(MAX_OUTBOX);
    let conn = {
        let mut s = lock(state);
        let conn = ConnId(s.next);
        s.next += 1;
        s.outboxes.insert(conn, tx);
        let now = s.now_ms();
        s.rooms.open(conn, intent, now);
        s.route();
        conn
    };
    pump(&mut ws, conn, &rx, state);
    let mut s = lock(state);
    s.outboxes.remove(&conn);
    let now = s.now_ms();
    s.rooms.closed(conn, now);
    s.route();
}

/// Reads frames into the rooms and writes the connection's outbox, in order, until either side closes.
fn pump(ws: &mut WebSocket<TcpStream>, conn: ConnId, rx: &Receiver<Out>, state: &Shared) {
    loop {
        match ws.read() {
            Ok(Message::Text(text)) => {
                let mut s = lock(state);
                let now = s.now_ms();
                s.rooms.text(conn, text.as_str(), now);
                s.route();
            }
            Ok(Message::Binary(bytes)) => {
                let mut s = lock(state);
                let now = s.now_ms();
                s.rooms.binary(conn, &bytes, now);
                s.route();
            }
            Ok(Message::Close(_)) => return,
            Ok(_) => {}
            Err(Error::Io(e))
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(_) => return,
        }
        loop {
            let out = match rx.try_recv() {
                Ok(out) => out,
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
            };
            let message = match out {
                Out::Text(text) => Message::text(text),
                Out::Binary(bytes) => Message::binary(bytes),
                Out::Close => {
                    let _ = ws.close(None);
                    let _ = ws.flush();
                    return;
                }
            };
            if ws.write(message).is_err() {
                return;
            }
        }
        if ws.flush().is_err() && !ws.can_write() {
            return;
        }
    }
}
