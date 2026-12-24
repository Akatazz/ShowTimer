#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
FFI_CRATE="showtimer-ffi"
LIB_NAME="showtimer_ffi"
OUT_PKG="${ROOT_DIR}/apps/macos-swift/Packages/ShowTimerCoreKit"
GENERATED_DIR="${OUT_PKG}/Generated"
HEADERS_DIR="${GENERATED_DIR}/Headers"
XCFRAMEWORK_OUT="${OUT_PKG}/ShowTimerCore.xcframework"
UNIVERSAL_DIR="${ROOT_DIR}/target/macos-universal/release"

echo "==> 1. Building Rust static libraries for macOS (arm64 + x86_64)..."
cargo build --release -p "${FFI_CRATE}" --target aarch64-apple-darwin
cargo build --release -p "${FFI_CRATE}" --target x86_64-apple-darwin

echo "==> 2. Creating universal macOS static library with lipo..."
mkdir -p "${UNIVERSAL_DIR}"
lipo -create \
  "${ROOT_DIR}/target/aarch64-apple-darwin/release/lib${LIB_NAME}.a" \
  "${ROOT_DIR}/target/x86_64-apple-darwin/release/lib${LIB_NAME}.a" \
  -output "${UNIVERSAL_DIR}/lib${LIB_NAME}.a"

echo "==> 3. Generating UniFFI Swift bindings and C headers..."
cargo build --release -p "${FFI_CRATE}" --bin uniffi-bindgen
rm -rf "${GENERATED_DIR}"
mkdir -p "${HEADERS_DIR}" "${OUT_PKG}/Sources/ShowTimerCoreKit"

"${ROOT_DIR}/target/release/uniffi-bindgen" generate \
  --library "${UNIVERSAL_DIR}/lib${LIB_NAME}.a" \
  --language swift \
  --out-dir "${GENERATED_DIR}"

mv "${GENERATED_DIR}/${LIB_NAME}FFI.h" "${HEADERS_DIR}/"
mv "${GENERATED_DIR}/${LIB_NAME}FFI.modulemap" "${HEADERS_DIR}/module.modulemap"
mv "${GENERATED_DIR}/${LIB_NAME}.swift" "${OUT_PKG}/Sources/ShowTimerCoreKit/${LIB_NAME}.swift"

echo "==> 4. Packaging ShowTimerCore.xcframework..."
rm -rf "${XCFRAMEWORK_OUT}"
xcodebuild -create-xcframework \
  -library "${UNIVERSAL_DIR}/lib${LIB_NAME}.a" \
  -headers "${HEADERS_DIR}" \
  -output "${XCFRAMEWORK_OUT}"

echo "==> Done! XCFramework written to: ${XCFRAMEWORK_OUT}"
