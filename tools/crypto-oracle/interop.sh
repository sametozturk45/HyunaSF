#!/usr/bin/env bash
# Live interop test: Rust server cipher <-> the original C++ client cipher.
#   tools/crypto-oracle/interop.sh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# Cargo is started from the repository root here, so the build directory of src/.cargo/config.toml is set explicitly.
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/build}"
WORK="${TMPDIR:-/tmp}/hyunasf-crypto-oracle"
"$ROOT/tools/crypto-oracle/generate.sh" "$WORK/vectors-for-interop.txt" >/dev/null
HYUNASF_CIPHER_ORACLE="$WORK/oracle" cargo test --manifest-path "$ROOT/src/Cargo.toml" -p hyunasf-tests --test modules_crypto_interop -- --ignored --nocapture
