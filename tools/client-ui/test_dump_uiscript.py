#!/usr/bin/env -S python3 -I
"""Tests for `dump-uiscript.py`.

Unit tests cover the pure logic (symbolic expressions, Python 2 handling, branch decisions,
flag reading, locale key lookup). The integration test runs the tool on the real client packs
and passes silently when the packs or the `hyunasf-tools` binary are not there.

Run:  python3 -I tools/client-ui/test_dump_uiscript.py
"""

import importlib.util
import json
import os
import sys
import tempfile
import unittest

TOOL_FOLDER = os.path.dirname(os.path.abspath(__file__))
REPOSITORY_ROOT = os.path.dirname(os.path.dirname(TOOL_FOLDER))


def load_tool_module():
    """Import `dump-uiscript.py` (its file name is not a valid module name)."""
    specification = importlib.util.spec_from_file_location(
        "dump_uiscript", os.path.join(TOOL_FOLDER, "dump-uiscript.py"))
    module = importlib.util.module_from_spec(specification)
    specification.loader.exec_module(module)
    return module


tool = load_tool_module()


def make_environment(known_values=None, registered_flags=None, helper_sources=None, locale_keys=()):
    catalogue = tool.LocaleCatalogue("tr", use_common_locale_folder=True)
    content = b"".join(key.encode("ascii") + b"\ttext\r\n" for key in locale_keys)
    catalogue.add_locale_file("locale/tr/locale_interface.txt", "uiScriptLocale", content)
    return tool.EvaluationEnvironment(catalogue, known_values or {}, set(), helper_sources or {}, registered_flags)


def dump(source, **environment_options):
    """Evaluate a script text and return (serialised window, evaluation)."""
    evaluation = tool.ScriptEvaluator(make_environment(**environment_options)).evaluate(
        source.encode("utf-8"), "uiscript/test.py")
    if evaluation.error is not None:
        return None, evaluation
    return tool.DumpSerializer(evaluation.recorder).serialize(evaluation.window), evaluation


class SymbolicExpressionTests(unittest.TestCase):
    def test_screen_arithmetic_keeps_expression_and_linear_form(self):
        window, _ = dump('window = {"x": SCREEN_WIDTH - 176 - 200, "y": 10}')
        self.assertEqual(window["y"], 10)
        self.assertEqual(window["x"]["expression"], "SCREEN_WIDTH - 176 - 200")
        self.assertEqual(window["x"]["operator"], "-")
        self.assertEqual(window["x"]["operands"][1], 200)
        self.assertEqual(window["x"]["linear"], {"terms": {"SCREEN_WIDTH": 1}, "constant": -376})

    def test_reflected_operand_order_and_parentheses(self):
        window, _ = dump('window = {"a": 10 - SCREEN_WIDTH, "b": 2 * (SCREEN_HEIGHT - 4)}')
        self.assertEqual(window["a"]["expression"], "10 - SCREEN_WIDTH")
        self.assertEqual(window["a"]["linear"], {"terms": {"SCREEN_WIDTH": -1}, "constant": 10})
        self.assertEqual(window["b"]["expression"], "2 * (SCREEN_HEIGHT - 4)")
        self.assertEqual(window["b"]["linear"], {"terms": {"SCREEN_HEIGHT": 2}, "constant": -8})

    def test_python2_division(self):
        window, _ = dump('window = {"concrete": 7 / 2, "real": 7 / 2.0, "screen": (SCREEN_WIDTH - 200) / 2,'
                         ' "scale": SCREEN_HEIGHT / 600.0}')
        self.assertEqual(window["concrete"], 3)
        self.assertEqual(window["real"], 3.5)
        self.assertEqual(window["screen"]["expression"], "(SCREEN_WIDTH - 200) // 2")
        self.assertNotIn("linear", window["screen"])
        self.assertEqual(window["scale"]["operator"], "/")
        self.assertEqual(window["scale"]["linear"]["terms"], {"SCREEN_HEIGHT": 1 / 600})

    def test_division_of_unknown_kind_is_reported(self):
        window, evaluation = dump('import item\nwindow = {"index": item.SLOT_COUNT / 2}')
        self.assertEqual(window["index"]["operator"], "/")
        self.assertTrue(any("bölmenin türü belirsiz" in warning["message"] for warning in evaluation.recorder.warnings))

    def test_module_symbols_calls_and_arithmetic(self):
        window, evaluation = dump(
            'import item\nimport grp\n'
            'window = {"index": item.EQUIPMENT_BODY, "next": item.EQUIPMENT_BODY + 1,'
            ' "color": grp.GenerateColor(0.0, 0.0, 0.0, 0.5)}')
        self.assertEqual(window["index"], {"symbol": "item.EQUIPMENT_BODY"})
        self.assertEqual(window["next"]["expression"], "item.EQUIPMENT_BODY + 1")
        self.assertEqual(window["next"]["operands"], [{"symbol": "item.EQUIPMENT_BODY"}, 1])
        self.assertEqual(window["color"]["call"], "grp.GenerateColor")
        self.assertEqual(window["color"]["arguments"], [0.0, 0.0, 0.0, 0.5])
        self.assertEqual(evaluation.recorder.imported_modules, ["item", "grp"])
        self.assertIn("grp.GenerateColor", evaluation.recorder.symbol_counts)

    def test_module_used_without_import_is_implicit(self):
        window, evaluation = dump('window = {"index": item.EQUIPMENT_HEAD}')
        self.assertEqual(window["index"], {"symbol": "item.EQUIPMENT_HEAD"})
        self.assertEqual(evaluation.recorder.implicit_modules, ["item"])

    def test_script_assigned_module_constant_is_used(self):
        window, evaluation = dump('import app\napp.START_INDEX = 0\nwindow = {"start_index": app.START_INDEX}')
        self.assertEqual(window["start_index"], 0)
        self.assertEqual(evaluation.recorder.module_assignments[0]["name"], "app.START_INDEX")

    def test_double_underscore_flag_is_a_symbol(self):
        window, _ = dump('import app\nwindow = {"flag": app.__BL_MULTI_LANGUAGE__}')
        self.assertEqual(window["flag"], {"symbol": "app.__BL_MULTI_LANGUAGE__"})

    def test_string_formatting_with_symbol_stays_symbolic(self):
        window, _ = dump('import localeInfo\nwindow = {"text": localeInfo.COST % localeInfo.Money(5).replace("Yang", "")}')
        self.assertEqual(window["text"]["operator"], "%")
        self.assertEqual(window["text"]["operands"][0], {"locale": "COST", "module": "localeInfo"})
        self.assertEqual(window["text"]["operands"][1]["call"], "localeInfo.Money(5).replace")

    def test_loader_dictionary_names(self):
        window, _ = dump('window = {"limit": PLAYER_NAME_MAX_LEN, "slot": DRAGON_SOUL_EQUIPMENT_SLOT_START + 1,'
                         ' "path": LOCALE_PATH + "/x.sub"}')
        self.assertEqual(window["limit"], {"symbol": "chr.CHARACTER_NAME_MAX_LEN"})
        self.assertEqual(window["slot"]["expression"], "player.DRAGON_SOUL_EQUIPMENT_SLOT_START + 1")
        self.assertEqual(window["path"], "locale/tr/x.sub")


class StructureTests(unittest.TestCase):
    def test_keys_order_and_local_constants_are_kept(self):
        window, _ = dump(
            'START = 90\n'
            'window = {"name": "W", "style": ("movable", "float",), "sytle": ("attach",),\n'
            '  "children": ({"name": "a", "type": "slot", "index": START + 1}, {"name": "b", "type": "text"})}')
        self.assertEqual(list(window), ["name", "style", "sytle", "children"])
        self.assertEqual(window["style"], ["movable", "float"])
        self.assertEqual([child["name"] for child in window["children"]], ["a", "b"])
        self.assertEqual(window["children"][0]["index"], 91)

    def test_functions_and_loops_run_as_python(self):
        window, _ = dump(
            'def make(index):\n    return {"name": "slot%d" % index, "x": index * 32}\n'
            'window = {"children": tuple(make(index) for index in xrange(3))}')
        self.assertEqual([child["name"] for child in window["children"]], ["slot0", "slot1", "slot2"])
        self.assertEqual(window["children"][2]["x"], 64)

    def test_statistics_ignore_expression_nodes(self):
        window, _ = dump('window = {"x": SCREEN_WIDTH - 1, "children": ({"type": "text"}, {"type": "text"}, {"type": "bar"})}')
        type_counts, key_counts = tool.collect_statistics(window)
        self.assertEqual(dict(type_counts), {"text": 2, "bar": 1})
        self.assertEqual(key_counts["type"], 3)
        self.assertNotIn("operator", key_counts)

    def test_duplicate_dictionary_key_is_reported(self):
        window, evaluation = dump('window = {"color": 1, "color": 2}')
        self.assertEqual(window["color"], 2)
        self.assertTrue(any("yinelenen anahtar" in warning["message"] for warning in evaluation.recorder.warnings))


class LocaleTests(unittest.TestCase):
    def test_locale_key_is_kept_as_key(self):
        window, evaluation = dump('import uiScriptLocale\nwindow = {"text": uiScriptLocale.INVENTORY_TITLE}',
                                  locale_keys=("INVENTORY_TITLE",))
        self.assertEqual(window["text"], {"locale": "INVENTORY_TITLE", "module": "uiScriptLocale"})
        self.assertEqual(evaluation.recorder.locale_counts[("uiScriptLocale", "INVENTORY_TITLE")], 1)

    def test_path_constants_are_resolved(self):
        window, evaluation = dump('import uiScriptLocale\n'
                                  'window = {"image": uiScriptLocale.LOCALE_UISCRIPT_PATH + "a.sub",'
                                  ' "select": uiScriptLocale.SELECT_PATH + "b.sub"}')
        self.assertEqual(window["image"], "locale/common/ui/a.sub")
        self.assertEqual(window["select"], "locale/tr/ui/select/b.sub")
        self.assertIn("uiScriptLocale.SELECT_PATH", evaluation.recorder.path_constants)

    def test_key_status(self):
        catalogue = tool.LocaleCatalogue("tr", use_common_locale_folder=False)
        catalogue.add_locale_file("locale/tr/locale_interface.txt", "uiScriptLocale", b"ACCEPT\tTamam\r\nBAD LINE\r\n")
        catalogue.add_locale_file("locale/tr/locale_game.txt", "localeInfo", b"WIKI_SHOP\tD\xfckkan\r\n")
        catalogue.add_module_source("uiScriptLocale", 'OPTION_SHADOW = "SHADOW"\nWIKI_SHOP = localeInfo.WIKI_SHOP\n')
        catalogue.add_module_source("localeInfo", "def NumberToMoneyString(number):\n\treturn str(number)\n")
        self.assertEqual(catalogue.key_status("uiScriptLocale", "ACCEPT")["status"], "found")
        self.assertEqual(catalogue.key_status("uiScriptLocale", "WIKI_SHOP")["alias_of"], "localeInfo.WIKI_SHOP")
        self.assertEqual(catalogue.key_status("uiScriptLocale", "WIKI_SHOP")["status"], "alias")
        self.assertEqual(catalogue.key_status("uiScriptLocale", "OPTION_SHADOW")["status"], "code")
        self.assertEqual(catalogue.key_status("uiScriptLocale", "NOPE")["status"], "missing")
        self.assertTrue(catalogue.is_function("localeInfo", "NumberToMoneyString"))
        self.assertEqual(catalogue.path_constants["LOCALE_UISCRIPT_PATH"], "locale/tr/ui/")


class BranchTests(unittest.TestCase):
    SCRIPT = ('import app\n'
              'if app.ENABLE_THING:\n    window = {"name": "with"}\n'
              'else:\n    window = {"name": "without"}\n')

    def test_unknown_flag_is_assumed_true_and_reported(self):
        window, evaluation = dump(self.SCRIPT)
        self.assertEqual(window["name"], "with")
        branch = list(evaluation.recorder.branches.values())[0]
        self.assertEqual((branch["line"], branch["condition"], branch["taken"]), (2, "app.ENABLE_THING", True))
        self.assertEqual(branch["decisions"], [{"expression": "app.ENABLE_THING", "value": True, "basis": "assumed"}])

    def test_known_flag_decides_the_branch(self):
        known = {"app.ENABLE_THING": (0, tool.BASIS_CLIENT_SOURCE)}
        window, evaluation = dump(self.SCRIPT, known_values=known)
        self.assertEqual(window["name"], "without")
        branch = list(evaluation.recorder.branches.values())[0]
        self.assertFalse(branch["taken"])
        self.assertEqual(branch["decisions"][0]["basis"], "client-source")

    def test_flag_missing_from_client_source_has_its_own_basis(self):
        _, evaluation = dump(self.SCRIPT, registered_flags={"app.OTHER"})
        branch = list(evaluation.recorder.branches.values())[0]
        self.assertEqual(branch["decisions"][0]["basis"], tool.BASIS_ASSUMED_ABSENT)

    def test_negation_and_conjunction(self):
        known = {"app.A": (1, tool.BASIS_CLIENT_SOURCE), "app.B": (0, tool.BASIS_CLIENT_SOURCE)}
        window, evaluation = dump(
            'import app\nwindow = {}\n'
            'if app.A and not app.B:\n    window["first"] = 1\n'
            'if not app.A:\n    window["second"] = 1\n'
            'window["third"] = 5 if app.B else 6\n', known_values=known)
        self.assertEqual(window, {"first": 1, "third": 6})
        self.assertEqual([branch["taken"] for branch in evaluation.recorder.branches.values()], [True, False, False])

    def test_screen_comparison_uses_override(self):
        script = 'window = {"size": "big"} if SCREEN_WIDTH >= 1036 else {"size": "small"}'
        assumed, _ = dump(script)
        self.assertEqual(assumed["size"], "big")
        decided, evaluation = dump(script, known_values={"SCREEN_WIDTH": (800, tool.BASIS_OVERRIDE)})
        self.assertEqual(decided["size"], "small")
        self.assertEqual(list(evaluation.recorder.branches.values())[0]["decisions"][0]["basis"], "override")

    def test_plain_conditions_are_not_reported(self):
        _, evaluation = dump('ALIGN = "left"\nwindow = {"a": 1} if ALIGN in ("left", "right") else {}')
        self.assertEqual(len(evaluation.recorder.branches), 0)


class Python2SourceTests(unittest.TestCase):
    def test_print_statement_is_fixed_and_listed(self):
        window, evaluation = dump('print "loading", 1\nwindow = {"name": "W"}')
        self.assertEqual(window["name"], "W")
        self.assertEqual(evaluation.python2_fixes, ["print-statement"])
        self.assertEqual(evaluation.recorder.printed_lines, ["loading 1"])

    def test_mixed_tabs_and_spaces(self):
        window, evaluation = dump('if True:\n\twindow = {"name": "W"}\n        window["x"] = 1\n')
        self.assertEqual(window, {"name": "W", "x": 1})
        self.assertEqual(evaluation.python2_fixes, ["mixed-tabs"])

    def test_has_key_and_except_clause(self):
        window, _ = dump('data = {"a": 1}\ntry:\n    value = data["b"]\nexcept KeyError, error:\n    value = 2\n'
                         'window = {"has": data.has_key("a"), "value": value}')
        self.assertEqual(window, {"has": True, "value": 2})

    def test_korean_and_turkish_sources_are_decoded(self):
        self.assertEqual(tool.decode_source("x = '이름'".encode("cp949")), ("x = '이름'", "cp949"))
        self.assertEqual(tool.decode_source("x = 'Dükkân şey'".encode("cp1254")), ("x = 'Dükkân şey'", "cp1254"))
        self.assertEqual(tool.decode_source(b"x = 1\r\ny = 2\r\n"), ("x = 1\ny = 2\n", "utf-8"))


class FailureTests(unittest.TestCase):
    def test_errors_are_described_not_raised(self):
        for source, error_type, line in (
                ('window = {\n', "SyntaxError", 1),
                ('import app\nwindow = {"x": undefined_name}', "NameError", 2),
                ('name = "W"', "LookupError", 0),
                ('window = {"x": open("/etc/hostname")}', "NameError", 1)):
            window, evaluation = dump(source)
            self.assertIsNone(window)
            self.assertEqual(evaluation.error["type"], error_type, source)
            self.assertEqual(evaluation.error["line"], line, source)

    def test_helper_module_functions_are_real(self):
        helper = 'class Sandbox(object):\n\tpass\ndef FindElementRef(parent, name):\n' \
                 '\tfor i in range(len(parent)):\n\t\tif parent[i]["name"] == name:\n\t\t\treturn parent[i]\n'
        window, evaluation = dump(
            'import uiScriptLocale\nfrom utils import FindElementRef\n'
            'window = {"children": [{"name": "board", "text": uiScriptLocale.TITLE}]}\n'
            'FindElementRef(window["children"], "board")["x"] = 5\n',
            helper_sources={"utils": tool.strip_classes_before_first_function(helper)})
        self.assertIsNone(evaluation.error)
        self.assertEqual(window["children"][0]["x"], 5)


class ClientFlagTableTests(unittest.TestCase):
    HEADER = ('#define ENABLE_ON\n//#define ENABLE_COMMENTED\n/* #define ENABLE_BLOCK */\n'
              '#ifdef ENABLE_ON\n#define ENABLE_NESTED\n#endif\n#ifndef ENABLE_ON\n#define ENABLE_NEVER\n#endif\n')
    MODULE = ('#ifdef ENABLE_ON\n\tPyModule_AddIntConstant(poModule, "ENABLE_ON", 1);\n#else\n'
              '\tPyModule_AddIntConstant(poModule, "ENABLE_ON", 0);\n#endif\n'
              '#ifdef ENABLE_COMMENTED\n\tPyModule_AddIntConstant(poModule, "ENABLE_COMMENTED", 1);\n#else\n'
              '\tPyModule_AddIntConstant(poModule, "ENABLE_COMMENTED", 0);\n#endif\n'
              '#if defined(ENABLE_NESTED) && !defined(ENABLE_NEVER)\n'
              '\tPyModule_AddIntConstant(poModule, "ENABLE_NESTED", true);\n#else\n'
              '\tPyModule_AddIntConstant(poModule, "ENABLE_NESTED", false);\n#endif\n'
              '#ifdef ENABLE_BLOCK\n\tPyModule_AddIntConstant(poModule, "ENABLE_BLOCK", 1);\n#endif\n'
              '#if SOME_VERSION > 3\n\tPyModule_AddIntConstant(poModule, "ENABLE_UNSURE", 1);\n#endif\n'
              '\tPyModule_AddIntConstant(poModule, "CAMERA_MAX", CCamera::MAX);\n')

    def test_values_follow_the_preprocessor(self):
        table = tool.ClientFlagTable()
        table.read_header(self.HEADER)
        table.read_module(self.MODULE)
        self.assertEqual(table.values, {"ENABLE_ON": 1, "ENABLE_COMMENTED": 0, "ENABLE_NESTED": 1})
        self.assertEqual(table.undefined, {"ENABLE_BLOCK"})
        self.assertEqual(table.unknown, {"ENABLE_UNSURE", "CAMERA_MAX"})
        self.assertEqual(table.known_values()["app.ENABLE_ON"], (1, tool.BASIS_CLIENT_SOURCE))
        self.assertIn("app.ENABLE_BLOCK", table.registered_names())


class RealPackIntegrationTests(unittest.TestCase):
    """Runs the whole tool on the client packs; passes silently when they are not available."""

    def test_inventory_window_from_packs(self):
        binary = os.path.join(REPOSITORY_ROOT, "build", "release", "hyunasf-tools")
        packs = os.path.join(REPOSITORY_ROOT, "extern", "Source", "Gelismis_Nidavelir2", "Client", "Client", "pack")
        if not (os.path.isfile(binary) and os.path.isdir(packs)):
            return
        with tempfile.TemporaryDirectory() as output_folder:
            exit_code = tool.main(["--output", output_folder, "--quiet", "--include", "uiscript/inventorywindow.py",
                                   "--include", "uiscript/costumewindow1.py"])
            self.assertEqual(exit_code, 0)
            with open(os.path.join(output_folder, "inventorywindow.json"), encoding="utf-8") as dump_file:
                document = json.load(dump_file)
            with open(os.path.join(output_folder, "_index.json"), encoding="utf-8") as index_file:
                index = json.load(index_file)
            self.assertTrue(os.path.isfile(os.path.join(output_folder, "_report.md")))
        window = document["window"]
        self.assertEqual(window["name"], "InventoryWindow")
        self.assertEqual(window["x"]["linear"], {"terms": {"SCREEN_WIDTH": 1}, "constant": -376})
        self.assertEqual(window["style"], ["movable", "float"])
        self.assertEqual(window["children"][0]["type"], "board")
        self.assertIn("item.EQUIPMENT_BODY", document["symbols"])
        self.assertTrue(all(key["status"] == "found" for key in document["locale_keys"]))
        # The broken script must be reported, not stop the run.
        statuses = {entry["path"]: entry["status"] for entry in index["files"]}
        self.assertEqual(statuses["uiscript/inventorywindow.py"], "ok")
        self.assertEqual(statuses["uiscript/costumewindow1.py"], "failed")


if __name__ == "__main__":
    unittest.main(argv=[sys.argv[0]] + sys.argv[1:])
