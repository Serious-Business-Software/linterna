//! `WsSocket`, a `LobbySocket` over a non-blocking `tungstenite` client, and `UrlLobby`, the `LobbyProvider` for any
//! provider's URL (the development server, `wrangler dev`, a deployment).

use crate::MAX_MESSAGE;
use netplay::lobby::frames::normalize_code;
use netplay::lobby::{LobbyProvider, LobbySocket, RoomTarget, SocketEvent};
use std::collections::VecDeque;
use std::io;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Error, Message, WebSocket};

/// How long connecting and the handshake may take.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// Frames queued for sending before more are dropped.
pub const MAX_QUEUED: usize = 256;
/// Frames read in one `poll`; the rest wait for the next.
pub const MAX_READ_PER_POLL: usize = 4096;

/// `host` from a URL with its port, adding the scheme's default (443 for `wss`, 80 for `ws`) when it has none. An IPv6
/// literal is bracketed (`[::1]`, `[::1]:9300`), so only a colon after the `]` is a port.
pub fn host_port(host: &str, tls: bool) -> String {
    let has_port = match host.strip_prefix('[') {
        Some(rest) => rest.contains("]:"),
        None => host.contains(':'),
    };
    match (has_port, tls) {
        (true, _) => host.to_string(),
        (false, true) => format!("{host}:443"),
        (false, false) => format!("{host}:80"),
    }
}

/// Connects to the first of `addrs` that answers, each within `timeout`, in order (a name often resolves to an IPv6
/// and an IPv4 address, and only one may be listening). The error is the last address's.
pub fn connect_any(addrs: &[SocketAddr], timeout: Duration) -> io::Result<TcpStream> {
    let mut last = io::Error::new(io::ErrorKind::NotFound, "no address");
    for addr in addrs {
        match TcpStream::connect_timeout(addr, timeout) {
            Ok(stream) => return Ok(stream),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// A non-blocking WebSocket to a lobby provider.
pub struct WsSocket {
    ws: WebSocket<MaybeTlsStream<TcpStream>>,
    events: VecDeque<SocketEvent>,
    queue: VecDeque<Message>,
    dropped: u64,
    closed: bool,
}

impl WsSocket {
    /// Connects to `url` (`ws://host:port/path`, or `wss://` through rustls with the web's root certificates) within
    /// [`CONNECT_TIMEOUT`], then turns non-blocking.
    pub fn connect(url: &str) -> Result<WsSocket, String> {
        let (rest, tls) = match (url.strip_prefix("ws://"), url.strip_prefix("wss://")) {
            (Some(rest), _) => (rest, false),
            (_, Some(rest)) => (rest, true),
            _ => return Err(format!("unsupported scheme in {url}: use ws:// or wss://")),
        };
        let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
        let addrs: Vec<SocketAddr> = host_port(host, tls)
            .to_socket_addrs()
            .map_err(|e| format!("cannot resolve {host}: {e}"))?
            .collect();
        let stream = connect_any(&addrs, CONNECT_TIMEOUT)
            .map_err(|e| format!("cannot connect to {host}: {e}"))?;
        let _ = stream.set_read_timeout(Some(CONNECT_TIMEOUT));
        let _ = stream.set_write_timeout(Some(CONNECT_TIMEOUT));
        let _ = stream.set_nodelay(true);
        let config = WebSocketConfig::default()
            .max_message_size(Some(MAX_MESSAGE))
            .max_frame_size(Some(MAX_MESSAGE));
        let ws = if tls {
            tungstenite::client_tls_with_config(url, stream, Some(config), None)
                .map_err(|e| format!("tls or websocket handshake with {host} failed: {e}"))?
                .0
        } else {
            tungstenite::client::client_with_config(
                url,
                MaybeTlsStream::Plain(stream),
                Some(config),
            )
            .map_err(|e| format!("websocket handshake with {host} failed: {e}"))?
            .0
        };
        Self::opened(ws)
    }

    fn opened(ws: WebSocket<MaybeTlsStream<TcpStream>>) -> Result<WsSocket, String> {
        let socket = match ws.get_ref() {
            MaybeTlsStream::Plain(s) => s,
            MaybeTlsStream::Rustls(s) => &s.sock,
            _ => return Err("unexpected stream kind".into()),
        };
        socket.set_nonblocking(true).map_err(|e| e.to_string())?;
        Ok(WsSocket {
            ws,
            events: VecDeque::from([SocketEvent::Open]),
            queue: VecDeque::new(),
            dropped: 0,
            closed: false,
        })
    }

    /// Frames dropped because the send queue was full.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    fn enqueue(&mut self, message: Message) {
        if self.closed {
            return;
        }
        if self.queue.len() >= MAX_QUEUED {
            self.dropped += 1;
            return;
        }
        self.queue.push_back(message);
        self.flush();
    }

    fn flush(&mut self) {
        while let Some(message) = self.queue.pop_front() {
            match self.ws.write(message) {
                Ok(()) => {}
                Err(Error::WriteBufferFull(message)) => {
                    self.queue.push_front(*message);
                    break;
                }
                Err(Error::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => return self.fail(format!("send failed: {e}")),
            }
        }
        match self.ws.flush() {
            Ok(()) => {}
            Err(Error::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => {}
            Err(e) => self.fail(format!("send failed: {e}")),
        }
    }

    fn fail(&mut self, reason: String) {
        if !self.closed {
            self.closed = true;
            self.events.push_back(SocketEvent::Closed(reason));
        }
    }
}

impl LobbySocket for WsSocket {
    fn send_text(&mut self, text: &str) {
        self.enqueue(Message::text(text));
    }

    fn send_binary(&mut self, bytes: &[u8]) {
        self.enqueue(Message::binary(bytes.to_vec()));
    }

    fn poll(&mut self, out: &mut Vec<SocketEvent>) {
        // A relay is untrusted: one that never stops sending must not keep this call from returning.
        let mut budget = MAX_READ_PER_POLL;
        while !self.closed && budget > 0 {
            budget -= 1;
            match self.ws.read() {
                Ok(Message::Text(text)) => {
                    self.events.push_back(SocketEvent::Text(text.to_string()))
                }
                Ok(Message::Binary(bytes)) => {
                    self.events.push_back(SocketEvent::Binary(bytes.to_vec()))
                }
                Ok(Message::Close(_)) => self.fail("closed by the relay".into()),
                Ok(_) => {}
                Err(Error::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => self.fail(format!("connection lost: {e}")),
            }
        }
        if !self.closed {
            self.flush();
        }
        out.extend(self.events.drain(..));
    }

    fn close(&mut self) {
        if !self.closed {
            let _ = self.ws.close(None);
            let _ = self.ws.flush();
            self.closed = true;
        }
    }
}

/// The lobby provider at a base URL such as `ws://127.0.0.1:9300`.
pub struct UrlLobby {
    base: String,
}

impl UrlLobby {
    pub fn new(base: &str) -> UrlLobby {
        UrlLobby {
            base: base.trim_end_matches('/').to_string(),
        }
    }

    /// The URL a target connects to; a join code is normalized and checked first, so nothing typed reaches the path
    /// unchecked.
    pub fn url_for(&self, target: &RoomTarget) -> Result<String, String> {
        match target {
            RoomTarget::Create => Ok(format!("{}/v1/rooms/new", self.base)),
            RoomTarget::Join(typed) => normalize_code(typed)
                .map(|code| format!("{}/v1/rooms/{code}", self.base))
                .ok_or_else(|| format!("{typed:?} is not a join code (6 letters and digits)")),
        }
    }
}

impl LobbyProvider for UrlLobby {
    fn connect(&mut self, target: &RoomTarget) -> Result<Box<dyn LobbySocket>, String> {
        let url = self.url_for(target)?;
        Ok(Box::new(WsSocket::connect(&url)?))
    }
}
