#!/usr/bin/env bash
# Adds a pack (hyunasf_maps) with the maps' area files cleaned of placed objects that can never be drawn, listed
# FIRST in pack/Index so it wins over the original files (the patch packs of the client work the same way).
#
#   tools/install-client-map-pack.sh            build the pack and register it in pack/Index
#   tools/install-client-map-pack.sh --restore  remove the pack and its Index entry
#
# Why: the shipped maps place thousands of objects (grass, city decoration, fish, rocks) whose model or tree file
# exists in no pack. Every client looks for the files, finds nothing and draws nothing; the Rust client reports
# each as a warning. The pack holds the `areadata.txt` files of the affected blocks without those placements.
# Nothing that is drawn today goes away: a placement is removed only when no property file with its number names
# a file that exists.
#
# How: `hyunasf-tools pack strip-missing-objects` writes the changed files (reading the original packs, never an
# earlier hyunasf_maps), the pack tool of the client (PackMakerLite.exe, under Wine) packs them. The original packs
# are never touched; the first run of any install script keeps the original index as Index.hyunasf-orig.
set -euo pipefail

pack_name="hyunasf_maps"
repo_root="$(cd "$(dirname "$0")/.." && pwd)"
pack_dir="${HYUNASF_CLIENT_DIR:-$repo_root/extern/Source/Gelismis_Nidavelir2/Client/Client}/pack"
tools_binary="${HYUNASF_TOOLS:-$repo_root/build/release/hyunasf-tools}"
export WINEPREFIX="${WINEPREFIX:-$HOME/.local/share/hyunasf/wineprefix}"
export WINEDLLOVERRIDES="${WINEDLLOVERRIDES:-mscoree,mshtml=}" WINEDEBUG="${WINEDEBUG:--all}"

# Adds ("add") or drops ("remove") the "*" + pack name lines right after the "PACK" line (CRLF text file).
edit_index() {
    python3 - "$pack_dir/Index" "$pack_name" "$1" <<'PY'
import sys
path, pack_name, action = sys.argv[1:4]
entry = '*\r\n' + pack_name + '\r\n'
text = open(path, 'rb').read().decode('latin1')
assert text.startswith('PACK\r\n')
text = text.replace(entry, '')
if action == 'add':
    # Right after the "PACK" line: the first pack wins.
    text = 'PACK\r\n' + entry + text[len('PACK\r\n'):]
open(path, 'wb').write(text.encode('latin1'))
PY
}

if [[ "${1:-}" == "--restore" ]]; then
    edit_index remove
    rm -f "$pack_dir/$pack_name.nid" "$pack_dir/$pack_name.nidx"
    echo "client map pack removed"
    exit 0
fi

[[ -x "$tools_binary" ]] || { echo "$tools_binary not found: build it with 'cargo build --release -p hyunasf-tools' in src/" >&2; exit 1; }
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cp "$pack_dir/PackMakerLite.exe" "$pack_dir/PackMakerLite.json" "$work/"
"$tools_binary" --repository "$repo_root" pack --pack-dir "$pack_dir" strip-missing-objects -o "$work/$pack_name" --except-pack "$pack_name" > "$work/report.txt"
sed -n 1,2p "$work/report.txt"
[[ -d "$work/$pack_name" ]] || { echo "nothing to strip: no pack built"; exit 0; }
mkdir -p "$repo_root/build/tmp"
cp "$work/report.txt" "$repo_root/build/tmp/$pack_name-report.txt"

cd "$work"
xvfb-run -a wine PackMakerLite.exe --nolog -p "$pack_name" > /dev/null 2>&1 || true
[[ -s "$pack_name.nid" && -s "$pack_name.nidx" ]] || { echo "packing failed" >&2; exit 1; }
# Each file is put in place in one step (copy beside it, then rename): a client that is running keeps reading the
# pack it opened and sees the new one at its next start.
for pack_file in "$pack_name.nid" "$pack_name.nidx"; do
    cp "$pack_file" "$pack_dir/$pack_file.new"
    mv -f "$pack_dir/$pack_file.new" "$pack_dir/$pack_file"
done

[[ -f "$pack_dir/Index.hyunasf-orig" ]] || cp "$pack_dir/Index" "$pack_dir/Index.hyunasf-orig"
edit_index add
echo "client map pack installed (report: build/tmp/$pack_name-report.txt)"
