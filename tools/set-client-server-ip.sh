#!/usr/bin/env bash
# Points the Windows client at another server by rewriting SERVER_IP in the client's root pack.
#
#   tools/set-client-server-ip.sh 127.0.0.1        # the docker stack on this machine
#   tools/set-client-server-ip.sh --restore        # put the original pack files back
#
# How: the pack tool of the client (PackMakerLite.exe, run under Wine) unpacks root.nid/.nidx into a temporary
# folder, SERVER_IP in serverinfo.py is replaced, the folder is packed again and the two files are installed.
# The first run keeps the original files as root.nid.hyunasf-orig / root.nidx.hyunasf-orig.
# Verified: unpacking the rebuilt pack gives the original 161 files, only serverinfo.py differs.
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
pack_dir="${HYUNASF_CLIENT_DIR:-$repo_root/extern/Source/Gelismis_Nidavelir2/Client/Client}/pack"
export WINEPREFIX="${WINEPREFIX:-$HOME/.local/share/hyunasf/wineprefix}"
export WINEDLLOVERRIDES="${WINEDLLOVERRIDES:-mscoree,mshtml=}" WINEDEBUG="${WINEDEBUG:--all}"

if [[ "${1:-}" == "--restore" ]]; then
    cp "$pack_dir/root.nid.hyunasf-orig" "$pack_dir/root.nid"
    cp "$pack_dir/root.nidx.hyunasf-orig" "$pack_dir/root.nidx"
    echo "original root pack restored"
    exit 0
fi

new_ip="${1:?usage: $0 <ip address> | --restore}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# Keep the original files once, always unpack from them (so repeated runs never stack changes).
[[ -f "$pack_dir/root.nid.hyunasf-orig" ]] || cp "$pack_dir/root.nid" "$pack_dir/root.nid.hyunasf-orig"
[[ -f "$pack_dir/root.nidx.hyunasf-orig" ]] || cp "$pack_dir/root.nidx" "$pack_dir/root.nidx.hyunasf-orig"
cp "$pack_dir/PackMakerLite.exe" "$pack_dir/PackMakerLite.json" "$work/"
cp "$pack_dir/root.nid.hyunasf-orig" "$work/root.nid"
cp "$pack_dir/root.nidx.hyunasf-orig" "$work/root.nidx"

cd "$work"
xvfb-run -a wine PackMakerLite.exe --nolog -u root > /dev/null 2>&1 || true
[[ -f root/serverinfo.py ]] || { echo "unpacking failed" >&2; exit 1; }
sed -i -E "s/^SERVER_IP = \"[0-9.]+\".*/SERVER_IP = \"$new_ip\" # set by tools\/set-client-server-ip.sh/" root/serverinfo.py
grep -q "^SERVER_IP = \"$new_ip\"" root/serverinfo.py || { echo "SERVER_IP line not found" >&2; exit 1; }
rm -f root.nid root.nidx
xvfb-run -a wine PackMakerLite.exe --nolog -p root > /dev/null 2>&1 || true
[[ -s root.nid && -s root.nidx ]] || { echo "packing failed" >&2; exit 1; }
cp root.nid root.nidx "$pack_dir/"
echo "client now connects to $new_ip"
