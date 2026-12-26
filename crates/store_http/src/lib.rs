//! A store over HTTP for games sold as a direct download: [`HttpStore`] is a [`StoreBackend`] for any server that
//! speaks `docs/store-protocol.md`. A thread of its own does the talking, so no call blocks. It runs on native
//! targets only: a browser needs an adapter of its own.

#![forbid(unsafe_code)]

mod address;
mod client;
mod config;
mod worker;

pub use config::{HttpStoreConfig, TIMEOUT};

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::{fmt, thread};
use store::{StoreAnswer, StoreBackend, StoreRequest};
use worker::{Ask, Worker};

/// One player's store on a server that speaks the store protocol.
pub struct HttpStore {
    url: String,
    /// `None` once the thread is gone and that has been said.
    asks: Option<mpsc::Sender<Ask>>,
    answers: mpsc::Receiver<StoreAnswer>,
    closed: Arc<AtomicBool>,
}

impl HttpStore {
    /// Checks `config` and starts the thread. Nothing is sent before the first request.
    pub fn new(config: HttpStoreConfig) -> Result<HttpStore, String> {
        let config = config.checked()?;
        let url = config.url.clone();
        let (asks, asked) = mpsc::channel();
        let (say, answers) = mpsc::channel();
        let closed = Arc::new(AtomicBool::new(false));
        let worker = Worker::new(config, say, Arc::clone(&closed));
        // Nobody waits for the thread: it ends by itself after the request it is in.
        thread::Builder::new()
            .name("store-http".into())
            .spawn(move || worker.run(&asked))
            .map_err(|e| format!("cannot start the store's thread: {e}"))?;
        Ok(HttpStore {
            url,
            asks: Some(asks),
            answers,
            closed,
        })
    }
}

impl fmt::Debug for HttpStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HttpStore({})", self.url)
    }
}

impl StoreBackend for HttpStore {
    fn id(&self) -> String {
        format!("http:{}", self.url)
    }

    fn begin(&mut self, request: StoreRequest) {
        if let Some(asks) = &self.asks {
            // If the thread is gone, `poll` says so.
            let _ = asks.send(Ask::Store(request));
        }
    }

    fn poll(&mut self) -> Option<StoreAnswer> {
        match self.answers.try_recv() {
            Ok(answer) => Some(answer),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.asks.take()?;
                let why = "the store's thread stopped".into();
                Some(StoreAnswer::Unavailable(why))
            }
        }
    }
}

impl Drop for HttpStore {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
    }
}
