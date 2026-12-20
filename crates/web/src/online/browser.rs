//! `BrowserSocket`, a `LobbySocket` over the page's `WebSocket`, and `BrowserLobby`, its `LobbyProvider`.

use super::{MAX_MESSAGE_BYTES, SocketQueue, room_url};
use netplay::lobby::{LobbyProvider, LobbySocket, RoomTarget, SocketEvent};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::js_sys::{ArrayBuffer, JsString, Uint8Array};
use web_sys::{BinaryType, CloseEvent, Event, MessageEvent, WebSocket};

/// Bytes the browser may hold unsent before more datagrams are dropped (the reliable channel resends them).
const MAX_BUFFERED: u32 = 1 << 20;

/// A WebSocket to a lobby provider; its callbacks feed a [`SocketQueue`] that `poll` drains.
pub struct BrowserSocket {
    ws: WebSocket,
    queue: Rc<RefCell<SocketQueue>>,
    dropped_sends: u64,
    _on_open: Closure<dyn FnMut(Event)>,
    _on_message: Closure<dyn FnMut(MessageEvent)>,
    _on_close: Closure<dyn FnMut(CloseEvent)>,
    _on_error: Closure<dyn FnMut(Event)>,
}

impl BrowserSocket {
    pub fn connect(url: &str) -> Result<BrowserSocket, String> {
        let ws = WebSocket::new(url).map_err(|e| format!("cannot open {url}: {e:?}"))?;
        ws.set_binary_type(BinaryType::Arraybuffer);
        let queue = Rc::new(RefCell::new(SocketQueue::new()));
        let q = queue.clone();
        let on_open = Closure::<dyn FnMut(Event)>::new(move |_: Event| {
            q.borrow_mut().push(SocketEvent::Open);
        });
        let q = queue.clone();
        let on_message = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
            let data = e.data();
            // Sizes are checked before a message is copied into wasm: a string's UTF-8 bytes are at least its UTF-16
            // units, so more units than the limit is too big already.
            if let Some(text) = data.dyn_ref::<JsString>() {
                if text.length() as usize > MAX_MESSAGE_BYTES {
                    return q.borrow_mut().too_big(true);
                }
                q.borrow_mut().push(SocketEvent::Text(String::from(text)));
            } else if let Ok(buffer) = data.dyn_into::<ArrayBuffer>() {
                if buffer.byte_length() as usize > MAX_MESSAGE_BYTES {
                    return q.borrow_mut().too_big(false);
                }
                let bytes = Uint8Array::new(&buffer).to_vec();
                q.borrow_mut().push(SocketEvent::Binary(bytes));
            }
        });
        let q = queue.clone();
        let on_close = Closure::<dyn FnMut(CloseEvent)>::new(move |e: CloseEvent| {
            let reason = match e.reason() {
                r if r.is_empty() => format!("closed by the relay (code {})", e.code()),
                r => format!("closed by the relay (code {}: {r})", e.code()),
            };
            q.borrow_mut().push(SocketEvent::Closed(reason));
        });
        let q = queue.clone();
        let on_error = Closure::<dyn FnMut(Event)>::new(move |_: Event| {
            let reason = "the connection to the relay failed".to_string();
            q.borrow_mut().push(SocketEvent::Closed(reason));
        });
        ws.set_onopen(Some(on_open.as_ref().unchecked_ref()));
        ws.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
        ws.set_onclose(Some(on_close.as_ref().unchecked_ref()));
        ws.set_onerror(Some(on_error.as_ref().unchecked_ref()));
        Ok(BrowserSocket {
            ws,
            queue,
            dropped_sends: 0,
            _on_open: on_open,
            _on_message: on_message,
            _on_close: on_close,
            _on_error: on_error,
        })
    }

    /// Datagrams dropped on the way in (a full queue) and on the way out (a full send buffer).
    pub fn dropped(&self) -> u64 {
        self.queue.borrow().dropped() + self.dropped_sends
    }

    fn open(&self) -> bool {
        self.ws.ready_state() == WebSocket::OPEN
    }

    /// Detaches the callbacks, so none runs after its closure is freed.
    fn detach(&self) {
        self.ws.set_onopen(None);
        self.ws.set_onmessage(None);
        self.ws.set_onclose(None);
        self.ws.set_onerror(None);
    }
}

impl LobbySocket for BrowserSocket {
    fn send_text(&mut self, text: &str) {
        if self.open() {
            let _ = self.ws.send_with_str(text);
        }
    }

    fn send_binary(&mut self, bytes: &[u8]) {
        if !self.open() || self.ws.buffered_amount() > MAX_BUFFERED {
            self.dropped_sends += 1;
            return;
        }
        let _ = self.ws.send_with_u8_array(bytes);
    }

    fn poll(&mut self, out: &mut Vec<SocketEvent>) {
        self.queue.borrow_mut().drain_into(out);
    }

    fn close(&mut self) {
        self.detach();
        let _ = self.ws.close();
        let mut queue = self.queue.borrow_mut();
        if !queue.is_closed() {
            queue.push(SocketEvent::Closed("closed by this player".into()));
        }
    }
}

impl Drop for BrowserSocket {
    fn drop(&mut self) {
        self.detach();
        let _ = self.ws.close();
    }
}

/// The browser's `LobbyProvider` for a provider's base URL (`ws://` or `wss://`).
pub struct BrowserLobby {
    base: String,
}

impl BrowserLobby {
    pub fn new(base: &str) -> BrowserLobby {
        BrowserLobby {
            base: base.to_string(),
        }
    }
}

impl LobbyProvider for BrowserLobby {
    fn connect(&mut self, target: &RoomTarget) -> Result<Box<dyn LobbySocket>, String> {
        let url = room_url(&self.base, target)?;
        Ok(Box::new(BrowserSocket::connect(&url)?))
    }
}
