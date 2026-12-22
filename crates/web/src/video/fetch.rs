//! The browser's side of the fetch window: each request is a `fetch` with a `Range` header whose body is read
//! in pieces and handed to the queue on the next poll.

use std::sync::{Arc, Mutex, PoisonError};

use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{ReadableStreamDefaultReader, Request, RequestInit, RequestMode, Response};

use super::{FetchQueue, FetchRequest, Transport, response_range};

enum Arrived {
    Bytes(u64, u64, Vec<u8>),
    Done(u64, Option<u64>),
    Failed(u64, String),
}

type Inbox = Arc<Mutex<Vec<Arrived>>>;

#[derive(Default)]
pub(super) struct BrowserTransport(Inbox);

impl Transport for BrowserTransport {
    fn poll(&mut self, queue: &mut FetchQueue) {
        let arrived = std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner));
        for event in arrived {
            match event {
                Arrived::Bytes(serial, offset, data) => queue.deliver(serial, offset, &data),
                Arrived::Done(serial, total) => queue.done(serial, total),
                Arrived::Failed(serial, why) => queue.fail(serial, &why),
            }
        }
        for request in queue.requests() {
            let inbox = self.0.clone();
            spawn_local(async move {
                let serial = request.serial;
                let end = match run(request, &inbox).await {
                    Ok(total) => Arrived::Done(serial, total),
                    Err(why) => Arrived::Failed(serial, why),
                };
                push(&inbox, end);
            });
        }
    }
}

fn push(inbox: &Inbox, event: Arrived) {
    inbox
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(event);
}

fn js(error: JsValue) -> String {
    format!("{error:?}")
}

/// Fetches one range, returning the clip's length when the response shows it.
async fn run(request: FetchRequest, inbox: &Inbox) -> Result<Option<u64>, String> {
    let init = RequestInit::new();
    init.set_mode(RequestMode::SameOrigin);
    let fetch = Request::new_with_str_and_init(&request.url, &init).map_err(js)?;
    let until = request.offset + request.len;
    let range = format!("bytes={}-{}", request.offset, until - 1);
    fetch.headers().set("Range", &range).map_err(js)?;
    let window = web_sys::window().ok_or("no window")?;
    let response: Response = JsFuture::from(window.fetch_with_request(&fetch))
        .await
        .map_err(js)?
        .dyn_into()
        .map_err(js)?;
    let content_range = response.headers().get("Content-Range").map_err(js)?;
    let (mut at, total) =
        response_range(response.status(), request.offset, content_range.as_deref())?;
    let body = response.body().ok_or("the response has no body")?;
    let reader: ReadableStreamDefaultReader = body
        .get_reader()
        .dyn_into()
        .map_err(|other| js(other.into()))?;
    loop {
        let step = JsFuture::from(reader.read()).await.map_err(js)?;
        let field = |name: &str| js_sys::Reflect::get(&step, &name.into()).map_err(js);
        if field("done")?.is_truthy() {
            // A whole-file response that ran out says how long the file is.
            return Ok(total.or((response.status() == 200).then_some(at)));
        }
        let data = js_sys::Uint8Array::new(&field("value")?).to_vec();
        let next = at + data.len() as u64;
        if next > request.offset {
            push(inbox, Arrived::Bytes(request.serial, at, data));
        }
        at = next;
        // A server without ranges sends the rest of the file too: stop once the request is served.
        if response.status() == 200 && at >= until {
            let _ = reader.cancel();
            return Ok(total);
        }
    }
}
