//! Pipeline error scopes (render contract, Fixed rule 12). Pipelines are made inside a validation error scope, so a
//! driver's or browser's refusal is an error and never a panic. On native the scope is awaited at once; on the web
//! it resolves later, and until it does the pipeline is pending and its items draw with the fallback. A refusal
//! names the compiler's first error, placed in the game's file when it points there.

use crate::shader::{ShaderError, ShaderErrorKind};
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

/// What a scope resolves to: `None` when the pipeline was made, else why it was refused.
#[cfg(not(target_arch = "wasm32"))]
type Check = Pin<Box<dyn Future<Output = Option<ShaderError>> + Send>>;
#[cfg(target_arch = "wasm32")]
type Check = Pin<Box<dyn Future<Output = Option<ShaderError>>>>;

/// A value made inside an error scope that has not resolved yet.
pub struct Scoped<T> {
    value: T,
    check: Check,
}

impl<T> Scoped<T> {
    /// `value`, usable once `check` resolves to `None`.
    pub fn new(
        value: T,
        check: impl Future<Output = Option<ShaderError>> + wgpu::WasmNotSend + 'static,
    ) -> Scoped<T> {
        let check = Box::pin(check);
        Scoped { value, check }
    }
}

/// A pipeline, or a material's set of them, and where its error scope stands.
pub enum Made<T> {
    Ready(T),
    Pending(Scoped<T>),
    Failed(ShaderError),
}

impl<T> Made<T> {
    /// Polls a pending scope once without blocking, keeping its outcome when it has one.
    pub fn settle(&mut self) {
        let Made::Pending(s) = self else {
            return;
        };
        let mut cx = Context::from_waker(Waker::noop());
        let Poll::Ready(error) = s.check.as_mut().poll(&mut cx) else {
            return;
        };
        let gone = ShaderError::new("", ShaderErrorKind::Pipeline, None, String::new());
        *self = match (error, std::mem::replace(self, Made::Failed(gone))) {
            (Some(e), _) => Made::Failed(e),
            (None, Made::Pending(s)) => Made::Ready(s.value),
            (None, other) => other,
        };
    }

    /// The outcome once the scope has resolved, else the scope still pending.
    pub fn resolved(self) -> Result<Result<T, ShaderError>, Scoped<T>> {
        match self {
            Made::Ready(v) => Ok(Ok(v)),
            Made::Failed(e) => Ok(Err(e)),
            Made::Pending(s) => Err(s),
        }
    }

    pub fn is_pending(&self) -> bool {
        matches!(self, Made::Pending(_))
    }

    /// The value, once its scope has passed.
    pub fn ready(&self) -> Option<&T> {
        match self {
            Made::Ready(v) => Some(v),
            _ => None,
        }
    }

    /// Why the value was refused, once its scope has failed.
    pub fn error(&self) -> Option<&ShaderError> {
        match self {
            Made::Failed(e) => Some(e),
            _ => None,
        }
    }
}

/// `value`, made after `scope` was pushed, from `module`: awaited at once on native, pending on the web until the
/// browser answers. `own_lines` is the number of lines of the game's file at the start of the module (0 for the
/// engine's own), which places a compiler message.
pub fn made<T>(
    value: T,
    shader: &str,
    own_lines: u32,
    scope: wgpu::ErrorScopeGuard,
    module: &wgpu::ShaderModule,
) -> Made<T> {
    let (shader, error, info) = (
        shader.to_string(),
        scope.pop(),
        module.get_compilation_info(),
    );
    let check = async move {
        let e = error.await?;
        Some(pipeline_error(&shader, own_lines, &e, &info.await))
    };
    #[cfg(not(target_arch = "wasm32"))]
    let made = match pollster::block_on(check) {
        Some(e) => Made::Failed(e),
        None => Made::Ready(value),
    };
    #[cfg(target_arch = "wasm32")]
    let made = {
        let mut m = Made::Pending(Scoped::new(value, check));
        m.settle();
        m
    };
    made
}

/// The error a refused pipeline of `shader` reports: the compiler's first error, at its place when that is inside
/// the game's file (its first `own_lines` lines), else the scope's error on one line.
pub fn pipeline_error(
    shader: &str,
    own_lines: u32,
    error: &wgpu::Error,
    info: &wgpu::CompilationInfo,
) -> ShaderError {
    let kind = ShaderErrorKind::Pipeline;
    let is_error =
        |m: &&wgpu::CompilationMessage| m.message_type == wgpu::CompilationMessageType::Error;
    if let Some(m) = info.messages.iter().find(is_error) {
        let inside = m.location.filter(|l| l.line_number <= own_lines);
        let at = inside.map(|l| (l.line_number, l.line_position));
        return ShaderError::new(shader, kind, at, m.message.clone());
    }
    // One line: the error and its causes, without wgpu's headings.
    let text = error.to_string();
    let skip = |l: &&str| l.is_empty() || *l == "Validation Error" || *l == "Caused by:";
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !skip(l)).collect();
    ShaderError::new(shader, kind, None, lines.join(": "))
}
