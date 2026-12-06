//! The `app` binary, the old name of `linterna`, kept as a compatibility alias.
#![forbid(unsafe_code)]

fn main() -> anyhow::Result<()> {
    app::main_entry()
}
