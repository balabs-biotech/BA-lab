#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
NDK_VERSION="${ANDROID_NDK_VERSION:-27.2.12479018}"
ANDROID_SDK_ROOT="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-}}"
NDK_ROOT="${ANDROID_SDK_ROOT}/ndk/${NDK_VERSION}"

if [[ -z "${ANDROID_SDK_ROOT}" || ! -d "${NDK_ROOT}" ]]; then
  echo "Android SDK/NDK not found. Expected NDK at: ${NDK_ROOT}" >&2
  exit 1
fi

case "$(uname -s)" in
  Linux) HOST_TAG="linux-x86_64" ;;
  Darwin) HOST_TAG="darwin-x86_64" ;;
  *) echo "Unsupported host for Android NDK: $(uname -s)" >&2; exit 1 ;;
esac

TOOLCHAIN_BIN="${NDK_ROOT}/toolchains/llvm/prebuilt/${HOST_TAG}/bin"
LINKER="${TOOLCHAIN_BIN}/aarch64-linux-android24-clang"
if [[ ! -x "${LINKER}" ]]; then
  echo "Android Rust linker not found: ${LINKER}" >&2
  exit 1
fi

export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="${LINKER}"
export CC_aarch64_linux_android="${LINKER}"
export AR_aarch64_linux_android="${TOOLCHAIN_BIN}/llvm-ar"
export CFLAGS_aarch64_linux_android="--target=aarch64-linux-android24"

TARGET="aarch64-linux-android"
# GitHub runners do not necessarily have Android Rust std installed.
rustup target add "${TARGET}"
cargo build --manifest-path "${ROOT_DIR}/Cargo.toml" --package cultureops-product-bridge --release --target "${TARGET}"
cargo build --manifest-path "${ROOT_DIR}/Cargo.toml" --package cultureops-mycology-android-bridge --release --target "${TARGET}"

SHARED_JNI_DIR="${ROOT_DIR}/apps/android/shared-shell/src/main/jniLibs/arm64-v8a"
MYCO_JNI_DIR="${ROOT_DIR}/apps/android/app/mycology/src/main/jniLibs/arm64-v8a"
mkdir -p "${SHARED_JNI_DIR}" "${MYCO_JNI_DIR}"
cp "${ROOT_DIR}/target/${TARGET}/release/libcultureops_product_bridge.so" "${SHARED_JNI_DIR}/libcultureops_product_bridge.so"
cp "${ROOT_DIR}/target/${TARGET}/release/libcultureops_mycology_android_bridge.so" "${MYCO_JNI_DIR}/libcultureops_mycology_bridge.so"
echo "Built and staged shared and Mycology-owned Rust JNI libraries for arm64-v8a."
