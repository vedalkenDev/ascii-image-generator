#!/bin/sh
# Checks, tests and compiles the Blood editor into studio.wasm.js. The module is embedded as text
# because browsers won't fetch a .wasm file for a page opened from disk.
set -eu
cd "$(dirname "$0")"
PATH="$HOME/.blood/bin:$PATH"
if [ -z "${BLOOD_WASM_LD:-}" ] && ! command -v wasm-ld >/dev/null; then
  # Rust ships the same linker.
  BLOOD_WASM_LD="$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n 's/^host: //p')/bin/gcc-ld/wasm-ld"
  export BLOOD_WASM_LD
fi
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
blood check
# The page's linker flag is for WebAssembly only, so tests run in Blood's own VM.
blood test --engine vm
blood lint
# Clang 23.1 before 23.1.8 can miscompile loops at the higher levels.
blood build studio --opt 1 --target wasm32-unknown-unknown --emit cdylib -o "$out/studio.wasm"
printf "const studioWasm = '%s'\n" "$(base64 < "$out/studio.wasm" | tr -d '\n')" > "$out/studio.wasm.js"
mv "$out/studio.wasm.js" studio.wasm.js
wc -c "$out/studio.wasm"
