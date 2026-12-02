//! Whether opening hardware devices is disabled, read from `LINTERNA_NO_DEVICES`.
//!
//! The audio crate keeps its own copy of this rule because it sits below the runtime.

/// True when a `LINTERNA_NO_DEVICES` value disables devices: non-empty and not `"0"`.
pub fn disabled_value(value: &str) -> bool {
    !value.is_empty() && value != "0"
}

/// True when `LINTERNA_NO_DEVICES` is set to a value that disables devices.
pub fn disabled() -> bool {
    std::env::var_os("LINTERNA_NO_DEVICES").is_some_and(|v| disabled_value(&v.to_string_lossy()))
}
