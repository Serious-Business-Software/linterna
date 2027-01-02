set -e
d=$1
mkdir -p "$d"
d=$(cd "$d" && pwd)
cd "$(dirname "$0")"
export CARGO_BUILD_JOBS=3
: "${NDK_BIN:?set NDK_BIN to the Android NDK LLVM bin directory}"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$NDK_BIN/aarch64-linux-android24-clang"
cargo build --release --locked --bin physics3d-profile
cp target/release/physics3d-profile "$d/mac"
cargo build --release --locked --target wasm32-unknown-unknown --lib
wasm-bindgen --target web --out-name target_profile --out-dir "$d/web" target/wasm32-unknown-unknown/release/physics3d_profile.wasm
for triple in aarch64-apple-ios-sim aarch64-apple-ios aarch64-linux-android; do
 cargo build --locked --release --target "$triple" --bin physics3d-profile
 cp target/$triple/release/physics3d-profile "$d/$triple"
done
