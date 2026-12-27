#!/usr/bin/env bash
# Adds a pack (hyunasf_ui) with HyunaSF's replacements of client files (scripts, texts, textures), listed near the
# top of pack/Index. The order of the Index does not decide alone which copy of a file the client reads: after a
# change compare the winners (docs/setup/tools.md, "hyunasf_ui paketini yenilemek").
#
#   tools/install-client-ui-pack.sh            build the pack and register it in pack/Index
#   tools/install-client-ui-pack.sh --restore  remove the pack and its Index entry
#
# Files (tools/client-ui/pack/, laid out like the pack): uirestart.py - the restart dialog of a dead character, its
# buttons count down like the server demands; locale/tr/*_ex.txt - the texts the Turkish locale lacks (the client
# aborts at start when scripts need a text that its locale files do not have; the missing ones come from English);
# ymir work/npc/blacksmith/*.dds - the blacksmith's texture without the forge light painted on the skin ("ymir work/"
# is found as "d:/ymir work/" in the pack).
#
# The Rust client reads its own copy: data/client/pack/hyunasf_ui.{nid,nidx} has to be renewed from the built pack.
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
pack_dir="${HYUNASF_CLIENT_DIR:-$repo_root/extern/Source/Gelismis_Nidavelir2/Client/Client}/pack"
export WINEPREFIX="${WINEPREFIX:-$HOME/.local/share/hyunasf/wineprefix}"
export WINEDLLOVERRIDES="${WINEDLLOVERRIDES:-mscoree,mshtml=}" WINEDEBUG="${WINEDEBUG:--all}"

remove_index_entry() {
    # Drops the "*" + "hyunasf_ui" lines (CRLF text file).
    python3 - "$pack_dir/Index" <<'PY'
import sys
path = sys.argv[1]
text = open(path, 'rb').read().decode('latin1')
text = text.replace('*\r\nhyunasf_ui\r\n', '')
open(path, 'wb').write(text.encode('latin1'))
PY
}

if [[ "${1:-}" == "--restore" ]]; then
    remove_index_entry
    rm -f "$pack_dir/hyunasf_ui.nid" "$pack_dir/hyunasf_ui.nidx"
    echo "client ui pack removed"
    exit 0
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cp "$pack_dir/PackMakerLite.exe" "$pack_dir/PackMakerLite.json" "$work/"
mkdir -p "$work/hyunasf_ui"
cp -r "$repo_root/tools/client-ui/pack/." "$work/hyunasf_ui/"
cd "$work"
xvfb-run -a wine PackMakerLite.exe --nolog -p hyunasf_ui > /dev/null 2>&1 || true
[[ -s hyunasf_ui.nid && -s hyunasf_ui.nidx ]] || { echo "packing failed" >&2; exit 1; }
cp hyunasf_ui.nid hyunasf_ui.nidx "$pack_dir/"

[[ -f "$pack_dir/Index.hyunasf-orig" ]] || cp "$pack_dir/Index" "$pack_dir/Index.hyunasf-orig"
if ! grep -q '^hyunasf_ui' "$pack_dir/Index"; then
    # Right after the "PACK" line: the first pack wins.
    python3 - "$pack_dir/Index" <<'PY'
import sys
path = sys.argv[1]
text = open(path, 'rb').read().decode('latin1')
assert text.startswith('PACK\r\n')
text = 'PACK\r\n*\r\nhyunasf_ui\r\n' + text[len('PACK\r\n'):]
open(path, 'wb').write(text.encode('latin1'))
PY
fi
echo "client ui pack installed"
