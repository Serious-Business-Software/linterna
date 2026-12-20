//! The development lobby and relay server: `netplay::lobby::rooms::Rooms` behind a `Mutex`, over plain `ws://` on a
//! `TcpListener`, one thread per connection and a ticker for timeouts and expiry. For local play and tests; it has no
//! TLS (the guide says so).

use crate::MAX_MESSAGE;
use netplay::lobby::rooms::{ConnId, Intent, Out, Rooms};
use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};
use tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Error, Message, WebSocket};

/// How long a connection thread waits for a frame before it drains its outbox.
const READ_SLICE: Duration = Duration::from_millis(5);
/// How long any one write may take.
const IO_TIMEOUT: Duration = Duration::from_secs(5);
/// How long a connection has, in all, to finish the WebSocket handshake.
pub const HANDSHAKE_DEADLINE: Duration = Duration::from_secs(5);
/// Open connections from one address; more from it are closed at once.
pub const MAX_CONNECTIONS_PER_ADDRESS: usize = 16;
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
    handshake: Duration,
    per_address: usize,
}

impl DevServer {
    /// Binds `addr` (`127.0.0.1:9300`, or port 0 for any free port).
    pub fn bind(addr: impl ToSocketAddrs) -> io::Result<DevServer> {
        let listener = TcpListener::bind(addr)?;
        let state = State {
            rooms: Rooms::new(crate::os_random()),
            outboxes: BTreeMap::new(),
            next: 1,
            started: Instant::now(),
        };
        Ok(DevServer {
            listener,
            state: Arc::new(Mutex::new(state)),
            handshake: HANDSHAKE_DEADLINE,
            per_address: MAX_CONNECTIONS_PER_ADDRESS,
        })
    }

    /// Sets the total time a connection has for its handshake (default [`HANDSHAKE_DEADLINE`]).
    #[must_use]
    pub fn handshake_deadline(mut self, deadline: Duration) -> Self {
        self.handshake = deadline;
        self
    }

    /// Sets the open connections allowed from one address (default [`MAX_CONNECTIONS_PER_ADDRESS`]).
    #[must_use]
    pub fn connections_per_address(mut self, most: usize) -> Self {
        self.per_address = most;
        self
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
        let gate = Arc::new(Admission {
            per_address: self.per_address,
            open: Mutex::new((0, BTreeMap::new())),
        });
        for stream in self.listener.incoming() {
            let Some((stream, ip)) = stream
                .ok()
                .and_then(|s| s.peer_addr().ok().map(|a| (s, a.ip())))
            else {
                // Out of descriptors or a transient error: back off instead of spinning.
                thread::sleep(Duration::from_millis(50));
                continue;
            };
            if !gate.admit(ip) {
                continue;
            }
            let (state, gate) = (Arc::clone(&self.state), Arc::clone(&gate));
            let deadline = Some(Instant::now() + self.handshake);
            thread::spawn(move || {
                serve(Timed { stream, deadline }, ip, &state);
                gate.leave(ip);
            });
        }
    }
}

/// Open connections, in all and per address.
struct Admission {
    per_address: usize,
    open: Mutex<(usize, BTreeMap<IpAddr, usize>)>,
}

impl Admission {
    /// Counts a new connection from `ip`, or refuses it when the server or that address is full.
    fn admit(&self, ip: IpAddr) -> bool {
        let mut open = self
            .open
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (total, by_address) = &mut *open;
        let mine = by_address.get(&ip).copied().unwrap_or(0);
        if *total >= MAX_CONNECTIONS || mine >= self.per_address {
            return false;
        }
        *total += 1;
        by_address.insert(ip, mine + 1);
        true
    }

    fn leave(&self, ip: IpAddr) {
        let mut open = self
            .open
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (total, by_address) = &mut *open;
        *total = total.saturating_sub(1);
        match by_address.get(&ip).copied() {
            Some(n) if n > 1 => _ = by_address.insert(ip, n - 1),
            _ => _ = by_address.remove(&ip),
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

/// A connection's stream with an optional deadline over every read: each read waits at most until the deadline, so a
/// client trickling bytes cannot hold the handshake open past it.
struct Timed {
    stream: TcpStream,
    deadline: Option<Instant>,
}

impl Read for Timed {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Some(deadline) = self.deadline {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            self.stream.set_read_timeout(Some(left))?;
        }
        self.stream.read(buf)
    }
}

impl Write for Timed {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.stream.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

fn serve(stream: Timed, ip: IpAddr, state: &Shared) {
    let _ = stream.stream.set_write_timeout(Some(IO_TIMEOUT));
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
    ws.get_mut().deadline = None;
    let _ = ws.get_ref().stream.set_read_timeout(Some(READ_SLICE));
    let (tx, rx) = sync_channel(MAX_OUTBOX);
    let conn = {
        let mut s = lock(state);
        let conn = ConnId(s.next);
        s.next += 1;
        s.outboxes.insert(conn, tx);
        let now = s.now_ms();
        s.rooms.open_from(conn, intent, &ip.to_string(), now);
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
fn pump(ws: &mut WebSocket<Timed>, conn: ConnId, rx: &Receiver<Out>, state: &Shared) {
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
