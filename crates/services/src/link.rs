/// A channel to the half of a service that is platform code, such as Swift or Kotlin: one line of text for each
/// message. Neither [`Link::send`] nor [`Link::receive`] may block.
pub trait Link: Send {
    /// Names what is at the other end, such as `app-store`; never a secret.
    fn name(&self) -> &'static str;
    fn send(&mut self, message: String);
    /// The next message the platform code sent.
    fn receive(&mut self) -> Option<String>;
}

impl Link for Box<dyn Link> {
    fn name(&self) -> &'static str {
        (**self).name()
    }

    fn send(&mut self, message: String) {
        (**self).send(message);
    }

    fn receive(&mut self) -> Option<String> {
        (**self).receive()
    }
}
