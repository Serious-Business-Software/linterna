//! Host toolchain check (`wasm32-unknown-unknown`) for `build_sms`.

use builders::{Need, tools};
use std::path::Path;

pub const WASM_TARGET: &str = "wasm32-unknown-unknown";

/// Injectable host toolchain probe for `build_sms`.
#[derive(Clone, Debug)]
pub struct Tools {
    pub check_target: fn(&Path) -> Option<Need>,
}

impl Default for Tools {
    fn default() -> Tools {
        Tools {
            check_target: default_check_target,
        }
    }
}

fn default_check_target(root: &Path) -> Option<Need> {
    tools::rust_target(root, WASM_TARGET)
}

impl Tools {
    pub fn needs(&self, root: &Path) -> Vec<Need> {
        (self.check_target)(root).into_iter().collect()
    }
}
