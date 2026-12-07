#!/usr/bin/env bash
# Regenerates the cipher test vectors from the real Crypto++ + original cipher.cpp.
#   tools/crypto-oracle/generate.sh [output-file]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
OUTPUT="${1:-$ROOT/tests/modules/crypto/vectors/cipher_vectors.txt}"
CRYPTOPP_SOURCE="${CRYPTOPP_SOURCE:-$ROOT/extern/Source/Gelismis_Nidavelir2/Client Src/Client Src/Extern/cryptopp}"
SERVER_SOURCE="$ROOT/extern/legacy/server/src/Server/game/src"
WORK="${TMPDIR:-/tmp}/hyunasf-crypto-oracle"

mkdir -p "$WORK"
# Crypto++ is built once into the work dir (needs its sources under a directory named `cryptopp`).
if [ ! -f "$WORK/cryptopp/libcryptopp.a" ]; then
  rm -rf "$WORK/cryptopp"
  cp -r "$CRYPTOPP_SOURCE" "$WORK/cryptopp"
  make -C "$WORK/cryptopp" -j"$(nproc)" libcryptopp.a CXX=clang++ CXXFLAGS="-O1 -DNDEBUG -DCRYPTOPP_DISABLE_ASM -fPIC -w" >"$WORK/cryptopp-build.log" 2>&1
fi

# Open up the private members of the ORIGINAL cipher so the oracle can probe SetUp/encoder_/decoder_.
sed 's/^ private:/ public:/' "$SERVER_SOURCE/cipher.h" > "$WORK/cipher_patched.h"
sed -e 's|#include "stdafx.h"||' -e 's|#include "cipher.h"|#include "cipher_patched.h"|' \
    -e 's|#include <cryptopp/cryptoppLibLink.h>||' "$SERVER_SOURCE/cipher.cpp" > "$WORK/cipher_patched.cpp"
cp "$ROOT/tools/crypto-oracle/oracle.cpp" "$WORK/oracle.cpp"

clang++ -std=c++14 -O1 -w -I"$WORK" "$WORK/oracle.cpp" "$WORK/cryptopp/libcryptopp.a" -o "$WORK/oracle"
mkdir -p "$(dirname "$OUTPUT")"
"$WORK/oracle" > "$OUTPUT"
echo "wrote $(wc -l < "$OUTPUT") vectors to $OUTPUT"
