//! Fixed rule 12 of the render contract on the web: a pipeline's error scope resolves later there, so the pipeline
//! stays pending (drawn with the fallback) until its scope does, then is ready or has failed with kind `pipeline`.
//! A failure names the browser compiler's first error, placed in the game's file when it points there.

use render::scope::{Made, Scoped, pipeline_error};
use render::shader::{ShaderError, ShaderErrorKind};
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

/// Resolves to `result` on its `after`th poll.
struct Later {
    after: u32,
    result: Option<ShaderError>,
}

impl Future for Later {
    type Output = Option<ShaderError>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        self.after = self.after.saturating_sub(1);
        if self.after == 0 {
            Poll::Ready(self.result.take())
        } else {
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    }
}

fn refused(message: &str) -> ShaderError {
    ShaderError {
        shader: "glow".to_string(),
        kind: ShaderErrorKind::Pipeline,
        line: Some(3),
        column: Some(5),
        message: message.to_string(),
    }
}

#[test]
fn a_pipeline_is_pending_until_its_scope_passes() {
    let later = Later {
        after: 3,
        result: None,
    };
    let mut made = Made::Pending(Scoped::new("pipeline", later));
    assert!(made.is_pending());
    assert_eq!((made.ready(), made.error()), (None, None));
    made.settle();
    made.settle();
    assert!(made.is_pending(), "two polls are not enough");
    made.settle();
    assert!(!made.is_pending());
    assert_eq!(made.ready(), Some(&"pipeline"));
    made.settle();
    assert_eq!(made.ready(), Some(&"pipeline"), "settling again keeps it");
}

#[test]
fn a_refused_pipeline_fails_with_its_error() {
    let later = Later {
        after: 2,
        result: Some(refused("no")),
    };
    let mut made = Made::Pending(Scoped::new(7, later));
    made.settle();
    assert!(made.is_pending());
    made.settle();
    assert_eq!(made.ready(), None);
    assert_eq!(made.error(), Some(&refused("no")));
    let failed: Made<u8> = Made::Failed(refused("yes"));
    assert_eq!(failed.error(), Some(&refused("yes")));
    assert!(Made::Ready(1).ready() == Some(&1));
}

fn message(
    text: &str,
    at: Option<(u32, u32)>,
    kind: wgpu::CompilationMessageType,
) -> wgpu::CompilationMessage {
    wgpu::CompilationMessage {
        message: text.to_string(),
        message_type: kind,
        location: at.map(|(line_number, line_position)| wgpu::SourceLocation {
            line_number,
            line_position,
            offset: 0,
            length: 1,
        }),
    }
}

fn scope_error() -> wgpu::Error {
    let source: Box<dyn std::error::Error + Send + Sync> = "shader module is invalid".into();
    wgpu::Error::Validation {
        source,
        description: "Validation Error\n\nCaused by:\n  In Device::create_render_pipeline\n    shader module is invalid\n".to_string(),
    }
}

#[test]
fn the_browser_compiler_error_is_placed_in_the_game_file() {
    use wgpu::CompilationMessageType::{Error, Info, Warning};
    let info = wgpu::CompilationInfo {
        messages: vec![
            message("unused", Some((2, 1)), Warning),
            message(
                "derivative in non-uniform control flow",
                Some((4, 7)),
                Error,
            ),
            message("later", Some((5, 1)), Error),
            message("note", None, Info),
        ],
    };
    let e = pipeline_error("glow", 10, &scope_error(), &info);
    assert_eq!(e.kind, ShaderErrorKind::Pipeline);
    assert_eq!((e.line, e.column), (Some(4), Some(7)));
    assert_eq!(e.message, "derivative in non-uniform control flow");
    assert_eq!(
        e.to_string(),
        "shaders/glow.wgsl:4:7: pipeline: derivative in non-uniform control flow"
    );

    let prelude = wgpu::CompilationInfo {
        messages: vec![message("bad helper", Some((14, 3)), Error)],
    };
    let e = pipeline_error("glow", 10, &scope_error(), &prelude);
    assert_eq!(
        (e.line, e.column),
        (None, None),
        "line 14 is past the game's 10"
    );
    assert_eq!(e.message, "bad helper");

    let none = wgpu::CompilationInfo { messages: vec![] };
    let e = pipeline_error("glow", 10, &scope_error(), &none);
    assert_eq!((e.line, e.column), (None, None));
    assert_eq!(
        e.message,
        "In Device::create_render_pipeline: shader module is invalid"
    );
}
