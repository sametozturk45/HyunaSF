#!/usr/bin/env -S python3 -I
"""Tests for `generate-classic-theme.py`.

Unit tests cover the pure logic (screen lengths, ids, placement, the translation of each kind of
part, picture size reading, the written files, the common style file, the names table). The integration test runs the tool on the real
uiscript dump and passes silently when the dump or the `hyunasf-tools` binary is not there.

Run:  python3 -I tools/client-ui/test_generate_classic_theme.py
"""

import importlib.util
import os
import struct
import sys
import tempfile
import unittest

TOOL_FOLDER = os.path.dirname(os.path.abspath(__file__))
REPOSITORY_ROOT = os.path.dirname(os.path.dirname(TOOL_FOLDER))


def load_tool_module():
    """Import `generate-classic-theme.py` (its file name is not a valid module name)."""
    specification = importlib.util.spec_from_file_location(
        "generate_classic_theme", os.path.join(TOOL_FOLDER, "generate-classic-theme.py"))
    module = importlib.util.module_from_spec(specification)
    specification.loader.exec_module(module)
    return module


tool = load_tool_module()

SCREEN_WIDTH = {"symbol": "SCREEN_WIDTH"}
SCREEN_HEIGHT = {"symbol": "SCREEN_HEIGHT"}
KNOWN_PICTURE_SIZES = {
    "tab_01.sub": [30, 20], "tab_02.sub": [30, 20], "tab_03.sub": [30, 20], "base.tga": [100, 50],
    "wide.tga": [256, 37], "slot.sub": [32, 32], "icon.tga": [16, 16],
    "d:/ymir work/ui/public/scrollbar_thin_up_button_01.sub": [9, 9],
    "d:/ymir work/ui/game/windows/sliderbar.sub": [90, 9],
}


def linear(symbol, factor, constant):
    return {"expression": "test", "linear": {"terms": {symbol: factor}, "constant": constant}}


def floor_division(dividend, divisor):
    return {"expression": "test", "operator": "//", "operands": [dividend, divisor]}


def translate(window, screen_name="test", extra_picture_sizes=None):
    """Translate a dumped window; returns (root part, translator, report)."""
    report = tool.GenerationReport()
    sizes = dict(KNOWN_PICTURE_SIZES, **(extra_picture_sizes or {}))
    translator = tool.ScreenTranslator(screen_name, tool.PictureCatalogue(known_sizes=sizes), report)
    return translator.translate(window), translator, report


def thin_board_edge_sizes(source_type, thickness):
    """Picture sizes that make the edges of a thin board `thickness` thick."""
    return {tool.PictureCatalogue.key(path): [thickness, thickness] for path in tool.THIN_BOARD_LOOKS[source_type].edge_pictures}


def tab_button(name, kind="radio_button", prefix="tab"):
    return {"name": name, "type": kind, "x": 0, "y": 0, "default_image": prefix + "_01.sub", "over_image": prefix + "_02.sub",
            "down_image": prefix + "_03.sub"}


def window_with(children, **overrides):
    window = {"name": "TestWindow", "x": 0, "y": 0, "width": 200, "height": 100, "children": children}
    window.update(overrides)
    return window


def find(part, identifier):
    if part.identifier == identifier:
        return part
    for child in part.children:
        found = find(child, identifier)
        if found is not None:
            return found
    return None


class ScreenLengthTests(unittest.TestCase):
    def test_numbers_symbols_and_linear_forms(self):
        self.assertEqual(tool.screen_length(12).constant, 12)
        self.assertEqual(tool.screen_length(SCREEN_WIDTH).factors, (1, 0))
        length = tool.screen_length(linear("SCREEN_HEIGHT", 1, -602))
        self.assertEqual((length.factors, length.constant, length.is_exact), ((0, 1), -602, True))

    def test_flooring_division_becomes_an_inexact_share(self):
        length = tool.screen_length(floor_division(linear("SCREEN_WIDTH", 1, -200), 2))
        self.assertEqual((length.factors, length.constant, length.is_exact), ((0.5, 0), -100, False))
        self.assertEqual(tool.screen_length(floor_division(9, 2)).constant, 4)

    def test_division_by_the_screen_size_has_no_length_form(self):
        with self.assertRaises(tool.NotALength):
            tool.screen_length(floor_division(56000, SCREEN_HEIGHT))
        self.assertEqual(tool.evaluate_at(floor_division(56000, SCREEN_HEIGHT), (1024, 768)), 72)

    def test_other_symbols_are_not_lengths(self):
        with self.assertRaises(tool.NotALength):
            tool.screen_length({"symbol": "item.EQUIPMENT_BODY"})


class FormattingTests(unittest.TestCase):
    def test_names_become_dashed_lower_case(self):
        self.assertEqual(tool.dashed_name("Inventory_Tab_01"), "inventory-tab-01")
        self.assertEqual(tool.dashed_name("TitleBar"), "title-bar")
        self.assertEqual(tool.dashed_name("DSSButton"), "dss-button")
        self.assertEqual(tool.dashed_name("item.EQUIPMENT_BODY".split(".")[-1]), "equipment-body")

    def test_colors(self):
        self.assertEqual(tool.format_packed_color(0xFFF8BF24), "#f8bf24")
        self.assertEqual(tool.format_packed_color(0x80000000), "#00000080")
        self.assertEqual(tool.color_of({"call": "grp.GenerateColor", "arguments": [0.0, 0.0, 0.0, 0.5]}), "#00000080")
        # `(DWORD)(channel * 255.0f + 0.5f)` in single precision: halves go up, not to the even number.
        self.assertEqual(tool.format_channel_color(0.3, 0.7, 0.2), "#4db333")
        self.assertEqual(tool.format_channel_color(0.0, 0.0, 0.0, 0.51), "#00000082")
        self.assertIsNone(tool.color_of("red"))

    def test_quoting_and_shares(self):
        self.assertEqual(tool.quoted('a "b" \\'), '"a \\"b\\" \\\\"')
        self.assertEqual(tool.format_share(0.5), "50%")
        self.assertEqual(tool.format_share(0.26), "26%")


class IdentifierTests(unittest.TestCase):
    def test_duplicates_and_unnamed_parts(self):
        registry = tool.IdentifierRegistry()
        self.assertEqual(registry.for_part("Board", None, "panel"), "board")
        self.assertEqual(registry.for_part("board", "board", "panel"), "board-2")
        self.assertEqual(registry.for_part("NONAME", "board", "image"), "board-image")
        self.assertEqual(registry.for_part(None, "board", "image"), "board-image-2")
        self.assertEqual(registry.for_part("01_Tab", "board", "button"), "part-01-tab")
        self.assertEqual(registry.renamed, [("board", "board-2")])
        self.assertEqual(registry.unnamed, ["board-image", "board-image-2"])


class PlacementTests(unittest.TestCase):
    def test_root_at_the_far_edges_of_the_screen(self):
        root, _, _ = translate(window_with([], x=linear("SCREEN_WIDTH", 1, -176), y=linear("SCREEN_HEIGHT", 1, -602), width=176, height=565))
        self.assertEqual(dict(root.declarations), {"right": "0", "width": "176", "bottom": "37", "height": "565"})

    def test_centered_root_uses_a_share_and_a_margin(self):
        root, _, report = translate(window_with([], x=floor_division(linear("SCREEN_WIDTH", 1, -200), 2), y=10))
        self.assertEqual(root.declarations["left"], "50%")
        self.assertEqual(root.declarations["margin"], "0 0 0 -100")
        self.assertEqual(root.declarations["top"], "10")
        self.assertEqual(sum(report.inexact_positions.counts.values()), 1)

    def test_full_screen_root(self):
        root, _, _ = translate(window_with([], width=SCREEN_WIDTH, height=SCREEN_HEIGHT))
        self.assertEqual((root.declarations["width"], root.declarations["height"]), ("100%", "100%"))

    def test_alignment_in_a_parent_of_known_size(self):
        children = [
            {"name": "Right", "type": "window", "x": 30, "y": 5, "width": 20, "height": 10, "horizontal_align": "right"},
            {"name": "Bottom", "type": "window", "x": 4, "y": 25, "width": 20, "height": 10, "vertical_align": "bottom"},
            {"name": "Center", "type": "window", "x": 3, "y": 2, "width": 21, "height": 11, "horizontal_align": "center", "vertical_align": "center"},
        ]
        root, _, _ = translate(window_with(children, width=201, height=100))
        self.assertEqual(find(root, "right").declarations["left"], "171")
        self.assertEqual(find(root, "bottom").declarations["top"], "75")
        # Across: parent / 2 - own / 2 + x, each division rounding down; down: (parent - own) / 2 + y.
        self.assertEqual(find(root, "center").declarations["left"], "93")
        self.assertEqual(find(root, "center").declarations["top"], "46")

    def test_alignment_in_a_parent_as_wide_as_the_screen(self):
        children = [{"name": "Right", "type": "window", "x": 30, "y": 0, "width": 20, "height": 10, "horizontal_align": "right"},
                    {"name": "Center", "type": "image", "x": 0, "y": 0, "image": "base.tga", "horizontal_align": "center"}]
        root, _, _ = translate(window_with(children, width=SCREEN_WIDTH))
        self.assertEqual(find(root, "right").declarations["right"], "10")
        center = find(root, "center")
        self.assertEqual((center.declarations["left"], center.declarations["margin"]), ("50%", "0 0 0 -50"))

    def test_position_that_depends_on_the_screen_inside_a_fixed_parent_falls_back(self):
        children = [{"name": "Odd", "type": "window", "x": linear("SCREEN_WIDTH", 0.5, 0), "y": 0, "width": 1, "height": 1}]
        root, _, report = translate(window_with(children))
        self.assertEqual(find(root, "odd").declarations["left"], "512")
        self.assertEqual(sum(report.reference_fallbacks.counts.values()), 1)


class PartTranslationTests(unittest.TestCase):
    def test_board_title_bar_and_dragging(self):
        board = {"name": "board", "type": "board", "style": ["attach"], "x": 0, "y": 0, "width": 200, "height": 100, "children": [
            {"name": "TitleBar", "type": "titlebar", "style": ["attach"], "x": 8, "y": 7, "width": 185, "color": "gray", "children": [
                {"name": "TitleName", "type": "text", "x": 90, "y": 3, "text": {"locale": "TITLE", "module": "uiScriptLocale"}, "text_horizontal_align": "center"}]}]}
        root, translator, _ = translate(window_with([board], style=["movable", "float"]))
        self.assertEqual(find(root, "board").classes, ["board"])
        title_bar = find(root, "title-bar")
        self.assertEqual(title_bar.classes, ["title-bar"])
        self.assertNotIn("height", title_bar.declarations)
        close = find(root, "close")
        self.assertEqual((close.kind, close.classes, close.children[0].text), ("button", ["close-button"], "@UI_CLOSE"))
        title = find(root, "title-name")
        self.assertEqual(title.text, "@TITLE")
        self.assertEqual(dict(title.declarations), {"width": "0", "text-align": "center", "left": "90", "top": "3"})
        self.assertEqual(translator.draggable_identifiers, ["test-window", "board", "title-bar"])
        self.assertEqual(translator.used_shared_rules[:3], ["board", "title-bar", "close-button"])

    def test_attach_without_a_movable_root_does_not_drag(self):
        board = {"name": "board", "type": "board", "style": ["attach"], "x": 0, "y": 0, "width": 200, "height": 100}
        _, translator, _ = translate(window_with([board]))
        self.assertEqual(translator.draggable_identifiers, [])

    def test_board_with_title_bar_builds_its_own_title_bar(self):
        board = {"name": "Board", "type": "board_with_titlebar", "x": 0, "y": 0, "width": 200, "height": 100, "title": "Hello"}
        root, _, _ = translate(window_with([board]))
        title_bar = find(root, "board-title-bar")
        self.assertEqual((title_bar.declarations["left"], title_bar.declarations["top"], title_bar.declarations["width"]), ("8", "7", "185"))
        self.assertEqual(find(root, "board-title").text, "Hello")
        self.assertEqual(find(root, "board-title").declarations["left"], "92")
        self.assertIsNotNone(find(root, "close"))

    def test_second_close_button_is_named_after_its_title_bar(self):
        bars = [{"name": name, "type": "titlebar", "x": 0, "y": 0, "width": 100} for name in ("First", "Second")]
        root, _, _ = translate(window_with(bars))
        self.assertIsNotNone(find(root, "close"))
        self.assertIsNotNone(find(root, "second-close"))

    def test_buttons_share_a_class_when_their_look_repeats(self):
        def tab(name, kind):
            return {"name": name, "type": kind, "x": 0, "y": 0, "default_image": "tab_01.sub", "over_image": "tab_02.sub", "down_image": "tab_03.sub"}
        single = {"name": "Single", "type": "button", "x": 1, "y": 2, "default_image": "icon.tga", "over_image": "icon.tga", "down_image": "tab_03.sub",
                  "text": "OK", "tooltip_text": {"locale": "HINT", "module": "uiScriptLocale"}}
        root, translator, _ = translate(window_with([tab("Tab_01", "radio_button"), tab("Tab_02", "radio_button"), single]))
        # A radio button's look also has `:selected`, and its class name says so.
        self.assertEqual(find(root, "tab-01").classes, ["tab-selectable"])
        self.assertEqual(translator.button_look_rules[0][0], "tab-selectable")
        rules = tool.ScreenTranslator.look_rules("", translator.button_look_rules[0][1])
        self.assertEqual([selector for selector, _ in rules], ["", ":hover", ":pressed, :selected"])
        single_part = find(root, "single")
        self.assertEqual(single_part.declarations["image"], '"icon.tga"')
        self.assertEqual(dict(single_part.state_declarations), {"pressed": {"image": '"tab_03.sub"'}})
        self.assertEqual([(child.kind, child.classes, child.text) for child in single_part.children],
                         [("text", ["button-label"], "OK"), ("tooltip", [], "@HINT")])

    def test_list_button_text_and_colored_text_get_an_id(self):
        button = {"name": "Row", "type": "button", "x": 0, "y": 0, "default_image": "tab_01.sub", "text": "Row", "text_x": 8, "text_color": 0xFFF8BF24}
        root, _, _ = translate(window_with([button]))
        label = find(root, "row-label")
        self.assertEqual(label.classes, ["button-label-left"])
        self.assertEqual(dict(label.declarations), {"left": "8", "text-color": "#f8bf24"})

    def test_slot_window_becomes_one_part_per_slot(self):
        slot_window = {"name": "EquipmentSlot", "type": "slot", "x": 3, "y": 3, "width": 150, "height": 182, "slot": [
            {"index": 0, "x": 39, "y": 37, "width": 32, "height": 64},
            {"index": 1, "x": 39, "y": 2, "width": 32, "height": 32},
            {"index": 2, "x": 75, "y": 2, "width": 32, "height": 32},
            {"index": {"symbol": "item.EQUIPMENT_BELT"}, "x": 39, "y": 106, "width": 32, "height": 32},
            {"index": {"expression": "item.COSTUME_SLOT_START + 1", "linear": {"terms": {"item.COSTUME_SLOT_START": 1}, "constant": 1}}, "x": 0, "y": 0, "width": 32, "height": 32}]}
        root, translator, _ = translate(window_with([slot_window]))
        self.assertEqual([child.identifier for child in root.children],
                         ["equipment-slot-0", "equipment-slot-1", "equipment-slot-2", "equipment-belt", "costume-slot-start-plus-1"])
        self.assertTrue(all(child.kind == "slot" for child in root.children))
        self.assertEqual(dict(find(root, "equipment-slot-0").declarations), {"left": "42", "top": "40", "width": "32", "height": "64"})
        self.assertEqual(dict(find(root, "equipment-belt").declarations), {"left": "42", "top": "109"})
        self.assertEqual(translator.common_slot_size, (32, 32))

    def test_grid_table(self):
        grid = {"name": "ItemSlot", "type": "grid_table", "x": 8, "y": 246, "start_index": 0, "x_count": 5, "y_count": 9, "x_step": 32, "y_step": 32, "image": "slot.sub"}
        root, _, report = translate(window_with([grid]))
        part = find(root, "item-slot")
        self.assertEqual(part.kind, "slots")
        self.assertEqual(dict(part.declarations), {"left": "8", "top": "246", "columns": "5", "rows": "9", "cell-size": "32", "image": '"slot.sub"', "image-fit": "tile"})
        self.assertEqual(sum(report.unsupported_features.counts.values()), 0)

    def test_grid_table_with_blank_reports_the_base_picture(self):
        grid = {"name": "Grid", "type": "grid_table", "x": 0, "y": 0, "start_index": 0, "x_count": 2, "y_count": 2, "x_step": 32, "y_step": 32, "x_blank": 4, "y_blank": 6, "image": "slot.sub"}
        root, _, report = translate(window_with([grid]))
        self.assertEqual(find(root, "grid").declarations["gap"], "6 4")
        self.assertEqual(sum(report.unsupported_features.counts.values()), 1)

    def test_text_alignment(self):
        texts = [
            {"name": "Plain", "type": "text", "x": 5, "y": 6, "text": "a"},
            {"name": "Right", "type": "text", "x": 3, "y": 3, "text": "b", "horizontal_align": "right", "text_horizontal_align": "right"},
            {"name": "Middle", "type": "text", "x": 0, "y": 0, "text": "c", "all_align": "center"},
            {"name": "Down", "type": "text", "x": 1, "y": 2, "text": "d", "text_vertical_align": "center"},
            {"name": "Korean", "type": "text", "x": 0, "y": 0, "text": "\uce90\ub9ad\ud130", "r": 1.0, "g": 0.5, "b": 0.0, "fontsize": "LARGE", "outline": 1},
        ]
        root, _, report = translate(window_with(texts))
        self.assertEqual(dict(find(root, "plain").declarations), {"left": "5", "top": "6"})
        self.assertEqual(dict(find(root, "right").declarations), {"width": "0", "text-align": "end", "left": "197", "top": "3"})
        self.assertEqual(dict(find(root, "middle").declarations), {"width": "100%", "text-align": "center center", "left": "0", "top": "0", "height": "100%"})
        self.assertEqual(dict(find(root, "down").declarations), {"height": "0", "text-align": "start center", "left": "1", "top": "2"})
        korean = find(root, "korean")
        self.assertEqual((korean.text, korean.declarations["text-color"], korean.declarations["font-size"]), ("", "#ff8000", "14"))
        self.assertEqual(sum(report.blanked_texts.counts.values()), 1)
        self.assertIn("yazı dış çizgisi (`outline`)", report.unsupported_features.counts)

    def test_text_with_children_is_wrapped(self):
        text = {"name": "Label", "type": "text", "x": 17, "y": 63, "text": "Name", "children": [
            {"name": "Slot", "type": "image", "x": 43, "y": -2, "image": "base.tga"}]}
        root, _, _ = translate(window_with([text]))
        anchor = find(root, "label-anchor")
        self.assertEqual(dict(anchor.declarations), {"left": "17", "width": "0", "top": "63", "height": "0"})
        self.assertEqual([child.identifier for child in anchor.children], ["label", "slot"])

    def test_expanded_image_rectangle_and_scale(self):
        children = [
            {"name": "Stretched", "type": "expanded_image", "x": 0, "y": 0, "image": "base.tga", "x_scale": 2.0, "y_scale": 0.5},
            {"name": "Repeated", "type": "expanded_image", "x": 0, "y": 0, "image": "base.tga", "rect": [0.0, 0.0, 1.5, 0.0]},
            {"name": "Cropped", "type": "expanded_image", "x": 0, "y": 0, "image": "base.tga", "rect": [0.0, 0.0, -0.5, 0.0]},
            {"name": "Shifted", "type": "expanded_image", "x": 0, "y": 0, "image": "base.tga", "rect": [-0.5, 0.0, 0.0, 0.0]},
            {"name": "Bar", "type": "expanded_image", "x": 263, "y": 0, "image": "wide.tga", "rect": [0.0, 0.0, linear("SCREEN_WIDTH", 1 / 256.0, -519 / 256.0), 0.0]},
        ]
        root, _, report = translate(window_with(children, width=SCREEN_WIDTH))
        self.assertEqual((find(root, "stretched").declarations["width"], find(root, "stretched").declarations["height"]), ("200", "25"))
        self.assertNotIn("image-fit", find(root, "stretched").declarations)
        repeated = find(root, "repeated")
        self.assertEqual((repeated.declarations["width"], repeated.declarations["height"], repeated.declarations["image-fit"]), ("250", "50", "tile"))
        self.assertEqual(find(root, "cropped").declarations["width"], "50")
        self.assertEqual(sum(report.unsupported_features.counts.values()), 1)
        bar = find(root, "bar")
        self.assertEqual((bar.declarations["left"], bar.declarations["right"], bar.declarations["width"]), ("263", "0", "auto"))

    def test_ready_made_parts(self):
        children = [
            {"name": "Thin", "type": "thinboard", "x": 0, "y": 0, "width": 10, "height": 100},
            {"name": "Bar", "type": "slotbar", "x": 0, "y": 0, "width": 50, "height": 18},
            {"name": "Fill", "type": "bar", "x": 0, "y": 0, "width": 50, "height": 18, "color": 0x80000000},
            {"name": "Rule", "type": "line", "x": 0, "y": 0, "width": 50, "height": 0, "color": 0xFFFFFFFF},
            {"name": "Health", "type": "gauge", "x": 0, "y": 0, "width": 95, "color": "red"},
            {"name": "Scroll", "type": "scrollbar", "x": 0, "y": 0, "size": 120},
            {"name": "Name", "type": "editline", "x": 0, "y": 0, "width": 90, "height": 18, "input_limit": 12, "secret_flag": 1},
            {"name": "Skipped", "type": "horizontal_separator", "x": 0, "y": 0, "width": 10},
        ]
        root, translator, report = translate(window_with(children))
        thin = find(root, "thin")
        # The edge pictures are unknown here, so the fill cannot be shown to match the frame: a helper part.
        self.assertEqual((thin.classes, thin.declarations["width"], thin.children[0].classes), (["thin-board"], "32", ["thin-board-fill"]))
        self.assertIn("thin-board-fill-part", translator.used_shared_rules)
        self.assertIn("edge-lines", translator.used_shared_rules)
        self.assertEqual([child.classes[0] for child in find(root, "bar").children], ["edge-top", "edge-right", "edge-bottom", "edge-left"])
        self.assertEqual(find(root, "fill").declarations["background"], "#00000080")
        self.assertEqual((find(root, "rule").declarations["width"], find(root, "rule").declarations["height"]), ("50", "1"))
        self.assertEqual(find(root, "health-fill").declarations["image"], '"d:/ymir work/ui/pattern/gauge_red.tga"')
        self.assertEqual([child.identifier for child in find(root, "scroll").children[1:]], ["scroll-handle", "scroll-up", "scroll-down"])
        self.assertEqual((find(root, "name").kind, find(root, "name").comment), ("input", "input_limit 12, secret_flag"))
        self.assertIsNone(find(root, "skipped"))
        self.assertEqual(dict(report.skipped_types.counts), {"horizontal_separator": 1})
        self.assertEqual(set(report.unsupported_types.counts), {"gauge", "scrollbar"})
        self.assertIn("slot-bar", translator.used_shared_rules)

    def test_thin_board_fill_is_the_frame_fill_only_when_it_covers_what_the_frame_leaves(self):
        thin = {"name": "Thin", "type": "thinboard", "x": 0, "y": 0, "width": 100, "height": 100}
        root, translator, _ = translate(window_with([thin]), extra_picture_sizes=thin_board_edge_sizes("thinboard", 16))
        self.assertEqual(find(root, "thin").children, [])
        self.assertIn("thin-board-fill-color", translator.used_shared_rules)
        self.assertNotIn("thin-board-fill-part", translator.used_shared_rules)
        # Edges thinner than the inset of the fill: the areas differ, the helper part stays.
        root, translator, _ = translate(window_with([thin]), extra_picture_sizes=thin_board_edge_sizes("thinboard", 12))
        self.assertEqual([child.classes for child in find(root, "thin").children], [["thin-board-fill"]])
        self.assertIn("thin-board-fill-part", translator.used_shared_rules)
        # A picture at 0.8 opacity has no `frame-fill` form whatever the sizes are.
        gold = dict(thin, type="thinboard_gold")
        root, translator, _ = translate(window_with([gold]), extra_picture_sizes=thin_board_edge_sizes("thinboard_gold", 16))
        self.assertEqual([child.classes for child in find(root, "thin").children], [["thin-board-gold-fill"]])

    def test_box_outline_and_boxed_board_border(self):
        children = [{"name": "Frame", "type": "box", "x": 0, "y": 0, "width": 50, "height": 40, "color": 0xFF112233},
                    {"name": "Boxed", "type": "boxed_board", "x": 0, "y": 0, "width": 50, "height": 40, "base_color": 0xFF000000}]
        root, translator, report = translate(window_with(children))
        frame = find(root, "frame")
        # The lines of a box lie on the inner border of a rectangle one pixel larger: one helper carries them.
        self.assertEqual([child.classes for child in frame.children], [["box-outline"]])
        self.assertEqual(frame.descendant_rules, [(" .box-outline", {"border-color": "#112233"})])
        self.assertIn("left: 0; top: 0; right: -1; bottom: -1;", tool.SHARED_RULES["box-outline"][1][0])
        boxed = find(root, "boxed")
        self.assertEqual((boxed.children, boxed.declarations["background"], boxed.declarations["border-color"]), ([], "#000000", "#4d4d4d"))
        self.assertEqual(dict(report.unsupported_types.counts), {})
        counts = tool.collections.Counter()
        tool.count_helper_parts(root, counts)
        self.assertEqual(dict(counts), {"box-outline": 1})

    def test_unread_keys_are_reported(self):
        root, _, report = translate(window_with([{"name": "Picture", "type": "image", "x": 0, "y": 0, "image": "base.tga", "alpha": 0.5}]))
        self.assertIsNotNone(find(root, "picture"))
        self.assertEqual(dict(report.ignored_keys.counts), {"image / alpha": 1})

    def test_missing_picture_is_reported(self):
        _, _, report = translate(window_with([{"name": "Picture", "type": "image", "x": 0, "y": 0, "image": "nowhere.tga"}]))
        self.assertEqual(dict(report.missing_pictures.counts), {"nowhere.tga": 1})


class PictureSizeTests(unittest.TestCase):
    def test_sub_picture(self):
        content = b'title subImage\r\nversion 1.0\r\nimage "public.tga"\r\nleft 25\r\ntop 425\r\nright 40\r\nbottom 440\r\n'
        self.assertEqual(tool.picture_size_from_bytes("a.sub", content), [15, 15])

    def test_targa_and_dds_headers(self):
        targa = bytes(12) + struct.pack("<HH", 156, 188) + bytes(2)
        self.assertEqual(tool.picture_size_from_bytes("a.tga", targa), [156, 188])
        dds = b"DDS " + struct.pack("<II", 124, 0) + struct.pack("<II", 64, 128)
        self.assertEqual(tool.picture_size_from_bytes("a.dds", dds), [128, 64])

    def test_unknown_content(self):
        self.assertIsNone(tool.picture_size_from_bytes("a.sub", b"nothing"))
        self.assertIsNone(tool.picture_size_from_bytes("a.bin", b"nothing"))


class WritingTests(unittest.TestCase):
    def render(self):
        board = {"name": "board", "type": "board", "style": ["attach"], "x": 0, "y": 0, "width": 200, "height": 100, "children": [
            {"name": "Ok", "type": "button", "x": 5, "y": 6, "default_image": "tab_01.sub", "over_image": "tab_02.sub", "down_image": "tab_03.sub", "text": 'Say "ok"'}]}
        root, translator, _ = translate(window_with([board], style=["movable"]))
        return tool.render_structure(root, "test", "uiscript/test.py"), tool.render_stylesheet(root, translator, "test", "uiscript/test.py")

    def test_structure_file(self):
        structure, _ = self.render()
        self.assertIn("window#test-window {\n    panel#board.board {\n", structure)
        self.assertIn('        button#ok { text.button-label "Say \\"ok\\"" }\n', structure)

    def test_style_file_puts_place_first_and_leaves_the_shared_rules_to_the_common_file(self):
        _, style = self.render()
        self.assertIn('#ok { left: 5; top: 6; image: "tab_01.sub"; }', style)
        self.assertIn('#ok:hover { image: "tab_02.sub"; }', style)
        self.assertIn("#test-window, #board { drag: window; }", style)
        self.assertIn("common.css", style)
        self.assertNotIn("position: absolute", style)
        self.assertNotIn(".board {", style)

    def test_every_property_written_is_known_to_the_client(self):
        style_source = os.path.join(REPOSITORY_ROOT, "src", "client", "ui", "src", "style.rs")
        if not os.path.isfile(style_source):
            return
        with open(style_source, "r", encoding="utf-8") as source_file:
            source = source_file.read()
        listing = source[source.index("KNOWN_PROPERTIES: &[&str] = &["):]
        listing = listing[:listing.index("];")]
        known = set(tool.re.findall(r'"([a-z\-]+)"', listing))
        _, style = self.render()
        children = [{"name": "Frame", "type": "box", "x": 0, "y": 0, "width": 50, "height": 40, "color": 0xFF112233},
                    {"name": "Boxed", "type": "boxed_board", "x": 0, "y": 0, "width": 50, "height": 40}]
        root, translator, _ = translate(window_with(children))
        style += tool.render_stylesheet(root, translator, "test", "uiscript/test.py")
        written = set(tool.re.findall(r"[{;]\s*([a-z\-]+):", style + "\n".join(line for _, lines in tool.SHARED_RULES.values() for line in lines)))
        self.assertEqual(written - known, set())


class CommonStylesheetTests(unittest.TestCase):
    @staticmethod
    def screens(**windows):
        translators = tool.collections.OrderedDict()
        roots = {}
        for screen_name, children in windows.items():
            roots[screen_name], translators[screen_name], _ = translate(window_with(children), screen_name)
        return roots, translators

    def test_shared_rules_come_from_every_screen_and_are_written_once(self):
        board = {"name": "board", "type": "board", "x": 0, "y": 0, "width": 200, "height": 100}
        bar = {"name": "Bar", "type": "slotbar", "x": 0, "y": 0, "width": 50, "height": 18}
        scroll = {"name": "Scroll", "type": "scrollbar", "x": 0, "y": 0, "size": 120}
        _, translators = self.screens(first=[board], second=[bar, scroll])
        common = tool.CommonStylesheet.from_screens(translators)
        self.assertEqual(common.shared_rule_keys, ["board", "edge-lines", "slot-bar", "scroll-bar"])
        style = common.render()
        self.assertTrue(style.index("* { position: absolute; }") < style.index(".board {"))
        self.assertEqual(style.count(".edge-top    {"), 1)
        self.assertNotIn(".title-bar", style)

    def test_a_look_under_one_class_name_in_several_screens_moves_to_the_common_file(self):
        roots, translators = self.screens(first=[tab_button("A"), tab_button("B")], second=[tab_button("C"), tab_button("D")],
                                          third=[tab_button("E", prefix="other"), tab_button("F", prefix="other")])
        common = tool.CommonStylesheet.from_screens(translators)
        self.assertEqual(list(common.shared_looks), ["tab-selectable"])
        self.assertEqual(dict(common.conflicting_looks), {})
        self.assertIn('.tab-selectable:pressed, .tab-selectable:selected { image: "tab_03.sub"; }', common.render())
        first_style = tool.render_stylesheet(roots["first"], translators["first"], "first", "uiscript/first.py", common)
        self.assertNotIn(".tab-selectable", first_style)
        # A look only one screen has stays in that screen's file.
        third_style = tool.render_stylesheet(roots["third"], translators["third"], "third", "uiscript/third.py", common)
        self.assertIn('.other-selectable { image: "other_01.sub"; }', third_style)
        self.assertNotIn("other", common.render())

    def test_one_class_name_with_different_looks_is_a_conflict_and_stays_in_the_screens(self):
        def with_disabled(name):
            return dict(tab_button(name, "button"), disable_image="tab_03.sub")
        roots, translators = self.screens(first=[tab_button("A", "button"), tab_button("B", "button")], second=[with_disabled("C"), with_disabled("D")])
        common = tool.CommonStylesheet.from_screens(translators)
        self.assertEqual(dict(common.shared_looks), {})
        self.assertEqual(dict(common.conflicting_looks), {"tab": ["first", "second"]})
        for screen_name in ("first", "second"):
            style = tool.render_stylesheet(roots[screen_name], translators[screen_name], screen_name, "uiscript/x.py", common)
            self.assertIn('.tab { image: "tab_01.sub"; }', style)
        self.assertNotIn(".tab", common.render())

    def test_picture_spelling_does_not_make_two_looks(self):
        upper = [dict(tab_button(name), default_image="TAB_01.sub") for name in ("A", "B")]
        _, translators = self.screens(first=[tab_button("A"), tab_button("B")], second=upper)
        self.assertEqual(list(tool.CommonStylesheet.from_screens(translators).shared_looks), ["tab-selectable"])

    def test_a_button_look_does_not_take_a_class_name_of_the_shared_rules(self):
        def board_button(name):
            return {"name": name, "type": "button", "x": 0, "y": 0, "default_image": "board_01.sub", "over_image": "tab_02.sub", "down_image": "tab_03.sub"}
        root, _, _ = translate(window_with([board_button("A"), board_button("B")]))
        self.assertIn("board", tool.RESERVED_CLASS_NAMES)
        self.assertEqual(find(root, "a").classes, ["board-2"])

    def test_usual_slot_size_is_common_and_a_screen_overrides_it(self):
        def slot_window(size, count):
            return {"name": "Slots", "type": "slot", "x": 0, "y": 0, "width": 100, "height": 100,
                    "slot": [{"index": index, "x": 0, "y": 0, "width": size, "height": size} for index in range(count)]}
        roots, translators = self.screens(first=[slot_window(32, 3)], second=[slot_window(40, 2)])
        common = tool.CommonStylesheet.from_screens(translators)
        self.assertEqual(common.slot_size, (32, 32))
        self.assertIn("slot { width: 32; height: 32; }", common.render())
        self.assertNotIn("slot {", tool.render_stylesheet(roots["first"], translators["first"], "first", "x", common))
        self.assertIn("slot { width: 40; height: 40; }", tool.render_stylesheet(roots["second"], translators["second"], "second", "x", common))


class NameTableTests(unittest.TestCase):
    WINDOW = {"name": "InventoryWindow", "x": 0, "y": 0, "width": 200, "height": 100, "style": ["movable"], "children": [
        {"name": "Equipment_Base", "type": "image", "x": 0, "y": 0, "image": "base.tga", "children": [
            {"name": "EquipmentSlot", "type": "slot", "x": 0, "y": 0, "width": 100, "height": 50,
             "slot": [{"index": 0, "x": 0, "y": 0, "width": 32, "height": 32}, {"index": 1, "x": 40, "y": 0, "width": 32, "height": 32}]}]},
        {"name": "ItemSlot", "type": "grid_table", "x": 0, "y": 50, "start_index": 0, "x_count": 2, "y_count": 1, "x_step": 32, "y_step": 32}]}

    @staticmethod
    def table(entry):
        return tool.NameTable.from_data({"screens": {"inventorywindow": entry}})

    def apply(self, entry):
        root, translator, _ = translate(self.WINDOW, "inventorywindow")
        renamed = tool.apply_screen_names(root, translator, self.table(entry).for_screen("inventorywindow"), "inventorywindow")
        return root, translator, renamed

    def test_ids_are_renamed_and_everything_else_stays(self):
        root, translator, renamed = self.apply({"identifiers": {"inventory-window": "inventory", "equipment-slot-0": "body", "item-slot": "bag"}})
        self.assertEqual(root.identifier, "inventory")
        self.assertIsNotNone(find(root, "body"))
        self.assertIsNotNone(find(root, "equipment-slot-1"))
        self.assertIsNone(find(root, "equipment-slot-0"))
        self.assertEqual(translator.draggable_identifiers, ["inventory"])
        self.assertEqual(renamed, [("inventory-window", "inventory"), ("equipment-slot-0", "body"), ("item-slot", "bag")])
        style = tool.render_stylesheet(root, translator, "inventory", "x")
        self.assertIn("#inventory { drag: window; }", style)
        self.assertIn("#body { left: 0; top: 0; }", style)

    def test_two_ids_can_swap_names(self):
        root, _, _ = self.apply({"identifiers": {"equipment-slot-0": "equipment-slot-1", "equipment-slot-1": "equipment-slot-0"}})
        self.assertEqual(find(root, "equipment-slot-0").declarations["left"], "40")

    def test_an_id_the_screen_lacks_is_an_error(self):
        with self.assertRaisesRegex(tool.NameTableError, "ekranda yok: no-such-part"):
            self.apply({"identifiers": {"no-such-part": "body"}})

    def test_a_new_name_that_meets_another_id_is_an_error(self):
        with self.assertRaisesRegex(tool.NameTableError, "`item-slot` çakışıyor"):
            self.apply({"identifiers": {"equipment-slot-0": "item-slot"}})
        with self.assertRaisesRegex(tool.NameTableError, "`body` çakışıyor"):
            self.apply({"identifiers": {"equipment-slot-0": "body", "equipment-slot-1": "body"}})

    def test_additional_parts_go_into_their_renamed_parent(self):
        root, translator, _ = self.apply({"identifiers": {"equipment-base": "equipment", "item-slot": "bag"}, "additional_parts": [
            {"parent": "equipment", "kind": "tooltip", "identifier": "equipment-tooltip"},
            {"parent": "bag", "kind": "tooltip", "identifier": "bag-tooltip"}]})
        self.assertEqual([(child.kind, child.identifier) for child in find(root, "equipment").children][-1], ("tooltip", "equipment-tooltip"))
        self.assertEqual([(child.kind, child.identifier, child.text) for child in find(root, "bag").children], [("tooltip", "bag-tooltip", None)])
        self.assertIn("tooltip", translator.used_shared_rules)
        self.assertIn("slots#bag {\n        tooltip#bag-tooltip\n    }", tool.render_structure(root, "inventory", "x"))

    def test_an_additional_part_can_go_under_its_siblings(self):
        root, _, _ = self.apply({"identifiers": {"equipment-base": "equipment"}, "additional_parts": [
            {"parent": "equipment", "kind": "panel", "identifier": "picture-under", "under_siblings": True},
            {"parent": "equipment", "kind": "panel", "identifier": "picture-over"}]})
        children = [child.identifier for child in find(root, "equipment").children]
        self.assertEqual((children[0], children[-1]), ("picture-under", "picture-over"))
        with self.assertRaisesRegex(tool.NameTableError, "`under_siblings` true ya da false"):
            self.table({"additional_parts": [{"parent": "equipment-base", "kind": "panel", "under_siblings": "yes"}]})

    def test_a_centered_screen_opens_in_the_middle_whatever_its_script_says(self):
        root, _, _ = self.apply({"centered": True})
        self.assertEqual((root.declarations["left"], root.declarations["top"], root.declarations["margin"]), ("50%", "50%", "-50 0 0 -100"))
        self.assertEqual((root.declarations["width"], root.declarations["height"]), ("200", "100"))
        with self.assertRaisesRegex(tool.NameTableError, "`centered` true ya da false"):
            self.table({"centered": "yes"})

    def test_state_rules_follow_the_rules_of_the_parts(self):
        root, translator, _ = self.apply({"identifiers": {"equipment-slot-0": "body"}, "state_rules": [
            {"selector": "#body.worn-out", "declarations": {"left": "12", "image": "\"a.tga\""}}]})
        style = tool.render_stylesheet(root, translator, "inventory", "x")
        self.assertTrue(style.rstrip().endswith('#body.worn-out { left: 12; image: "a.tga"; }'), style)
        self.assertNotIn("sınıflar", tool.render_stylesheet(*self.apply({})[:2], "inventory", "x"))
        for broken in ({"selector": "#body"}, {"selector": "", "declarations": {"left": "1"}}, {"selector": "#body", "declarations": {"left": 1}}, "#body { left: 1; }"):
            with self.assertRaisesRegex(tool.NameTableError, "durum kuralı"):
                self.table({"state_rules": [broken]})

    def test_additional_part_errors(self):
        with self.assertRaisesRegex(tool.NameTableError, "üst parçası `nowhere`"):
            self.apply({"additional_parts": [{"parent": "nowhere", "kind": "tooltip"}]})
        with self.assertRaisesRegex(tool.NameTableError, "`item-slot` ekranda zaten var"):
            self.apply({"additional_parts": [{"parent": "equipment-base", "kind": "tooltip", "identifier": "item-slot"}]})

    def test_table_shape_is_checked(self):
        with self.assertRaisesRegex(tool.NameTableError, "bilinmeyen anahtar: identifers"):
            self.table({"identifers": {}})
        with self.assertRaisesRegex(tool.NameTableError, "geçersiz ad"):
            self.table({"identifiers": {"item-slot": "Bag Slot"}})
        with self.assertRaisesRegex(tool.NameTableError, "`parent` ve `kind`"):
            self.table({"additional_parts": [{"kind": "tooltip"}]})

    def test_screen_names(self):
        table = self.table({"screen": "inventory"})
        self.assertEqual(dict(table.screen_names(["inventorywindow", "taskbar"])), {"inventorywindow": "inventory", "taskbar": "taskbar"})
        with self.assertRaisesRegex(tool.NameTableError, "dökümde yok: inventorywindow"):
            table.screen_names(["taskbar"])
        with self.assertRaisesRegex(tool.NameTableError, "iki ekrana düşüyor"):
            table.screen_names(["inventory", "inventorywindow"])
        with self.assertRaisesRegex(tool.NameTableError, "ekran adı olamaz"):
            self.table({"screen": "common"}).screen_names(["inventorywindow"])
        with self.assertRaisesRegex(tool.NameTableError, "ekran adı olamaz"):
            tool.NameTable().screen_names(["common"])

    def test_the_table_in_the_repository_reads(self):
        table = tool.NameTable.load(os.path.join(TOOL_FOLDER, "classic-theme-names.json"))
        # The client opens the extended inventory (uiinventory.py loads InventoryWindowEx.py), so that one is "inventory".
        inventory = table.for_screen("inventorywindowex")
        self.assertEqual(inventory.screen_name, "inventory")
        self.assertEqual((inventory.identifiers["equipment-weapon"], inventory.identifiers["item-slot"]), ("weapon", "bag"))
        self.assertIsNone(table.for_screen("inventorywindow").screen_name)


class GenerationTests(unittest.TestCase):
    """`generate` on small dumps written to a temporary folder."""

    @staticmethod
    def write_dumps(folder, **windows):
        for screen_name, children in windows.items():
            with open(os.path.join(folder, screen_name + ".json"), "w", encoding="utf-8") as dump_file:
                tool.json.dump({"source": {"path": "uiscript/%s.py" % screen_name}, "window": window_with(children)}, dump_file)
        return tool.collect_dump_files(folder)

    def test_include_limits_the_written_screens_but_not_the_common_file(self):
        with tempfile.TemporaryDirectory() as dump_folder, tempfile.TemporaryDirectory() as output_folder:
            dump_files = self.write_dumps(dump_folder, first=[tab_button("A"), tab_button("B")], second=[tab_button("C"), tab_button("D")])
            name_table = tool.NameTable.from_data({"screens": {"second": {"screen": "renamed"}}})
            report = tool.GenerationReport()
            screens = tool.generate(dump_files, tool.PictureCatalogue(known_sizes=KNOWN_PICTURE_SIZES), output_folder, report, name_table, ["renamed"])
            self.assertEqual(screens, ["renamed"])
            self.assertEqual(sorted(os.listdir(output_folder)), ["common.css", "renamed.css", "renamed.ui"])
            with open(os.path.join(output_folder, "common.css"), "r", encoding="utf-8") as common_file:
                self.assertIn(".tab-selectable {", common_file.read())
            self.assertEqual(report.renamed_screens, [("second", "renamed")])

    def test_a_full_run_removes_generated_files_of_screens_that_are_gone(self):
        with tempfile.TemporaryDirectory() as dump_folder, tempfile.TemporaryDirectory() as output_folder:
            dump_files = self.write_dumps(dump_folder, first=[])
            for file_name, first_line in (("old.ui", "// old, klasik tema. %s: elle düzenlemeyin." % tool.GENERATED_FILE_MARK), ("mine.css", "/* elle yazıldı */")):
                with open(os.path.join(output_folder, file_name), "w", encoding="utf-8") as theme_file:
                    theme_file.write(first_line + "\n")
            tool.generate(dump_files, tool.PictureCatalogue(known_sizes=KNOWN_PICTURE_SIZES), output_folder, tool.GenerationReport())
            self.assertEqual(sorted(os.listdir(output_folder)), ["common.css", "first.css", "first.ui", "mine.css"])


class RealDumpTests(unittest.TestCase):
    def test_real_dump_translates(self):
        dump_folder = os.path.join(REPOSITORY_ROOT, "build", "uiscript-dump")
        tools_binary = os.path.join(REPOSITORY_ROOT, "build", "release", "hyunasf-tools")
        if not os.path.isdir(dump_folder) or not os.path.isfile(tools_binary):
            return
        dump_files = tool.collect_dump_files(dump_folder, ["inventorywindow", "inventorywindowex", "taskbar", "systemdialog", "questiondialogitem", "popupdialog", "picketcdialog", "questiondialog", "characterwindow", "minimap", "atlaswindow", "custominventorywindow"])
        if len(dump_files) != 12:
            return
        self.assertTrue(dump_files["inventorywindow"].endswith(os.path.join("locale", "common", "ui", "inventorywindow.json")))
        name_table = tool.NameTable.load(os.path.join(TOOL_FOLDER, "classic-theme-names.json"))
        with tempfile.TemporaryDirectory() as output_folder:
            pictures = tool.PictureCatalogue(tools_binary, REPOSITORY_ROOT, None, os.path.join(output_folder, "sizes.json"))
            report = tool.GenerationReport()
            screens = tool.generate(dump_files, pictures, output_folder, report, name_table)
            os.remove(os.path.join(output_folder, "sizes.json"))
            self.assertEqual(sorted(screens), ["area-map", "character", "inventory", "inventorywindow", "item-count", "item-question", "mini-map", "popup", "question", "special-inventory", "systemdialog", "task-bar"])
            self.assertEqual(len(os.listdir(output_folder)), 25)
            contents = {}
            for file_name in ("inventory.css", "inventory.ui", "common.css", "systemdialog.ui", "item-question.css"):
                with open(os.path.join(output_folder, file_name), "r", encoding="utf-8") as theme_file:
                    contents[file_name] = theme_file.read()
        style, structure, common = contents["inventory.css"], contents["inventory.ui"], contents["common.css"]
        # The names table says the dialog opens in the middle of the screen; its script says 125 left of the middle.
        self.assertIn("#question-dialog { left: 50%; top: 50%; margin: -52 0 0 -170; width: 340; height: 105; }", contents["item-question.css"])
        self.assertIn("#inventory { right: 20; bottom: 57; width: 178; height: 545; }", style)
        self.assertIn("#bag { left: 8; top: 246; columns: 5; rows: 9; cell-size: 32;", style)
        self.assertIn("#inventory, #board, #separate-base-image, #title-bar { drag: window; }", style)
        self.assertIn("#weapon { left: 29; top: 5; width: 32; height: 96; }", style)
        self.assertNotIn("frame-corners", style)
        for heading in ("window#inventory {", "panel#equipment-panel {", "panel#costume-panel {", "panel#buffi-panel {", "panel#pendants-panel {",
                        "image#equipment {", "slot#belt", "slot#shield", "slot#glove", "button#equipment-page-4", "button#bag-page-4",
                        "button#dragon-soul-button", "button#mall-button", "button#sort-button", 'text#title "@INVENTORY_TITLE"',
                        "tooltip#item-tooltip", 'text#money "123456789"', 'text#cheque "99"'):
            self.assertIn(heading, structure)
        self.assertIn("* { position: absolute; }", common)
        self.assertIn(".board {", common)
        self.assertIn("slot { width: 32; height: 32; }", common)
        # The thin board of the system dialog is filled by its frame: no helper part.
        self.assertIn(".thin-board { frame-fill: #00000082; }", common)
        self.assertNotIn("thin-board-fill", contents["systemdialog.ui"])
        self.assertEqual(report.failed_screens, [])
        self.assertEqual(report.renamed_screens, [("atlaswindow", "area-map"), ("characterwindow", "character"), ("custominventorywindow", "special-inventory"), ("inventorywindowex", "inventory"), ("minimap", "mini-map"), ("picketcdialog", "item-count"), ("popupdialog", "popup"), ("questiondialog", "question"), ("questiondialogitem", "item-question"), ("taskbar", "task-bar")])


if __name__ == "__main__":
    unittest.main(argv=[sys.argv[0]] + sys.argv[1:])
