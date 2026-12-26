//! Messages between the Rust side of a service and its half in Kotlin, which `MainActivity` holds: a store or a
//! platform's leaderboards.

use jni::objects::JValue;
use jni::{jni_sig, jni_str};
use services::{Link, Mail};

static MAIL: Mail = Mail::new();

pub(crate) fn push(service: &str, message: String) {
    MAIL.put(service, message);
}

/// The Kotlin half of `service`, or `None` in an app whose project was generated without it.
pub fn link(service: &'static str) -> Option<Box<dyn Link>> {
    let there = crate::app::with_activity(|env, activity| {
        let name = env.new_string(service)?;
        let found = env.call_method(
            activity,
            jni_str!("hasService"),
            jni_sig!("(Ljava/lang/String;)Z"),
            &[JValue::Object(&name)],
        );
        match found {
            Ok(found) => found.z(),
            // The activity has no such method, since the game asks for no service.
            Err(_) => {
                env.exception_clear();
                Ok(false)
            }
        }
    });
    if there != Some(true) {
        return None;
    }
    MAIL.open(service);
    Some(Box::new(Kotlin(service)))
}

struct Kotlin(&'static str);

impl Link for Kotlin {
    fn name(&self) -> &'static str {
        self.0
    }

    fn send(&mut self, message: String) {
        let _ = crate::app::with_activity(|env, activity| {
            let service = env.new_string(self.0)?;
            let message = env.new_string(&message)?;
            env.call_method(
                activity,
                jni_str!("serviceSend"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;)V"),
                &[JValue::Object(&service), JValue::Object(&message)],
            )?;
            Ok(())
        });
    }

    fn receive(&mut self) -> Option<String> {
        MAIL.take(self.0)
    }
}
