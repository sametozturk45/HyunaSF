#!/usr/bin/env -S python3 -I
"""Dump the original client's interface layout scripts (`uiscript/*.py`) to neutral JSON.

What it does
------------
The original client describes every window with a Python file that defines a `window = {...}`
dictionary. Those files are code, not data: they contain `SCREEN_WIDTH - 176 - 200`,
`uiScriptLocale.SOMETHING`, `item.EQUIPMENT_BODY`, `if app.ENABLE_...:` and helper functions.
The Rust client will not embed Python, so this tool evaluates each file ONCE with real Python,
with stand-in modules, and writes the resulting dictionary to `build/uiscript-dump/<name>.json`.

Original counterpart
--------------------
`root/ui.py`, `PythonScriptLoader.LoadScriptFile` (the script is executed with a dictionary that
holds `SCREEN_WIDTH`, `SCREEN_HEIGHT`, `PLAYER_NAME_MAX_LEN`, `DRAGON_SOUL_EQUIPMENT_SLOT_START`
and `LOCALE_PATH`; the result is read from its `window` entry) and `root/utils.py` (`Sandbox`).

Evaluation rules
----------------
* `SCREEN_WIDTH` / `SCREEN_HEIGHT` stay symbolic; arithmetic on them is kept as an expression tree.
* `uiScriptLocale.X` / `localeInfo.X` become `{"locale": "X", "module": ...}` (the key, not the text).
  The path constants of `uiScriptLocale` (`LOCALE_UISCRIPT_PATH`, `SELECT_PATH` ...) are not
  translations; they are resolved to their real string for the chosen locale.
* Attributes and calls of the C++ modules (`item`, `player`, `app`, `grp` ...) stay symbolic.
* A condition that contains a symbol is decided by: `--define` overrides, then the feature flags
  read from the client source (`Locale_inc.h` + `PythonApplicationModule.cpp`), otherwise it is
  assumed true. Every such decision is written to the report with its basis.
* Nothing in the dictionary is renamed, dropped or interpreted.

The scripts were written for Python 2.7. Division and `%` are routed through helpers that keep the
Python 2 meaning, and small source fixes (print statement, `except X, e`, mixed tabs) are applied
only to files that Python 3 cannot parse; those files are listed in the report.

Usage
-----
    tools/client-ui/dump-uiscript.py                       # all layout scripts -> build/uiscript-dump
    tools/client-ui/dump-uiscript.py --output build/other  # another output folder
    tools/client-ui/dump-uiscript.py --include "uiscript/inventory*.py"
    tools/client-ui/dump-uiscript.py --define app.ENABLE_WOLFMAN_CHARACTER=0 --define SCREEN_WIDTH=800

Pack reading is delegated to `hyunasf-tools pack` (no pack reader lives here).
"""

import argparse
import ast
import builtins
import collections
import fnmatch
import json
import math
import operator
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
from fractions import Fraction

DUMP_FORMAT = "hyunasf-uiscript-dump/1"
INDEX_FILE_NAME = "_index.json"
REPORT_FILE_NAME = "_report.md"

# Names the original loader allows a layout script to use (`Sandbox(True, [...])` in ui.py).
# Scripts use some of them without importing; the report lists those as implicit.
SANDBOX_ALLOWED_MODULES = ("uiScriptLocale", "localeInfo", "sys", "item", "app", "player", "utils", "grp")
LOCALE_MODULES = ("uiScriptLocale", "localeInfo")
SCREEN_SYMBOLS = ("SCREEN_WIDTH", "SCREEN_HEIGHT")
SCRIPT_TIMEOUT_SECONDS = 20
MAXIMUM_SERIALIZATION_DEPTH = 200

# Basis of a decision taken for a symbolic condition.
BASIS_OVERRIDE = "override"
BASIS_CLIENT_SOURCE = "client-source"
BASIS_ASSUMED = "assumed"
BASIS_ASSUMED_UNDEFINED = "assumed-undefined-in-client-source"
BASIS_ASSUMED_ABSENT = "assumed-absent-from-client-source"
ASSUMED_BASES = (BASIS_ASSUMED, BASIS_ASSUMED_UNDEFINED, BASIS_ASSUMED_ABSENT)


# ---------------------------------------------------------------------------------------------
# Symbolic expressions
# ---------------------------------------------------------------------------------------------

class UnknownValue(Exception):
    """Raised while resolving an expression whose value is not known."""


# Operator symbol and binding strength per Python special method name.
BINARY_OPERATORS = {
    "add": ("+", 60), "sub": ("-", 60),
    "mul": ("*", 70), "truediv": ("/", 70), "floordiv": ("//", 70), "mod": ("%", 70),
    "pow": ("**", 85),
    "lshift": ("<<", 55), "rshift": (">>", 55),
    "and": ("&", 50), "xor": ("^", 48), "or": ("|", 46),
}
COMPARISON_OPERATORS = {"eq": "==", "ne": "!=", "lt": "<", "le": "<=", "gt": ">", "ge": ">="}
COMPARISON_PRECEDENCE = 40
UNARY_PRECEDENCE = 80
ATOM_PRECEDENCE = 100


def python2_divide(left, right):
    """Python 2 `/`: floor division when both sides are integers, true division otherwise."""
    if is_plain_integer(left) and is_plain_integer(right):
        return left // right
    return left / right


CONCRETE_OPERATIONS = {
    "+": operator.add, "-": operator.sub, "*": operator.mul, "/": python2_divide,
    "//": operator.floordiv, "%": operator.mod, "**": operator.pow,
    "<<": operator.lshift, ">>": operator.rshift, "&": operator.and_, "^": operator.xor,
    "|": operator.or_, "==": operator.eq, "!=": operator.ne, "<": operator.lt, "<=": operator.le,
    ">": operator.gt, ">=": operator.ge,
}


def is_plain_integer(value):
    return isinstance(value, int) and not isinstance(value, bool)


def is_known_integer(value):
    """True when the value is certainly an integer (concrete, or a symbol known to be one)."""
    if isinstance(value, Expression):
        return value.is_integer is True
    return is_plain_integer(value)


def is_known_float(value):
    """True when the value is certainly a floating point number."""
    if isinstance(value, Expression):
        return value.is_integer is False
    return isinstance(value, float)


def contains_expression(value):
    """True when a value (or a tuple / list / dict inside it) holds a symbolic expression."""
    if isinstance(value, Expression):
        return True
    if isinstance(value, (tuple, list)):
        return any(contains_expression(element) for element in value)
    if isinstance(value, dict):
        return any(contains_expression(element) for element in value.values())
    return False


def render_operand(value):
    return value.text if isinstance(value, Expression) else repr(value)


def operand_precedence(value):
    if isinstance(value, Expression):
        return value.precedence
    if isinstance(value, (int, float)) and not isinstance(value, bool) and value < 0:
        return UNARY_PRECEDENCE
    return ATOM_PRECEDENCE


class Expression:
    """A value that is not known while dumping: a symbol or a computation that involves one.

    Kinds and their payload:
      symbol     name                              `item.EQUIPMENT_BODY`, `SCREEN_WIDTH`
      locale     (module, key)                     `uiScriptLocale.INVENTORY_TITLE`
      call       (function, arguments, keywords)   `grp.GenerateColor(0.0, 0.0, 0.0, 0.5)`
      attribute  (owner, name)                     `<call>.replace`
      index      (owner, key)                      `<symbol>[0]`
      operation  (operator, operands)              `SCREEN_WIDTH - 176`
    """

    __slots__ = ("kind", "payload", "text", "precedence", "is_integer")

    def __init__(self, kind, payload, text, precedence=ATOM_PRECEDENCE, is_integer=None):
        self.kind = kind
        self.payload = payload
        self.text = text
        self.precedence = precedence
        self.is_integer = is_integer

    # -- constructors -------------------------------------------------------------------------

    @staticmethod
    def symbol(name, is_integer=None):
        return Expression("symbol", name, name, ATOM_PRECEDENCE, is_integer)

    @staticmethod
    def locale(module, key):
        return Expression("locale", (module, key), "%s.%s" % (module, key))

    @staticmethod
    def operation(operator_symbol, precedence, operands):
        if len(operands) == 1:
            operand = operands[0]
            inner = render_operand(operand)
            if operand_precedence(operand) < UNARY_PRECEDENCE:
                inner = "(%s)" % inner
            text = operator_symbol + inner
        else:
            left, right = operands
            left_text, right_text = render_operand(left), render_operand(right)
            if operand_precedence(left) < precedence:
                left_text = "(%s)" % left_text
            if operand_precedence(right) <= precedence:
                right_text = "(%s)" % right_text
            text = "%s %s %s" % (left_text, operator_symbol, right_text)
        # Whether the result is an integer decides what a later Python 2 `/` means.
        integer_result = None
        if operator_symbol in ("+", "-", "*", "/", "//"):
            if operator_symbol != "/" and all(is_known_integer(operand) for operand in operands):
                integer_result = True
            elif operator_symbol != "//" and any(is_known_float(operand) for operand in operands):
                integer_result = False
        return Expression("operation", (operator_symbol, tuple(operands)), text, precedence, integer_result)

    # -- behaviour inside the script ----------------------------------------------------------

    def __getattr__(self, name):
        if name.startswith("__") and name.endswith("__"):
            raise AttributeError(name)
        if self.kind == "symbol":
            return Expression.symbol("%s.%s" % (self.payload, name))
        return Expression("attribute", (self, name), "%s.%s" % (self._atom_text(), name))

    def __call__(self, *arguments, **keywords):
        rendered = [render_operand(argument) for argument in arguments]
        rendered += ["%s=%s" % (name, render_operand(value)) for name, value in keywords.items()]
        text = "%s(%s)" % (self._atom_text(), ", ".join(rendered))
        # `int(...)` / `float(...)` on a symbol: the builtin wrappers produce these calls.
        number_kind = {"int": True, "float": False}.get(self.payload) if self.kind == "symbol" else None
        return Expression("call", (self, arguments, keywords), text, is_integer=number_kind)

    def __getitem__(self, key):
        return Expression("index", (self, key), "%s[%s]" % (self._atom_text(), render_operand(key)))

    def __iter__(self):
        raise TypeError("sembolik değer üzerinde dolaşılamaz: %s" % self.text)

    def __neg__(self):
        return Expression.operation("-", UNARY_PRECEDENCE, (self,))

    def __pos__(self):
        return self

    def __hash__(self):
        return id(self)

    def __repr__(self):
        return self.text

    def __str__(self):
        recorder = EvaluationRecorder.active()
        if recorder is not None:
            recorder.warn("sembolik değer metne çevrildi: %s" % self.text, recorder.current_line())
        return "${%s}" % self.text

    def __format__(self, format_specification):
        return str(self)

    def __bool__(self):
        """Decide a symbolic condition: known value if there is one, otherwise assume true."""
        recorder = EvaluationRecorder.active()
        if recorder is None:
            return True
        return recorder.decide(self)

    def _atom_text(self):
        return self.text if self.precedence >= ATOM_PRECEDENCE else "(%s)" % self.text

    # -- analysis -----------------------------------------------------------------------------

    def leaf_names(self):
        """Names of the symbols / locale keys this expression is built from."""
        names = []
        collect_leaf_names(self, names)
        return names

    def resolve(self, known_values):
        """Compute the concrete value from known symbol values; raises UnknownValue otherwise."""
        if self.kind == "symbol":
            if self.payload in known_values:
                return known_values[self.payload][0]
            raise UnknownValue(self.payload)
        if self.kind == "operation":
            operator_symbol, operands = self.payload
            values = [resolve_value(operand, known_values) for operand in operands]
            if len(values) == 1:
                return -values[0]
            try:
                return CONCRETE_OPERATIONS[operator_symbol](*values)
            except Exception as error:  # division by zero, type mismatch ...
                raise UnknownValue(str(error))
        raise UnknownValue(self.text)


def resolve_value(value, known_values):
    return value.resolve(known_values) if isinstance(value, Expression) else value


def collect_leaf_names(value, names):
    if isinstance(value, Expression):
        if value.kind in ("symbol", "locale"):
            names.append(value.text)
        elif value.kind == "call":
            function, arguments, keywords = value.payload
            collect_leaf_names(function, names)
            collect_leaf_names(arguments, names)
            collect_leaf_names(keywords, names)
        elif value.kind in ("attribute", "index"):
            collect_leaf_names(value.payload[0], names)
            if value.kind == "index":
                collect_leaf_names(value.payload[1], names)
        else:
            collect_leaf_names(value.payload[1], names)
    elif isinstance(value, (tuple, list)):
        for element in value:
            collect_leaf_names(element, names)
    elif isinstance(value, dict):
        for element in value.values():
            collect_leaf_names(element, names)


def _install_operator_methods():
    """Give Expression the arithmetic and comparison special methods (forward and reflected)."""
    def make_binary(operator_symbol, precedence, reflected):
        def method(self, other):
            operands = (other, self) if reflected else (self, other)
            return Expression.operation(operator_symbol, precedence, operands)
        return method

    for method_name, (operator_symbol, precedence) in BINARY_OPERATORS.items():
        setattr(Expression, "__%s__" % method_name, make_binary(operator_symbol, precedence, False))
        setattr(Expression, "__r%s__" % method_name, make_binary(operator_symbol, precedence, True))
    for method_name, operator_symbol in COMPARISON_OPERATORS.items():
        setattr(Expression, "__%s__" % method_name, make_binary(operator_symbol, COMPARISON_PRECEDENCE, False))


_install_operator_methods()


def linear_form(value):
    """Express a value as `sum(coefficient * symbol) + constant`, or None when it is not linear.

    Lets a theme generator recover edge-relative positions: `SCREEN_WIDTH - 176 - 200` becomes
    `{"SCREEN_WIDTH": 1}` with constant -376, i.e. "376 from the right edge".
    The constant is stored under the key None.
    """
    if isinstance(value, bool):
        return None
    if isinstance(value, int) or (isinstance(value, float) and math.isfinite(value)):
        return {None: Fraction(value)}
    if not isinstance(value, Expression):
        return None
    if value.kind == "symbol":
        return {value.payload: Fraction(1)}
    if value.kind == "call":
        function, arguments, keywords = value.payload
        if function.kind == "symbol" and function.payload == "float" and len(arguments) == 1 and not keywords:
            return linear_form(arguments[0])
        return None
    if value.kind != "operation":
        return None
    operator_symbol, operands = value.payload
    forms = [linear_form(operand) for operand in operands]
    if any(form is None for form in forms):
        return None
    if len(forms) == 1:
        return {name: -coefficient for name, coefficient in forms[0].items()}
    left, right = forms
    if operator_symbol in ("+", "-"):
        sign = 1 if operator_symbol == "+" else -1
        combined = dict(left)
        for name, coefficient in right.items():
            combined[name] = combined.get(name, Fraction(0)) + sign * coefficient
        return combined
    if operator_symbol == "*":
        for constant_side, other_side in ((left, right), (right, left)):
            if set(constant_side) <= {None}:
                factor = constant_side.get(None, Fraction(0))
                return {name: coefficient * factor for name, coefficient in other_side.items()}
    # True division by a constant is linear; floor division (`//`) is not.
    if operator_symbol == "/" and value.is_integer is False and set(right) <= {None} and right.get(None):
        return {name: coefficient / right[None] for name, coefficient in left.items()}
    return None


# ---------------------------------------------------------------------------------------------
# Recording what happened while a script ran
# ---------------------------------------------------------------------------------------------

class EvaluationRecorder:
    """Collects everything worth reporting about one script evaluation."""

    _active = None

    def __init__(self, script_name, known_values, undefined_flags, registered_flags=None):
        self.script_name = script_name
        self.known_values = known_values
        self.undefined_flags = undefined_flags
        # Every `app.*` integer constant the client source registers; None when it was not read.
        self.registered_flags = registered_flags
        self.pending_decisions = []
        self.branches = collections.OrderedDict()
        self.loose_decisions = collections.OrderedDict()
        self.imported_modules = []
        self.implicit_modules = []
        self.symbol_counts = collections.Counter()
        self.call_counts = collections.Counter()
        self.locale_counts = collections.Counter()
        self.path_constants = {}
        self.module_assignments = []
        self.printed_lines = []
        self.warnings = []

    @classmethod
    def active(cls):
        return cls._active

    def __enter__(self):
        EvaluationRecorder._active = self
        return self

    def __exit__(self, *exception_details):
        EvaluationRecorder._active = None
        self.flush_pending_decisions()

    def current_line(self):
        """Line of the script that is executing right now (0 when it cannot be told)."""
        frame = sys._getframe(1)
        while frame is not None:
            if frame.f_code.co_filename == self.script_name:
                return frame.f_lineno
            frame = frame.f_back
        return 0

    def warn(self, message, line=0):
        entry = {"line": line, "message": message}
        if entry not in self.warnings:
            self.warnings.append(entry)

    def decide(self, expression):
        """Truth value of a symbolic condition, plus a record of how it was decided."""
        try:
            value = bool(expression.resolve(self.known_values))
            bases = {self.known_values[name][1] for name in expression.leaf_names() if name in self.known_values}
            basis = BASIS_OVERRIDE if BASIS_OVERRIDE in bases else BASIS_CLIENT_SOURCE
        except UnknownValue:
            value = True
            basis = self._assumption_basis(expression.leaf_names())
        self.pending_decisions.append(
            {"expression": expression.text, "value": value, "basis": basis, "line": self.current_line()})
        return value

    def _assumption_basis(self, names):
        """Why a condition had to be assumed: plain unknown, or a flag the client source lacks."""
        if any(name in self.undefined_flags for name in names):
            return BASIS_ASSUMED_UNDEFINED
        if self.registered_flags is not None:
            flags = [name for name in names if name.startswith("app.") and name not in self.known_values]
            if any(name not in self.registered_flags for name in flags):
                return BASIS_ASSUMED_ABSENT
        return BASIS_ASSUMED

    def record_branch(self, line, condition, taken):
        """Called for every `if` / `while` / conditional expression whose test involved a symbol."""
        decisions = []
        for decision in self.pending_decisions:
            summary = {name: decision[name] for name in ("expression", "value", "basis")}
            if summary not in decisions:
                decisions.append(summary)
        self.pending_decisions = []
        key = (line, condition, taken, json.dumps(decisions, sort_keys=True))
        if key in self.branches:
            self.branches[key]["count"] += 1
        else:
            self.branches[key] = {"line": line, "condition": condition, "taken": taken,
                                  "decisions": decisions, "count": 1}

    def flush_pending_decisions(self):
        """Decisions taken outside an `if` test (e.g. `x = flag and value`)."""
        for decision in self.pending_decisions:
            key = (decision["line"], decision["expression"])
            self.loose_decisions.setdefault(key, decision)
        self.pending_decisions = []


# ---------------------------------------------------------------------------------------------
# Stand-in modules
# ---------------------------------------------------------------------------------------------

# Attribute names Python itself may probe on a module object. Everything else, including the
# client's own double underscore flags (`app.__BL_MULTI_LANGUAGE__`), is a module constant.
PYTHON_PROTOCOL_ATTRIBUTES = frozenset((
    "__path__", "__spec__", "__file__", "__all__", "__dict__", "__loader__", "__package__", "__wrapped__",
    "__class__", "__name__", "__doc__", "__iter__", "__len__", "__call__", "__getitem__",
))

class SymbolicModule:
    """Stand-in for a C++ module (`app`, `item`, `player`, `grp` ...): every attribute is a symbol."""

    def __init__(self, name, recorder):
        object.__setattr__(self, "_name", name)
        object.__setattr__(self, "_recorder", recorder)
        object.__setattr__(self, "_assigned", {})
        object.__setattr__(self, "_imported", False)

    def _note_access(self):
        if not self._imported and self._name not in self._recorder.implicit_modules:
            self._recorder.implicit_modules.append(self._name)

    def __getattr__(self, attribute):
        if attribute in PYTHON_PROTOCOL_ATTRIBUTES:
            raise AttributeError(attribute)
        self._note_access()
        if attribute in self._assigned:
            return self._assigned[attribute]
        return Expression.symbol("%s.%s" % (self._name, attribute))

    def __setattr__(self, attribute, value):
        # Scripts sometimes patch a module constant (`app.SPECIAL_ACTION_START_INDEX = 0`).
        self._note_access()
        self._assigned[attribute] = value
        self._recorder.module_assignments.append(
            {"name": "%s.%s" % (self._name, attribute), "value": repr(value),
             "line": self._recorder.current_line()})


class LocaleModule:
    """Stand-in for `uiScriptLocale` / `localeInfo`: attributes are locale keys, not their text."""

    def __init__(self, name, recorder, locale_catalogue):
        self._name = name
        self._recorder = recorder
        self._locale_catalogue = locale_catalogue
        self._imported = False

    def __getattr__(self, attribute):
        if attribute in PYTHON_PROTOCOL_ATTRIBUTES:
            raise AttributeError(attribute)
        if not self._imported and self._name not in self._recorder.implicit_modules:
            self._recorder.implicit_modules.append(self._name)
        path_constant = self._locale_catalogue.path_constant(self._name, attribute)
        if path_constant is not None:
            self._recorder.path_constants["%s.%s" % (self._name, attribute)] = path_constant
            return path_constant
        if self._locale_catalogue.is_function(self._name, attribute):
            return Expression.symbol("%s.%s" % (self._name, attribute))
        return Expression.locale(self._name, attribute)


class HelperModule:
    """A pure Python helper module of the client (`utils`) whose real functions are used."""

    def __init__(self, name, namespace):
        self._name = name
        self._namespace = namespace
        self._imported = False

    def __getattr__(self, attribute):
        try:
            return self._namespace[attribute]
        except KeyError:
            raise AttributeError("%s modülünde '%s' yok" % (self._name, attribute))


# ---------------------------------------------------------------------------------------------
# Locale keys
# ---------------------------------------------------------------------------------------------

class LocaleCatalogue:
    """Which locale keys exist, where, and which `uiScriptLocale` names are paths or code.

    Mirrors what `root/uiscriptlocale.py` and `root/localeinfo.py` do at import time:
    load `locale/<xx>/locale_interface.txt` (resp. `locale_game.txt`) plus the `_ex` overlays,
    compute the path constants, and alias some interface names to `localeInfo` keys.
    """

    # (pack path template, module whose keys the file provides)
    LOCALE_FILES = (
        ("locale/{locale}/locale_interface.txt", "uiScriptLocale"),
        ("locale/common/locale_interface_ex.txt", "uiScriptLocale"),
        ("locale/{locale}/locale_interface_ex.txt", "uiScriptLocale"),
        ("locale/{locale}/locale_interface_maliml.txt", "uiScriptLocale"),
        ("locale/{locale}/locale_game.txt", "localeInfo"),
        ("locale/common/locale_game_ex.txt", "localeInfo"),
        ("locale/{locale}/locale_game_ex.txt", "localeInfo"),
    )
    MODULE_SOURCES = {"uiScriptLocale": "uiscriptlocale.py", "localeInfo": "localeinfo.py"}

    def __init__(self, locale_name, use_common_locale_folder):
        self.locale_name = locale_name
        self.locale_path = "locale/%s" % locale_name
        self.use_common_locale_folder = use_common_locale_folder
        self.key_sources = {module: {} for module in LOCALE_MODULES}
        self.loaded_files = []
        self.missing_files = []
        self.aliases = {}
        self.functions = {module: set() for module in LOCALE_MODULES}
        self.code_names = {module: set() for module in LOCALE_MODULES}
        self.path_constants = self._build_path_constants()

    def _build_path_constants(self):
        """Same strings `uiscriptlocale.py` builds from `app.GetLocalePath()`."""
        base = self.locale_path
        shared_folder = self.use_common_locale_folder and self.locale_name != "ae"
        constants = {
            "LOCALE_UISCRIPT_PATH": "locale/common/ui/" if shared_folder else base + "/ui/",
            "GUILD_PATH": "locale/common/ui/guild/" if shared_folder else base + "/ui/guild/",
            "LOGIN_PATH": base + "/ui/login/",
            "EMPIRE_PATH": base + "/ui/empire/",
            "SELECT_PATH": base + "/ui/select/",
            "WINDOWS_PATH": base + "/ui/windows/",
            "MAPNAME_PATH": base + "/ui/mapname/",
            "LOCALE_INTERFACE_FILE_NAME": base + "/locale_interface.txt",
            "name": base,
        }
        for job in ("warrior", "assassin", "sura", "shaman", "wolfman"):
            constants["JOBDESC_%s_PATH" % job.upper()] = "%s/jobdesc_%s.txt" % (base, job)
        for empire in ("a", "b", "c"):
            constants["EMPIREDESC_%s" % empire.upper()] = "%s/empiredesc_%s.txt" % (base, empire)
        return constants

    def add_locale_file(self, pack_path, module, content):
        """Register the keys of one `key<TAB>text` file (bytes; keys are ASCII)."""
        self.loaded_files.append(pack_path)
        for line in content.split(b"\n"):
            tokens = line.rstrip(b"\r").split(b"\t")
            if len(tokens) >= 2 and tokens[0]:
                self.key_sources[module].setdefault(tokens[0].decode("latin-1"), pack_path)

    def add_module_source(self, module, source_text):
        """Find the aliases, functions and code-defined names of a locale module's own source."""
        for match in re.finditer(r"^[ \t]*def[ \t]+(\w+)", source_text, re.MULTILINE):
            self.functions[module].add(match.group(1))
        for match in re.finditer(r"^[ \t]*(\w+)[ \t]*=[^=]", source_text, re.MULTILINE):
            self.code_names[module].add(match.group(1))
        if module == "uiScriptLocale":
            for match in re.finditer(r"^(\w+)[ \t]*=[ \t]*localeInfo\.(\w+)[ \t]*$", source_text, re.MULTILINE):
                self.aliases[match.group(1)] = match.group(2)

    def path_constant(self, module, attribute):
        if module == "uiScriptLocale":
            return self.path_constants.get(attribute)
        return None

    def is_function(self, module, attribute):
        return attribute in self.functions[module] and attribute not in self.key_sources[module]

    def key_status(self, module, key):
        """Where a key comes from: `found`, `alias`, `code` (set by module code only) or `missing`."""
        source = self.key_sources[module].get(key)
        if source is not None:
            return {"status": "found", "file": source}
        if module == "uiScriptLocale" and key in self.aliases:
            target = self.aliases[key]
            target_source = self.key_sources["localeInfo"].get(target)
            if target_source is not None:
                return {"status": "alias", "file": target_source, "alias_of": "localeInfo.%s" % target}
            return {"status": "missing", "alias_of": "localeInfo.%s" % target}
        if key in self.code_names[module]:
            return {"status": "code", "file": self.MODULE_SOURCES[module]}
        return {"status": "missing"}


# ---------------------------------------------------------------------------------------------
# Feature flags from the client source
# ---------------------------------------------------------------------------------------------

class ClientFlagTable:
    """Values of the `app.*` integer constants, read from the client's C++ source.

    `PythonApplicationModule.cpp` registers them with
        #ifdef ENABLE_X
            PyModule_AddIntConstant(poModule, "ENABLE_X", 1);
        #else
            PyModule_AddIntConstant(poModule, "ENABLE_X", 0);
        #endif
    and the macros come from `Locale_inc.h`. A small preprocessor pass over both files tells
    which registration is compiled in. Constants seen only in a disabled block are `undefined`
    (the attribute would not exist in that build); the tool never invents a value for them.
    """

    HEADER_NAME = "Locale_inc.h"
    MODULE_NAME = "PythonApplicationModule.cpp"
    BOOLEAN_LITERALS = {"true": 1, "TRUE": 1, "false": 0, "FALSE": 0}
    CONSTANT_PATTERN = re.compile(r'PyModule_AddIntConstant\s*\(\s*\w+\s*,\s*"(\w+)"\s*,\s*([^;]+?)\s*\)\s*;')

    def __init__(self):
        self.defined_macros = set()
        self.values = {}
        self.undefined = set()
        self.unknown = set()
        self.source_folder = None

    @classmethod
    def from_source_folder(cls, folder):
        table = cls()
        header_path = os.path.join(folder, cls.HEADER_NAME)
        module_path = os.path.join(folder, cls.MODULE_NAME)
        if not (os.path.isfile(header_path) and os.path.isfile(module_path)):
            return None
        table.source_folder = folder
        with open(header_path, encoding="latin-1") as header_file:
            table.read_header(header_file.read())
        with open(module_path, encoding="latin-1") as module_file:
            table.read_module(module_file.read())
        return table

    def read_header(self, text):
        for state, line in self._preprocess(text):
            match = re.match(r"\s*#\s*(define|undef)\s+(\w+)", line)
            if match and state is True:
                if match.group(1) == "define":
                    self.defined_macros.add(match.group(2))
                else:
                    self.defined_macros.discard(match.group(2))

    def read_module(self, text):
        seen_inactive = set()
        for state, line in self._preprocess(text):
            for match in self.CONSTANT_PATTERN.finditer(line):
                name, value_text = match.group(1), match.group(2)
                if state is True:
                    if value_text in self.BOOLEAN_LITERALS:
                        self.values[name] = self.BOOLEAN_LITERALS[value_text]
                        continue
                    try:
                        self.values[name] = int(value_text, 0)
                    except ValueError:
                        self.unknown.add(name)
                elif state is None:
                    self.unknown.add(name)
                else:
                    seen_inactive.add(name)
        self.unknown -= set(self.values)
        self.undefined = seen_inactive - set(self.values) - self.unknown

    def _preprocess(self, text):
        """Yield `(state, line)`; state is True (compiled), False (skipped) or None (cannot tell)."""
        text = re.sub(r"/\*.*?\*/", lambda match: "\n" * match.group(0).count("\n"), text, flags=re.DOTALL)
        # Each stack entry: [state of the enclosing block, state of this branch, a branch was taken]
        stack = []
        for raw_line in text.split("\n"):
            line = re.sub(r"//.*", "", raw_line)
            directive = re.match(r"\s*#\s*(ifdef|ifndef|if|elif|else|endif)\b(.*)", line)
            enclosing = stack[-1][1] if stack else True
            if directive is None:
                yield enclosing, line
                continue
            keyword, rest = directive.group(1), directive.group(2).strip()
            if keyword in ("ifdef", "ifndef", "if"):
                condition = self._condition(keyword, rest)
                stack.append([enclosing, self._combine(enclosing, condition), condition])
            elif keyword in ("elif", "else") and stack:
                outer, _, taken = stack[-1]
                condition = True if keyword == "else" else self._condition("if", rest)
                if taken is True:
                    branch = False
                elif taken is None:
                    branch = None if condition is not False else False
                else:
                    branch = condition
                stack[-1][1] = self._combine(outer, branch)
                if taken is False:
                    stack[-1][2] = condition
            elif keyword == "endif" and stack:
                stack.pop()

    @staticmethod
    def _combine(enclosing, condition):
        if enclosing is False or condition is False:
            return False
        if enclosing is None or condition is None:
            return None
        return True

    def _condition(self, keyword, rest):
        if keyword == "ifdef":
            return rest.split()[0] in self.defined_macros if rest else None
        if keyword == "ifndef":
            return rest.split()[0] not in self.defined_macros if rest else None
        expression = re.sub(r"defined\s*\(\s*(\w+)\s*\)|defined\s+(\w+)",
                            lambda match: str((match.group(1) or match.group(2)) in self.defined_macros), rest)
        expression = expression.replace("&&", " and ").replace("||", " or ")
        expression = re.sub(r"!(?!=)", " not ", expression)
        if not re.fullmatch(r"(?:\s|True|False|and|or|not|\(|\)|0|1)*", expression):
            return None
        try:
            return bool(eval(expression, {"__builtins__": {}}, {}))  # only True/False/and/or/not/0/1 reach here
        except Exception:
            return None

    def known_values(self):
        return {"app.%s" % name: (value, BASIS_CLIENT_SOURCE) for name, value in self.values.items()}

    def registered_names(self):
        """Every constant the module registers in some configuration."""
        return {"app.%s" % name for name in set(self.values) | self.undefined | self.unknown}

    def undefined_names(self):
        return {"app.%s" % name for name in self.undefined}


# ---------------------------------------------------------------------------------------------
# Python 2 source -> something Python 3 can run with the same meaning
# ---------------------------------------------------------------------------------------------

def expand_leading_tabs(source):
    """Python 2 treats a tab as "advance to the next multiple of 8"; Python 3 rejects the mix."""
    lines = []
    for line in source.split("\n"):
        stripped = line.lstrip(" \t")
        indentation = line[:len(line) - len(stripped)]
        lines.append(indentation.expandtabs(8) + stripped)
    return "\n".join(lines)


def fix_print_statement(source):
    def replace(match):
        arguments = match.group(2).rstrip()
        if arguments.endswith(","):
            arguments = arguments[:-1]
        return "%sprint(%s)" % (match.group(1), arguments)
    source = re.sub(r"^([ \t]*)print[ \t]+(?![(=])(.+)$", replace, source, flags=re.MULTILINE)
    return re.sub(r"^([ \t]*)print[ \t]*$", r"\1print()", source, flags=re.MULTILINE)


def fix_except_clause(source):
    return re.sub(r"\bexcept[ \t]+([\w.]+|\([^)\n]*\))[ \t]*,[ \t]*(\w+)[ \t]*:", r"except \1 as \2:", source)


def fix_raise_statement(source):
    return re.sub(r"^([ \t]*)raise[ \t]+([\w.]+)[ \t]*,[ \t]*(.+)$", r"\1raise \2(\3)", source, flags=re.MULTILINE)


def fix_not_equal_operator(source):
    return source.replace("<>", "!=")


def fix_long_integer_suffix(source):
    return re.sub(r"\b(\d+)[lL]\b", r"\1", source)


# Always applied: newer Python 3 versions parse `except KeyError, error:` without complaint, but
# as "catch either of the two", which is not what the Python 2 source means.
PYTHON2_MEANING_FIXES = (
    ("except-comma", fix_except_clause),
)

# Applied one by one, in this order, only while Python 3 still cannot parse the file.
PYTHON2_SOURCE_FIXES = (
    ("mixed-tabs", expand_leading_tabs),
    ("print-statement", fix_print_statement),
    ("raise-comma", fix_raise_statement),
    ("not-equal-operator", fix_not_equal_operator),
    ("long-integer-suffix", fix_long_integer_suffix),
)


def parse_python2_source(source, file_name):
    """Parse a script, applying Python 2 fixes where needed. Returns (tree, source, fixes used)."""
    applied = []
    for fix_name, fix in PYTHON2_MEANING_FIXES:
        fixed = fix(source)
        if fixed != source:
            source = fixed
            applied.append(fix_name)
    try:
        return ast.parse(source, file_name), source, applied
    except SyntaxError as first_error:
        last_error = first_error
    for fix_name, fix in PYTHON2_SOURCE_FIXES:
        fixed = fix(source)
        if fixed == source:
            continue
        source = fixed
        applied.append(fix_name)
        try:
            return ast.parse(source, file_name), source, applied
        except SyntaxError as error:
            last_error = error
    last_error.python2_fixes = applied
    raise last_error


class Python2SemanticsTransformer(ast.NodeTransformer):
    """Rewrites the syntax tree so Python 3 runs it like Python 2 and conditions get recorded.

    * `a / b` -> `__divide__(a, b)` (integer division on integers) and `a % b` -> `__modulo__(a, b)`
      (so `"%s" % symbol` is not swallowed by `str.__mod__`).
    * `mapping.has_key(key)` -> `key in mapping`.
    * every `if` / `while` / conditional expression / comprehension filter test is wrapped in
      `__branch__(lambda: <test>, line, "<source>")`, which records the branch taken.
    * duplicate keys in a dictionary literal are collected (the last one wins, as in Python 2).
    """

    HELPER_FOR_OPERATOR = {ast.Div: "__divide__", ast.Mod: "__modulo__"}

    def __init__(self, source):
        self.source = source
        self.duplicate_keys = []

    def _helper_call(self, helper_name, arguments, template):
        call = ast.Call(func=ast.Name(id=helper_name, ctx=ast.Load()), args=arguments, keywords=[])
        return ast.copy_location(call, template)

    def visit_BinOp(self, node):
        self.generic_visit(node)
        helper_name = self.HELPER_FOR_OPERATOR.get(type(node.op))
        if helper_name is None:
            return node
        return self._helper_call(helper_name, [node.left, node.right], node)

    def visit_AugAssign(self, node):
        self.generic_visit(node)
        helper_name = self.HELPER_FOR_OPERATOR.get(type(node.op))
        if helper_name is None or not isinstance(node.target, ast.Name):
            return node
        current = ast.copy_location(ast.Name(id=node.target.id, ctx=ast.Load()), node.target)
        value = self._helper_call(helper_name, [current, node.value], node)
        return ast.copy_location(ast.Assign(targets=[node.target], value=value), node)

    def visit_Call(self, node):
        self.generic_visit(node)
        function = node.func
        if isinstance(function, ast.Attribute) and function.attr == "has_key" and len(node.args) == 1:
            comparison = ast.Compare(left=node.args[0], ops=[ast.In()], comparators=[function.value])
            return ast.copy_location(comparison, node)
        return node

    def visit_Dict(self, node):
        seen = set()
        for key in node.keys:
            if isinstance(key, ast.Constant) and isinstance(key.value, str):
                if key.value in seen:
                    self.duplicate_keys.append((key.lineno, key.value))
                seen.add(key.value)
        self.generic_visit(node)
        return node

    def _wrap_test(self, test):
        condition = ast.get_source_segment(self.source, test) or ""
        condition = " ".join(condition.split())
        deferred = ast.Lambda(
            args=ast.arguments(posonlyargs=[], args=[], kwonlyargs=[], kw_defaults=[], defaults=[]), body=test)
        arguments = [deferred, ast.Constant(value=test.lineno), ast.Constant(value=condition)]
        return self._helper_call("__branch__", arguments, test)

    def visit_If(self, node):
        self.generic_visit(node)
        node.test = self._wrap_test(node.test)
        return node

    visit_While = visit_If
    visit_IfExp = visit_If

    def visit_comprehension(self, node):
        self.generic_visit(node)
        node.ifs = [self._wrap_test(test) for test in node.ifs]
        return node


# ---------------------------------------------------------------------------------------------
# Running one script
# ---------------------------------------------------------------------------------------------

class ScriptTimeout(Exception):
    pass


def symbolic_aware(function, name):
    """Wrap a builtin so a symbolic argument gives a symbolic call instead of a TypeError."""
    def wrapper(*arguments, **keywords):
        if any(isinstance(argument, Expression) for argument in arguments):
            return Expression.symbol(name)(*arguments, **keywords)
        return function(*arguments, **keywords)
    wrapper.__name__ = name
    return wrapper


def branch_helper(deferred_test, line, condition):
    """Runtime side of the `__branch__` wrapper: evaluate the test and record symbolic ones."""
    recorder = EvaluationRecorder.active()
    if recorder is None:
        return bool(deferred_test())
    decisions_before = len(recorder.pending_decisions)
    taken = bool(deferred_test())
    if len(recorder.pending_decisions) > decisions_before:
        recorder.record_branch(line, condition, taken)
    return taken


def divide_helper(left, right):
    """Python 2 `/`. Symbolic result: `//` when both sides are integers, `/` when one is a float.

    When the kind of a symbol is unknown the operator stays `/` and the file gets a warning,
    because the original would floor the result only if both sides were integers.
    """
    if isinstance(left, Expression) or isinstance(right, Expression):
        if is_known_integer(left) and is_known_integer(right):
            symbol = "//"
        else:
            symbol = "/"
            if not (is_known_float(left) or is_known_float(right)):
                recorder = EvaluationRecorder.active()
                if recorder is not None:
                    recorder.warn("bölmenin türü belirsiz (iki taraf da tamsayıysa aşağı yuvarlanır): %s / %s"
                                  % (render_operand(left), render_operand(right)), recorder.current_line())
        return Expression.operation(symbol, BINARY_OPERATORS["truediv"][1], (left, right))
    return python2_divide(left, right)


def modulo_helper(left, right):
    if isinstance(left, Expression) or contains_expression(right):
        return Expression.operation("%", BINARY_OPERATORS["mod"][1], (left, right))
    return left % right


class EvaluationEnvironment:
    """Everything shared by all scripts of a run: known values, locale keys, helper sources."""

    def __init__(self, locale_catalogue, known_values, undefined_flags, helper_sources, registered_flags=None):
        self.locale_catalogue = locale_catalogue
        self.known_values = known_values
        self.undefined_flags = undefined_flags
        self.helper_sources = helper_sources
        self.registered_flags = registered_flags


class ScriptEvaluation:
    """Result of evaluating one script: the `window` value (or the error) and the record."""

    def __init__(self, recorder):
        self.recorder = recorder
        self.window = None
        self.error = None
        self.source_encoding = None
        self.python2_fixes = []


class ScriptEvaluator:
    """Runs one layout script the way `PythonScriptLoader.LoadScriptFile` does, symbolically."""

    REMOVED_BUILTINS = ("open", "exec", "eval", "compile", "input", "breakpoint", "exit", "quit", "help")
    SYMBOLIC_AWARE_BUILTINS = ("int", "float", "str", "abs", "min", "max", "round", "len")

    def __init__(self, environment):
        self.environment = environment

    def evaluate(self, source_bytes, script_name):
        recorder = EvaluationRecorder(script_name, self.environment.known_values, self.environment.undefined_flags,
                                      self.environment.registered_flags)
        evaluation = ScriptEvaluation(recorder)
        try:
            source, evaluation.source_encoding = decode_source(source_bytes)
            tree, source, evaluation.python2_fixes = parse_python2_source(source, script_name)
            transformer = Python2SemanticsTransformer(source)
            tree = ast.fix_missing_locations(transformer.visit(tree))
            for line, key in transformer.duplicate_keys:
                recorder.warn("sözlükte yinelenen anahtar '%s' (sonuncusu geçerli)" % key, line)
            code = compile(tree, script_name, "exec")
            script_globals = self._script_globals(recorder)
            with recorder:
                run_with_timeout(code, script_globals, SCRIPT_TIMEOUT_SECONDS)
            if "window" not in script_globals:
                raise LookupError("betik 'window' değişkenini tanımlamıyor")
            evaluation.window = script_globals["window"]
        except BaseException as error:
            if isinstance(error, KeyboardInterrupt):
                raise
            evaluation.error = describe_error(error, script_name)
            evaluation.python2_fixes = getattr(error, "python2_fixes", evaluation.python2_fixes)
        return evaluation

    def _script_globals(self, recorder):
        modules = {}

        def module_for(name):
            if name not in modules:
                if name in LOCALE_MODULES:
                    modules[name] = LocaleModule(name, recorder, self.environment.locale_catalogue)
                elif name in self.environment.helper_sources:
                    modules[name] = self._helper_module(name, recorder, script_builtins)
                else:
                    modules[name] = SymbolicModule(name, recorder)
            return modules[name]

        def import_module(name, globals_=None, locals_=None, fromlist=(), level=0):
            root_name = name.split(".")[0]
            module = module_for(root_name)
            object.__setattr__(module, "_imported", True)
            if root_name not in recorder.imported_modules:
                recorder.imported_modules.append(root_name)
            return module

        script_builtins = dict(vars(builtins))
        for removed in self.REMOVED_BUILTINS:
            script_builtins.pop(removed, None)
        for name in self.SYMBOLIC_AWARE_BUILTINS:
            script_builtins[name] = symbolic_aware(getattr(builtins, name), name)
        script_builtins.update({
            "__import__": import_module,
            "print": lambda *values, **options: recorder.printed_lines.append(" ".join(map(str, values))),
            # Python 2 names.
            "xrange": range, "unicode": str, "basestring": str, "long": int,
            "map": lambda *arguments: list(map(*arguments)),
            "filter": lambda *arguments: list(filter(*arguments)),
            "zip": lambda *arguments: list(zip(*arguments)),
            "__branch__": branch_helper, "__divide__": divide_helper, "__modulo__": modulo_helper,
        })
        # The original sandbox makes these modules reachable without an import statement.
        for name in SANDBOX_ALLOWED_MODULES:
            script_builtins[name] = module_for(name)
        locale_path = self.environment.locale_catalogue.locale_path
        return {
            "__builtins__": script_builtins,
            "__name__": "uiscript",
            # Same entries as PythonScriptLoader.ScriptDictionary.
            "SCREEN_WIDTH": Expression.symbol("SCREEN_WIDTH", is_integer=True),
            "SCREEN_HEIGHT": Expression.symbol("SCREEN_HEIGHT", is_integer=True),
            "PLAYER_NAME_MAX_LEN": Expression.symbol("chr.CHARACTER_NAME_MAX_LEN"),
            "DRAGON_SOUL_EQUIPMENT_SLOT_START": Expression.symbol("player.DRAGON_SOUL_EQUIPMENT_SLOT_START"),
            "LOCALE_PATH": locale_path,
        }

    def _helper_module(self, name, recorder, script_builtins):
        """Run a pure Python helper module of the client (same transformations as a script)."""
        namespace = {"__builtins__": script_builtins, "__name__": name}
        source = self.environment.helper_sources[name]
        tree, source, _ = parse_python2_source(source, name + ".py")
        tree = ast.fix_missing_locations(Python2SemanticsTransformer(source).visit(tree))
        exec(compile(tree, name + ".py", "exec"), namespace)
        return HelperModule(name, namespace)


def run_with_timeout(code, script_globals, seconds):
    """Execute compiled script code; give up if it loops for too long (where signals exist)."""
    if not hasattr(signal, "SIGALRM"):
        exec(code, script_globals)
        return

    def on_alarm(signal_number, frame):
        raise ScriptTimeout("betik %d saniyede bitmedi" % seconds)

    previous_handler = signal.signal(signal.SIGALRM, on_alarm)
    signal.alarm(seconds)
    try:
        exec(code, script_globals)
    finally:
        signal.alarm(0)
        signal.signal(signal.SIGALRM, previous_handler)


def is_korean_text(text):
    """True when every non-ASCII character is Hangul or Korean punctuation."""
    return all(character.isascii() or "\uac00" <= character <= "\ud7a3" or "\u3000" <= character <= "\u318f"
               for character in text)


def decode_source(source_bytes):
    """Decode a script. Returns (text, encoding name).

    The files carry no encoding mark. UTF-8 is tried first; then Korean (cp949, left over from
    the original developer: comments and placeholder texts) but only if the result is purely
    Hangul; otherwise the Turkish client code page (cp1254).
    """
    if source_bytes.startswith(b"\xef\xbb\xbf"):
        source_bytes = source_bytes[3:]
    try:
        return normalize_newlines(source_bytes.decode("utf-8")), "utf-8"
    except UnicodeDecodeError:
        pass
    try:
        korean = source_bytes.decode("cp949")
        if is_korean_text(korean):
            return normalize_newlines(korean), "cp949"
    except UnicodeDecodeError:
        pass
    try:
        return normalize_newlines(source_bytes.decode("cp1254")), "cp1254"
    except UnicodeDecodeError:
        return normalize_newlines(source_bytes.decode("latin-1")), "latin-1"


def normalize_newlines(text):
    return text.replace("\r\n", "\n").replace("\r", "\n")


def strip_classes_before_first_function(source):
    """`utils.py` starts with the `Sandbox` class (Python 2 `exec` statements); keep the helpers."""
    match = re.search(r"^def ", source, re.MULTILINE)
    return source[match.start():] if match else ""


def describe_error(error, script_name):
    """Error type, message and the script line it happened on."""
    line = 0
    if isinstance(error, SyntaxError):
        line = error.lineno or 0
    else:
        traceback = error.__traceback__
        while traceback is not None:
            if traceback.tb_frame.f_code.co_filename == script_name:
                line = traceback.tb_lineno
            traceback = traceback.tb_next
    message = error.msg if isinstance(error, SyntaxError) else str(error)
    return {"type": type(error).__name__, "message": message, "line": line}


# ---------------------------------------------------------------------------------------------
# JSON serialisation
# ---------------------------------------------------------------------------------------------

class DumpSerializer:
    """Turns the evaluated `window` value into JSON data, keeping keys and order untouched."""

    def __init__(self, recorder):
        self.recorder = recorder

    def serialize(self, value, depth=0):
        if depth > MAXIMUM_SERIALIZATION_DEPTH:
            self.recorder.warn("çok derin ya da kendine başvuran yapı kesildi")
            return {"unsupported": "maximum depth"}
        if isinstance(value, Expression):
            return self._expression(value, depth)
        if value is None or isinstance(value, (bool, int, str)):
            return value
        if isinstance(value, float):
            return value if math.isfinite(value) else {"unsupported": repr(value)}
        if isinstance(value, dict):
            return {self._key(key): self.serialize(element, depth + 1) for key, element in value.items()}
        if isinstance(value, (tuple, list)):
            return [self.serialize(element, depth + 1) for element in value]
        self.recorder.warn("JSON'a çevrilemeyen değer: %s" % type(value).__name__)
        return {"unsupported": repr(value)}

    def _key(self, key):
        if isinstance(key, str):
            return key
        self.recorder.warn("metin olmayan sözlük anahtarı metne çevrildi: %r" % (key,))
        return key.text if isinstance(key, Expression) else str(key)

    def _expression(self, expression, depth):
        kind, payload = expression.kind, expression.payload
        if kind == "symbol":
            self.recorder.symbol_counts[payload] += 1
            return {"symbol": payload}
        if kind == "locale":
            self.recorder.locale_counts[payload] += 1
            return {"locale": payload[1], "module": payload[0]}
        if kind == "call":
            function, arguments, keywords = payload
            node = {"call": function.text, "arguments": [self.serialize(argument, depth + 1) for argument in arguments]}
            if keywords:
                node["keywords"] = {name: self.serialize(value, depth + 1) for name, value in keywords.items()}
            if function.kind == "symbol":
                self.recorder.call_counts[function.payload] += 1
                self.recorder.symbol_counts[function.payload] += 1
            else:
                node["function"] = self.serialize(function, depth + 1)
            node["expression"] = expression.text
            return node
        if kind == "attribute":
            return {"attribute": payload[1], "of": self.serialize(payload[0], depth + 1), "expression": expression.text}
        if kind == "index":
            return {"index": self.serialize(payload[1], depth + 1), "of": self.serialize(payload[0], depth + 1),
                    "expression": expression.text}
        operator_symbol, operands = payload
        node = {"expression": expression.text, "operator": operator_symbol,
                "operands": [self.serialize(operand, depth + 1) for operand in operands]}
        form = linear_form(expression)
        if form is not None:
            node["linear"] = {
                "terms": {name: plain_number(coefficient) for name, coefficient in form.items()
                          if name is not None and coefficient != 0},
                "constant": plain_number(form.get(None, Fraction(0))),
            }
        return node


def plain_number(fraction):
    return int(fraction) if fraction.denominator == 1 else float(fraction)


def walk_elements(node):
    """Yield every dictionary of a serialised window tree (the window itself and all descendants)."""
    if isinstance(node, dict):
        yield node
        for value in node.values():
            yield from walk_elements(value)
    elif isinstance(node, list):
        for value in node:
            yield from walk_elements(value)


def collect_non_ascii_texts(node):
    """Every string of a serialised window that has a non-ASCII character."""
    if isinstance(node, str):
        return [] if node.isascii() else [node]
    children = list(node.items()) if isinstance(node, dict) else node if isinstance(node, list) else []
    texts = []
    for child in children:
        for part in (child if isinstance(child, tuple) else (child,)):
            texts += collect_non_ascii_texts(part)
    return texts


EXPRESSION_NODE_KEYS = ({"symbol"}, {"locale", "module"})


def is_expression_node(node):
    """True for the JSON objects this tool produced for symbolic values (not layout elements)."""
    keys = set(node)
    return keys in EXPRESSION_NODE_KEYS or "expression" in keys and bool(keys & {"operator", "call", "attribute", "index"})


def collect_statistics(window):
    """Count `type` values and dictionary keys of the layout elements in a serialised window."""
    type_counts = collections.Counter()
    key_counts = collections.Counter()

    def visit(node):
        if isinstance(node, list):
            for value in node:
                visit(value)
        elif isinstance(node, dict) and not is_expression_node(node):
            element_type = node.get("type")
            if isinstance(element_type, str):
                type_counts[element_type] += 1
            for key, value in node.items():
                key_counts[key] += 1
                visit(value)

    visit(window)
    return type_counts, key_counts


# ---------------------------------------------------------------------------------------------
# Reading the packs (through hyunasf-tools)
# ---------------------------------------------------------------------------------------------

class PackToolError(Exception):
    pass


class PackTool:
    """Thin wrapper around `hyunasf-tools pack list / extract` (the only pack reader)."""

    def __init__(self, binary_path, repository_root, pack_folder=None):
        self.binary_path = binary_path
        self.repository_root = repository_root
        self.pack_folder = pack_folder

    def _run(self, arguments):
        command = [self.binary_path, "pack"] + arguments + ["--format", "json", "--repository", self.repository_root]
        if self.pack_folder:
            command += ["--pack-dir", self.pack_folder]
        try:
            completed = subprocess.run(command, capture_output=True, text=True, cwd=self.repository_root)
        except OSError as error:
            raise PackToolError("%s çalıştırılamadı: %s" % (self.binary_path, error))
        if completed.returncode != 0:
            raise PackToolError(completed.stderr.strip() or "hyunasf-tools hata kodu %d" % completed.returncode)
        return json.loads(completed.stdout)

    def list_paths(self, pattern):
        """Paths matching a pattern, in pack order, without duplicates."""
        listing = self._run(["list", "--filter", pattern])
        return list(collections.OrderedDict.fromkeys(entry["path"] for entry in listing["files"]))

    def extract(self, pack_path, output_path):
        """Extract one file (client search order); returns the name of the pack it came from."""
        os.makedirs(os.path.dirname(output_path), exist_ok=True)
        return self._run(["extract", pack_path, "--output", output_path]).get("pack", "")

    def read(self, pack_path, work_folder):
        """Content of a pack file as bytes, or None when no pack has it."""
        output_path = os.path.join(work_folder, pack_path.replace(":", "_"))
        try:
            self.extract(pack_path, output_path)
        except PackToolError:
            return None
        with open(output_path, "rb") as extracted:
            return extracted.read()


class FolderSource:
    """Already extracted scripts in a folder (same relative paths as in the packs)."""

    def __init__(self, folder):
        self.folder = folder

    def list_paths(self, pattern):
        paths = []
        for directory, _, file_names in os.walk(self.folder):
            for file_name in file_names:
                relative = os.path.relpath(os.path.join(directory, file_name), self.folder).replace(os.sep, "/")
                if fnmatch.fnmatchcase(relative.lower(), pattern.lower()):
                    paths.append(relative)
        return sorted(paths)

    def read(self, pack_path, work_folder):
        path = os.path.join(self.folder, pack_path)
        if not os.path.isfile(path):
            return None
        with open(path, "rb") as source_file:
            return source_file.read()


# ---------------------------------------------------------------------------------------------
# Report
# ---------------------------------------------------------------------------------------------

def output_relative_path(pack_path):
    """`uiscript/x.py` -> `x.json`; scripts from other folders keep their folder to avoid clashes."""
    stem = pack_path[:-3] if pack_path.lower().endswith(".py") else pack_path
    if stem.lower().startswith("uiscript/"):
        stem = stem[len("uiscript/"):]
    return stem + ".json"


def markdown_cell(text):
    return str(text).replace("|", "\\|").replace("\n", " ")


def markdown_table(headers, rows):
    lines = ["| " + " | ".join(headers) + " |", "|" + "|".join("---" for _ in headers) + "|"]
    lines += ["| " + " | ".join(markdown_cell(cell) for cell in row) + " |" for row in rows]
    return lines


class RunSummary:
    """Totals over all scripts of a run; turned into `_report.md` and `_index.json`."""

    def __init__(self):
        self.files = []
        self.type_counts = collections.Counter()
        self.type_files = collections.defaultdict(set)
        self.key_counts = collections.Counter()
        self.symbol_counts = collections.Counter()
        self.symbol_files = collections.defaultdict(set)
        self.call_counts = collections.Counter()
        self.module_files = collections.defaultdict(set)
        self.implicit_module_files = collections.defaultdict(set)
        self.locale_files = collections.defaultdict(set)
        self.path_constants = {}
        self.non_ascii_texts = []

    def add(self, pack_path, pack_name, evaluation, document):
        recorder = evaluation.recorder
        entry = {
            "path": pack_path,
            "pack": pack_name,
            "status": "failed" if evaluation.error else "ok",
            "output": None if evaluation.error else output_relative_path(pack_path),
            "error": evaluation.error,
            "encoding": evaluation.source_encoding,
            "python2_fixes": evaluation.python2_fixes,
            "branches": list(recorder.branches.values()),
            "loose_decisions": list(recorder.loose_decisions.values()),
            "warnings": recorder.warnings,
            "module_assignments": recorder.module_assignments,
        }
        self.files.append(entry)
        for module in recorder.imported_modules:
            self.module_files[module].add(pack_path)
        for module in recorder.implicit_modules:
            self.module_files[module].add(pack_path)
            self.implicit_module_files[module].add(pack_path)
        if document is None:
            return
        type_counts, key_counts = collect_statistics(document["window"])
        self.type_counts.update(type_counts)
        self.key_counts.update(key_counts)
        for element_type in type_counts:
            self.type_files[element_type].add(pack_path)
        self.symbol_counts.update(recorder.symbol_counts)
        self.call_counts.update(recorder.call_counts)
        for symbol in recorder.symbol_counts:
            self.symbol_files[symbol].add(pack_path)
        for locale_key in document["locale_keys"]:
            self.locale_files[(locale_key["module"], locale_key["key"])].add(pack_path)
        self.path_constants.update(recorder.path_constants)
        texts = sorted(set(collect_non_ascii_texts(document["window"])))
        if texts:
            self.non_ascii_texts.append((pack_path, evaluation.source_encoding, texts))

    def counts(self):
        succeeded = sum(1 for entry in self.files if entry["status"] == "ok")
        return {"total": len(self.files), "evaluated": succeeded, "failed": len(self.files) - succeeded}


def decision_basis_label(basis):
    return {
        BASIS_OVERRIDE: "--define ile verildi",
        BASIS_CLIENT_SOURCE: "client kaynağından",
        BASIS_ASSUMED: "VARSAYIM (doğru sayıldı)",
        BASIS_ASSUMED_UNDEFINED: "VARSAYIM (doğru sayıldı; client kaynağında bu derlemede tanımsız)",
        BASIS_ASSUMED_ABSENT: "VARSAYIM (doğru sayıldı; client kaynağında böyle bir app sabiti hiç yok, "
                              "gerçek client'ta bu satır AttributeError verir)",
    }[basis]


def build_report(summary, locale_catalogue, flag_table, options):
    """The Markdown report (Turkish, for people)."""
    counts = summary.counts()
    lines = ["# uiscript dökümü raporu", ""]
    lines += [
        "Üreten: `tools/client-ui/dump-uiscript.py` (elle düzenleme; araç yeniden yazar).", "",
        "## Özet", "",
        "* Betik sayısı: **%d**; değerlendirilen: **%d**; değerlendirilemeyen: **%d**"
        % (counts["total"], counts["evaluated"], counts["failed"]),
    ]
    by_folder = collections.Counter(os.path.dirname(entry["path"]) for entry in summary.files)
    failed_by_folder = collections.Counter(
        os.path.dirname(entry["path"]) for entry in summary.files if entry["status"] == "failed")
    for folder, count in sorted(by_folder.items()):
        lines.append("  * `%s/`: %d betik, %d hata" % (folder, count, failed_by_folder.get(folder, 0)))
    lines.append("* Dil: `%s`; `uiScriptLocale.LOCALE_UISCRIPT_PATH` = `%s`"
                 % (locale_catalogue.locale_name, locale_catalogue.path_constants["LOCALE_UISCRIPT_PATH"]))
    if flag_table is not None:
        lines.append("* Bayrak kaynağı: client kaynağı `%s` (%d `app.*` sabiti okundu, %d tanesi bu derlemede tanımsız)"
                     % (options["client_source_label"], len(flag_table.values), len(flag_table.undefined)))
    else:
        lines.append("* Bayrak kaynağı: **yok** (client kaynağı bulunamadı ya da kapatıldı); bütün sembolik koşullar doğru sayıldı")
    if options["overrides"]:
        lines.append("* `--define`: " + ", ".join("`%s=%r`" % item for item in sorted(options["overrides"].items())))
    lines.append("* Yüklenen dil dosyaları: " + ", ".join("`%s`" % path for path in locale_catalogue.loaded_files))
    if locale_catalogue.missing_files:
        lines.append("* Bulunamayan dil dosyaları: " + ", ".join("`%s`" % path for path in locale_catalogue.missing_files))
    lines.append("")

    lines += ["## Değerlendirilemeyen dosyalar", ""]
    failed = [entry for entry in summary.files if entry["status"] == "failed"]
    if failed:
        rows = [(("`%s`" % entry["path"]), entry["error"]["type"], entry["error"]["line"] or "-", entry["error"]["message"])
                for entry in failed]
        lines += markdown_table(("Dosya", "Hata türü", "Satır", "İleti"), rows)
    else:
        lines.append("Yok.")
    lines.append("")

    lines += ["## Python 3 ile doğrudan ayrışmayan dosyalar", ""]
    fixed = [entry for entry in summary.files if entry["python2_fixes"]]
    unparsed = [entry for entry in failed if entry["error"]["type"] in ("SyntaxError", "TabError", "IndentationError")]
    if fixed or unparsed:
        rows = [("`%s`" % entry["path"], ", ".join(entry["python2_fixes"]) or "-",
                 "çözüldü" if entry["status"] == "ok" else "çözülemedi: " + entry["error"]["message"])
                for entry in fixed + [entry for entry in unparsed if entry not in fixed]]
        lines += markdown_table(("Dosya", "Uygulanan ön dönüşüm", "Sonuç"), rows)
    else:
        lines.append("Yok; bütün dosyalar ön dönüşümsüz ayrıştı.")
    lines += ["", "Not: bölme ve `%` her dosyada Python 2 anlamıyla çalıştırılır (tamsayı / tamsayı aşağı yuvarlanır).", ""]

    lines += ["## Kullanılan `type` değerleri", ""]
    rows = [("`%s`" % element_type, count, len(summary.type_files[element_type]))
            for element_type, count in sorted(summary.type_counts.items(), key=lambda item: (-item[1], item[0]))]
    lines += markdown_table(("type", "Kaç kez", "Kaç dosyada"), rows)
    lines.append("")

    lines += ["## Kullanılan sözlük anahtarları", ""]
    rows = [("`%s`" % key, count) for key, count in sorted(summary.key_counts.items(), key=lambda item: (-item[1], item[0]))]
    lines += markdown_table(("Anahtar", "Kaç kez"), rows)
    lines.append("")

    lines += ["## Modüller", ""]
    rows = []
    for module, files in sorted(summary.module_files.items(), key=lambda item: (-len(item[1]), item[0])):
        if module in LOCALE_MODULES:
            kind = "dil modülü (anahtar olarak bırakılır)"
        elif module in options["helper_modules"]:
            kind = "client'ın saf Python yardımcı modülü (gerçek işlevleri çalıştırıldı)"
        else:
            kind = "sembolik (C++ modülü)"
        rows.append(("`%s`" % module, len(files), len(summary.implicit_module_files.get(module, ())), kind))
    lines += markdown_table(("Modül", "Kaç dosyada", "import etmeden kullanan dosya", "Ele alınışı"), rows)
    lines.append("")

    lines += ["## Dökümde kalan semboller", ""]
    rows = [("`%s`" % symbol, count, len(summary.symbol_files[symbol]),
             "çağrı" if symbol in summary.call_counts else "")
            for symbol, count in sorted(summary.symbol_counts.items(), key=lambda item: (-item[1], item[0]))]
    lines += markdown_table(("Sembol", "Kaç kez", "Kaç dosyada", "Not"), rows) if rows else ["Yok."]
    lines.append("")
    assignments = [(entry["path"], assignment) for entry in summary.files for assignment in entry["module_assignments"]]
    if assignments:
        lines += ["Betiğin kendi atadığı modül sabitleri (atanan değer kullanılır):", ""]
        lines += ["* `%s:%d`: `%s = %s`" % (path, assignment["line"], assignment["name"], assignment["value"])
                  for path, assignment in assignments]
        lines.append("")

    lines += ["## Koşullu dallar (sembol içeren koşullar)", ""]
    rows = []
    assumed = collections.defaultdict(set)
    for entry in summary.files:
        for branch in entry["branches"]:
            decisions = "; ".join("`%s` = %s (%s)" % (decision["expression"], "doğru" if decision["value"] else "yanlış",
                                                      decision_basis_label(decision["basis"]))
                                  for decision in branch["decisions"])
            rows.append(("`%s:%d`" % (entry["path"], branch["line"]), "`%s`" % branch["condition"],
                         "doğru dalı" if branch["taken"] else "yanlış / else dalı", decisions))
            for decision in branch["decisions"]:
                if decision["basis"] in ASSUMED_BASES:
                    assumed[(decision["expression"], decision["basis"])].add(entry["path"])
        for decision in entry["loose_decisions"]:
            rows.append(("`%s:%d`" % (entry["path"], decision["line"]), "`%s` (if dışında)" % decision["expression"],
                         "doğru" if decision["value"] else "yanlış",
                         decision_basis_label(decision["basis"])))
            if decision["basis"] in ASSUMED_BASES:
                assumed[(decision["expression"], decision["basis"])].add(entry["path"])
    lines += markdown_table(("Yer", "Koşul", "Alınan dal", "Karar"), rows) if rows else ["Yok."]
    lines.append("")
    lines += ["### Değeri bilinmeyip doğru sayılan koşullar", ""]
    if assumed:
        rows = [("`%s`" % expression, decision_basis_label(basis), ", ".join("`%s`" % path for path in sorted(files)))
                for (expression, basis), files in sorted(assumed.items())]
        lines += markdown_table(("İfade", "Neden", "Dosyalar"), rows)
    else:
        lines.append("Yok; bütün sembolik koşulların değeri biliniyordu.")
    lines.append("")

    lines += ["## Locale anahtarları", ""]
    statuses = {key: locale_catalogue.key_status(*key) for key in summary.locale_files}
    status_counts = collections.Counter(status["status"] for status in statuses.values())
    lines.append("Kullanılan anahtar: %d; dil dosyasında bulunan: %d; `localeInfo` takma adıyla bulunan: %d; "
                 "yalnız modül kodunda atanan: %d; **bulunamayan: %d**"
                 % (len(statuses), status_counts["found"], status_counts["alias"], status_counts["code"],
                    status_counts["missing"]))
    lines.append("")
    for status_name, title in (("missing", "Bulunamayan anahtarlar"),
                               ("code", "Dil dosyasında olmayıp modül kodunda atanan adlar"),
                               ("alias", "`uiScriptLocale` içinde `localeInfo` anahtarına takma ad olanlar")):
        selected = sorted(key for key, status in statuses.items() if status["status"] == status_name)
        lines += ["### %s" % title, ""]
        if not selected:
            lines += ["Yok.", ""]
            continue
        rows = [("`%s.%s`" % key, statuses[key].get("alias_of", "") and "`%s`" % statuses[key]["alias_of"],
                 ", ".join("`%s`" % path for path in sorted(summary.locale_files[key]))) for key in selected]
        lines += markdown_table(("Anahtar", "Takma adı olduğu anahtar", "Dosyalar"), rows)
        lines.append("")

    lines += ["## Çözülen yol sabitleri", "",
              "Bunlar çeviri değil yol olduğu için gerçek değerleriyle yazıldı (`root/uiscriptlocale.py` ile aynı hesap).", ""]
    rows = [("`%s`" % name, "`%s`" % value) for name, value in sorted(summary.path_constants.items())]
    lines += markdown_table(("Ad", "Değer"), rows) if rows else ["Yok."]
    lines.append("")

    lines += ["## Uyarılar", ""]
    rows = [("`%s:%d`" % (entry["path"], warning["line"]), warning["message"])
            for entry in summary.files for warning in entry["warnings"]]
    lines += markdown_table(("Yer", "Uyarı"), rows) if rows else ["Yok."]
    lines.append("")
    lines += ["## Kaynak kodlamaları", "",
              "Dosyalarda kodlama işareti yok; UTF-8 değilse önce Korece (cp949, yalnız sonuç tümüyle Hangul ise), "
              "sonra Türkçe (cp1254) denenir. Dökümdeki ASCII dışı metinler aşağıda; yanlış çözülen varsa buradan görülür.", ""]
    encoding_counts = collections.Counter(entry["encoding"] for entry in summary.files if entry["encoding"])
    lines.append("Kodlamalar: " + ", ".join("%s: %d dosya" % item for item in sorted(encoding_counts.items())))
    lines.append("")
    rows = [("`%s`" % path, encoding, "; ".join(texts)) for path, encoding, texts in summary.non_ascii_texts]
    lines += markdown_table(("Dosya", "Kodlama", "ASCII dışı metinler"), rows) if rows else ["Dökümde ASCII dışı metin yok."]
    lines.append("")
    return "\n".join(lines)


# ---------------------------------------------------------------------------------------------
# Command line
# ---------------------------------------------------------------------------------------------

def find_repository_root():
    """The repository is two folders above this file (`tools/client-ui/`)."""
    return os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


def parse_define(text):
    """`NAME=VALUE` -> (name, value); value is an integer, a float or a string."""
    if "=" not in text:
        raise argparse.ArgumentTypeError("AD=DEĞER biçiminde olmalı: %s" % text)
    name, value_text = text.split("=", 1)
    for convert in (lambda item: int(item, 0), float):
        try:
            return name.strip(), convert(value_text)
        except ValueError:
            continue
    return name.strip(), value_text


def build_argument_parser(repository_root):
    parser = argparse.ArgumentParser(
        description="Orijinal client'ın arayüz yerleşim betiklerini (uiscript/*.py) gerçek Python ile bir kez "
                    "değerlendirip dosya başına nötr bir JSON dökümü yazar.",
        epilog="Örnek: tools/client-ui/dump-uiscript.py --include 'uiscript/inventory*.py' --output build/tmp/dump",
        formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--output", metavar="KLASÖR", default=os.path.join(repository_root, "build", "uiscript-dump"),
                        help="Çıktı klasörü (varsayılan: build/uiscript-dump)")
    parser.add_argument("--include", metavar="KALIP", action="append",
                        help="Paket yolu kalıbı; birden çok verilebilir (varsayılan: uiscript/*.py, "
                             "locale/common/ui/*.py, locale/<dil>/ui/*.py)")
    parser.add_argument("--locale", metavar="DİL", default="tr", help="Dil klasörü (varsayılan: tr)")
    parser.add_argument("--define", metavar="AD=DEĞER", action="append", type=parse_define, default=[],
                        help="Koşullarda kullanılacak bilinen değer (ör. app.ENABLE_X=0, SCREEN_WIDTH=800). "
                             "Yalnız koşulları etkiler; dökümdeki ifadeler sembolik kalır")
    parser.add_argument("--client-source", metavar="KLASÖR",
                        default=os.path.join(repository_root, "extern", "Source", "Gelismis_Nidavelir2", "Client Src",
                                             "Client Src", "Client", "UserInterface"),
                        help="Client'ın UserInterface kaynak klasörü (bayrak değerleri için; salt okunur)")
    parser.add_argument("--no-client-source", action="store_true",
                        help="Bayrakları client kaynağından okuma; bütün sembolik koşulları doğru say")
    parser.add_argument("--tools-binary", metavar="DOSYA",
                        default=os.path.join(repository_root, "build", "release", "hyunasf-tools"),
                        help="hyunasf-tools ikilisi (paket okuma için)")
    parser.add_argument("--pack-dir", metavar="KLASÖR", help="Paket klasörü (verilmezse hyunasf-tools varsayılanı)")
    parser.add_argument("--source-dir", metavar="KLASÖR",
                        help="Paketler yerine önceden çıkarılmış dosyaları kullan (paketteki yollarla aynı düzen)")
    parser.add_argument("--keep-sources", metavar="KLASÖR", help="Paketten çıkarılan betikleri bu klasörde bırak")
    parser.add_argument("--quiet", action="store_true", help="Özet satırlarını yazma")
    return parser


def build_environment(source, work_folder, locale_name, flag_table, overrides):
    """Load locale keys, helper modules and known values for a run."""
    known_values = flag_table.known_values() if flag_table is not None else {}
    undefined_flags = flag_table.undefined_names() if flag_table is not None else set()
    known_values.update({name: (value, BASIS_OVERRIDE) for name, value in overrides.items()})
    # Unknown means "assume true", same as every other symbolic condition.
    use_common_locale_folder = bool(known_values.get("app.ENABLE_LOCALE_COMMON", (1, BASIS_ASSUMED))[0])
    catalogue = LocaleCatalogue(locale_name, use_common_locale_folder)
    for template, module in LocaleCatalogue.LOCALE_FILES:
        pack_path = template.format(locale=locale_name)
        content = source.read(pack_path, work_folder)
        if content is None:
            catalogue.missing_files.append(pack_path)
        else:
            catalogue.add_locale_file(pack_path, module, content)
    for module, file_name in LocaleCatalogue.MODULE_SOURCES.items():
        content = source.read(file_name, work_folder)
        if content is not None:
            catalogue.add_module_source(module, decode_source(content)[0])
    helper_sources = {}
    utilities = source.read("utils.py", work_folder)
    if utilities is not None:
        helper_sources["utils"] = strip_classes_before_first_function(decode_source(utilities)[0])
    registered_flags = flag_table.registered_names() if flag_table is not None else None
    return EvaluationEnvironment(catalogue, known_values, undefined_flags, helper_sources, registered_flags)


def build_document(pack_path, pack_name, evaluation, locale_catalogue):
    """The JSON document written for one successfully evaluated script."""
    recorder = evaluation.recorder
    window = DumpSerializer(recorder).serialize(evaluation.window)
    locale_keys = []
    for (module, key), count in sorted(recorder.locale_counts.items()):
        status = locale_catalogue.key_status(module, key)
        locale_keys.append(dict({"module": module, "key": key, "count": count}, **status))
    return {
        "format": DUMP_FORMAT,
        "source": {"path": pack_path, "pack": pack_name, "encoding": evaluation.source_encoding,
                   "python2_fixes": evaluation.python2_fixes},
        "window": window,
        "branches": list(recorder.branches.values()),
        "loose_decisions": list(recorder.loose_decisions.values()),
        "modules": sorted(set(recorder.imported_modules) | set(recorder.implicit_modules)),
        "symbols": sorted(recorder.symbol_counts),
        "locale_keys": locale_keys,
        "path_constants": dict(sorted(recorder.path_constants.items())),
        "module_assignments": recorder.module_assignments,
        "warnings": recorder.warnings,
    }


def write_json(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as output_file:
        json.dump(data, output_file, ensure_ascii=False, indent=1)
        output_file.write("\n")


def remove_stale_outputs(output_folder, current_outputs):
    """Delete dump files a previous run wrote for scripts that are no longer produced."""
    index_path = os.path.join(output_folder, INDEX_FILE_NAME)
    if not os.path.isfile(index_path):
        return
    try:
        with open(index_path, encoding="utf-8") as index_file:
            previous = json.load(index_file)
    except (OSError, ValueError):
        return
    for entry in previous.get("files", []):
        relative = entry.get("output")
        if relative and relative not in current_outputs and not os.path.isabs(relative) and ".." not in relative:
            stale_path = os.path.join(output_folder, relative)
            if os.path.isfile(stale_path):
                os.remove(stale_path)


def run(arguments, repository_root):
    output_folder = os.path.abspath(arguments.output)
    if os.path.commonpath([output_folder, os.path.join(repository_root, "extern")]) == os.path.join(repository_root, "extern"):
        raise SystemExit("hata: çıktı klasörü extern/ altında olamaz")
    overrides = dict(arguments.define)
    flag_table = None
    if not arguments.no_client_source:
        flag_table = ClientFlagTable.from_source_folder(arguments.client_source)
    patterns = arguments.include or ["uiscript/*.py", "locale/common/ui/*.py", "locale/%s/ui/*.py" % arguments.locale]

    work_folder = arguments.keep_sources or tempfile.mkdtemp(prefix="hyunasf-uiscript-")
    try:
        if arguments.source_dir:
            source = FolderSource(arguments.source_dir)
        else:
            if not os.path.isfile(arguments.tools_binary):
                raise SystemExit("hata: %s yok. Önce derleyin: (src/ içinde) cargo build --release -p hyunasf-tools"
                                 % arguments.tools_binary)
            source = PackTool(arguments.tools_binary, repository_root, arguments.pack_dir)
        try:
            pack_paths = []
            for pattern in patterns:
                for pack_path in source.list_paths(pattern):
                    if pack_path not in pack_paths:
                        pack_paths.append(pack_path)
            environment = build_environment(source, work_folder, arguments.locale, flag_table, overrides)
        except PackToolError as error:
            raise SystemExit("hata: %s" % error)
        if not pack_paths:
            raise SystemExit("hata: kalıplara uyan betik yok: %s" % ", ".join(patterns))

        evaluator = ScriptEvaluator(environment)
        summary = RunSummary()
        documents = {}
        for pack_path in sorted(pack_paths):
            pack_name = ""
            if isinstance(source, PackTool):
                try:
                    pack_name = source.extract(pack_path, os.path.join(work_folder, pack_path))
                except PackToolError as error:
                    evaluation = ScriptEvaluation(EvaluationRecorder(pack_path, {}, set()))
                    evaluation.error = {"type": "PackToolError", "message": str(error), "line": 0}
                    summary.add(pack_path, pack_name, evaluation, None)
                    continue
            content = source.read(pack_path, work_folder) if isinstance(source, FolderSource) else None
            if content is None:
                with open(os.path.join(work_folder, pack_path), "rb") as script_file:
                    content = script_file.read()
            evaluation = evaluator.evaluate(content, pack_path)
            document = None
            if evaluation.error is None:
                try:
                    document = build_document(pack_path, pack_name, evaluation, environment.locale_catalogue)
                except Exception as error:  # a value that cannot be serialised must not stop the run
                    evaluation.error = {"type": type(error).__name__, "message": str(error), "line": 0}
            if document is not None:
                documents[output_relative_path(pack_path)] = document
            summary.add(pack_path, pack_name, evaluation, document)

        os.makedirs(output_folder, exist_ok=True)
        remove_stale_outputs(output_folder, set(documents))
        for relative_path, document in documents.items():
            write_json(os.path.join(output_folder, relative_path), document)

        client_source_label = os.path.relpath(arguments.client_source, repository_root) if flag_table else ""
        options = {"overrides": overrides, "client_source_label": client_source_label,
                   "helper_modules": sorted(environment.helper_sources)}
        report = build_report(summary, environment.locale_catalogue, flag_table, options)
        with open(os.path.join(output_folder, REPORT_FILE_NAME), "w", encoding="utf-8") as report_file:
            report_file.write(report + "\n")
        index = {
            "format": DUMP_FORMAT,
            "locale": arguments.locale,
            "counts": summary.counts(),
            "flag_source": client_source_label or None,
            "overrides": overrides,
            "path_constants": dict(sorted(summary.path_constants.items())),
            "types": dict(sorted(summary.type_counts.items())),
            "keys": dict(sorted(summary.key_counts.items())),
            "symbols": dict(sorted(summary.symbol_counts.items())),
            "files": summary.files,
        }
        write_json(os.path.join(output_folder, INDEX_FILE_NAME), index)
    finally:
        if not arguments.keep_sources:
            shutil.rmtree(work_folder, ignore_errors=True)

    if not arguments.quiet:
        counts = summary.counts()
        print("%d betik: %d değerlendirildi, %d değerlendirilemedi" % (counts["total"], counts["evaluated"], counts["failed"]))
        for entry in summary.files:
            if entry["status"] == "failed":
                print("  değerlendirilemedi: %s: %s: %s" % (entry["path"], entry["error"]["type"], entry["error"]["message"]))
        print("döküm: %s" % output_folder)
        print("rapor: %s" % os.path.join(output_folder, REPORT_FILE_NAME))
    return 0


def main(argument_list=None):
    repository_root = find_repository_root()
    arguments = build_argument_parser(repository_root).parse_args(argument_list)
    return run(arguments, repository_root)


if __name__ == "__main__":
    sys.exit(main())
