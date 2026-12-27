use crate::client::{Client, Entitlements, Page};
use crate::{HttpStoreConfig, address};
use game::purchases::Outcome;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError::Disconnected};
use std::time::{Duration, Instant};
use store::{StoreAnswer, StoreRequest};

/// What the game's side sends.
pub enum Ask {
    Store(StoreRequest),
    OpenAgain,
    Cancel,
}

type Opener = Box<dyn FnMut(&str) -> Result<(), String> + Send>;

/// The thread that talks to the server.
pub struct Worker {
    client: Client,
    open: Opener,
    say: mpsc::Sender<StoreAnswer>,
    /// The game is gone, so what it asked last need not be sent: an unfinished purchase comes again.
    closed: Arc<AtomicBool>,
    /// Whether to show the player that a page is open.
    waiting: Arc<AtomicBool>,
    checkout: Option<Checkout>,
    check_every: Duration,
    wait: Duration,
}

/// The purchase that is open in the browser.
struct Checkout {
    product: String,
    page: Page,
    /// When to ask next whether it is paid.
    look_at: Instant,
    until: Instant,
}

impl Worker {
    pub fn new(
        config: HttpStoreConfig,
        open: Opener,
        say: mpsc::Sender<StoreAnswer>,
        closed: Arc<AtomicBool>,
        waiting: Arc<AtomicBool>,
    ) -> Worker {
        Worker {
            check_every: config.check_every,
            wait: config.wait,
            client: Client::new(config),
            open,
            say,
            closed,
            waiting,
            checkout: None,
        }
    }

    pub fn run(mut self, asked: &mpsc::Receiver<Ask>) {
        loop {
            let ask = match &self.checkout {
                Some(c) => asked.recv_timeout(c.look_at.saturating_duration_since(Instant::now())),
                None => asked.recv().map_err(|_| Disconnected),
            };
            if matches!(ask, Err(Disconnected)) || self.closed.load(Ordering::Acquire) {
                return;
            }
            let answers = match ask {
                Ok(ask) => self.answer(ask),
                Err(_) => self.look(),
            };
            let answers = answers.unwrap_or_else(|why| match &self.checkout {
                // The server may be back before the player has paid.
                Some(_) => Vec::new(),
                None => vec![StoreAnswer::Unavailable(why)],
            });
            for answer in answers {
                let _ = self.say.send(answer);
            }
        }
    }

    fn answer(&mut self, ask: Ask) -> Result<Vec<StoreAnswer>, String> {
        Ok(match ask {
            Ask::Store(StoreRequest::Products(_)) => {
                vec![StoreAnswer::Products(self.client.products()?)]
            }
            Ask::Store(StoreRequest::Refresh) => {
                let now = self.client.entitlements()?;
                let end = self.settle(&now);
                now.answers().into_iter().chain(end).collect()
            }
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
                self.close();
                let Some(page) = self.client.checkout(&product)? else {
                    return Ok(vec![ended(Some(product), Outcome::Failed)]);
                };
                // Before the page opens, so that the player is never at an open page with nothing said about it.
                self.waiting.store(true, Ordering::Release);
                self.show_checkout(&page.url)?;
                let now = Instant::now();
                self.checkout = Some(Checkout {
                    product,
                    page,
                    look_at: now + self.check_every,
                    until: now + self.wait,
                });
                Vec::new()
            }
            Ask::Store(StoreRequest::Manage) => {
                if let Some(page) = self.client.manage()? {
                    self.show(&page.url)?;
                }
                Vec::new()
            }
            Ask::OpenAgain => {
                if let Some(checkout) = self.checkout.take() {
                    self.show_checkout(&checkout.page.url)?;
                    self.checkout = Some(checkout);
                }
                Vec::new()
            }
            Ask::Cancel => self.end(Outcome::Cancelled),
        })
    }

    /// Asks whether the open checkout has ended.
    fn look(&mut self) -> Result<Vec<StoreAnswer>, String> {
        let now = Instant::now();
        match &mut self.checkout {
            Some(checkout) if now < checkout.until => checkout.look_at = now + self.check_every,
            _ => return Ok(self.end(Outcome::Failed)),
        }
        let now = self.client.entitlements()?;
        let end = self.settle(&now);
        if self.checkout.is_some() {
            return Ok(end);
        }
        Ok(now.answers().into_iter().chain(end).collect())
    }

    /// Ends the open checkout if the server says it has ended. That it was paid is told as `Bought`.
    fn settle(&mut self, now: &Entitlements) -> Vec<StoreAnswer> {
        let open = self.checkout.as_ref();
        match open.and_then(|c| now.end_of(&c.page.checkout)) {
            Some(Outcome::Purchased) => {
                self.close();
                Vec::new()
            }
            Some(outcome) => self.end(outcome),
            None => Vec::new(),
        }
    }

    fn end(&mut self, outcome: Outcome) -> Vec<StoreAnswer> {
        let end = |c: Checkout| ended(Some(c.product), outcome);
        self.close().map(end).into_iter().collect()
    }

    fn close(&mut self) -> Option<Checkout> {
        self.waiting.store(false, Ordering::Release);
        self.checkout.take()
    }

    /// Opens the page of a checkout. If it does not open, the purchase is over.
    fn show_checkout(&mut self, url: &str) -> Result<(), String> {
        self.show(url)
            .inspect_err(|_| self.waiting.store(false, Ordering::Release))
    }

    fn show(&mut self, url: &str) -> Result<(), String> {
        if !address::safe(url) {
            return Err("the server's page has an address that is not safe to open".into());
        }
        (self.open)(url).map_err(|why| format!("the browser did not open: {why}"))
    }
}

fn ended(product: Option<String>, outcome: Outcome) -> StoreAnswer {
    StoreAnswer::Ended { product, outcome }
}
