//! The thread that reads and writes the tools and the mailbox (rule 20), so that no file there, however many or whatever
//! they are, holds up a frame. The frame takes one letter at a time from it.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::time::Duration;
use tools::{Asked, Listed, Report, Shelf, Tool, Window};

/// How often the thread looks for requests.
const TURN: Duration = Duration::from_millis(100);
/// How long a window that closes waits for its last results to be written.
const LAST: Duration = Duration::from_millis(500);

/// What the frame asks of the thread. The number comes back with the answer.
#[derive(Debug)]
pub enum Post {
    Load(u32, String),
    List(u32),
    Tell(Report),
    /// The answer to the agent's request, as for [`Window::answer`].
    Answer(Option<Report>),
    End,
}

/// What the thread has for the frame.
#[derive(Debug, PartialEq)]
pub enum Letter {
    /// The saved tool of [`Post::Load`], or why there is none.
    Loaded(u32, String, Result<Tool, String>),
    Listed(u32, Result<Vec<Listed>, String>),
    /// An agent's request. No other comes before [`Post::Answer`].
    Asked(Asked),
}

/// The frame's end.
pub struct Mail {
    posts: Sender<Post>,
    letters: Receiver<Letter>,
}

impl Mail {
    pub fn post(&self, post: Post) {
        // Without the thread there is nobody to tell.
        let _ = self.posts.send(post);
    }

    pub fn take(&self) -> Option<Letter> {
        self.letters.try_recv().ok()
    }

    /// Ends the thread, once it has written what it was given or that has taken too long.
    pub fn end(&self) {
        self.post(Post::End);
        while self.letters.recv_timeout(LAST).is_ok() {}
    }
}

/// The thread's work, which a test does by hand with [`Mailman::turn`].
pub struct Mailman {
    window: Option<Window>,
    dir: PathBuf,
    game: String,
    posts: Receiver<Post>,
    letters: Sender<Letter>,
    said: Option<String>,
}

impl Mailman {
    /// The two ends of the mail of a window of `game` that takes the tools in `dir`.
    pub fn new(dir: &Path, game: &str) -> (Mail, Mailman) {
        let ((posts, inbox), (outbox, letters)) = (channel(), channel());
        let man = Mailman {
            window: None,
            dir: dir.into(),
            game: game.into(),
            posts: inbox,
            letters: outbox,
            said: None,
        };
        (Mail { posts, letters }, man)
    }

    /// Does what was posted, then looks at the mailbox. The first turn makes the window known. `now` is Unix time.
    /// `false` once the window has closed.
    pub fn turn(&mut self, now: Duration) -> bool {
        if self.window.is_none() {
            match Window::start(&self.dir, &self.game, now) {
                Ok(window) => self.window = Some(window),
                Err(why) => self.say(&why.to_string()),
            }
        }
        loop {
            let go_on = match self.posts.try_recv() {
                Ok(post) => self.does(post),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => false,
            };
            if !go_on {
                return self.ended();
            }
        }
        match self.window.as_mut().map(|window| window.turn(now)) {
            Some(Ok(Some(asked))) => self.send(Letter::Asked(asked)),
            Some(Err(why)) => self.say(&why.to_string()),
            _ => {}
        }
        true
    }

    fn does(&mut self, post: Post) -> bool {
        let done = match (post, &mut self.window) {
            (Post::Load(n, name), _) => {
                let tool = Shelf::new(&self.dir).load(&name).map_err(|e| e.to_string());
                self.send(Letter::Loaded(n, name, tool));
                Ok(())
            }
            (Post::List(n), _) => {
                let list = Shelf::new(&self.dir).list(Some(&self.game));
                self.send(Letter::Listed(n, list.map_err(|e| e.to_string())));
                Ok(())
            }
            (Post::Tell(report), Some(window)) => window.tell(report),
            (Post::Answer(report), Some(window)) => window.answer(report),
            (Post::End, _) => return false,
            (_, None) => Ok(()),
        };
        if let Err(why) = done {
            self.say(&why.to_string());
        }
        true
    }

    fn ended(&mut self) -> bool {
        if let Some(window) = self.window.take() {
            window.end();
        }
        false
    }

    fn send(&self, letter: Letter) {
        let _ = self.letters.send(letter);
    }

    /// Says what is wrong with the mailbox, once while it stays the same.
    fn say(&mut self, why: &str) {
        if self.said.as_deref() != Some(why) {
            eprintln!("tools: {why}");
            self.said = Some(why.into());
        }
    }

    fn run(mut self) {
        let now = || {
            let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
            since.unwrap_or_default()
        };
        while self.turn(now()) {
            let go_on = match self.posts.recv_timeout(TURN) {
                Ok(post) => self.does(post),
                Err(why) => why == RecvTimeoutError::Timeout,
            };
            if !go_on {
                self.ended();
                return;
            }
        }
    }
}

/// Starts the thread for a window of `game`.
pub fn start(dir: &Path, game: &str) -> Mail {
    let (mail, man) = Mailman::new(dir, game);
    let thread = std::thread::Builder::new().name("tools".into());
    if let Err(why) = thread.spawn(|| man.run()) {
        eprintln!("tools: {why}");
    }
    mail
}
