use block2::RcBlock;
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2_foundation::{NSBundle, NSString};
use std::collections::VecDeque;
use std::ptr::NonNull;
use std::sync::{Arc, Mutex, PoisonError};
use store::bridge::Link;

/// The loaded `LinternaServices` object and the messages it has sent. The class is declared in the generated Swift
/// file: `start:` takes the block it calls with each message, on any thread, and `send:` takes one message.
pub(super) struct Framework {
    services: Retained<AnyObject>,
    inbox: Arc<Mutex<VecDeque<String>>>,
}

// SAFETY: the only thing done with `services` is sending `send:`, and the Swift class is `final` and `Sendable`, which
// the Swift compiler checks, so it may be messaged from whichever thread owns this.
unsafe impl Send for Framework {}

impl Framework {
    /// Loads the framework from the app's `Frameworks` folder and starts it, or returns `None` without one.
    pub(super) fn load() -> Option<Framework> {
        let folder = NSBundle::mainBundle().privateFrameworksPath()?;
        let path = NSString::from_str(&format!("{folder}/LinternaServices.framework"));
        let bundle = NSBundle::bundleWithPath(&path)?;
        // SAFETY: loading runs the framework's initializers. It is part of this app, signed with it.
        if !unsafe { bundle.load() } {
            return None;
        }
        let class = AnyClass::get(c"LinternaServices")?;
        let inbox = Arc::new(Mutex::new(VecDeque::new()));
        let heard = Arc::clone(&inbox);
        let reply = RcBlock::new(move |message: NonNull<NSString>| {
            // SAFETY: the framework passes a string that lives for this call.
            let message = unsafe { message.as_ref() }.to_string();
            let mut heard = heard.lock().unwrap_or_else(PoisonError::into_inner);
            heard.push_back(message);
        });
        // SAFETY: `new` returns an owned object, and `start:` takes a block of one string that returns nothing, which
        // it copies and keeps. The block holds only an `Arc<Mutex<..>>`, so it may be called from any thread.
        let services = unsafe {
            let services: Retained<AnyObject> = msg_send![class, new];
            let _: () = msg_send![&*services, start: &*reply];
            services
        };
        Some(Framework { services, inbox })
    }
}

impl Link for Framework {
    fn name(&self) -> &'static str {
        "app-store"
    }

    fn send(&mut self, message: String) {
        let message = NSString::from_str(&message);
        // SAFETY: `send:` takes one string and returns nothing.
        let _: () = unsafe { msg_send![&*self.services, send: &*message] };
    }

    fn receive(&mut self) -> Option<String> {
        self.inbox
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
    }
}
