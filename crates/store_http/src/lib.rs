//! A store over HTTP for games sold as a direct download: [`HttpStore`] is a [`StoreBackend`] for any server that
//! speaks `docs/store-protocol.md`. A thread of its own does the talking, so no call blocks. It runs on native
//! targets only: a browser needs an adapter of its own.

#![forbid(unsafe_code)]

mod address;
mod browser;
mod client;
mod config;
mod worker;

pub use config::{HttpStoreConfig, TIMEOUT};

use services::Sheet;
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
    /// A checkout is open in the browser.
    waiting: Arc<AtomicBool>,
}

impl HttpStore {
    /// Checks `config` and starts the thread. Nothing is sent before the first request. A checkout opens in the
    /// player's browser.
    pub fn new(config: HttpStoreConfig) -> Result<HttpStore, String> {
        HttpStore::opening_with(config, browser::open)
    }

    /// Like [`HttpStore::new`], with `open` to show the player a page, called on the store's thread. It only gets
    /// addresses that are `https://` or on this machine.
    pub fn opening_with(
        config: HttpStoreConfig,
        open: impl FnMut(&str) -> Result<(), String> + Send + 'static,
    ) -> Result<HttpStore, String> {
        let config = config.checked()?;
        let url = config.url.clone();
        let (asks, asked) = mpsc::channel();
        let (say, answers) = mpsc::channel();
        let closed = Arc::new(AtomicBool::new(false));
        let waiting = Arc::new(AtomicBool::new(false));
        let (gone, open_page) = (Arc::clone(&closed), Arc::clone(&waiting));
        let worker = Worker::new(config, Box::new(open), say, gone, open_page);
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
            waiting,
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

    fn sheet(&self) -> Option<Sheet> {
        let waiting = self.waiting.load(Ordering::Acquire);
        waiting.then(|| Sheet {
            title: "Pay in your browser".into(),
            lines: vec!["Come back here when you are done.".into()],
            choices: vec!["Open the page again".into(), "Cancel".into()],
        })
    }

    fn choose(&mut self, choice: usize) {
        let ask = match choice {
            0 => Ask::OpenAgain,
            1 => {
                // The thread may be in a request, and the player should not have to wait for it.
                self.waiting.store(false, Ordering::Release);
                Ask::Cancel
            }
            _ => return,
        };
        if let Some(asks) = &self.asks {
            let _ = asks.send(ask);
        }
    }
}

impl Drop for HttpStore {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
    }
}
