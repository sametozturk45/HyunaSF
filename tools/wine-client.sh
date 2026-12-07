#!/usr/bin/env bash
# Starts the unmodified Windows client under Wine with its own, separate wine prefix.
#
#   tools/wine-client.sh            open the client on the current display
#   tools/wine-client.sh --headless run it on a virtual display (smoke test, 60 s)
#   tools/wine-client.sh --desktop  open it inside its own Wine virtual desktop window (size: HYUNASF_WINE_DESKTOP_SIZE,
#                                   default 1280x731, the client window size of metin2.cfg). Helps when two clients run at once and the keyboard focus jumps
#                                   between their windows (Enter does not open the chat, typing does nothing).
#
# The prefix lives in ~/.local/share/hyunasf/wineprefix, so the default ~/.wine is never touched.
# The client connects to the address inside its pack (see docs/client/phase4-wine-client.md).
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
client_dir="${HYUNASF_CLIENT_DIR:-$repo_root/extern/Source/Gelismis_Nidavelir2/Client/Client}"
export WINEPREFIX="${WINEPREFIX:-$HOME/.local/share/hyunasf/wineprefix}"
# The client needs neither Mono nor Gecko; skipping them avoids download prompts.
export WINEDLLOVERRIDES="${WINEDLLOVERRIDES:-mscoree,mshtml=}"
export WINEDEBUG="${WINEDEBUG:--all}"

mkdir -p "$WINEPREFIX"
cd "$client_dir"

# The client rewrites metin2.cfg with the size of its window whenever it closes, so one run in a small window (or a
# virtual desktop) shrinks every later run. The launcher puts the wanted size back before each start
# (HYUNASF_CLIENT_WIDTH / HYUNASF_CLIENT_HEIGHT, default 1680x1009).
if [[ -f metin2.cfg ]]; then
    width="${HYUNASF_CLIENT_WIDTH:-1680}"
    height="${HYUNASF_CLIENT_HEIGHT:-1009}"
    sed -i -E "s/^(WIDTH[[:space:]]+)[0-9]+/\\1${width}/; s/^(HEIGHT[[:space:]]+)[0-9]+/\\1${height}/" metin2.cfg
fi
if [[ "${1:-}" == "--headless" ]]; then
    exec timeout 60 xvfb-run -a -s "-screen 0 1280x720x24" wine Nidavelir2.exe
fi
if [[ "${1:-}" == "--desktop" ]]; then
    # A virtual desktop per client: the window manager sees one window, Wine handles the focus inside it.
    exec wine explorer "/desktop=HyunaSF-$$,${HYUNASF_WINE_DESKTOP_SIZE:-1280x731}" Nidavelir2.exe
fi
exec wine Nidavelir2.exe
