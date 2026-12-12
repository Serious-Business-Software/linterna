//! The `linterna` command line.
#![forbid(unsafe_code)]

fn main() -> std::process::ExitCode {
    app::tool::main(app::Catalog::builtin())
}
