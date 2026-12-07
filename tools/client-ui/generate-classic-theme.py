#!/usr/bin/env -S python3 -I
"""Generate the classic theme of the Rust client (`<screen>.ui` + `<screen>.css` + `common.css`) from the uiscript dump.

What it does
------------
`dump-uiscript.py` evaluated the original client's layout scripts into neutral JSON
(`build/uiscript-dump/`). This tool turns every dumped screen into the two theme files the Rust
client reads (`docs/client/ui.md`, "Tema dosyaları"): the structure (`.ui`) and the style (`.css`).
What the screens share goes to `common.css`, which the client loads before every screen's own style file.
The classic theme has to look like the original client, so every part is placed absolutely and the
ready made parts of the original (board, title bar, thin board, slot bar, gauge ...) are rebuilt from
the same pictures.

Original counterpart
--------------------
* `root/ui.py`, `PythonScriptLoader.LoadChildren` / `LoadElement*` (which keys every type reads) and
  the part classes (`Board`, `TitleBar`, `ThinBoard`, `HorizontalBar`, `SlotBar`, `Gauge`, `ScrollBar`
  ...: which pictures they are made of and how large they are).
* Client source `EterPythonLib/PythonWindow.cpp`: `CWindow::UpdateRect` (alignment), `CButton`,
  `CImageBox`, `CExpandedImageBox` (size from the picture, scale, rendering rectangle), `CBar3D`
  (slot bar colors and which pixels its lines fall on), `CBox`; `EterLib/GrpScreen.cpp` (`RenderBox3d`,
  `RenderLine3d`); `PythonGridSlotWindow.cpp` (`ArrangeGridSlot`).

Rules
-----
* Source: `uiscript/` and `locale/common/ui/` dumps; a screen present in both comes from
  `locale/common/ui/`. `locale/tr/ui/` is not used.
* Kinds with behavior are only `text`, `button`, `slot`, `slots`, `tooltip`; everything else is a
  plain box with a readable kind name.
* Ids are the original `name` in lower case with dashes; see `IdentifierRegistry`. Ids are the contract
  between the screen logic and the themes: the names table (`classic-theme-names.json`, edited by hand)
  renames the screens and ids the logic relies on and adds the parts the scripts lack; see `NameTable`.
* `common.css` holds `* { position: absolute; }`, the rules of the ready made parts and the button looks
  that several screens have under the same class name with the same pictures; see `CommonStylesheet`.
* A helper part (a part without an id that stands in for a missing property) is only written where a
  property does not draw the same pixels: `frame-fill` fills a thin board when the fill is exactly what
  the frame leaves free, `border-color` draws a border when the original lines lie on the inside edge.
* Positions are absolute. Expressions on the screen size become shares of the parent
  (`SCREEN_WIDTH - 176` with a width of 176 -> `right: 0`); flooring divisions are written as shares
  (at most one pixel off) and counted in the report.
* Whatever the theme format cannot express is still written as a plain box and counted in
  `_report.md`.

Usage
-----
    tools/client-ui/generate-classic-theme.py                 # build/uiscript-dump -> build/classic-theme
    tools/client-ui/generate-classic-theme.py --include "inventory*"
    tools/client-ui/generate-classic-theme.py --verify        # also run every screen through interface_viewer
    tools/client-ui/generate-classic-theme.py --names tools/client-ui/classic-theme-names.json

Picture sizes are read from the client packs through `hyunasf-tools pack extract` and cached in
`build/classic-theme-picture-sizes.json`.
"""

import argparse
import collections
import concurrent.futures
import fnmatch
import json
import math
import os
import re
import struct
import subprocess
import sys
import tempfile

REPORT_FILE_NAME = "_report.md"
DUMP_SOURCE_FOLDERS = ("", "locale/common/ui")
# Surface the screens are checked on, and the screen size used when an expression has no share form.
REFERENCE_SCREEN_SIZE = (1024, 768)
AXIS_NAMES = ("SCREEN_WIDTH", "SCREEN_HEIGHT")
HORIZONTAL, VERTICAL = 0, 1

# Text colors of the original: `LoadElementText` (0.8549) and the C++ default of a text line (0.78).
SCRIPT_TEXT_COLOR = "#dadada"
PLAIN_TEXT_COLOR = "#c7c7c7"
DEFAULT_FONT_SIZE = 12
LARGE_FONT_SIZE = 14

PATTERN_FOLDER = "d:/ymir work/ui/pattern/"
PUBLIC_FOLDER = "d:/ymir work/ui/public/"
SLIDER_BAR_PICTURE = "d:/ymir work/ui/game/windows/sliderbar.sub"
SLIDER_CURSOR_PICTURE = "d:/ymir work/ui/game/windows/sliderbar_cursor.sub"
CLOSE_BUTTON_PICTURE = PUBLIC_FOLDER + "close_button_01.sub"
THIN_SCROLL_BAR_BUTTON_PICTURE = PUBLIC_FOLDER + "scrollbar_thin_up_button_01.sub"
CLOSE_BUTTON_IDENTIFIER = "close"
CLOSE_TOOLTIP_TEXT = "@UI_CLOSE"


def frame_pictures(folder, template, names):
    return " ".join('"%s"' % (folder + template % name) for name in names)


CORNER_NAMES = ("lefttop", "righttop", "rightbottom", "leftbottom")
EDGE_NAMES = ("top", "right", "bottom", "left")

# Rules shared by the screens: (key, comment, rule lines). A screen's style file gets only the ones it uses.
SHARED_RULES = collections.OrderedDict([
    ("board", ("Pencere tahtası: köşeler kendi boyunda, kenarlar ve dolgu döşenir (ui.py, Board).", [
        ".board {\n    frame-corners: %s;\n    frame-edges: %s;\n    frame-fill: \"%sboard_base.tga\";\n}" % (
            frame_pictures(PATTERN_FOLDER, "board_corner_%s.tga", CORNER_NAMES),
            frame_pictures(PATTERN_FOLDER, "board_line_%s.tga", EDGE_NAMES), PATTERN_FOLDER)])),
    ("title-bar", ("Başlık çubuğu: iki uç resmi, arası döşenir (ui.py, TitleBar).", [
        ".title-bar { height: 23; frame-edges: none \"%stitlebar_right.tga\" none \"%stitlebar_left.tga\"; frame-fill: \"%stitlebar_center.tga\"; }" % ((PATTERN_FOLDER,) * 3)])),
    ("close-button", ("Kapatma düğmesi (ui.py, TitleBar.MakeTitleBar).", [
        ".close-button         { right: 3; top: 3; image: \"%sclose_button_01.sub\"; }" % PUBLIC_FOLDER,
        ".close-button:hover   { image: \"%sclose_button_02.sub\"; }" % PUBLIC_FOLDER,
        ".close-button:pressed { image: \"%sclose_button_03.sub\"; }" % PUBLIC_FOLDER])),
    ("horizontal-bar", ("Yatay çubuk: iki uç resmi, arası döşenir (ui.py, HorizontalBar).", [
        ".horizontal-bar { height: 17; frame-edges: none \"%shorizontalbar_right.tga\" none \"%shorizontalbar_left.tga\"; frame-fill: \"%shorizontalbar_center.tga\"; }" % ((PATTERN_FOLDER,) * 3)])),
    ("thin-board", ("İnce tahta: resimli çerçeve (ui.py, ThinBoard).", [
        ".thin-board {\n    frame-corners: %s;\n    frame-edges: %s;\n}" % (
            frame_pictures(PATTERN_FOLDER, "thinboard_corner_%s.tga", CORNER_NAMES),
            frame_pictures(PATTERN_FOLDER, "thinboard_line_%s.tga", EDGE_NAMES))])),
    ("thin-board-fill-color", ("İnce tahtanın içi: köşe ve kenarların bıraktığı alan yarı saydam siyah (ui.py, ThinBoard.Base).", [
        ".thin-board { frame-fill: #00000082; }"])),
    ("thin-board-fill-part", ("İnce tahtanın içi: çerçevenin bıraktığı alanla örtüşmediği için ayrı parça (ui.py, ThinBoard.Base).", [
        ".thin-board-fill { left: 16; top: 16; right: 16; bottom: 16; background: #00000082; pointer: none; }"])),
    ("thin-board-gold", ("Altın ince tahta: resimli çerçeve (ui.py, ThinBoardGold).", [
        ".thin-board-gold {\n    frame-corners: %s;\n    frame-edges: %s;\n}" % (
            frame_pictures(PATTERN_FOLDER + "thinboardgold/", "thinboard_corner_%s_gold.tga", CORNER_NAMES),
            frame_pictures(PATTERN_FOLDER + "thinboardgold/", "thinboard_line_%s_gold.tga", EDGE_NAMES))])),
    ("thin-board-gold-fill-part", ("Altın ince tahtanın içi: 0,8 saydamlıkta resim; `frame-fill` saydamlık taşımadığı için ayrı parça.", [
        ".thin-board-gold-fill { left: 16; top: 16; right: 16; bottom: 16; width: auto; height: auto; image: \"%sboard_base.tga\"; image-fit: tile; opacity: 0.8; pointer: none; }" % PATTERN_FOLDER])),
    ("thin-board-circle", ("Yuvarlak köşeli ince tahta: resimli çerçeve (ui.py, ThinBoardCircle).", [
        ".thin-board-circle {\n    frame-corners: %s;\n    frame-edges: %s;\n}" % (
            frame_pictures(PATTERN_FOLDER + "thinboardcircle/", "thinboard_corner_%s_circle.tga", CORNER_NAMES),
            frame_pictures(PATTERN_FOLDER + "thinboardcircle/", "thinboard_line_%s_circle.tga", EDGE_NAMES))])),
    ("thin-board-circle-fill-color", ("Yuvarlak köşeli ince tahtanın içi: köşe ve kenarların bıraktığı alan siyah (ui.py, ThinBoardCircle.Base).", [
        ".thin-board-circle { frame-fill: #000000; }"])),
    ("thin-board-circle-fill-part", ("Yuvarlak köşeli ince tahtanın içi: çerçevenin bıraktığı alanla örtüşmediği için ayrı parça.", [
        ".thin-board-circle-fill { left: 4; top: 4; right: 4; bottom: 4; background: #000000; pointer: none; }"])),
    ("edge-lines", ("Kabartma çizgileri (PythonWindow.cpp, CBar3D::OnRender): üst ve sol çizgi dikdörtgenin içinde, alt ve sağ çizgi bir "
                    "piksel dışındadır (`RenderLine2d(left, bottom, right, bottom)`); iç kenarlıkla (`border-color`) aynı pikseller değil.", [
        ".edge-top    { left: 0; top: 0; width: 100%; height: 1; pointer: none; }",
        ".edge-left   { left: 0; top: 0; width: 1; height: 100%; pointer: none; }",
        ".edge-bottom { left: 0; top: 100%; width: 100%; height: 1; pointer: none; }",
        ".edge-right  { left: 100%; top: 0; width: 1; height: 100%; pointer: none; }"])),
    ("slot-bar", ("Slot çubuğu: siyah zemin, üst ve sol kenar koyu, alt ve sağ kenar açık çizgi (PythonWindow.cpp, CBar3D).", [
        ".slot-bar { background: #000000; }",
        ".slot-bar .edge-top, .slot-bar .edge-left { background: #333333; }",
        ".slot-bar .edge-bottom, .slot-bar .edge-right { background: #b3b3b3; }"])),
    ("box-outline", ("Çerçeve (PythonWindow.cpp, CBox -> GrpScreen.cpp, RenderBox3d): dört çizgi parçadan bir piksel geniş ve yüksek bir "
                     "dikdörtgenin iç kenarlığına düşer; rengi parçanın kendi kuralında.", [
        ".box-outline { left: 0; top: 0; right: -1; bottom: -1; pointer: none; }"])),
    ("gauge", ("Ölçer: yuva (iki uç + döşenen orta) ve içindeki dolgu (ui.py, Gauge). Dolgu tam dolu yazılır.", [
        ".gauge { height: 7; frame-edges: none \"%sgauge_slot_right.tga\" none \"%sgauge_slot_left.tga\"; frame-fill: \"%sgauge_slot_center.tga\"; }" % ((PATTERN_FOLDER,) * 3),
        ".gauge-fill { left: 12; top: 0; right: 12; width: auto; height: 7; image-fit: tile; pointer: none; }"])),
    ("scroll-bar", ("Kaydırma çubuğu: iki düğme, yuva ve tutamak (ui.py, ScrollBar). Davranışı yok.", [
        ".scroll-bar { width: 17; }",
        ".scroll-bar-track { left: 0; top: 17; width: 15; bottom: 19; background: #000000; }",
        ".scroll-bar-track .edge-top, .scroll-bar-track .edge-left { background: #333333; }",
        ".scroll-bar-track .edge-bottom, .scroll-bar-track .edge-right { background: #b3b3b3; }",
        ".scroll-bar-handle { left: 5; top: 20; width: 10; height: 12; frame-edges: \"%sscrollbar_top.tga\" none \"%sscrollbar_bottom.tga\" none; frame-fill: \"%sscrollbar_middle.tga\"; }" % ((PATTERN_FOLDER,) * 3),
        ".scroll-bar-up           { left: 0; top: 0; image: \"%sscrollbar_up_button_01.sub\"; }" % PUBLIC_FOLDER,
        ".scroll-bar-up:hover     { image: \"%sscrollbar_up_button_02.sub\"; }" % PUBLIC_FOLDER,
        ".scroll-bar-up:pressed   { image: \"%sscrollbar_up_button_03.sub\"; }" % PUBLIC_FOLDER,
        ".scroll-bar-down         { left: 0; bottom: 0; image: \"%sscrollbar_down_button_01.sub\"; }" % PUBLIC_FOLDER,
        ".scroll-bar-down:hover   { image: \"%sscrollbar_down_button_02.sub\"; }" % PUBLIC_FOLDER,
        ".scroll-bar-down:pressed { image: \"%sscrollbar_down_button_03.sub\"; }" % PUBLIC_FOLDER])),
    ("thin-scroll-bar", ("İnce kaydırma çubuğu: üç düğme (ui.py, ThinScrollBar). Davranışı yok.", [
        ".thin-scroll-bar-up             { left: 0; top: 0; image: \"%sscrollbar_thin_up_button_01.sub\"; }" % PUBLIC_FOLDER,
        ".thin-scroll-bar-up:hover       { image: \"%sscrollbar_thin_up_button_02.sub\"; }" % PUBLIC_FOLDER,
        ".thin-scroll-bar-up:pressed     { image: \"%sscrollbar_thin_up_button_03.sub\"; }" % PUBLIC_FOLDER,
        ".thin-scroll-bar-down           { left: 0; bottom: 0; image: \"%sscrollbar_thin_down_button_01.sub\"; }" % PUBLIC_FOLDER,
        ".thin-scroll-bar-down:hover     { image: \"%sscrollbar_thin_down_button_02.sub\"; }" % PUBLIC_FOLDER,
        ".thin-scroll-bar-down:pressed   { image: \"%sscrollbar_thin_down_button_03.sub\"; }" % PUBLIC_FOLDER,
        ".thin-scroll-bar-handle         { left: 0; image: \"%sscrollbar_thin_middle_button_01.sub\"; }" % PUBLIC_FOLDER,
        ".thin-scroll-bar-handle:hover   { image: \"%sscrollbar_thin_middle_button_02.sub\"; }" % PUBLIC_FOLDER,
        ".thin-scroll-bar-handle:pressed { image: \"%sscrollbar_thin_middle_button_03.sub\"; }" % PUBLIC_FOLDER])),
    ("slider", ("Sürgü: zemin resmi ve imleci (ui.py, SliderBar). Davranışı yok.", [
        ".slider { image: \"%s\"; }" % SLIDER_BAR_PICTURE,
        ".slider-cursor { left: 0; top: 0; image: \"%s\"; }" % SLIDER_CURSOR_PICTURE])),
    ("button-label", ("Düğme yazısı düğmenin ortasında (ui.py, Button.SetText).", [
        ".button-label { left: 0; top: 0; width: 100%%; height: 100%%; text-align: center center; text-color: %s; }" % PLAIN_TEXT_COLOR])),
    ("button-label-left", ("Liste düğmesi yazısı: soldan, dikeyde ortada (ui.py, Button.SetListText).", [
        ".button-label-left { top: 0; height: 100%%; text-align: start center; text-color: %s; }" % PLAIN_TEXT_COLOR])),
    ("text", ("Yazılar fareyi tutmaz (orijinalde yazı parçasının boyu sıfırdır).", [
        "text { text-color: %s; pointer: none; }" % SCRIPT_TEXT_COLOR])),
    ("slot", ("Slotlar (elle yazılmış envanter örneğindeki değerler).", [
        "slot, slots { cell-highlight: #ffffff30; item-mark: \"d:/ymir work/ui/public/slotactiveeffect/00.sub\"; item-rest: #00000080; font-size: 11; }"])),
    ("tooltip", ("İpucu imlecin yanında çizilir (elle yazılmış envanter örneğindeki değerler).", [
        "tooltip { left: 0; top: 22; padding: 5 8; background: #000000d0; radius: 3; text-color: #ffffff; }"])),
    ("item-tooltip", ("Eşya ipucu (uitooltip.py, ItemToolTip): ince tahta, en az 190 genişlik, ortalı satırlar, satır aralığı 17, "
                      "gruplar arası 5 boşluk. Satır sınıflarını ekran mantığı verir (item_tooltip.rs), renkleri orijinaldeki sabitlerdir. "
                      "Soket sınıfları resimli girdidir (paint.rs, tooltip_commands).", [
        ".item-tooltip { min-width: 190; padding: 10 10 5 10; line-height: 17; gap: 5; text-align: center; background: #00000000; radius: 0; text-color: #c2c2c2; }",
        ".item-tooltip .title         { text-color: #f2e7c1; }",
        ".item-tooltip .special-title { text-color: #ffc800; }",
        ".item-tooltip .description   { text-color: #c2c2c2; }",
        ".item-tooltip .condition     { text-color: #beb47d; }",
        ".item-tooltip .normal        { text-color: #c2c2c2; }",
        ".item-tooltip .positive      { text-color: #8ab98e; }",
        ".item-tooltip .bonus         { text-color: #b0dfb4; }",
        ".item-tooltip .rare-bonus    { text-color: #e1fae1; }",
        ".item-tooltip .negative      { text-color: #e67976; }",
        ".item-tooltip .disabled      { text-color: #e67976; }",
        ".item-tooltip .look-title    { text-color: #a3b5d9; }",
        ".item-tooltip .look-name     { text-color: #c6d874; }",
        # Soket: çerçeve satırın bir piksel solunda ve üstünde (9, -1), taş çerçevenin ortasında, ad 50'de ve 2
        # aşağıda, verdikleri 16 arayla altında; soket en az 35 yüksek (__AppendMetinSlotInfo_AppendMetinSocketData).
        ".item-tooltip .socket        { image: \"d:/ymir work/ui/game/windows/metin_slot_silver.sub\"; left: -1; top: -1; padding: 2 0 1 40; height: 35; line-height: 16; text-align: start; text-color: #c2c2c2; }",
        ".item-tooltip .gold-socket   { image: \"d:/ymir work/ui/game/windows/metin_slot_gold.sub\"; left: -1; top: -1; padding: 2 0 1 40; height: 35; line-height: 16; text-align: start; text-color: #c2c2c2; }"])),
])

# Sınıfı bu anahtarlardan biri olan ek parça (ad tablosu, additional_parts) şu ortak kuralları kullanır.
SHARED_RULES_OF_CLASS = {"item-tooltip": ["thin-board", "thin-board-fill-color", "item-tooltip"]}


class ThinBoardLook:
    """How one of the thin boards of `ui.py` is built: its frame pictures and the bar or picture inside it."""

    def __init__(self, class_name, folder, corner_template, edge_template, fill_inset, fill_is_plain_color, minimum_size):
        self.class_name = class_name
        self.corner_pictures = [folder + corner_template % name for name in CORNER_NAMES]
        # top, right, bottom, left
        self.edge_pictures = [folder + edge_template % name for name in EDGE_NAMES]
        # How far `Base` lies inside the board on every side (`CORNER_WIDTH` / `CORNER_HEIGHT` of the class).
        self.fill_inset = fill_inset
        # A color can be written as `frame-fill`; a picture drawn at 0.8 opacity cannot.
        self.fill_is_plain_color = fill_is_plain_color
        self.minimum_size = minimum_size

    def fill_fits_frame(self, picture_size_of):
        """Whether `Base` covers exactly what the frame leaves free, so `frame-fill` can replace the helper part.

        The client leaves free, on every side, the thickness of that side's edge picture (`paint.rs`,
        `paint_frame`). Unknown picture sizes mean "no": the helper part is always right.
        """
        if not self.fill_is_plain_color:
            return False
        top, right, bottom, left = [picture_size_of(path) for path in self.edge_pictures]
        if None in (top, right, bottom, left):
            return False
        return [top[1], right[0], bottom[1], left[0]] == [self.fill_inset] * 4


THIN_BOARD_LOOKS = {
    "thinboard": ThinBoardLook("thin-board", PATTERN_FOLDER, "thinboard_corner_%s.tga", "thinboard_line_%s.tga", 16, True, 32),
    "thinboard_gold": ThinBoardLook("thin-board-gold", PATTERN_FOLDER + "thinboardgold/", "thinboard_corner_%s_gold.tga",
                                    "thinboard_line_%s_gold.tga", 16, False, 32),
    "thinboard_circle": ThinBoardLook("thin-board-circle", PATTERN_FOLDER + "thinboardcircle/", "thinboard_corner_%s_circle.tga",
                                      "thinboard_line_%s_circle.tga", 4, True, 8),
}

# Classes of the helper parts (parts without an id that only exist because the format lacks a property).
EDGE_LINE_CLASSES = tuple("edge-" + name for name in EDGE_NAMES)
BOX_OUTLINE_CLASS = "box-outline"
FILL_PART_CLASSES = tuple(look.class_name + "-fill" for look in THIN_BOARD_LOOKS.values())

# Border of `BoxedBoard` (`DEFAULT_BORDER_COLOR`, 0.3 gray): four bars along the inside of the board, one pixel thick.
BOXED_BOARD_BORDER_CHANNELS = (0.3, 0.3, 0.3, 1.0)

# Kinds whose shared rule selects by kind; a part added through the names table gets the rule of its kind.
SHARED_RULE_OF_KIND = {"tooltip": "tooltip", "text": "text", "slot": "slot", "slots": "slot"}

# Pictures the shared rules name; their presence in the packs is checked like any other picture.
SHARED_RULE_PICTURE_PATTERN = re.compile(r'"([^"]+\.(?:tga|sub|dds|png|jpg))"')
# Class names the shared rules use; a button look may not take one of them.
RESERVED_CLASS_NAMES = frozenset(
    class_name for _comment, lines in SHARED_RULES.values() for line in lines
    for class_name in re.findall(r"\.([a-z][a-z0-9\-]*)", line.split("{")[0]))

# Kind names of the plain boxes, by original type.
BOX_KIND_NAMES = {
    "window": "panel", "board": "panel", "board_with_titlebar": "panel", "board_with_titlebar_without_button": "panel",
    "titlebar": "panel", "horizontalbar": "panel", "thinboard": "panel", "thinboard_gold": "panel",
    "thinboard_circle": "panel", "boxed_board": "panel", "slotbar": "panel", "bar": "panel", "box": "panel",
    "line": "line", "image": "image", "expanded_image": "image", "ani_image": "image", "mark": "mark",
    "gauge": "gauge", "scrollbar": "scrollbar", "thin_scrollbar": "scrollbar", "scrollbar_flat": "scrollbar",
    "new_scrollbar": "scrollbar", "sliderbar": "slider", "listbox": "list", "listbox2": "list", "listboxex": "list",
    "editline": "input", "editline_centered": "input", "candidate_list": "list", "checkbox_biolog": "checkbox",
    "render_target": "viewport",
}
BUTTON_TYPES = ("button", "radio_button", "toggle_button")
SELECTABLE_BUTTON_TYPES = ("radio_button", "toggle_button")
# Types `PythonScriptLoader.LoadChildren` has no branch for: the original never builds them (nor their children).
TYPES_THE_ORIGINAL_SKIPS = ("base_button", "middleboard", "horizontal_separator")

# What the theme format has no counterpart for: (type) -> what is needed.
UNSUPPORTED_TYPE_NEEDS = {
    "editline_centered": "ortalanmış metin kutusu",
    "scrollbar": "kaydırma çubuğu davranışı (tutamağı sürükleme, düğmeler, tekerlek); görünümü yazıldı",
    "thin_scrollbar": "ince kaydırma çubuğu davranışı; düğmeleri yazıldı",
    "scrollbar_flat": "düz kaydırma çubuğu (görünümü de yazılmadı, yalnız yeri)",
    "new_scrollbar": "yeni kaydırma çubuğu (görünümü de yazılmadı, yalnız yeri)",
    "sliderbar": "sürgü davranışı (imleci sürükleme, değer); zemini ve imleci yazıldı",
    "gauge": "ölçer: dolgunun genişliğini orana göre ayarlama (tam dolu yazıldı)",
    "ani_image": "animasyonlu resim (kare listesi + gecikme); yalnız ilk kare yazıldı",
    "listbox": "liste kutusu (satırlar, seçim)",
    "listbox2": "çok sütunlu liste kutusu",
    "listboxex": "öğe pencereli liste kutusu",
    "candidate_list": "IME aday listesi",
    "mark": "lonca işareti resmi (çalışırken yüklenen resim)",
    "render_target": "3B model görüntüsü (render target)",
    "checkbox_biolog": "onay kutusu (işaretli / işaretsiz resim + yazı); yalnız yeri yazıldı",
}

# Keys every type may carry and that are handled in one place.
COMMON_KEYS = {"name", "type", "x", "y", "children", "style", "horizontal_align", "vertical_align"}
# Keys read per type; any other key on a part is reported as ignored.
TYPE_KEYS = {
    "window": {"width", "height"}, "board": {"width", "height"}, "board_with_titlebar": {"width", "height", "title"},
    "board_with_titlebar_without_button": {"width", "height", "title"}, "titlebar": {"width"},
    "horizontalbar": {"width"}, "thinboard": {"width", "height"}, "thinboard_gold": {"width", "height"},
    "thinboard_circle": {"width", "height"}, "boxed_board": {"width", "height", "base_color"},
    "slotbar": {"width", "height"}, "bar": {"width", "height", "color"}, "box": {"width", "height", "color"},
    "line": {"width", "height", "color"}, "image": {"image"},
    "expanded_image": {"image", "x_scale", "y_scale", "rect"},
    "ani_image": {"images", "delay", "x_scale", "y_scale", "width", "height"},
    "button": {"width", "height", "default_image", "over_image", "down_image", "disable_image", "text", "text_x",
               "text_color", "tooltip_text", "tooltip_x", "tooltip_y"},
    "slot": {"width", "height", "slot", "image", "image_r", "image_g", "image_b", "image_a"},
    "grid_table": {"start_index", "x_count", "y_count", "x_step", "y_step", "x_blank", "y_blank", "image",
                   "image_r", "image_g", "image_b", "image_a"},
    "text": {"text", "text_horizontal_align", "text_vertical_align", "all_align", "r", "g", "b", "color",
             "fontsize", "fontname", "outline"},
    "editline": {"width", "height", "input_limit", "secret_flag", "only_number", "text", "enable_codepage",
                 "with_codepage", "limit_width", "multi_line", "info_text", "r", "g", "b", "color"},
    "gauge": {"width", "color"}, "scrollbar": {"size"}, "thin_scrollbar": {"size"}, "scrollbar_flat": {"size"},
    "new_scrollbar": {"size"}, "sliderbar": set(), "listbox": {"width", "height", "item_align"},
    "listbox2": {"width", "height", "item_align", "row_count"}, "listboxex": {"width", "height"},
    "candidate_list": {"item_xsize", "item_ysize", "item_step"}, "mark": set(), "checkbox_biolog": set(),
    "render_target": {"width", "height", "index"},
}
TYPE_KEYS["radio_button"] = TYPE_KEYS["toggle_button"] = TYPE_KEYS["button"]
TYPE_KEYS["editline_centered"] = TYPE_KEYS["editline"]


# ----------------------------------------------------------------------------------------------------------------
# Lengths that depend on the screen size
# ----------------------------------------------------------------------------------------------------------------

class ScreenLength:
    """`width_factor * SCREEN_WIDTH + height_factor * SCREEN_HEIGHT + constant`.

    `is_exact` is false when a flooring division on the screen size was replaced by a real one.
    """

    __slots__ = ("factors", "constant", "is_exact")

    def __init__(self, constant=0, width_factor=0, height_factor=0, is_exact=True):
        self.factors = (width_factor, height_factor)
        self.constant = constant
        self.is_exact = is_exact

    def is_constant(self):
        return self.factors == (0, 0)

    def plus(self, other, sign=1):
        return ScreenLength(self.constant + sign * other.constant, self.factors[0] + sign * other.factors[0],
                            self.factors[1] + sign * other.factors[1], self.is_exact and other.is_exact)

    def times(self, factor):
        return ScreenLength(self.constant * factor, self.factors[0] * factor, self.factors[1] * factor, self.is_exact)

    def floor_divided_by(self, divisor):
        if self.is_constant():
            return ScreenLength(self.constant // divisor)
        scaled = self.times(1.0 / divisor)
        scaled.is_exact = False
        return scaled

    def value_at(self, screen_size):
        return self.factors[0] * screen_size[0] + self.factors[1] * screen_size[1] + self.constant

    def __repr__(self):
        return "ScreenLength(%r, %r, %r, exact=%r)" % (self.constant, self.factors[0], self.factors[1], self.is_exact)


class NotALength(Exception):
    """The dumped value has no `ScreenLength` form."""


def is_number(value):
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def tidy_number(value):
    """A float that is a whole number becomes an int; other floats lose their rounding noise."""
    if isinstance(value, float):
        rounded = round(value, 4)
        return int(rounded) if rounded == int(rounded) else rounded
    return value


def screen_length(value):
    """The `ScreenLength` of a dumped value (number, symbol, linear form or expression tree)."""
    if is_number(value):
        return ScreenLength(value)
    if not isinstance(value, dict):
        raise NotALength(repr(value))
    if value.get("symbol") in AXIS_NAMES:
        return ScreenLength(0, *[1 if value["symbol"] == name else 0 for name in AXIS_NAMES])
    linear = value.get("linear")
    if linear is not None:
        terms = linear.get("terms", {})
        if set(terms) <= set(AXIS_NAMES):
            return ScreenLength(linear.get("constant", 0), terms.get(AXIS_NAMES[0], 0), terms.get(AXIS_NAMES[1], 0))
        raise NotALength(value.get("expression", ""))
    if value.get("call") == "float" and len(value.get("arguments", [])) == 1:
        return screen_length(value["arguments"][0])
    operator_symbol, operands = value.get("operator"), value.get("operands", [])
    if operator_symbol is None or len(operands) != 2:
        raise NotALength(value.get("expression", ""))
    left, right = screen_length(operands[0]), screen_length(operands[1])
    if operator_symbol == "+":
        return left.plus(right)
    if operator_symbol == "-":
        return left.plus(right, -1)
    if operator_symbol == "*" and (left.is_constant() or right.is_constant()):
        return right.times(left.constant) if left.is_constant() else left.times(right.constant)
    if operator_symbol == "/" and right.is_constant() and right.constant != 0:
        return left.times(1.0 / right.constant)
    if operator_symbol == "//" and right.is_constant() and right.constant != 0:
        return left.floor_divided_by(right.constant)
    raise NotALength(value.get("expression", ""))


def evaluate_at(value, screen_size):
    """The number a dumped value has on a screen of `screen_size`, with the meaning the scripts give it."""
    if is_number(value):
        return value
    if isinstance(value, dict):
        if value.get("symbol") in AXIS_NAMES:
            return screen_size[AXIS_NAMES.index(value["symbol"])]
        if value.get("call") == "float" and len(value.get("arguments", [])) == 1:
            return float(evaluate_at(value["arguments"][0], screen_size))
        operator_symbol, operands = value.get("operator"), value.get("operands", [])
        if operator_symbol is not None and len(operands) == 2:
            left, right = evaluate_at(operands[0], screen_size), evaluate_at(operands[1], screen_size)
            operations = {"+": lambda: left + right, "-": lambda: left - right, "*": lambda: left * right,
                          "/": lambda: left / right, "//": lambda: left // right, "%": lambda: left % right}
            if operator_symbol in operations:
                return operations[operator_symbol]()
    raise NotALength(repr(value)[:80])


def expression_text(value):
    if isinstance(value, dict):
        return str(value.get("expression") or value.get("symbol") or value.get("locale") or "?")
    return repr(value)


# ----------------------------------------------------------------------------------------------------------------
# Formatting
# ----------------------------------------------------------------------------------------------------------------

def format_number(value):
    value = tidy_number(float(value)) if isinstance(value, float) else value
    return str(value)


def format_share(share):
    return format_number(round(share * 100.0, 4)) + "%"


def format_packed_color(packed):
    """`0xAARRGGBB` (how the scripts and `grp.GenerateColor` write colors) as `#rrggbb` / `#rrggbbaa`."""
    packed = int(packed) & 0xFFFFFFFF
    alpha, red_green_blue = packed >> 24, packed & 0xFFFFFF
    return "#%06x" % red_green_blue if alpha == 0xFF else "#%06x%02x" % (red_green_blue, alpha)


def single_precision(value):
    return struct.unpack("<f", struct.pack("<f", value))[0]


def channel_byte(channel):
    """A color channel of 0..1 as a byte, the way the client does it (`D3DXCOLOR::operator DWORD`):
    `(DWORD)(channel * 255.0f + 0.5f)` in single precision, so 0.3 is 77 and 0.7 is 179."""
    scaled = single_precision(single_precision(float(channel)) * 255.0)
    return max(0, min(255, int(single_precision(scaled + 0.5))))


def format_channel_color(red, green, blue, alpha=1.0):
    channels = [channel_byte(channel) for channel in (red, green, blue, alpha)]
    return "#%02x%02x%02x" % tuple(channels[:3]) if channels[3] == 255 else "#%02x%02x%02x%02x" % tuple(channels)


def color_of(value):
    """The style color of a dumped color (packed integer or `grp.GenerateColor(...)`), or None."""
    if is_number(value):
        return format_packed_color(value)
    if isinstance(value, dict) and value.get("call") == "grp.GenerateColor":
        arguments = value.get("arguments", [])
        if len(arguments) == 4 and all(is_number(argument) for argument in arguments):
            return format_channel_color(*arguments)
    return None


def quoted(text):
    return '"%s"' % text.replace("\\", "\\\\").replace('"', '\\"')


def picture_value(path):
    return quoted(path.replace("\\", "/"))


def dashed_name(name):
    """`Inventory_Tab_01` -> `inventory-tab-01`, `TitleBar` -> `title-bar`, `DSSButton` -> `dss-button`."""
    text = re.sub(r"([a-z0-9])([A-Z])", r"\1-\2", str(name))
    text = re.sub(r"([A-Z]+)([A-Z][a-z])", r"\1-\2", text)
    text = re.sub(r"[^A-Za-z0-9]+", "-", text).strip("-").lower()
    return text


class IdentifierRegistry:
    """Hands out the ids of one screen.

    * A named part gets its dashed name; a name that does not start with a letter gets the prefix `part-`.
    * A part without a usable name (`NONAME`, empty) gets `<parent id>-<kind>`.
    * An id already taken in the file gets `-2`, `-3` ... in document order.
    """

    UNNAMED = ("", "noname")

    def __init__(self):
        self.taken = set()
        self.renamed = []
        self.unnamed = []

    def unique(self, base):
        candidate, counter = base, 1
        while candidate in self.taken:
            counter += 1
            candidate = "%s-%d" % (base, counter)
        self.taken.add(candidate)
        return candidate

    def for_part(self, name, parent_identifier, kind):
        base = dashed_name(name) if isinstance(name, str) else ""
        if base in self.UNNAMED:
            identifier = self.unique("%s-%s" % (parent_identifier or "screen", kind))
            self.unnamed.append(identifier)
            return identifier
        if not base[0].isalpha():
            base = "part-" + base
        identifier = self.unique(base)
        if identifier != base:
            self.renamed.append((str(name), identifier))
        return identifier


# ----------------------------------------------------------------------------------------------------------------
# Picture sizes (from the client packs)
# ----------------------------------------------------------------------------------------------------------------

def picture_size_from_bytes(path, content):
    """Width and height of a picture file's content, or None when the format is not understood."""
    lowered = path.lower()
    if lowered.endswith(".sub"):
        edges = {}
        for line in content.decode("latin-1").splitlines():
            words = line.split()
            if len(words) == 2 and words[0].lower() in ("left", "top", "right", "bottom"):
                try:
                    edges[words[0].lower()] = int(words[1])
                except ValueError:
                    return None
        if len(edges) == 4:
            return [edges["right"] - edges["left"], edges["bottom"] - edges["top"]]
        return None
    if content[:4] == b"DDS " and len(content) >= 20:
        height, width = struct.unpack_from("<II", content, 12)
        return [width, height]
    if content[:8] == b"\x89PNG\r\n\x1a\n" and len(content) >= 24:
        width, height = struct.unpack_from(">II", content, 16)
        return [width, height]
    if content[:2] == b"\xff\xd8":
        position = 2
        while position + 9 < len(content):
            if content[position] != 0xFF:
                return None
            marker = content[position + 1]
            length = struct.unpack_from(">H", content, position + 2)[0]
            if 0xC0 <= marker <= 0xCF and marker not in (0xC4, 0xC8, 0xCC):
                height, width = struct.unpack_from(">HH", content, position + 5)
                return [width, height]
            position += 2 + length
        return None
    if lowered.endswith(".tga") and len(content) >= 18:
        width, height = struct.unpack_from("<HH", content, 12)
        return [width, height]
    return None


class PictureCatalogue:
    """Sizes of the pictures the scripts name, read once from the packs and remembered in a cache file."""

    def __init__(self, tools_binary=None, repository_root=None, pack_folder=None, cache_path=None, known_sizes=None):
        self.tools_binary = tools_binary
        self.repository_root = repository_root
        self.pack_folder = pack_folder
        self.cache_path = cache_path
        # path (lower case) -> [width, height], or None for a picture no pack has.
        self.sizes = dict(known_sizes or {})
        if cache_path and os.path.isfile(cache_path):
            with open(cache_path, "r", encoding="utf-8") as cache_file:
                self.sizes.update(json.load(cache_file))

    @staticmethod
    def key(path):
        return path.replace("\\", "/").lower()

    def size(self, path):
        return self.sizes.get(self.key(path))

    def _read_from_packs(self, path, work_folder, index):
        output_path = os.path.join(work_folder, "picture-%d" % index)
        command = [self.tools_binary, "pack", "extract", path, "--output", output_path, "--format", "json",
                   "--repository", self.repository_root]
        if self.pack_folder:
            command += ["--pack-dir", self.pack_folder]
        completed = subprocess.run(command, capture_output=True, text=True, check=False)
        if completed.returncode != 0 or not os.path.isfile(output_path):
            return None
        with open(output_path, "rb") as picture_file:
            content = picture_file.read()
        os.remove(output_path)
        return picture_size_from_bytes(path, content)

    def load(self, paths):
        """Read the sizes of every path not known yet."""
        missing = sorted({self.key(path) for path in paths} - set(self.sizes))
        if not missing or not self.tools_binary:
            return
        with tempfile.TemporaryDirectory(prefix="classic-theme-") as work_folder:
            with concurrent.futures.ThreadPoolExecutor(max_workers=8) as executor:
                results = executor.map(lambda item: self._read_from_packs(item[1], work_folder, item[0]), enumerate(missing))
                for path, size in zip(missing, results):
                    self.sizes[path] = size
        if self.cache_path:
            os.makedirs(os.path.dirname(self.cache_path), exist_ok=True)
            with open(self.cache_path, "w", encoding="utf-8") as cache_file:
                json.dump(self.sizes, cache_file, indent=0, sort_keys=True)


PICTURE_KEYS = ("image", "default_image", "over_image", "down_image", "disable_image")


def pictures_named_in(node, found):
    """Every picture path a dumped part (and its children) names."""
    for key in PICTURE_KEYS:
        if isinstance(node.get(key), str) and node[key]:
            found.add(node[key])
    for path in node.get("images", []) or []:
        if isinstance(path, str):
            found.add(path)
    if node.get("type") == "gauge" and isinstance(node.get("color"), str):
        found.add(gauge_picture(node["color"]))
    for child in node.get("children", []) or []:
        if isinstance(child, dict):
            pictures_named_in(child, found)


def gauge_picture(color_name):
    return "%sgauge_%s.tga" % (PATTERN_FOLDER, color_name)


def shared_rule_pictures():
    found = {SLIDER_BAR_PICTURE, SLIDER_CURSOR_PICTURE}
    for _comment, lines in SHARED_RULES.values():
        for line in lines:
            found.update(SHARED_RULE_PICTURE_PATTERN.findall(line))
    return found


# ----------------------------------------------------------------------------------------------------------------
# Report
# ----------------------------------------------------------------------------------------------------------------

class Tally:
    """Counts how often something happened and on which screens."""

    def __init__(self):
        self.counts = collections.Counter()
        self.screens = collections.defaultdict(set)
        self.examples = {}

    def add(self, key, screen, example=None):
        self.counts[key] += 1
        self.screens[key].add(screen)
        if example is not None and key not in self.examples:
            self.examples[key] = "%s: %s" % (screen, example)

    def rows(self):
        return [(key, len(self.screens[key]), count, self.examples.get(key, ""))
                for key, count in sorted(self.counts.items(), key=lambda item: (-item[1], str(item[0])))]


class GenerationReport:
    """Everything `_report.md` says, collected while the screens are translated."""

    def __init__(self):
        self.screens = []
        self.source_types = Tally()
        self.unsupported_types = Tally()
        self.unsupported_features = Tally()
        self.ignored_keys = Tally()
        self.skipped_types = Tally()
        self.inexact_positions = Tally()
        self.reference_fallbacks = Tally()
        self.missing_pictures = Tally()
        self.blanked_texts = Tally()
        self.notes = Tally()
        self.renamed_identifiers = []
        self.unnamed_identifiers = []
        self.failed_screens = []
        self.verification = None
        # (dump screen name, file name) of the screens the names table renames
        self.renamed_screens = []
        # (screen, generated id, new id) and (screen, parent id, part heading) from the names table
        self.table_identifiers = []
        self.additional_parts = []
        self.common = None
        # what the helper parts stand in for -> how many the written screens have
        self.helper_parts = collections.Counter()


# ----------------------------------------------------------------------------------------------------------------
# Theme parts
# ----------------------------------------------------------------------------------------------------------------

class Part:
    """One part of a structure file together with the declarations of its own style rules."""

    def __init__(self, kind, identifier=None, classes=(), text=None):
        self.kind = kind
        self.identifier = identifier
        self.classes = list(classes)
        self.text = text
        self.children = []
        self.declarations = collections.OrderedDict()
        # state name ("hover", "pressed, selected" ...) -> declarations
        self.state_declarations = collections.OrderedDict()
        # (selector text after the part's own selector, declarations)
        self.descendant_rules = []
        self.comment = None

    def set(self, property_name, value):
        self.declarations[property_name] = value if isinstance(value, str) else format_number(value)


class AxisPlacement:
    """Where a part starts along one axis: a share of its parent plus pixels."""

    def __init__(self, share, pixels):
        self.share = share
        self.pixels = pixels


class ScreenTranslator:
    """Turns the dumped `window` of one screen into theme parts."""

    def __init__(self, screen_name, pictures, report):
        self.screen_name = screen_name
        self.pictures = pictures
        self.report = report
        self.identifiers = IdentifierRegistry()
        self.used_shared_rules = []
        self.draggable_identifiers = []
        # [(selector, declarations)] of the names table: looks of the classes the screen logic gives parts
        self.state_rules = []
        self.button_look_names = {}
        self.button_look_counts = collections.Counter()
        self.button_look_rules = []
        self.common_slot_size = None
        # (width, height) of a slot entry -> how many entries of the screen have it
        self.slot_size_counts = collections.Counter()

    # -- small helpers -------------------------------------------------------------------------------------------

    def use_shared_rule(self, key):
        if key not in SHARED_RULES:
            raise KeyError("no shared rule %r" % key)
        if key not in self.used_shared_rules:
            self.used_shared_rules.append(key)

    def note_unsupported(self, feature, example=None):
        self.report.unsupported_features.add(feature, self.screen_name, example)

    def picture_size(self, path):
        if not isinstance(path, str) or not path:
            return None
        size = self.pictures.size(path)
        if size is None:
            self.report.missing_pictures.add(path, self.screen_name)
        return size

    def length(self, node, key, default=0):
        """The `ScreenLength` of a size or position key; expressions without one are evaluated at the reference size."""
        value = node.get(key, default)
        try:
            return screen_length(value)
        except NotALength:
            try:
                number = evaluate_at(value, REFERENCE_SCREEN_SIZE)
            except (NotALength, ZeroDivisionError, TypeError):
                number = 0
            self.report.reference_fallbacks.add(expression_text(value), self.screen_name, "%s.%s" % (node.get("name"), key))
            return ScreenLength(int(number) if key in ("x", "y", "width", "height") else number)

    def number(self, node, key, default=0):
        length = self.length(node, key, default)
        if not length.is_constant():
            self.report.reference_fallbacks.add(expression_text(node.get(key)), self.screen_name, "%s.%s" % (node.get("name"), key))
            return length.value_at(REFERENCE_SCREEN_SIZE)
        return length.constant

    def flags(self, node):
        style = node.get("style")
        return [flag for flag in style if isinstance(flag, str)] if isinstance(style, list) else []

    def text_value(self, value, where):
        """The text a theme file shows for a dumped text: locale keys as `@KEY`, placeholders empty."""
        if isinstance(value, dict):
            if "locale" in value and "operator" not in value:
                return "@" + str(value["locale"])
            self.note_unsupported("hesaplanan yazı (ifade); boş bırakıldı", "%s: %s" % (where, expression_text(value)))
            return ""
        if is_number(value):
            return format_number(value)
        if not isinstance(value, str):
            return ""
        if any(ord(character) > 127 for character in value):
            self.report.blanked_texts.add("ASCII dışı yer tutucu metin", self.screen_name, where)
            return ""
        if "\n" in value or "\r" in value:
            self.note_unsupported("çok satırlı yazı; tek satıra indirildi", where)
            value = " ".join(value.split())
        return value

    # -- sizes ---------------------------------------------------------------------------------------------------

    def keyed_size(self, node, minimum_width=None, minimum_height=None):
        sizes = [self.length(node, "width"), self.length(node, "height")]
        for axis, minimum in ((HORIZONTAL, minimum_width), (VERTICAL, minimum_height)):
            if minimum is not None and sizes[axis].is_constant():
                sizes[axis] = ScreenLength(max(minimum, int(sizes[axis].constant)))
        return sizes

    def scaled_picture_size(self, node, path):
        """Size of an expanded picture: its own size times `x_scale` / `y_scale` (`CExpandedImageBox::SetScale`)."""
        size = self.picture_size(path)
        if size is None:
            return [None, None]
        if "x_scale" in node and "y_scale" in node:
            scales = [self.length(node, "x_scale"), self.length(node, "y_scale")]
            result = []
            for axis in (HORIZONTAL, VERTICAL):
                scaled = scales[axis].times(size[axis])
                result.append(ScreenLength(int(scaled.constant)) if scaled.is_constant() else scaled)
            return result
        return [ScreenLength(size[0]), ScreenLength(size[1])]

    # -- placement -----------------------------------------------------------------------------------------------

    def placement_along(self, axis, position, alignment, own_length, parent_length, where):
        """`CWindow::UpdateRect` for one axis, as a share of the parent plus pixels."""
        own_known = own_length is not None and own_length.is_constant()
        parent_known = parent_length is not None and parent_length.is_constant()
        if alignment in ("center", "bottom", "right") and position.is_constant() and parent_known and (alignment != "center" or own_known):
            parent_pixels, own_pixels, offset = int(parent_length.constant), int(own_length.constant) if own_known else 0, position.constant
            if alignment != "center":
                return AxisPlacement(0, parent_pixels - offset)
            if axis == HORIZONTAL:
                return AxisPlacement(0, int(parent_pixels / 2) - int(own_pixels / 2) + offset)
            return AxisPlacement(0, int((parent_pixels - own_pixels) / 2) + offset)
        share, offset = 0.0, position
        if alignment in ("bottom", "right"):
            share, offset = 1.0, position.times(-1)
        elif alignment == "center":
            share = 0.5
            if own_length is None:
                self.report.notes.add("ortalanan parçanın boyu bilinmiyor (0 sayıldı)", self.screen_name, where)
            elif own_known:
                offset = position.plus(ScreenLength(int(own_length.constant / 2)), -1)
            else:
                offset = position.plus(own_length.times(0.5), -1)
        pixels = offset.constant
        if parent_known:
            pixels += share * parent_length.constant
            share = 0.0
        factor, other_factor = offset.factors[axis], offset.factors[1 - axis]
        if factor != 0 or other_factor != 0:
            parent_factor = parent_length.factors[axis] if parent_length is not None else 0
            if other_factor == 0 and parent_factor != 0 and parent_length.factors[1 - axis] == 0:
                extra_share = factor / parent_factor
                share += extra_share
                pixels -= extra_share * parent_length.constant
            else:
                pixels = offset.value_at(REFERENCE_SCREEN_SIZE)
                self.report.reference_fallbacks.add("konum üst parçanın payı olarak yazılamadı", self.screen_name, where)
        if not offset.is_exact:
            self.report.inexact_positions.add("aşağı yuvarlayan bölme pay olarak yazıldı (en çok 1 piksel fark)", self.screen_name, where)
        return AxisPlacement(share, pixels)

    def place(self, part, node, own_size, parent_size, drawn_size=(None, None), alignments=None):
        """Writes `left` / `top` / `right` / `bottom` / `margin` and, for `drawn_size`, `width` / `height`."""
        where = str(node.get("name"))
        if alignments is None:
            alignments = (node.get("horizontal_align"), node.get("vertical_align"))
        positions = (self.length(node, "x"), self.length(node, "y"))
        start_names, end_names, size_names = ("left", "top"), ("right", "bottom"), ("width", "height")
        margins = [0, 0]
        for axis in (HORIZONTAL, VERTICAL):
            placement = self.placement_along(axis, positions[axis], alignments[axis], own_size[axis], parent_size[axis], where)
            share, pixels = round(placement.share, 6), tidy_number(float(placement.pixels))
            own_length, parent_length, drawn_length = own_size[axis], parent_size[axis], drawn_size[axis]
            size_done = False
            if share == 0:
                part.set(start_names[axis], pixels)
            elif share == 1 and own_length is not None and own_length.is_constant() and (drawn_length is None or drawn_length.is_constant()):
                # `SCREEN_WIDTH - 176` with a width of 176: measured from the far edge instead.
                part.set(end_names[axis], tidy_number(float(-pixels - own_length.constant)))
            else:
                part.set(start_names[axis], format_share(share))
                margins[axis] = pixels
            if drawn_length is not None:
                if drawn_length.is_constant():
                    part.set(size_names[axis], tidy_number(drawn_length.constant))
                    size_done = True
                elif parent_length is not None and parent_length.factors[axis] != 0 and drawn_length.factors[1 - axis] == 0 and parent_length.factors[1 - axis] == 0:
                    size_share = drawn_length.factors[axis] / parent_length.factors[axis]
                    rest = tidy_number(float(drawn_length.constant - size_share * parent_length.constant))
                    if rest == 0:
                        part.set(size_names[axis], format_share(size_share))
                        size_done = True
                    elif round(size_share, 6) == 1 and share == 0:
                        # As wide as the parent less a fixed amount: both edges are given instead of a width.
                        # `auto` keeps a part with a picture from taking the picture's size instead.
                        part.set(end_names[axis], tidy_number(float(-rest - pixels)))
                        part.set(size_names[axis], "auto")
                        size_done = True
                if not size_done:
                    part.set(size_names[axis], tidy_number(float(int(drawn_length.value_at(REFERENCE_SCREEN_SIZE)))))
                    self.report.reference_fallbacks.add("boy üst parçanın payı olarak yazılamadı", self.screen_name, where)
                if not drawn_length.is_exact:
                    self.report.inexact_positions.add("aşağı yuvarlayan bölme pay olarak yazıldı (en çok 1 piksel fark)", self.screen_name, where)
        if margins != [0, 0]:
            part.set("margin", "%s 0 0 %s" % (format_number(margins[VERTICAL]), format_number(margins[HORIZONTAL])))

    def apply_flags(self, part, node, is_root, parent_drags, implied_flags=()):
        """`not_pick` and the `movable` / `attach` pair. Returns whether pressing this part drags the screen."""
        flags = list(self.flags(node)) + list(implied_flags)
        if "sytle" in node:
            self.report.notes.add("`sytle` yazım hatası: orijinal yükleyici bu anahtarı okumaz, bayraklar uygulanmadı", self.screen_name, str(node.get("name")))
        for flag in flags:
            if flag not in ("movable", "attach", "not_pick", "float", "ltr"):
                self.report.notes.add("`style` bayrağı `%s` karşılıksız (yok sayıldı)" % flag, self.screen_name, str(node.get("name")))
        if "not_pick" in flags:
            part.set("pointer", "none")
            return False
        drags = ("movable" in flags) if is_root else ("attach" in flags and parent_drags)
        if drags and part.identifier:
            self.draggable_identifiers.append(part.identifier)
        return drags

    # -- translation ---------------------------------------------------------------------------------------------

    def translate(self, window):
        self.count_button_looks(window)
        self.common_slot_size = self.most_common_slot_size(window)
        # A root without a name is named after its screen.
        root_name = window.get("name") if dashed_name(window.get("name", "")) not in IdentifierRegistry.UNNAMED else self.screen_name
        root = Part("window", self.identifiers.for_part(root_name, None, "window"))
        size = self.keyed_size(window)
        screen_size = (ScreenLength(0, 1, 0), ScreenLength(0, 0, 1))
        self.note_ignored_keys(window, "window", "<kök>")
        self.place(root, window, size, screen_size, drawn_size=size)
        drags = self.apply_flags(root, window, True, False)
        self.add_children(root, window, size, drags)
        self.report.renamed_identifiers += [(self.screen_name,) + pair for pair in self.identifiers.renamed]
        self.report.unnamed_identifiers += [(self.screen_name, identifier) for identifier in self.identifiers.unnamed]
        return root

    def add_children(self, part, node, size, drags):
        for child in node.get("children", []) or []:
            if isinstance(child, dict):
                part.children.extend(self.translate_part(child, size, drags, part.identifier))

    def note_ignored_keys(self, node, source_type, shown_type):
        known = COMMON_KEYS | TYPE_KEYS.get(source_type, set()) | {"sytle"}
        for key in node:
            if key not in known:
                self.report.ignored_keys.add("%s / %s" % (shown_type, key), self.screen_name, str(node.get("name")))

    def translate_part(self, node, parent_size, parent_drags, parent_identifier):
        """The theme parts of one dumped part (usually one; a slot window becomes one part per slot)."""
        source_type = node.get("type", "window")
        self.report.source_types.add(source_type, self.screen_name)
        if source_type in TYPES_THE_ORIGINAL_SKIPS or source_type not in TYPE_KEYS:
            self.report.skipped_types.add(source_type, self.screen_name, str(node.get("name")))
            return []
        self.note_ignored_keys(node, source_type, source_type)
        if source_type in UNSUPPORTED_TYPE_NEEDS:
            self.report.unsupported_types.add(source_type, self.screen_name)
        if source_type == "slot":
            return self.translate_slot_window(node, parent_identifier)
        if source_type == "text":
            return [self.translate_text(node, parent_size, parent_drags, parent_identifier)]
        if source_type in BUTTON_TYPES:
            return [self.translate_button(node, source_type, parent_size, parent_drags, parent_identifier)]
        if source_type == "grid_table":
            return [self.translate_grid(node, parent_size, parent_drags, parent_identifier)]
        return [self.translate_box(node, source_type, parent_size, parent_drags, parent_identifier)]

    def new_part(self, node, kind, parent_identifier, classes=()):
        return Part(kind, self.identifiers.for_part(node.get("name"), parent_identifier, kind), classes)

    def edge_lines(self):
        self.use_shared_rule("edge-lines")
        return [Part("line", classes=[class_name]) for class_name in EDGE_LINE_CLASSES]

    def translate_box(self, node, source_type, parent_size, parent_drags, parent_identifier):
        part = self.new_part(node, BOX_KIND_NAMES[source_type], parent_identifier)
        size, drawn_size, implied_flags, first_children = [None, None], [None, None], (), []
        where = str(node.get("name"))
        if source_type in ("window", "listbox", "listbox2", "listboxex", "render_target", "editline", "editline_centered"):
            size = drawn_size = self.keyed_size(node)
            if source_type.startswith("editline"):
                limit = node.get("input_limit")
                details = ["input_limit %s" % (format_number(limit) if is_number(limit) else expression_text(limit))]
                details += [key for key in ("secret_flag", "only_number", "multi_line") if node.get(key)]
                if node.get("text") not in (None, ""):
                    details.append("text %s" % quoted(self.text_value(node.get("text"), where)))
                part.comment = ", ".join(details)
        elif source_type in ("board", "board_with_titlebar", "board_with_titlebar_without_button"):
            size = drawn_size = self.keyed_size(node, 64, 64)
            part.classes.append("board")
            self.use_shared_rule("board")
            if source_type != "board":
                # Both types build a `BoardWithTitleBar`, close button included (`LoadChildren`).
                first_children = [self.board_title_bar(node, part.identifier, size)]
        elif source_type == "titlebar":
            size = [self.keyed_size(node, 64)[HORIZONTAL], ScreenLength(23)]
            drawn_size = [size[HORIZONTAL], None]
            part.classes.append("title-bar")
            self.use_shared_rule("title-bar")
            implied_flags = ("attach",)
            first_children = [self.close_button(part.identifier)]
        elif source_type == "horizontalbar":
            size = [self.keyed_size(node, 96)[HORIZONTAL], ScreenLength(17)]
            drawn_size = [size[HORIZONTAL], None]
            part.classes.append("horizontal-bar")
            self.use_shared_rule("horizontal-bar")
            implied_flags = ("attach",)
        elif source_type in ("thinboard", "thinboard_gold", "thinboard_circle"):
            look = THIN_BOARD_LOOKS[source_type]
            size = drawn_size = self.keyed_size(node, look.minimum_size, look.minimum_size)
            part.classes.append(look.class_name)
            self.use_shared_rule(look.class_name)
            if look.fill_fits_frame(self.pictures.size):
                self.use_shared_rule(look.class_name + "-fill-color")
            else:
                self.use_shared_rule(look.class_name + "-fill-part")
                first_children = [Part("panel", classes=[look.class_name + "-fill"])]
        elif source_type == "slotbar":
            size = drawn_size = self.keyed_size(node)
            part.classes.append("slot-bar")
            self.use_shared_rule("slot-bar")
            # The lower and right lines of `CBar3D` fall one pixel outside the bar: not an inner border.
            first_children = self.edge_lines()
        elif source_type == "bar":
            size = drawn_size = self.keyed_size(node)
            color = color_of(node.get("color"))
            if color:
                part.set("background", color)
        elif source_type == "box":
            # `RenderBox3d` draws the outline of a rectangle one pixel wider and higher than the part: a helper
            # of that size carries it as its inner border.
            size = drawn_size = self.keyed_size(node)
            self.use_shared_rule("box-outline")
            first_children = [Part("panel", classes=[BOX_OUTLINE_CLASS])]
            part.descendant_rules.append((" ." + BOX_OUTLINE_CLASS, {"border-color": color_of(node.get("color")) or "#ffffff"}))
        elif source_type == "boxed_board":
            # `BoxedBoard.UpdateBoard`: four bars along the inside of the board and a base inside them, which is
            # what an (opaque) inner border over the background draws.
            size = drawn_size = self.keyed_size(node, 3, 3)
            part.set("background", color_of(node.get("base_color")) or format_channel_color(0, 0, 0, 0.5))
            part.set("border-color", format_channel_color(*BOXED_BOARD_BORDER_CHANNELS))
        elif source_type == "line":
            size = self.keyed_size(node)
            width, height = self.number(node, "width"), self.number(node, "height")
            color = color_of(node.get("color")) or "#ffffff"
            if width != 0 and height != 0:
                self.note_unsupported("eğik çizgi (`line`, hem genişliği hem yüksekliği var)", where)
            else:
                drawn_size = [ScreenLength(max(1, abs(int(width)))), ScreenLength(max(1, abs(int(height))))]
                part.set("background", color)
                part.set("pointer", "none")
        elif source_type == "image":
            size = [ScreenLength(value) if value is not None else None for value in (self.picture_size(node.get("image")) or [None, None])]
            if isinstance(node.get("image"), str) and node["image"]:
                part.set("image", picture_value(node["image"]))
        elif source_type == "expanded_image":
            size, drawn_size = self.expanded_picture(part, node)
        elif source_type == "ani_image":
            size, drawn_size = self.animated_picture(part, node)
        elif source_type == "gauge":
            size = [self.length(node, "width"), ScreenLength(7)]
            drawn_size = [size[HORIZONTAL], None]
            part.classes.append("gauge")
            self.use_shared_rule("gauge")
            fill = Part("image", self.identifiers.unique(part.identifier + "-fill"), ["gauge-fill"])
            fill.set("image", picture_value(gauge_picture(str(node.get("color")))))
            self.picture_size(gauge_picture(str(node.get("color"))))
            first_children = [fill]
        elif source_type in ("scrollbar", "thin_scrollbar", "scrollbar_flat", "new_scrollbar"):
            size, drawn_size, first_children = self.scroll_bar(part, node, source_type)
        elif source_type == "sliderbar":
            picture = self.picture_size(SLIDER_BAR_PICTURE)
            size = [ScreenLength(picture[0]), ScreenLength(picture[1])] if picture else [None, None]
            part.classes.append("slider")
            self.use_shared_rule("slider")
            first_children = [Part("image", self.identifiers.unique(part.identifier + "-cursor"), ["slider-cursor"])]
        elif source_type in ("mark", "candidate_list", "checkbox_biolog"):
            size = [ScreenLength(0), ScreenLength(0)]
        self.place(part, node, size, parent_size, drawn_size=drawn_size)
        drags = self.apply_flags(part, node, False, parent_drags, implied_flags)
        part.children.extend(first_children)
        self.add_children(part, node, size, drags)
        return part

    def close_button(self, owner_identifier):
        """The close button `TitleBar.MakeTitleBar` adds. The first one of a screen gets the id that hides it."""
        if CLOSE_BUTTON_IDENTIFIER in self.identifiers.taken:
            identifier = self.identifiers.unique(owner_identifier + "-close")
            self.report.notes.add("ekranda birden çok kapatma düğmesi: sonrakiler `<başlık çubuğu>-close` adını aldı", self.screen_name, identifier)
        else:
            identifier = self.identifiers.unique(CLOSE_BUTTON_IDENTIFIER)
        button = Part("button", identifier, ["close-button"])
        button.children.append(Part("tooltip", text=CLOSE_TOOLTIP_TEXT))
        self.use_shared_rule("close-button")
        self.use_shared_rule("tooltip")
        return button

    def board_title_bar(self, node, board_identifier, board_size):
        """The title bar and title of `BoardWithTitleBar`: at (8, 7), 15 narrower than the board."""
        title_bar = Part("panel", self.identifiers.unique(board_identifier + "-title-bar"), ["title-bar"])
        self.use_shared_rule("title-bar")
        title_bar.set("left", 8)
        title_bar.set("top", 7)
        board_width = board_size[HORIZONTAL]
        if board_width.is_constant():
            width = int(board_width.constant) - 15
            title_bar.set("width", width)
            title_left = format_number(int(width / 2))
        else:
            title_bar.set("right", 7)
            title_left = "50%"
        title_bar.children.append(self.close_button(title_bar.identifier))
        title = Part("text", self.identifiers.unique(board_identifier + "-title"), text=self.text_value(node.get("title"), board_identifier))
        self.use_shared_rule("text")
        title.set("left", title_left)
        title.set("top", 4)
        title.set("width", 0)
        title.set("text-align", "center")
        title.set("text-color", PLAIN_TEXT_COLOR)
        title_bar.children.append(title)
        return title_bar

    def expanded_picture(self, part, node):
        """`expanded_image`: scale stretches the picture, the rendering rectangle repeats or crops it."""
        path, where = node.get("image"), str(node.get("name"))
        natural = self.picture_size(path)
        size = self.scaled_picture_size(node, path)
        drawn_size = [None, None]
        if isinstance(path, str) and path:
            part.set("image", picture_value(path))
        has_scale = "x_scale" in node and "y_scale" in node
        rectangle = node.get("rect") if isinstance(node.get("rect"), list) and len(node.get("rect")) == 4 else None
        if natural is None:
            if has_scale or rectangle:
                self.note_unsupported("resmi bulunamayan `expanded_image` ölçeği / kırpması uygulanamadı", where)
            return size, drawn_size
        if has_scale:
            drawn_size = list(size)
        if rectangle:
            edges = []
            for value in rectangle:
                try:
                    edges.append(screen_length(value))
                except NotALength:
                    edges.append(ScreenLength(0))
                    self.report.reference_fallbacks.add(expression_text(value), self.screen_name, where + ".rect")
            left, top, right, bottom = edges
            if not (left.is_constant() and left.constant == 0 and top.is_constant() and top.constant == 0):
                self.note_unsupported("`expanded_image` `rect`: sol / üst kenardan kırpma ya da uzatma (resmin başlangıcını kaydırma)", where)
            if has_scale and any(not (edge.is_constant() and edge.constant == 0) for edge in edges):
                self.note_unsupported("`expanded_image`: ölçek ile `rect` birlikte", where)
            elif not all(edge.is_constant() and edge.constant == 0 for edge in (right, bottom)):
                # The drawn rectangle grows (repeating the picture) or shrinks (cropping it) at the right and bottom.
                drawn_size = [ScreenLength(natural[0]).plus(right.times(natural[0])), ScreenLength(natural[1]).plus(bottom.times(natural[1]))]
                drawn_size = [ScreenLength(tidy_number(float(length.constant))) if length.is_constant() else length for length in drawn_size]
                part.set("image-fit", "tile")
        return size, drawn_size

    def animated_picture(self, part, node):
        frames = [path for path in node.get("images", []) or [] if isinstance(path, str)]
        first = frames[0] if frames else None
        size = self.scaled_picture_size(node, first)
        drawn_size = [None, None]
        if first:
            part.set("image", picture_value(first))
        if "x_scale" in node and "y_scale" in node and size[0] is not None:
            drawn_size = list(size)
        if "width" in node and "height" in node:
            # `SetSize` after the frames: the window is this large, the frames keep their own size.
            size = self.keyed_size(node)
        part.comment = "%d kare, gecikme %s" % (len(frames), format_number(self.number(node, "delay")))
        return size, drawn_size

    def scroll_bar(self, part, node, source_type):
        height = self.length(node, "size")
        if source_type == "scrollbar":
            part.classes.append("scroll-bar")
            self.use_shared_rule("scroll-bar")
            track = Part("panel", classes=["scroll-bar-track"])
            track.children.extend(self.edge_lines())
            children = [track, Part("panel", self.identifiers.unique(part.identifier + "-handle"), ["scroll-bar-handle"]),
                        Part("button", self.identifiers.unique(part.identifier + "-up"), ["scroll-bar-up"]),
                        Part("button", self.identifiers.unique(part.identifier + "-down"), ["scroll-bar-down"])]
            return [ScreenLength(17), height], [None, height], children
        if source_type == "thin_scrollbar":
            self.use_shared_rule("thin-scroll-bar")
            button_size = self.picture_size(THIN_SCROLL_BAR_BUTTON_PICTURE) or [0, 0]
            handle = Part("button", self.identifiers.unique(part.identifier + "-handle"), ["thin-scroll-bar-handle"])
            handle.set("top", button_size[1])
            children = [handle, Part("button", self.identifiers.unique(part.identifier + "-up"), ["thin-scroll-bar-up"]),
                        Part("button", self.identifiers.unique(part.identifier + "-down"), ["thin-scroll-bar-down"])]
            width = ScreenLength(button_size[0])
            return [width, height], [width, height], children
        width = ScreenLength(11 if source_type == "scrollbar_flat" else 17)
        return [width, height], [width, height], []

    # -- text ----------------------------------------------------------------------------------------------------

    def text_look(self, part, node, where):
        """Color, size and the looks the format lacks (`LoadElementText`)."""
        if all(key in node for key in ("r", "g", "b")) and all(is_number(node[key]) for key in ("r", "g", "b")):
            part.set("text-color", format_channel_color(node["r"], node["g"], node["b"]))
        elif "color" in node and color_of(node["color"]):
            part.set("text-color", color_of(node["color"]))
        if node.get("fontsize") == "LARGE":
            part.set("font-size", LARGE_FONT_SIZE)
        elif isinstance(node.get("fontname"), str) and ":" in node["fontname"]:
            family, _, size_text = node["fontname"].rpartition(":")
            if size_text.isdigit() and int(size_text) != DEFAULT_FONT_SIZE:
                part.set("font-size", int(size_text))
            if family.lower() != "tahoma":
                self.note_unsupported("yazı tipi ailesi (`fontname`)", "%s: %s" % (where, node["fontname"]))
        if node.get("outline"):
            self.note_unsupported("yazı dış çizgisi (`outline`)", where)

    def translate_text(self, node, parent_size, parent_drags, parent_identifier):
        where = str(node.get("name"))
        part = self.new_part(node, "text", parent_identifier)
        part.text = self.text_value(node.get("text", ""), where)
        self.use_shared_rule("text")
        self.text_look(part, node, where)
        point = [ScreenLength(0), ScreenLength(0)]
        children = [child for child in node.get("children", []) or [] if isinstance(child, dict)]
        across = {"center": "center", "right": "end"}.get(node.get("text_horizontal_align"), "start")
        down = {"center": "center", "bottom": "end"}.get(node.get("text_vertical_align"), "start")
        all_align = bool(node.get("all_align"))
        if all_align:
            across = down = "center"
        if across != "start" or all_align:
            part.set("width", 0)
        if down != "start":
            part.set("height", 0)
        if across != "start" or down != "start":
            part.set("text-align", across if down == "start" else "%s %s" % (across, down))
        for flag in self.flags(node):
            if flag not in ("ltr", "not_pick", "attach", "float"):
                self.report.notes.add("`style` bayrağı `%s` karşılıksız (yok sayıldı)" % flag, self.screen_name, where)
        if not children:
            if all_align and is_number(node.get("x", 0)) and is_number(node.get("y", 0)):
                # A point in the middle of the parent: the same as a text centered in a box as large as the parent.
                for property_name, value in (("left", node.get("x", 0)), ("top", node.get("y", 0)), ("width", "100%"), ("height", "100%")):
                    part.set(property_name, value)
                return part
            alignments = ("center", "center") if all_align else None
            self.place(part, node, point, parent_size, alignments=alignments)
            return part
        # A text part is a leaf in the theme format: the text and its children share a box without size at its place.
        anchor = Part("panel", self.identifiers.unique(part.identifier + "-anchor"))
        self.report.notes.add("alt parçalı yazı: `<kimlik>-anchor` kutusuna alındı", self.screen_name, where)
        self.place(anchor, node, point, parent_size, drawn_size=point, alignments=("center", "center") if all_align else None)
        part.set("left", 0)
        part.set("top", 0)
        anchor.children.append(part)
        self.add_children(anchor, node, point, False)
        return anchor

    # -- buttons -------------------------------------------------------------------------------------------------

    @staticmethod
    def button_look(node, source_type):
        pictures = tuple(node.get(key) if isinstance(node.get(key), str) and node.get(key) else None
                         for key in ("default_image", "over_image", "down_image", "disable_image"))
        return pictures + (source_type in SELECTABLE_BUTTON_TYPES,)

    def count_button_looks(self, node):
        if node.get("type") in BUTTON_TYPES:
            look = self.button_look(node, node.get("type"))
            if look[0]:
                self.button_look_counts[look] += 1
        for child in node.get("children", []) or []:
            if isinstance(child, dict):
                self.count_button_looks(child)

    def button_look_class(self, look):
        """The class of a look several buttons of the screen share, named after its first picture."""
        if look not in self.button_look_names:
            base_name = os.path.splitext(os.path.basename(look[0].replace("\\", "/")))[0]
            base_name = re.sub(r"[_\-]?(0?1|up|default|normal|off|n)$", "", base_name, flags=re.IGNORECASE) or base_name
            class_name = dashed_name(base_name) or "button-look"
            if not class_name[0].isalpha():
                class_name = "look-" + class_name
            if look[4]:
                # The same pictures on a radio or toggle button are another look (it also has `:selected`); the
                # name says so, which keeps one class name from meaning two looks in different screens.
                class_name += "-selectable"
            taken = set(self.button_look_names.values()) | RESERVED_CLASS_NAMES
            candidate, counter = class_name, 1
            while candidate in taken:
                counter += 1
                candidate = "%s-%d" % (class_name, counter)
            self.button_look_names[look] = candidate
            self.button_look_rules.append((candidate, look))
        return self.button_look_names[look]

    @staticmethod
    def look_rules(selector, look):
        """(selector, declarations) of a button look: plain, hover, pressed (and selected), disabled."""
        default_picture, over_picture, down_picture, disabled_picture, is_selectable = look
        rules = []
        if default_picture:
            rules.append((selector, {"image": picture_value(default_picture)}))
        if over_picture and over_picture != default_picture:
            rules.append((selector + ":hover", {"image": picture_value(over_picture)}))
        if down_picture and (down_picture != default_picture or (over_picture and over_picture != default_picture)):
            pressed_selector = "%s:pressed, %s:selected" % (selector, selector) if is_selectable else selector + ":pressed"
            rules.append((pressed_selector, {"image": picture_value(down_picture)}))
        if disabled_picture:
            rules.append((selector + ":disabled", {"image": picture_value(disabled_picture)}))
        return rules

    def translate_button(self, node, source_type, parent_size, parent_drags, parent_identifier):
        where = str(node.get("name"))
        part = self.new_part(node, "button", parent_identifier)
        look = self.button_look(node, source_type)
        size, drawn_size = [None, None], [None, None]
        for path in look[:4]:
            self.picture_size(path)
        if look[0]:
            picture = self.picture_size(look[0])
            if picture:
                size = [ScreenLength(picture[0]), ScreenLength(picture[1])]
            if self.button_look_counts[look] >= 2:
                part.classes.append(self.button_look_class(look))
            else:
                for selector, declarations in self.look_rules("", look):
                    if selector == "":
                        part.declarations.update(declarations)
                    else:
                        states = ", ".join(piece.strip().lstrip(":") for piece in selector.split(","))
                        part.state_declarations[states] = declarations
        else:
            if any(look[1:4]):
                self.report.notes.add("`default_image` olmayan düğmenin öbür resimleri yazılmadı", self.screen_name, where)
            if "width" in node and "height" in node:
                size = drawn_size = self.keyed_size(node)
        self.place(part, node, size, parent_size, drawn_size=drawn_size)
        self.apply_flags(part, node, False, parent_drags)
        if "text" in node:
            label = Part("text", text=self.text_value(node["text"], where))
            if "text_x" in node:
                label.classes.append("button-label-left")
                self.use_shared_rule("button-label-left")
                label.identifier = self.identifiers.unique(part.identifier + "-label")
                label.set("left", tidy_number(self.number(node, "text_x")))
            else:
                label.classes.append("button-label")
                self.use_shared_rule("button-label")
            if "text_color" in node and color_of(node["text_color"]):
                label.identifier = label.identifier or self.identifiers.unique(part.identifier + "-label")
                label.set("text-color", color_of(node["text_color"]))
            if label.text == "" and label.identifier is None:
                # A placeholder the screen's logic writes over while the game runs: it needs a name.
                label.identifier = self.identifiers.unique(part.identifier + "-label")
            self.use_shared_rule("text")
            part.children.append(label)
        self.add_children(part, node, size, False)
        if "tooltip_text" in node:
            part.children.append(Part("tooltip", text=self.text_value(node["tooltip_text"], where)))
            self.use_shared_rule("tooltip")
            if "tooltip_x" in node or "tooltip_y" in node:
                self.note_unsupported("düğme ipucunun düğmeye göre yeri (`tooltip_x` / `tooltip_y`); ipucu imleçte çizilir", where)
        return part

    # -- slots ---------------------------------------------------------------------------------------------------

    def most_common_slot_size(self, window):
        sizes = collections.Counter()

        def visit(node):
            if node.get("type") == "slot":
                for entry in node.get("slot", []) or []:
                    if isinstance(entry, dict) and is_number(entry.get("width")) and is_number(entry.get("height")):
                        sizes[(entry["width"], entry["height"])] += 1
            for child in node.get("children", []) or []:
                if isinstance(child, dict):
                    visit(child)

        visit(window)
        self.slot_size_counts = sizes
        return sizes.most_common(1)[0][0] if sizes else None

    @staticmethod
    def slot_identifier_base(index, window_identifier):
        """`item.EQUIPMENT_BODY` -> `equipment-body`; `item.X + 1` -> `x-plus-1`; 3 -> `<window>-slot-3`."""
        prefix = window_identifier if window_identifier.endswith("slot") else window_identifier + "-slot"
        if is_number(index):
            return "%s-%d" % (prefix, int(index))
        if isinstance(index, dict):
            if "symbol" in index:
                return dashed_name(str(index["symbol"]).split(".")[-1])
            terms = index.get("linear", {}).get("terms", {})
            constant = index.get("linear", {}).get("constant", 0)
            if len(terms) == 1 and list(terms.values())[0] == 1 and float(constant) == int(constant):
                symbol_name = dashed_name(list(terms)[0].split(".")[-1])
                constant = int(constant)
                if constant == 0:
                    return symbol_name
                return "%s-%s-%d" % (symbol_name, "plus" if constant > 0 else "minus", abs(constant))
        return prefix + "-expression"

    def base_picture_color(self, node):
        keys = ("image_r", "image_g", "image_b", "image_a")
        if all(key in node and is_number(node[key]) for key in keys):
            color = format_channel_color(*[node[key] for key in keys])
            return None if color == "#ffffff" else color
        return None

    def translate_slot_window(self, node, parent_identifier):
        """A `slot` window: one `slot` part per entry, placed in the window's parent (the window itself is not written)."""
        where = str(node.get("name"))
        window_identifier = dashed_name(node.get("name")) if isinstance(node.get("name"), str) else ""
        if window_identifier in IdentifierRegistry.UNNAMED:
            window_identifier = (parent_identifier or "screen") + "-slot"
        origin = (self.number(node, "x"), self.number(node, "y"))
        base_picture = node.get("image") if isinstance(node.get("image"), str) and node.get("image") else None
        base_size = self.picture_size(base_picture) if base_picture else None
        color = self.base_picture_color(node)
        if node.get("children"):
            self.report.notes.add("`slot` penceresinin alt parçaları yazılmadı", self.screen_name, where)
        if "horizontal_align" in node or "vertical_align" in node:
            self.report.notes.add("`slot` / `grid_table` hizalama anahtarı: orijinal yükleyici okumaz, uygulanmadı", self.screen_name, where)
        parts = []
        self.use_shared_rule("slot")
        for entry in node.get("slot", []) or []:
            if not isinstance(entry, dict):
                continue
            part = Part("slot", self.identifiers.unique(self.slot_identifier_base(entry.get("index"), window_identifier)))
            part.set("left", tidy_number(origin[0] + self.number(entry, "x")))
            part.set("top", tidy_number(origin[1] + self.number(entry, "y")))
            entry_size = (self.number(entry, "width"), self.number(entry, "height"))
            if entry_size != self.common_slot_size:
                part.set("width", tidy_number(entry_size[0]))
                part.set("height", tidy_number(entry_size[1]))
            if base_picture:
                part.set("image", picture_value(base_picture))
                if base_size and tuple(base_size) != tuple(entry_size):
                    part.set("image-fit", "tile")
                    self.report.notes.add("slot zemin resmi hücreden farklı boyda: döşenerek yazıldı (orijinal bir kez, kendi boyunda çizer)", self.screen_name, where)
                if color:
                    part.set("color", color)
            parts.append(part)
        return parts

    def translate_grid(self, node, parent_size, parent_drags, parent_identifier):
        """`grid_table`: a grid of equal cells (`CGridSlotWindow::ArrangeGridSlot`)."""
        where = str(node.get("name"))
        part = self.new_part(node, "slots", parent_identifier)
        self.use_shared_rule("slot")
        columns, rows = int(self.number(node, "x_count")), int(self.number(node, "y_count"))
        cell = (self.number(node, "x_step"), self.number(node, "y_step"))
        blank = (self.number(node, "x_blank"), self.number(node, "y_blank"))
        part.set("left", tidy_number(self.number(node, "x")))
        part.set("top", tidy_number(self.number(node, "y")))
        part.set("columns", columns)
        part.set("rows", rows)
        part.set("cell-size", format_number(tidy_number(cell[0])) if cell[0] == cell[1] else "%s %s" % (format_number(tidy_number(cell[0])), format_number(tidy_number(cell[1]))))
        if blank != (0, 0):
            # `gap` is row gap, then column gap.
            part.set("gap", "%s %s" % (format_number(tidy_number(blank[1])), format_number(tidy_number(blank[0]))))
        if "horizontal_align" in node or "vertical_align" in node:
            self.report.notes.add("`slot` / `grid_table` hizalama anahtarı: orijinal yükleyici okumaz, uygulanmadı", self.screen_name, where)
        if isinstance(node.get("style"), str):
            self.report.notes.add("`grid_table` `style: %s` (seçim görünümü) karşılıksız" % node["style"], self.screen_name, where)
        base_picture = node.get("image") if isinstance(node.get("image"), str) and node.get("image") else None
        if base_picture:
            part.set("image", picture_value(base_picture))
            part.set("image-fit", "tile")
            base_size = self.picture_size(base_picture)
            if blank != (0, 0) or (base_size and tuple(base_size) != tuple(cell)):
                self.note_unsupported("slot ızgarasında hücre başına zemin resmi (aralıklı ızgara ya da hücreden farklı boyda resim); döşeme tam oturmaz", where)
            color = self.base_picture_color(node)
            if color:
                part.set("color", color)
        size = [ScreenLength(columns * (cell[0] + blank[0])), ScreenLength(rows * (cell[1] + blank[1]))]
        self.add_children(part, node, size, False)
        return part


# ----------------------------------------------------------------------------------------------------------------
# Writing the theme files
# ----------------------------------------------------------------------------------------------------------------

def part_heading(part):
    heading = part.kind
    if part.identifier:
        heading += "#" + part.identifier
    heading += "".join("." + class_name for class_name in part.classes)
    if part.text is not None:
        heading += " " + quoted(part.text)
    return heading


def is_compact(part):
    """Parts written on their parent's line: helper children without id and without children of their own."""
    return part.identifier is None and not part.children and part.comment is None


def structure_lines(part, depth=0):
    indent = "    " * depth
    heading = part_heading(part)
    comment = "  // " + part.comment if part.comment else ""
    if not part.children:
        return [indent + heading + comment]
    if all(is_compact(child) for child in part.children):
        return ["%s%s { %s }%s" % (indent, heading, "  ".join(part_heading(child) for child in part.children), comment)]
    lines = [indent + heading + " {" + comment]
    compact_run = []
    for child in part.children:
        if is_compact(child):
            compact_run.append(part_heading(child))
            continue
        if compact_run:
            lines.append(indent + "    " + "  ".join(compact_run))
            compact_run = []
        lines.extend(structure_lines(child, depth + 1))
    if compact_run:
        lines.append(indent + "    " + "  ".join(compact_run))
    lines.append(indent + "}")
    return lines


# Place and size come first in a rule, in this order; the other properties follow as they were set.
LEADING_PROPERTIES = ("left", "top", "right", "bottom", "margin", "width", "height")


def declarations_text(declarations):
    ordered = [name for name in LEADING_PROPERTIES if name in declarations] + [name for name in declarations if name not in LEADING_PROPERTIES]
    return " ".join("%s: %s;" % (property_name, declarations[property_name]) for property_name in ordered)


def rule_line(selector, declarations):
    return "%s { %s }" % (selector, declarations_text(declarations))


def part_rule_lines(part):
    lines = []
    if part.identifier:
        selector = "#" + part.identifier
        if part.declarations:
            lines.append(rule_line(selector, part.declarations))
        for states, declarations in part.state_declarations.items():
            lines.append(rule_line(", ".join("%s:%s" % (selector, state.strip()) for state in states.split(",")), declarations))
        for suffix, declarations in part.descendant_rules:
            lines.append(rule_line(selector + suffix, declarations))
    for child in part.children:
        lines.extend(part_rule_lines(child))
    return lines


GENERATED_FILE_MARK = "ÜRETİLMİŞ DOSYA"
COMMON_STYLESHEET_NAME = "common"
COMMON_STYLESHEET_FILE_NAME = COMMON_STYLESHEET_NAME + ".css"


def render_structure(root, screen_name, source_path):
    header = ["// %s, klasik tema. %s: elle düzenlemeyin." % (screen_name, GENERATED_FILE_MARK),
              "// Kaynak: %s (tools/client-ui/generate-classic-theme.py)." % source_path]
    return "\n".join(header + structure_lines(root)) + "\n"


def normalized_look(look):
    """A button look with its picture paths spelled one way, to compare the looks of different screens."""
    return tuple(PictureCatalogue.key(value) if isinstance(value, str) else value for value in look)


def look_rule_lines(class_name, look):
    return [rule_line(", ".join("." + class_name + piece.strip() for piece in selector.split(",")) if selector else "." + class_name, declarations)
            for selector, declarations in ScreenTranslator.look_rules("", look)]


def slot_size_rule(slot_size):
    return "slot { width: %s; height: %s; }" % tuple(format_number(tidy_number(side)) for side in slot_size)


class CommonStylesheet:
    """What `common.css` holds: the rules every screen of the theme gets before its own file.

    * `shared_rule_keys`: the `SHARED_RULES` at least one screen uses.
    * `slot_size`: the slot size most slots of the theme have; a screen with another usual size overrides it.
    * `shared_looks`: class name -> button look, for the looks several screens share under the same class name.
    * `conflicting_looks`: class name -> screens, where the same class name means different looks; those stay
      in the files of their screens.
    """

    def __init__(self):
        self.shared_rule_keys = []
        self.slot_size = None
        self.shared_looks = collections.OrderedDict()
        self.conflicting_looks = collections.OrderedDict()

    @classmethod
    def from_screens(cls, translators):
        """`translators`: screen name -> `ScreenTranslator`, of every screen of the theme."""
        common = cls()
        used_keys = {key for translator in translators.values() for key in translator.used_shared_rules}
        common.shared_rule_keys = [key for key in SHARED_RULES if key in used_keys]
        slot_sizes = collections.Counter()
        for translator in translators.values():
            slot_sizes.update(translator.slot_size_counts)
        if slot_sizes:
            common.slot_size = sorted(slot_sizes.items(), key=lambda item: (-item[1], item[0]))[0][0]
        # class name -> [(screen name, look)] in screen order
        uses = collections.OrderedDict()
        for screen_name, translator in translators.items():
            for class_name, look in translator.button_look_rules:
                uses.setdefault(class_name, []).append((screen_name, look))
        for class_name, screen_looks in sorted(uses.items()):
            if len(screen_looks) < 2:
                continue
            if len({normalized_look(look) for _screen_name, look in screen_looks}) == 1:
                common.shared_looks[class_name] = screen_looks[0][1]
            else:
                common.conflicting_looks[class_name] = [screen_name for screen_name, _look in screen_looks]
        return common

    def holds_look(self, class_name, look):
        return class_name in self.shared_looks and normalized_look(self.shared_looks[class_name]) == normalized_look(look)

    def render(self):
        lines = ["/* Klasik temanın her ekranında geçerli kurallar. %s: elle düzenlemeyin." % GENERATED_FILE_MARK,
                 "   Her ekranın stil dosyasından önce yüklenir; ekranın kendi kuralları eşit özgüllükte bunları ezer.",
                 "   Üreten: tools/client-ui/generate-classic-theme.py. */", "",
                 "* { position: absolute; }"]
        for key in self.shared_rule_keys:
            comment, rules = SHARED_RULES[key]
            lines += ["", "/* %s */" % comment] + rules
        if self.slot_size:
            lines += ["", "/* Temadaki slotların çoğunun boyu; başka boyda slotları olan ekran kendi dosyasında ezer. */",
                      slot_size_rule(self.slot_size)]
        if self.shared_looks:
            lines += ["", "/* --- Birden çok ekranda aynı sınıf adı ve aynı resimlerle geçen düğme görünümleri --- */"]
            for class_name, look in self.shared_looks.items():
                lines += look_rule_lines(class_name, look)
        return "\n".join(lines) + "\n"


def render_stylesheet(root, translator, screen_name, source_path, common=None):
    """The style file of one screen: what `common.css` (`common`) does not already say."""
    common = common or CommonStylesheet()
    lines = ["/* %s, klasik tema. %s: elle düzenlemeyin." % (screen_name, GENERATED_FILE_MARK),
             "   Kaynak: %s (tools/client-ui/generate-classic-theme.py).",
             "   Ortak kurallar (tahta, başlık çubuğu, slot, ipucu, paylaşılan düğme görünümleri): %s */" % COMMON_STYLESHEET_FILE_NAME]
    lines[1] = lines[1] % source_path
    if translator.common_slot_size and tuple(translator.common_slot_size) != tuple(common.slot_size or ()):
        lines += ["", "/* Bu ekrandaki slotların olağan boyu. */", slot_size_rule(translator.common_slot_size)]
    own_looks = [(class_name, look) for class_name, look in translator.button_look_rules if not common.holds_look(class_name, look)]
    if own_looks:
        lines += ["", "/* --- Bu ekranda birden çok düğmenin paylaştığı görünümler --- */"]
        for class_name, look in own_looks:
            lines += look_rule_lines(class_name, look)
    if translator.draggable_identifiers:
        lines += ["", "/* Basılıp sürüklenince pencereyi taşıyan parçalar (orijinalde `movable` + `attach`). */",
                  rule_line(", ".join("#" + identifier for identifier in translator.draggable_identifiers), {"drag": "window"})]
    lines += ["", "/* --- %s --- */" % screen_name, ""] + part_rule_lines(root)
    state_rules = translator.state_rules
    if state_rules:
        lines += ["", "/* Ekran mantığının parçalara verdiği sınıflar (orijinalde Python başka resim yükler ya da parçayı taşır). */"]
        lines += [rule_line(selector, declarations) for selector, declarations in state_rules]
    return "\n".join(lines) + "\n"


# ----------------------------------------------------------------------------------------------------------------
# Names table (screen file names and part ids the screen logic relies on)
# ----------------------------------------------------------------------------------------------------------------

class NameTableError(Exception):
    """The names table does not fit the screens (unknown id, clashing new name ...)."""


IDENTIFIER_PATTERN = re.compile(r"^[a-z][a-z0-9]*(-[a-z0-9]+)*$")


class AdditionalPart:
    """A part the original script does not have and the screen logic needs (an item tooltip, for instance).

    It becomes the last part of its parent (drawn over the others) unless `under_siblings` is set: then it is the
    first one, drawn under everything else of the parent (what the original draws in the window's own `OnRender`,
    before its children: the map of the mini map).
    """

    KNOWN_KEYS = {"parent", "kind", "identifier", "classes", "text", "under_siblings"}

    def __init__(self, parent, kind, identifier=None, classes=(), text=None, under_siblings=False):
        self.parent = parent
        self.kind = kind
        self.identifier = identifier
        self.classes = list(classes)
        self.text = text
        self.under_siblings = under_siblings


class ScreenNames:
    """The names of one screen: its file name, the ids to rename (generated -> new) and the parts to add.

    `centered`: the old client opens the window in the middle of the screen whatever its script says
    (`SetCenterPosition` in the window's Python class, which the dump does not see): dialogs, mostly.

    `state_rules`: [(selector, declarations)] the screen's style file gets after its parts' rules. They say what
    a class the screen's logic gives a part looks like (`#face.sura-male`: the old client's Python loads another
    picture or moves the part, which the dump does not see). The selectors use the new ids.
    """

    KNOWN_KEYS = {"screen", "identifiers", "additional_parts", "centered", "state_rules"}

    def __init__(self, screen_name=None, identifiers=None, additional_parts=(), centered=False, state_rules=()):
        self.screen_name = screen_name
        self.identifiers = collections.OrderedDict(identifiers or {})
        self.additional_parts = list(additional_parts)
        self.centered = centered
        self.state_rules = list(state_rules)


class NameTable:
    """`classic-theme-names.json`: dump screen name -> `ScreenNames`. Whatever it does not name keeps its generated name."""

    def __init__(self, screens=None):
        self.screens = collections.OrderedDict(screens or {})

    @classmethod
    def from_data(cls, data):
        if not isinstance(data, dict) or not isinstance(data.get("screens", {}), dict):
            raise NameTableError("ad tablosu `{\"screens\": {<ekran>: {...}}}` biçiminde olmalı")
        unknown = set(data) - {"description", "screens"}
        if unknown:
            raise NameTableError("ad tablosunda bilinmeyen anahtar: %s" % ", ".join(sorted(unknown)))
        table = cls()
        for dump_name, entry in data.get("screens", {}).items():
            if not isinstance(entry, dict):
                raise NameTableError("%s: girdi bir sözlük olmalı" % dump_name)
            unknown = set(entry) - ScreenNames.KNOWN_KEYS
            if unknown:
                raise NameTableError("%s: bilinmeyen anahtar: %s" % (dump_name, ", ".join(sorted(unknown))))
            identifiers = entry.get("identifiers", {})
            if not isinstance(identifiers, dict):
                raise NameTableError("%s: `identifiers` bir sözlük olmalı" % dump_name)
            for new_identifier in list(identifiers.values()) + ([entry["screen"]] if "screen" in entry else []):
                if not isinstance(new_identifier, str) or not IDENTIFIER_PATTERN.match(new_identifier):
                    raise NameTableError("%s: geçersiz ad %r (küçük harf, rakam ve tire; harfle başlar)" % (dump_name, new_identifier))
            additions = []
            for addition in entry.get("additional_parts", []):
                if not isinstance(addition, dict) or set(addition) - AdditionalPart.KNOWN_KEYS or not {"parent", "kind"} <= set(addition):
                    raise NameTableError("%s: ek parça `parent` ve `kind` ister; bilinen anahtarlar: %s" % (
                        dump_name, ", ".join(sorted(AdditionalPart.KNOWN_KEYS))))
                for word in [addition["kind"]] + ([addition["identifier"]] if "identifier" in addition else []) + list(addition.get("classes", [])):
                    if not isinstance(word, str) or not IDENTIFIER_PATTERN.match(word):
                        raise NameTableError("%s: ek parçada geçersiz ad %r" % (dump_name, word))
                if not isinstance(addition.get("under_siblings", False), bool):
                    raise NameTableError("%s: ek parçada `under_siblings` true ya da false olmalı" % dump_name)
                additions.append(AdditionalPart(addition["parent"], addition["kind"], addition.get("identifier"),
                                                addition.get("classes", ()), addition.get("text"), addition.get("under_siblings", False)))
            if not isinstance(entry.get("centered", False), bool):
                raise NameTableError("%s: `centered` true ya da false olmalı" % dump_name)
            state_rules = []
            for state_rule in entry.get("state_rules", []):
                is_well_formed = (isinstance(state_rule, dict) and set(state_rule) == {"selector", "declarations"} and isinstance(state_rule["selector"], str)
                                  and state_rule["selector"].strip() and isinstance(state_rule["declarations"], dict) and state_rule["declarations"]
                                  and all(isinstance(word, str) for pair in state_rule["declarations"].items() for word in pair))
                if not is_well_formed:
                    raise NameTableError("%s: durum kuralı `selector` (metin) ve `declarations` (özellik -> değer metni) ister" % dump_name)
                state_rules.append((state_rule["selector"].strip(), collections.OrderedDict(state_rule["declarations"])))
            table.screens[dump_name] = ScreenNames(entry.get("screen"), identifiers, additions, entry.get("centered", False), state_rules)
        return table

    @classmethod
    def load(cls, path):
        with open(path, "r", encoding="utf-8") as table_file:
            try:
                data = json.load(table_file, object_pairs_hook=collections.OrderedDict)
            except ValueError as error:
                raise NameTableError("%s okunamadı: %s" % (path, error))
        return cls.from_data(data)

    def for_screen(self, dump_name):
        return self.screens.get(dump_name) or ScreenNames()

    def screen_names(self, dump_names):
        """dump screen name -> the name its files get. Fails on a screen the dump lacks and on clashing names."""
        unknown = [dump_name for dump_name in self.screens if dump_name not in dump_names]
        if unknown:
            raise NameTableError("ad tablosundaki ekran dökümde yok: %s" % ", ".join(unknown))
        names, owners = collections.OrderedDict(), {}
        for dump_name in dump_names:
            name = self.for_screen(dump_name).screen_name or dump_name
            if name == COMMON_STYLESHEET_NAME:
                raise NameTableError("%s: `%s` ekran adı olamaz (ortak stil dosyasının adı)" % (dump_name, COMMON_STYLESHEET_NAME))
            if name in owners:
                raise NameTableError("ekran adı `%s` iki ekrana düşüyor: %s ve %s" % (name, owners[name], dump_name))
            owners[name] = dump_name
            names[dump_name] = name
        return names


def parts_by_identifier(root):
    found = collections.OrderedDict()

    def visit(part):
        if part.identifier:
            found[part.identifier] = part
        for child in part.children:
            visit(child)

    visit(root)
    return found


def center_on_screen(root, dump_name):
    """Places the screen's root in the middle of the screen (`CWindow::SetCenterPosition`), whatever its script says."""
    sizes = [root.declarations.get(size_name, "") for size_name in ("width", "height")]
    if not all(re.match(r"^\d+(\.\d+)?$", size) for size in sizes):
        raise NameTableError("%s: `centered` için pencerenin eni ve boyu sabit olmalı (%s x %s)" % (dump_name, sizes[0] or "?", sizes[1] or "?"))
    for edge_name in ("right", "bottom"):
        root.declarations.pop(edge_name, None)
    root.set("left", format_share(0.5))
    root.set("top", format_share(0.5))
    # `SetCenterPosition` halves with whole numbers.
    root.set("margin", "%s 0 0 %s" % (format_number(-(int(float(sizes[1])) // 2)), format_number(-(int(float(sizes[0])) // 2))))


def apply_screen_names(root, translator, names, dump_name):
    """Rename the ids of a translated screen and add its additional parts. Returns [(generated id, new id)]."""
    if names.centered:
        center_on_screen(root, dump_name)
    parts = parts_by_identifier(root)
    missing = [identifier for identifier in names.identifiers if identifier not in parts]
    if missing:
        raise NameTableError("%s: ad tablosundaki kimlik ekranda yok: %s" % (dump_name, ", ".join(missing)))
    renamed, final_owner = collections.OrderedDict(), {}
    for identifier, part in parts.items():
        new_identifier = names.identifiers.get(identifier, identifier)
        if new_identifier in final_owner:
            raise NameTableError("%s: yeni ad `%s` çakışıyor (`%s` ve `%s` aynı kimliğe düşüyor)" % (
                dump_name, new_identifier, final_owner[new_identifier], identifier))
        final_owner[new_identifier] = identifier
        renamed[new_identifier] = part
    for new_identifier, part in renamed.items():
        part.identifier = new_identifier
    translator.draggable_identifiers = [names.identifiers.get(identifier, identifier) for identifier in translator.draggable_identifiers]
    translator.state_rules = list(names.state_rules)
    for addition in names.additional_parts:
        parent = renamed.get(addition.parent)
        if parent is None:
            raise NameTableError("%s: ek parçanın üst parçası `%s` ekranda yok" % (dump_name, addition.parent))
        if addition.identifier:
            if addition.identifier in renamed:
                raise NameTableError("%s: ek parçanın kimliği `%s` ekranda zaten var" % (dump_name, addition.identifier))
        part = Part(addition.kind, addition.identifier, addition.classes, addition.text)
        if addition.under_siblings:
            parent.children.insert(0, part)
        else:
            parent.children.append(part)
        if addition.identifier:
            renamed[addition.identifier] = part
        if addition.kind in SHARED_RULE_OF_KIND:
            translator.use_shared_rule(SHARED_RULE_OF_KIND[addition.kind])
        for class_name in addition.classes:
            for shared_rule in SHARED_RULES_OF_CLASS.get(class_name, []):
                translator.use_shared_rule(shared_rule)
    return [(identifier, new_identifier) for identifier, new_identifier in names.identifiers.items() if identifier != new_identifier]


def count_helper_parts(root, counts):
    """Count the parts without an id that stand in for a missing property, by what they stand in for."""
    def visit(part):
        if part.identifier is None:
            if any(class_name in EDGE_LINE_CLASSES for class_name in part.classes):
                counts["edge-line"] += 1
            elif BOX_OUTLINE_CLASS in part.classes:
                counts["box-outline"] += 1
            elif any(class_name in FILL_PART_CLASSES for class_name in part.classes):
                counts["fill"] += 1
        for child in part.children:
            visit(child)

    visit(root)


# ----------------------------------------------------------------------------------------------------------------
# Verification through the real parser (interface_viewer)
# ----------------------------------------------------------------------------------------------------------------

WARNING_PICTURE_PATTERN = re.compile(r"([a-z]:/[^:'\"]+?\.(?:tga|sub|dds|png|jpg))", re.IGNORECASE)


class VerificationResult:
    def __init__(self):
        self.clean = []
        self.with_warnings = {}
        self.failed = {}
        self.viewer = ""
        self.surface_size = REFERENCE_SCREEN_SIZE

    def warned_pictures(self):
        """picture path (lower case) -> the first warning line that names it."""
        found = {}
        for warnings in self.with_warnings.values():
            for line in warnings:
                for path in WARNING_PICTURE_PATTERN.findall(line):
                    found.setdefault(PictureCatalogue.key(path), line.strip())
        return found


def verify_screens(screen_names, theme_folder, viewer_path, source_folder, preview_folder, surface_size, workers=4):
    """Draw every screen with `interface_viewer`; a parse error fails the run, unreadable pictures are warnings.

    The viewer loads `common.css` of the theme folder before the screen's own style file, like the game.
    """
    result = VerificationResult()
    result.viewer = viewer_path
    result.surface_size = surface_size
    os.makedirs(preview_folder, exist_ok=True)

    def run(screen_name):
        command = [os.path.abspath(viewer_path), os.path.abspath(theme_folder), screen_name,
                   os.path.join(os.path.abspath(preview_folder), screen_name + ".png"), str(surface_size[0]), str(surface_size[1])]
        try:
            completed = subprocess.run(command, cwd=source_folder, capture_output=True, text=True, check=False, timeout=120)
        except subprocess.TimeoutExpired:
            return screen_name, 1, ["zaman aşımı (120 sn)"]
        output_lines = [line for line in (completed.stdout + "\n" + completed.stderr).splitlines() if line.strip()]
        return screen_name, completed.returncode, output_lines

    with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as executor:
        for screen_name, return_code, output_lines in executor.map(run, screen_names):
            warnings = [line for line in output_lines if "uyarı:" in line]
            if return_code != 0:
                result.failed[screen_name] = output_lines[-3:] or ["çıkış kodu %d" % return_code]
            elif warnings:
                result.with_warnings[screen_name] = warnings
            else:
                result.clean.append(screen_name)
    return result


# ----------------------------------------------------------------------------------------------------------------
# Report file
# ----------------------------------------------------------------------------------------------------------------

def table(headers, rows):
    lines = ["| " + " | ".join(headers) + " |", "|" + "---|" * len(headers)]
    lines += ["| " + " | ".join(str(cell).replace("|", "\\|") for cell in row) + " |" for row in rows]
    return lines


def render_report(report, arguments_summary):
    lines = ["# Klasik tema üretimi raporu", "",
             "Üreten: `tools/client-ui/generate-classic-theme.py`. Girdi: `%s`." % arguments_summary, "",
             "## Sayılar", ""]
    part_total = sum(report.source_types.counts.values())
    lines += table(["", ""], [
        ("Yazılan ekran", len(report.screens)),
        ("Yazılamayan ekran", len(report.failed_screens)),
        ("Çevrilen parça (kaynak dökümde)", part_total),
        ("Karşılığı olmayan türde parça", sum(report.unsupported_types.counts.values())),
        ("Paketlerde bulunamayan resim", len(report.missing_pictures.counts)),
        ("Yardımcı parça: kabartma çizgisi (`line.edge-*`)", report.helper_parts["edge-line"]),
        ("Yardımcı parça: kutu çerçevesi (`panel.box-outline`)", report.helper_parts["box-outline"]),
        ("Yardımcı parça: ince tahta dolgusu (`...-fill`)", report.helper_parts["fill"]),
    ])
    if report.failed_screens:
        lines += ["", "### Yazılamayan ekranlar", ""] + ["* `%s`: %s" % pair for pair in report.failed_screens]
    verification = report.verification
    lines += ["", "## Doğrulama (interface_viewer)", ""]
    if verification is None:
        lines.append("Çalıştırılmadı (`--verify` verilmedi).")
    else:
        lines += ["Görüntüleyici: `%s`, yüzey %d x %d." % ((verification.viewer,) + tuple(verification.surface_size)), ""]
        lines += table(["Sonuç", "Ekran"], [("Temiz", len(verification.clean)), ("Uyarılı (eksik resim vb.)", len(verification.with_warnings)),
                                            ("Ayrışmadı / çizilemedi", len(verification.failed))])
        if verification.failed:
            lines += ["", "### Ayrışmayan ekranlar", ""] + ["* `%s`: %s" % (name, " / ".join(output)) for name, output in sorted(verification.failed.items())]
        if verification.with_warnings:
            lines += ["", "### Uyarılı ekranlar", ""] + ["* `%s` (%d uyarı): %s" % (name, len(warnings), warnings[0].strip()) for name, warnings in sorted(verification.with_warnings.items())]
        warned = verification.warned_pictures()
        missing = set(report.missing_pictures.counts)
        missing_keys = {PictureCatalogue.key(path) for path in missing}
        lines += ["", "### Uyarılar ile paketlerde bulunamayan resimlerin karşılaştırması", "",
                  "Görüntüleyici yalnız çizdiği resmi yükler: bir düğmenin `:hover` / `:pressed` / `:disabled` resmi ekran bu "
                  "durumda çizilmedikçe uyarı vermez.", ""]
        lines += table(["", "Resim"], [
            ("Üreticinin bulamadığı", len(missing_keys)),
            ("Görüntüleyicinin uyardığı", len(warned)),
            ("İkisinde de", len(missing_keys & set(warned))),
            ("Yalnız üreticide (çizilmeyen durum resmi vb.)", len(missing_keys - set(warned))),
            ("Yalnız görüntüleyicide (pakette var, okunamadı)", len(set(warned) - missing_keys)),
        ])
        if missing_keys - set(warned):
            lines += ["", "Yalnız üreticide:", ""] + ["* `%s`" % path for path in sorted(missing_keys - set(warned))]
        if set(warned) - missing_keys:
            lines += ["", "Yalnız görüntüleyicide:", ""] + ["* `%s`: %s" % (path, warned[path]) for path in sorted(set(warned) - missing_keys)]

    def tally_section(title, introduction, tally, headers, key_format="%s"):
        section = ["", "## " + title, ""]
        if introduction:
            section += [introduction, ""]
        if not tally.counts:
            return section + ["Yok."]
        return section + table(headers, [(key_format % key, screens, count, example) for key, screens, count, example in tally.rows()])

    needs = collections.OrderedDict()
    for source_type, screens, count, _example in report.unsupported_types.rows():
        needs[source_type] = (screens, count)
    lines += ["", "## Biçimin karşılayamadığı türler", "",
              "Bu parçalar yeriyle (ve varsa resmiyle) düz kutu olarak yazıldı; davranışları yok.", ""]
    lines += table(["Tür", "Ekran", "Kez", "Gereken"], [("`%s`" % source_type, screens, count, UNSUPPORTED_TYPE_NEEDS[source_type]) for source_type, (screens, count) in needs.items()]) if needs else ["Yok."]
    lines += tally_section("Biçimin karşılayamadığı özellikler", "", report.unsupported_features, ["Özellik", "Ekran", "Kez", "Örnek"])
    lines += tally_section("Yok sayılan anahtarlar", "Orijinal yükleyicinin de okumadığı ya da temada karşılığı olmayan anahtarlar (`tür / anahtar`).", report.ignored_keys, ["Anahtar", "Ekran", "Kez", "Örnek"], "`%s`")
    lines += tally_section("Orijinalin de kurmadığı türler", "`PythonScriptLoader.LoadChildren` bu türler için dal içermez; parça (ve alt parçaları) yazılmadı.", report.skipped_types, ["Tür", "Ekran", "Kez", "Örnek"], "`%s`")
    lines += tally_section("Yaklaşık yazılan konumlar", "", report.inexact_positions, ["Durum", "Ekran", "Kez", "Örnek"])
    lines += tally_section("Pay olarak yazılamayan ifadeler", "Değer %d x %d ekrana göre sabit sayı olarak yazıldı." % REFERENCE_SCREEN_SIZE, report.reference_fallbacks, ["İfade / durum", "Ekran", "Kez", "Örnek"], "`%s`")
    lines += tally_section("Notlar ve varsayımlar", "", report.notes, ["Not", "Ekran", "Kez", "Örnek"])
    lines += tally_section("Boş bırakılan metinler", "", report.blanked_texts, ["Durum", "Ekran", "Kez", "Örnek"])
    lines += tally_section("Paketlerde bulunamayan resimler", "", report.missing_pictures, ["Resim", "Ekran", "Kez", ""], "`%s`")
    lines += tally_section("Kaynak türleri", "", report.source_types, ["Tür", "Ekran", "Kez", ""], "`%s`")
    common = report.common
    lines += ["", "## Ortak stil dosyası (`%s`)" % COMMON_STYLESHEET_FILE_NAME, ""]
    if common is None:
        lines.append("Yazılmadı.")
    else:
        lines += ["Ortak kurallar: %s." % ", ".join("`%s`" % key for key in common.shared_rule_keys), "",
                  "Slotların olağan boyu: %s." % ("%s x %s" % tuple(format_number(tidy_number(side)) for side in common.slot_size) if common.slot_size else "yok"), "",
                  "### Ortak dosyaya taşınan düğme görünümleri", "",
                  "Aynı sınıf adı ve aynı resimlerle birden çok ekranda geçenler.", ""]
        lines += table(["Sınıf", "İlk resim"], [("`.%s`" % class_name, "`%s`" % look[0]) for class_name, look in common.shared_looks.items()]) if common.shared_looks else ["Yok."]
        lines += ["", "### Sınıf adı çakışmaları", "",
                  "Aynı sınıf adı farklı resimlerle birden çok ekranda geçiyor; kurallar ekranların kendi dosyasında kaldı.", ""]
        lines += table(["Sınıf", "Ekranlar"], [("`.%s`" % class_name, ", ".join(screens)) for class_name, screens in common.conflicting_looks.items()]) if common.conflicting_looks else ["Yok."]
    lines += ["", "## Ad tablosu", "", "### Dosya adı değişen ekranlar", ""]
    lines += table(["Döküm", "Dosya adı"], report.renamed_screens) if report.renamed_screens else ["Yok."]
    lines += ["", "### Yeniden adlandırılan kimlikler", ""]
    lines += table(["Ekran", "Üretilen", "Yeni"], report.table_identifiers) if report.table_identifiers else ["Yok."]
    lines += ["", "### Ek parçalar", ""]
    lines += table(["Ekran", "Üst parça", "Parça"], report.additional_parts) if report.additional_parts else ["Yok."]
    lines += ["", "## Kimlik çakışmaları", "", "Aynı dosyada ikinci kez geçen ad sıradaki sayıyı alır (`-2`, `-3` ...), belge sırasıyla (ad tablosundan önceki kimlikler).", ""]
    lines += table(["Ekran", "Orijinal ad", "Verilen kimlik"], report.renamed_identifiers) if report.renamed_identifiers else ["Yok."]
    lines += ["", "## Adsız parçalar", "", "Adı olmayan (`NONAME` / boş) parça `<üst parçanın kimliği>-<tür>` adını alır.", ""]
    lines += table(["Ekran", "Verilen kimlik"], report.unnamed_identifiers) if report.unnamed_identifiers else ["Yok."]
    return "\n".join(lines) + "\n"


# ----------------------------------------------------------------------------------------------------------------
# Command line
# ----------------------------------------------------------------------------------------------------------------

def find_repository_root():
    return os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


def collect_dump_files(dump_folder, include_patterns=None):
    """screen name -> dump file; `locale/common/ui/` wins over `uiscript/`."""
    screens = collections.OrderedDict()
    for relative_folder in DUMP_SOURCE_FOLDERS:
        folder = os.path.join(dump_folder, relative_folder)
        if not os.path.isdir(folder):
            continue
        for file_name in sorted(os.listdir(folder)):
            if not file_name.endswith(".json") or file_name.startswith("_"):
                continue
            screen_name = file_name[:-len(".json")]
            if include_patterns and not any(fnmatch.fnmatch(screen_name, pattern) for pattern in include_patterns):
                continue
            screens[screen_name] = os.path.join(folder, file_name)
    return collections.OrderedDict(sorted(screens.items()))


def is_included(dump_name, screen_name, include_patterns):
    """Whether `--include` selects a screen, by its dump name or by the name its files get."""
    return not include_patterns or any(fnmatch.fnmatch(name, pattern) for pattern in include_patterns for name in (dump_name, screen_name))


def remove_stale_files(output_folder, written_file_names):
    """Remove generated theme files of an earlier run that this (full) run did not write. Returns their names."""
    removed = []
    for file_name in sorted(os.listdir(output_folder)):
        if file_name in written_file_names or not file_name.endswith((".ui", ".css")):
            continue
        file_path = os.path.join(output_folder, file_name)
        with open(file_path, "r", encoding="utf-8", errors="replace") as theme_file:
            first_line = theme_file.readline()
        if GENERATED_FILE_MARK in first_line:
            os.remove(file_path)
            removed.append(file_name)
    return removed


def generate(dump_files, pictures, output_folder, report, name_table=None, include_patterns=None):
    """Translate the dumped screens and write the theme. Returns the names of the screens written.

    Every screen of `dump_files` is translated, because `common.css` depends on all of them; `include_patterns`
    only limits which screens are written and reported.
    """
    name_table = name_table or NameTable()
    windows = collections.OrderedDict()
    unreadable = []
    for dump_name, dump_path in dump_files.items():
        with open(dump_path, "r", encoding="utf-8") as dump_file:
            dump = json.load(dump_file)
        window = dump.get("window")
        if not isinstance(window, dict):
            unreadable.append(dump_name)
            continue
        windows[dump_name] = (window, dump.get("source", {}).get("path", os.path.basename(dump_path)))
    screen_names = name_table.screen_names(list(dump_files))
    for dump_name in unreadable:
        if is_included(dump_name, screen_names[dump_name], include_patterns):
            report.failed_screens.append((dump_name, "dökümde `window` sözlüğü yok"))
    named_pictures = shared_rule_pictures()
    for window, _source_path in windows.values():
        pictures_named_in(window, named_pictures)
    pictures.load(named_pictures)

    translated = collections.OrderedDict()
    for dump_name, (window, source_path) in windows.items():
        screen_name = screen_names[dump_name]
        included = is_included(dump_name, screen_name, include_patterns)
        # A screen that is not written still decides what is common; what it reports is dropped.
        translator = ScreenTranslator(dump_name, pictures, report if included else GenerationReport())
        root = translator.translate(window)
        table_identifiers = apply_screen_names(root, translator, name_table.for_screen(dump_name), dump_name)
        for key in translator.used_shared_rules:
            for line in SHARED_RULES[key][1]:
                for path in SHARED_RULE_PICTURE_PATTERN.findall(line):
                    translator.picture_size(path)
        translated[screen_name] = (dump_name, root, translator, source_path, included)
        if included:
            if screen_name != dump_name:
                report.renamed_screens.append((dump_name, screen_name))
            report.table_identifiers += [(screen_name,) + pair for pair in table_identifiers]
            report.additional_parts += [(screen_name, addition.parent, part_heading(Part(addition.kind, addition.identifier, addition.classes, addition.text)))
                                        for addition in name_table.for_screen(dump_name).additional_parts]

    common = CommonStylesheet.from_screens(collections.OrderedDict((screen_name, entry[2]) for screen_name, entry in translated.items()))
    report.common = common
    os.makedirs(output_folder, exist_ok=True)
    written_file_names = {COMMON_STYLESHEET_FILE_NAME, REPORT_FILE_NAME}
    with open(os.path.join(output_folder, COMMON_STYLESHEET_FILE_NAME), "w", encoding="utf-8") as common_file:
        common_file.write(common.render())
    for screen_name, (dump_name, root, translator, source_path, included) in translated.items():
        if not included:
            continue
        with open(os.path.join(output_folder, screen_name + ".ui"), "w", encoding="utf-8") as structure_file:
            structure_file.write(render_structure(root, screen_name, source_path))
        with open(os.path.join(output_folder, screen_name + ".css"), "w", encoding="utf-8") as style_file:
            style_file.write(render_stylesheet(root, translator, screen_name, source_path, common))
        written_file_names.update((screen_name + ".ui", screen_name + ".css"))
        count_helper_parts(root, report.helper_parts)
        report.screens.append(screen_name)
    if not include_patterns:
        remove_stale_files(output_folder, written_file_names)
    return report.screens


def build_argument_parser(repository_root):
    parser = argparse.ArgumentParser(
        description="uiscript dökümünden klasik tema dosyalarını (.ui + .css) üretir.",
        epilog="Örnek: tools/client-ui/generate-classic-theme.py --include \"inventory*\" --verify")
    parser.add_argument("--dump", metavar="KLASÖR", default=os.path.join(repository_root, "build", "uiscript-dump"),
                        help="dump-uiscript.py çıktısı (varsayılan: build/uiscript-dump)")
    parser.add_argument("--output", metavar="KLASÖR", default=os.path.join(repository_root, "build", "classic-theme"),
                        help="Tema dosyalarının yazılacağı klasör (varsayılan: build/classic-theme)")
    parser.add_argument("--include", metavar="KALIP", action="append",
                        help="Yalnız adı (döküm adı ya da ad tablosundaki dosya adı) bu kalıba uyan ekranları yaz "
                             "(ör. \"inventory*\"); birden çok kez verilebilir. common.css her zaman bütün ekranlardan üretilir")
    parser.add_argument("--names", metavar="DOSYA", default=os.path.join(repository_root, "tools", "client-ui", "classic-theme-names.json"),
                        help="Ad tablosu: ekran dosya adları, yeniden adlandırılan kimlikler, ek parçalar "
                             "(varsayılan: tools/client-ui/classic-theme-names.json)")
    parser.add_argument("--tools-binary", metavar="DOSYA", default=os.path.join(repository_root, "build", "release", "hyunasf-tools"),
                        help="hyunasf-tools ikilisi (resim boylarını paketlerden okumak için)")
    parser.add_argument("--pack-dir", metavar="KLASÖR", help="Paket klasörü (verilmezse hyunasf-tools varsayılanı)")
    parser.add_argument("--picture-cache", metavar="DOSYA", default=os.path.join(repository_root, "build", "classic-theme-picture-sizes.json"),
                        help="Resim boylarının saklandığı dosya (varsayılan: build/classic-theme-picture-sizes.json)")
    parser.add_argument("--verify", action="store_true", help="Her ekranı interface_viewer ile çiz, sonucu rapora yaz")
    parser.add_argument("--viewer", metavar="DOSYA", default=os.path.join(repository_root, "build", "release", "interface_viewer"),
                        help="interface_viewer ikilisi (varsayılan: build/release/interface_viewer)")
    parser.add_argument("--preview", metavar="KLASÖR", default=os.path.join(repository_root, "build", "classic-theme-preview"),
                        help="--verify ile çizilen PNG'lerin klasörü (varsayılan: build/classic-theme-preview)")
    parser.add_argument("--quiet", action="store_true", help="Özet satırlarını yazma")
    return parser


def main(argument_list=None):
    repository_root = find_repository_root()
    arguments = build_argument_parser(repository_root).parse_args(argument_list)
    dump_files = collect_dump_files(arguments.dump)
    if not dump_files:
        raise SystemExit("hata: %s altında döküm yok. Önce: tools/client-ui/dump-uiscript.py" % arguments.dump)
    if not os.path.isfile(arguments.tools_binary):
        raise SystemExit("hata: %s yok. Önce derleyin: (src/ içinde) cargo build --release -p hyunasf-tools" % arguments.tools_binary)
    pictures = PictureCatalogue(arguments.tools_binary, repository_root, arguments.pack_dir, arguments.picture_cache)
    report = GenerationReport()
    try:
        name_table = NameTable.load(arguments.names) if os.path.isfile(arguments.names) else NameTable()
        screens = generate(dump_files, pictures, arguments.output, report, name_table, arguments.include)
    except NameTableError as error:
        raise SystemExit("hata: ad tablosu (%s): %s" % (os.path.relpath(arguments.names, repository_root), error))
    if not screens:
        raise SystemExit("hata: --include kalıplarına uyan ekran yok")
    if arguments.verify:
        if not os.path.isfile(arguments.viewer):
            raise SystemExit("hata: %s yok. Önce derleyin: (src/ içinde) cargo build --release -p hyunasf-app --bin interface_viewer" % arguments.viewer)
        report.verification = verify_screens(screens, arguments.output, arguments.viewer, os.path.join(repository_root, "src"),
                                             arguments.preview, REFERENCE_SCREEN_SIZE)
    with open(os.path.join(arguments.output, REPORT_FILE_NAME), "w", encoding="utf-8") as report_file:
        report_file.write(render_report(report, os.path.relpath(arguments.dump, repository_root)))
    if not arguments.quiet:
        print("%d ekran + %s yazıldı -> %s" % (len(screens), COMMON_STYLESHEET_FILE_NAME, os.path.relpath(arguments.output, repository_root)))
        print("yardımcı parça: %d kabartma çizgisi, %d kutu çerçevesi, %d dolgu" % (
            report.helper_parts["edge-line"], report.helper_parts["box-outline"], report.helper_parts["fill"]))
        print("karşılığı olmayan türde parça: %d, bulunamayan resim: %d" % (
            sum(report.unsupported_types.counts.values()), len(report.missing_pictures.counts)))
        if report.verification is not None:
            print("doğrulama: %d temiz, %d uyarılı, %d ayrışmadı" % (
                len(report.verification.clean), len(report.verification.with_warnings), len(report.verification.failed)))
        print("rapor: %s" % os.path.relpath(os.path.join(arguments.output, REPORT_FILE_NAME), repository_root))
    return 1 if report.failed_screens or (report.verification is not None and report.verification.failed) else 0


if __name__ == "__main__":
    sys.exit(main())
