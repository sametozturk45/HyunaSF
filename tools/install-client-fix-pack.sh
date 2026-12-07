#!/usr/bin/env bash
# Adds a small pack (hyunasf_fix) with the files the shipped client data is missing.
#
#   tools/install-client-fix-pack.sh            build the pack and register it in pack/Index
#   tools/install-client-fix-pack.sh --restore  remove the pack and restore pack/Index
#
# Why (1): the capital maps (metin2_map_a1 / b1 / c1) name `cerapus4.msenv` as their environment, but none of the 31
# packs contains it. The client then keeps no environment data and crashes in `CMapOutdoor::SkyUtil` as soon as
# the character enters the map. The pack provides `cerapus4.msenv` as a copy of the neighbouring `cerapus.msenv`,
# with another sky: the pictures `cerapus.msenv` names for its sky box (`Epic Sunset B_*.dds`) exist in no pack
# either, which leaves the sky a flat blue. The copy uses the blue, cloudy sky of `capedragonhead.msenv` (`CapeDragonHead_*.dds`) on a
# cube shaped box instead; light, fog and everything else stay those of `cerapus.msenv`.
# Why (2): the mark that game masters carry above their head is loaded from `locale/common/effect/gm.mse`, which
# exists in no pack (only `locale/<language>/effect/gm.mse` does). The pack provides it, with its texture
# `ymirred.tga`, as copies of the English files.
# Why (3): pictures that models of the packs name and no pack holds. Each is provided as a copy of the nearest
# picture that exists (source -> name it is asked for under, in `missing_pictures` below):
#   * the grass set `tree/shye/grass` is a copy of `tree/plants` whose leaf pictures were left behind: the same
#     pictures under the names the copied trees ask for;
#   * `tree/plants/plant_grass_bush1.dds` (asked for by plant_bush.spt and plant_bush2.spt): a stand-in, its
#     sibling `plant_grass_bush2.dds`;
#   * the ground picture `terrainmaps/texturi_vlad/aerial_beach_4k.dds` of the texture set `texturi_vlad`
#     (the capitals): a stand-in, the beach sand of `terrainmaps/b/beach`.
# The two stand-ins are guesses at what the missing pictures looked like; swap the sources below for better ones.
#
# How: the pack tool of the client (PackMakerLite.exe, under Wine) unpacks yw_etc and locale to find the files, packs
# the new folder, and `hyunasf_fix` is appended to pack/Index. The original packs are never touched; the first
# run keeps the original index as Index.hyunasf-orig.
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
pack_dir="${HYUNASF_CLIENT_DIR:-$repo_root/extern/Source/Gelismis_Nidavelir2/Client/Client}/pack"
export WINEPREFIX="${WINEPREFIX:-$HOME/.local/share/hyunasf/wineprefix}"
export WINEDLLOVERRIDES="${WINEDLLOVERRIDES:-mscoree,mshtml=}" WINEDEBUG="${WINEDEBUG:--all}"

if [[ "${1:-}" == "--restore" ]]; then
    [[ -f "$pack_dir/Index.hyunasf-orig" ]] && cp "$pack_dir/Index.hyunasf-orig" "$pack_dir/Index"
    rm -f "$pack_dir/hyunasf_fix.nid" "$pack_dir/hyunasf_fix.nidx"
    echo "client fix pack removed"
    exit 0
fi

tools_binary="${HYUNASF_TOOLS:-$repo_root/build/release/hyunasf-tools}"
[[ -x "$tools_binary" ]] || { echo "$tools_binary not found: build it with 'cargo build --release -p hyunasf-tools' in src/" >&2; exit 1; }
# "<pack path of the source>|<pack path it is provided under>"; `d:/ymir work/...` both.
missing_pictures=(
    "d:/ymir work/tree/plants/plant_grass.dds|d:/ymir work/tree/shye/grass/plant_grass.dds"
    "d:/ymir work/tree/plants/plant_grass2.dds|d:/ymir work/tree/shye/grass/plant_grass2.dds"
    "d:/ymir work/tree/plants/plant_grass3.dds|d:/ymir work/tree/shye/grass/plant_grass3.dds"
    "d:/ymir work/tree/plants/plant_grass_bush2.dds|d:/ymir work/tree/plants/plant_grass_bush1.dds"
    "d:/ymir work/terrainmaps/b/beach/beach sand 01.dds|d:/ymir work/terrainmaps/texturi_vlad/aerial_beach_4k.dds"
)

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cp "$pack_dir/PackMakerLite.exe" "$pack_dir/PackMakerLite.json" "$work/"
cd "$work"

# Unpacks one of the client's packs next to the pack tool (the tool exits with an error code even on success).
unpack() {
    cp "$pack_dir/$1.nid" "$pack_dir/$1.nidx" "$work/"
    xvfb-run -a wine PackMakerLite.exe --nolog -u "$1" > /dev/null 2>&1 || true
    rm -f "$1.nid" "$1.nidx"
}

unpack yw_etc
unpack locale
environment_source="yw_etc/ymir work/environment/cerapus.msenv"
effect_source="locale/locale/en/effect"
[[ -f "$environment_source" ]] || { echo "cerapus.msenv not found in yw_etc" >&2; exit 1; }
[[ -f "$effect_source/gm.mse" && -f "$effect_source/ymirred.tga" ]] || { echo "gm.mse not found in locale" >&2; exit 1; }

mkdir -p "hyunasf_fix/ymir work/environment" "hyunasf_fix/locale/common/effect"
cp "$environment_source" "hyunasf_fix/ymir work/environment/cerapus4.msenv"
# The sky box of the copy: one picture per side and the top (the bottom face keeps its own, which exists), and the
# box scale those pictures were made for. The file has Windows line endings; only the values are replaced.
sky_picture_prefix='D:\\ymir work\\environment\\skybox\\CapeDragonHead_'
sed -i -E \
    -e "s|^(\s*FrontFaceFileName\s+)\"[^\"]*\"|\1\"${sky_picture_prefix}f.dds\"|" \
    -e "s|^(\s*BackFaceFileName\s+)\"[^\"]*\"|\1\"${sky_picture_prefix}b.dds\"|" \
    -e "s|^(\s*LeftFaceFileName\s+)\"[^\"]*\"|\1\"${sky_picture_prefix}l.dds\"|" \
    -e "s|^(\s*RightFaceFileName\s+)\"[^\"]*\"|\1\"${sky_picture_prefix}r.dds\"|" \
    -e "s|^(\s*TopFaceFileName\s+)\"[^\"]*\"|\1\"${sky_picture_prefix}t.dds\"|" \
    -e "/^Group SkyBox/,/^}/ s|^(\s*Scale\s+)[0-9. ]+|\13500.000000 3500.000000 3500.000000|" \
    "hyunasf_fix/ymir work/environment/cerapus4.msenv"
[[ "$(grep -c 'skybox\\CapeDragonHead_' "hyunasf_fix/ymir work/environment/cerapus4.msenv")" == 5 ]] || { echo "sky box of cerapus4.msenv could not be rewritten" >&2; exit 1; }
cp "$effect_source/gm.mse" "$effect_source/ymirred.tga" "hyunasf_fix/locale/common/effect/"
for pair in "${missing_pictures[@]}"; do
    source_path="${pair%%|*}"
    # A pack folder has no drive: `d:/ymir work/x` lies in `ymir work/x`.
    target="hyunasf_fix/${pair##*|d:/}"
    mkdir -p "$(dirname "$target")"
    # Read from the original packs only, never from an earlier hyunasf_fix.
    "$tools_binary" --repository "$repo_root" pack --pack-dir "$pack_dir" extract "$source_path" -o "$work/$target" > /dev/null
done
rm -rf yw_etc locale
xvfb-run -a wine PackMakerLite.exe --nolog -p hyunasf_fix > /dev/null 2>&1 || true
[[ -s hyunasf_fix.nid && -s hyunasf_fix.nidx ]] || { echo "packing failed" >&2; exit 1; }
# Each file is put in place in one step (copy beside it, then rename): a client that is running keeps reading the
# pack it opened and sees the new one at its next start.
for pack_file in hyunasf_fix.nid hyunasf_fix.nidx; do
    cp "$pack_file" "$pack_dir/$pack_file.new"
    mv -f "$pack_dir/$pack_file.new" "$pack_dir/$pack_file"
done

[[ -f "$pack_dir/Index.hyunasf-orig" ]] || cp "$pack_dir/Index" "$pack_dir/Index.hyunasf-orig"
if ! grep -q '^hyunasf_fix' "$pack_dir/Index"; then
    # The index is a Windows text file: keep its CRLF line endings.
    [[ -n "$(tail -c1 "$pack_dir/Index")" ]] && printf '\r\n' >> "$pack_dir/Index"
    printf '*\r\nhyunasf_fix' >> "$pack_dir/Index"
fi
echo "client fix pack installed"
