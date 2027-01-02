#!/bin/sh
# Run from tools/target-profile on macOS with Xcode and an Android NDK.
set -eu
: "${NDK_BIN:?Set NDK_BIN to the NDK LLVM bin directory}"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$NDK_BIN/aarch64-linux-android24-clang"
cargo build --locked --features "${PROBE_FEATURES:-}" --release --target wasm32-unknown-unknown --lib
wasm-bindgen --target web --out-dir target/web target/wasm32-unknown-unknown/release/target_profile.wasm
for triple in aarch64-apple-ios-sim aarch64-linux-android aarch64-apple-ios; do
    cargo build --locked --features "${PROBE_FEATURES:-}" --release --target "$triple" --bin target-profile
done
