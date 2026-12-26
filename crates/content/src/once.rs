//! Values made once and then shared: the standard library's `OnceLock` and a locked list, or without `std` the same
//! two things from atomics alone.
//!
//! Without `std` two threads that ask first at the same moment may both make the value; one of the two is kept and
//! everyone gets that one. A handheld runs one game thread, so there it is made once.

#[cfg(not(feature = "std"))]
use alloc::boxed::Box;
use alloc::sync::Arc;
#[cfg(feature = "std")]
use alloc::vec::Vec;
use core::any::Any;

type Shared = Arc<dyn Any + Send + Sync>;

/// A value made on first use, for a `static`.
#[cfg(feature = "std")]
pub struct Once<T>(std::sync::OnceLock<T>);
#[cfg(not(feature = "std"))]
pub struct Once<T>(once_cell::race::OnceBox<T>);

#[cfg(feature = "std")]
impl<T> Once<T> {
    pub const fn new() -> Once<T> {
        Once(std::sync::OnceLock::new())
    }

    /// The value, made by `make` when there is none yet.
    pub fn get_or_init(&self, make: impl FnOnce() -> T) -> &T {
        self.0.get_or_init(make)
    }
}

#[cfg(not(feature = "std"))]
impl<T> Once<T> {
    pub const fn new() -> Once<T> {
        Once(once_cell::race::OnceBox::new())
    }

    /// The value, made by `make` when there is none yet.
    pub fn get_or_init(&self, make: impl FnOnce() -> T) -> &T {
        self.0.get_or_init(|| Box::new(make()))
    }
}

impl<T> Default for Once<T> {
    fn default() -> Once<T> {
        Once::new()
    }
}

/// One value of each type, made on first use.
#[cfg(feature = "std")]
#[derive(Default)]
pub(crate) struct Cache(std::sync::Mutex<Vec<Shared>>);

#[cfg(feature = "std")]
impl Cache {
    pub fn get_or<T: Any + Send + Sync>(&self, make: impl FnOnce() -> T) -> Arc<T> {
        let mut cache = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(found) = cache.iter().find_map(|v| v.clone().downcast::<T>().ok()) {
            return found;
        }
        let made = Arc::new(make());
        cache.push(made.clone());
        made
    }
}

/// A list that only ever grows at its end.
#[cfg(not(feature = "std"))]
#[derive(Default)]
pub(crate) struct Cache(once_cell::race::OnceBox<Link>);

#[cfg(not(feature = "std"))]
struct Link {
    value: Shared,
    next: Cache,
}

#[cfg(not(feature = "std"))]
impl Cache {
    pub fn get_or<T: Any + Send + Sync>(&self, make: impl FnOnce() -> T) -> Arc<T> {
        let (mut end, mut make, mut made) = (self, Some(make), None);
        loop {
            while let Some(link) = end.0.get() {
                if let Ok(found) = link.value.clone().downcast::<T>() {
                    return found;
                }
                end = &link.next;
            }
            if let Some(make) = make.take() {
                made = Some(Arc::new(make()));
            }
            // Someone else may take the end first; then the walk goes on from what they added.
            if let Some(value) = made.clone() {
                let next = Cache::default();
                let _ = end.0.set(Box::new(Link { value, next }));
            }
        }
    }
}
