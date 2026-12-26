use crate::HttpStoreConfig;
use crate::client::Client;
use game::purchases::Outcome;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use store::{StoreAnswer, StoreRequest};

/// What the game's side sends.
pub enum Ask {
    Store(StoreRequest),
}

/// The thread that talks to the server.
pub struct Worker {
    client: Client,
    say: mpsc::Sender<StoreAnswer>,
    /// The game is gone, so what it asked last need not be sent: an unfinished purchase comes again.
    closed: Arc<AtomicBool>,
}

impl Worker {
    pub fn new(
        config: HttpStoreConfig,
        say: mpsc::Sender<StoreAnswer>,
        closed: Arc<AtomicBool>,
    ) -> Worker {
        Worker {
            client: Client::new(config),
            say,
            closed,
        }
    }

    pub fn run(mut self, asked: &mpsc::Receiver<Ask>) {
        while let Ok(ask) = asked.recv() {
            if self.closed.load(Ordering::Acquire) {
                return;
            }
            let answers = self.answer(ask);
            for answer in answers.unwrap_or_else(|why| vec![StoreAnswer::Unavailable(why)]) {
                let _ = self.say.send(answer);
            }
        }
    }

    fn answer(&mut self, ask: Ask) -> Result<Vec<StoreAnswer>, String> {
        Ok(match ask {
            Ask::Store(StoreRequest::Products(_)) => {
                vec![StoreAnswer::Products(self.client.products()?)]
            }
            Ask::Store(StoreRequest::Refresh) => self.client.entitlements()?.answers(),
            Ask::Store(StoreRequest::Restore) => {
                let mut answers = self.client.entitlements()?.answers();
                answers.push(ended(None, Outcome::Restored));
                answers
            }
            Ask::Store(StoreRequest::Finish(transaction)) => {
                self.client.finish(&transaction)?;
                vec![StoreAnswer::Finished(transaction)]
            }
            Ask::Store(StoreRequest::Buy { product }) => {
                vec![ended(Some(product), Outcome::Unavailable)]
            }
            Ask::Store(StoreRequest::Manage) => Vec::new(),
        })
    }
}

fn ended(product: Option<String>, outcome: Outcome) -> StoreAnswer {
    StoreAnswer::Ended { product, outcome }
}
