#!/usr/bin/env bash
# Baut dist/Transit-Android.apk. Braucht ANDROID_HOME mit Plattform 36 und NDK sowie Gradle.
# Signiert wird mit TRANSIT_KEY_FILE und TRANSIT_KEY_PASSWORD; ohne sie nur mit einem Testschlüssel.
# ABIS="arm64-v8a" baut nur für eine Prozessorart.
set -euo pipefail
cd "$(dirname "$0")/.."
ndk=${ANDROID_NDK_HOME:-$(ls -d "$ANDROID_HOME"/ndk/* | sort -V | tail -1)}
bin=$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin
out=${KERN_TARGET_DIR:-$PWD/android/kern/target}
libs=android/app/src/main/jniLibs
rm -rf "$libs"
for abi in ${ABIS:-arm64-v8a armeabi-v7a x86_64}; do
  case $abi in
    arm64-v8a) triple=aarch64-linux-android clang=aarch64-linux-android ;;
    armeabi-v7a) triple=armv7-linux-androideabi clang=armv7a-linux-androideabi ;;
    x86_64) triple=x86_64-linux-android clang=x86_64-linux-android ;;
  esac
  name=${triple//-/_}
  export "CC_$name=$bin/${clang}26-clang" "AR_$name=$bin/llvm-ar" "CARGO_TARGET_${name^^}_LINKER=$bin/${clang}26-clang"
  # Neuere Geräte verlangen Bibliotheken, die an 16-KB-Seiten ausgerichtet sind.
  export "CARGO_TARGET_${name^^}_RUSTFLAGS=-C link-arg=-Wl,-z,max-page-size=16384"
  CARGO_TARGET_DIR=$out cargo build --release --manifest-path android/kern/Cargo.toml --target "$triple"
  mkdir -p "$libs/$abi" && cp "$out/$triple/release/libtransit.so" "$libs/$abi/"
done
"${GRADLE:-android/gradlew}" -p android --console=plain -q assembleRelease
mkdir -p dist && cp android/app/build/outputs/apk/release/app-release.apk dist/Transit-Android.apk
ls -l dist/Transit-Android.apk
