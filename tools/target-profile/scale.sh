#!/bin/sh
set -eu
cargo build --locked --features scaling --release --target wasm32-unknown-unknown --lib
wasm-bindgen --target web --out-dir target/scale target/wasm32-unknown-unknown/release/target_profile.wasm
cargo build --locked --features scaling --release --target aarch64-apple-ios-sim --bin target-profile
cp target/aarch64-apple-ios-sim/release/target-profile target/scale/probe
# Restore the normal simulator binary for subsequent Drop Line runs.
cargo build --locked --release --target aarch64-apple-ios-sim --bin target-profile
