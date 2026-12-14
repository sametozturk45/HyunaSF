//! Script level tests of the dump (the unit tests of `tools/client-ui/test_dump_uiscript.py`, ported): a script
//! text is evaluated against a small environment and its serialised window and records are checked.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::evaluation::{EvaluationEnvironment, HelperSource, ScriptEvaluation, ScriptEvaluator};
use super::json_text::JsonValue;
use super::locale_catalogue::LocaleCatalogue;
use super::python::symbolic::KnownValues;
use super::python::value::Value;
use super::recorder::{BASIS_ASSUMED, BASIS_ASSUMED_ABSENT, BASIS_CLIENT_SOURCE, BASIS_OVERRIDE};
use super::serialize::{DumpSerializer, collect_statistics};
use super::source_text::{parse_python2_source, strip_classes_before_first_function};

#[derive(Default)]
struct Setup {
    known_values: KnownValues,
    registered_flags: Option<HashSet<String>>,
    helper: Option<&'static str>,
    locale_keys: Vec<&'static str>,
}

fn environment(setup: Setup) -> EvaluationEnvironment {
    let mut catalogue = LocaleCatalogue::new("tr", true);
    let content: Vec<u8> = setup.locale_keys.iter().flat_map(|key| format!("{key}\ttext\r\n").into_bytes()).collect();
    catalogue.add_locale_file("locale/tr/locale_interface.txt", "uiScriptLocale", &content);
    let mut helper_sources = HashMap::new();
    if let Some(helper) = setup.helper {
        let parsed = parse_python2_source(&strip_classes_before_first_function(helper)).expect("helper parses");
        helper_sources.insert("utils".to_string(), HelperSource { statements: parsed.statements, source: Rc::from(parsed.source.as_str()) });
    }
    EvaluationEnvironment { locale_catalogue: Rc::new(catalogue), known_values: setup.known_values, undefined_flags: HashSet::new(), helper_sources, registered_flags: setup.registered_flags }
}

/// Evaluates a script; returns the serialised window (`None` on error) and the evaluation.
fn dump_with(source: &str, setup: Setup) -> (Option<JsonValue>, ScriptEvaluation) {
    let environment = environment(setup);
    let evaluation = ScriptEvaluator::new(&environment).evaluate(source.as_bytes());
    let window = evaluation.window.as_ref().map(|window| DumpSerializer::new(&mut evaluation.recorder.borrow_mut()).serialize(window));
    (window, evaluation)
}

fn dump(source: &str) -> (JsonValue, ScriptEvaluation) {
    let (window, evaluation) = dump_with(source, Setup::default());
    assert!(evaluation.error.is_none(), "{:?}", evaluation.error);
    (window.expect("evaluated"), evaluation)
}

fn at<'a>(value: &'a JsonValue, path: &[&str]) -> &'a JsonValue {
    path.iter().fold(value, |node, key| match (node, key.parse::<usize>()) {
        (JsonValue::Array(elements), Ok(index)) => &elements[index],
        _ => node.get(key).unwrap_or_else(|| panic!("no {key} in {node:?}")),
    })
}

fn text(value: &JsonValue) -> &str {
    match value {
        JsonValue::Text(text) => text,
        other => panic!("not a text: {other:?}"),
    }
}

fn known(entries: &[(&str, Value, &'static str)]) -> KnownValues {
    entries.iter().map(|(name, value, basis)| (name.to_string(), (value.clone(), *basis))).collect()
}

// -- symbolic expressions -----------------------------------------------------------------------------------------

#[test]
fn screen_arithmetic_keeps_expression_and_linear_form() {
    let (window, _) = dump(r#"window = {"x": SCREEN_WIDTH - 176 - 200, "y": 10}"#);
    assert_eq!(at(&window, &["y"]), &JsonValue::Integer(10));
    assert_eq!(text(at(&window, &["x", "expression"])), "SCREEN_WIDTH - 176 - 200");
    assert_eq!(at(&window, &["x", "operands", "1"]), &JsonValue::Integer(200));
    assert_eq!(at(&window, &["x", "linear"]).to_python_json(), "{\n \"terms\": {\n  \"SCREEN_WIDTH\": 1\n },\n \"constant\": -376\n}");
}

#[test]
fn reflected_operand_order_and_parentheses() {
    let (window, _) = dump(r#"window = {"a": 10 - SCREEN_WIDTH, "b": 2 * (SCREEN_HEIGHT - 4)}"#);
    assert_eq!(text(at(&window, &["a", "expression"])), "10 - SCREEN_WIDTH");
    assert_eq!(at(&window, &["a", "linear", "terms", "SCREEN_WIDTH"]), &JsonValue::Integer(-1));
    assert_eq!(text(at(&window, &["b", "expression"])), "2 * (SCREEN_HEIGHT - 4)");
    assert_eq!(at(&window, &["b", "linear", "constant"]), &JsonValue::Integer(-8));
}

#[test]
fn python2_division() {
    let (window, _) = dump(r#"window = {"concrete": 7 / 2, "real": 7 / 2.0, "screen": (SCREEN_WIDTH - 200) / 2, "scale": SCREEN_HEIGHT / 600.0}"#);
    assert_eq!(at(&window, &["concrete"]), &JsonValue::Integer(3));
    assert_eq!(at(&window, &["real"]), &JsonValue::Float(3.5));
    assert_eq!(text(at(&window, &["screen", "expression"])), "(SCREEN_WIDTH - 200) // 2");
    assert!(at(&window, &["screen"]).get("linear").is_none());
    assert_eq!(at(&window, &["scale", "linear", "terms", "SCREEN_HEIGHT"]), &JsonValue::Float(1.0 / 600.0));
}

#[test]
fn division_of_unknown_kind_is_reported() {
    let (window, evaluation) = dump("import item\nwindow = {\"index\": item.SLOT_COUNT / 2}");
    assert_eq!(text(at(&window, &["index", "operator"])), "/");
    let recorder = evaluation.recorder.borrow();
    assert!(recorder.warnings.iter().any(|warning| warning.message.contains("bölmenin türü belirsiz") && warning.line == 2));
}

#[test]
fn module_symbols_calls_and_arithmetic() {
    let (window, evaluation) = dump("import item\nimport grp\nwindow = {\"index\": item.EQUIPMENT_BODY, \"next\": item.EQUIPMENT_BODY + 1, \"color\": grp.GenerateColor(0.0, 0.0, 0.0, 0.5)}");
    assert_eq!(text(at(&window, &["index", "symbol"])), "item.EQUIPMENT_BODY");
    assert_eq!(text(at(&window, &["next", "expression"])), "item.EQUIPMENT_BODY + 1");
    assert_eq!(text(at(&window, &["color", "call"])), "grp.GenerateColor");
    assert_eq!(at(&window, &["color", "arguments", "3"]), &JsonValue::Float(0.5));
    let recorder = evaluation.recorder.borrow();
    assert_eq!(recorder.imported_modules, vec!["item", "grp"]);
    assert!(recorder.symbol_counts.contains_key("grp.GenerateColor"));
}

#[test]
fn module_used_without_import_is_implicit() {
    let (window, evaluation) = dump(r#"window = {"index": item.EQUIPMENT_HEAD}"#);
    assert_eq!(text(at(&window, &["index", "symbol"])), "item.EQUIPMENT_HEAD");
    assert_eq!(evaluation.recorder.borrow().implicit_modules, vec!["item"]);
}

#[test]
fn script_assigned_module_constant_is_used() {
    let (window, evaluation) = dump("import app\napp.START_INDEX = 0\nwindow = {\"start_index\": app.START_INDEX}");
    assert_eq!(at(&window, &["start_index"]), &JsonValue::Integer(0));
    let recorder = evaluation.recorder.borrow();
    assert_eq!((recorder.module_assignments[0].name.as_str(), recorder.module_assignments[0].line), ("app.START_INDEX", 2));
}

#[test]
fn double_underscore_flag_is_a_symbol() {
    let (window, _) = dump("import app\nwindow = {\"flag\": app.__BL_MULTI_LANGUAGE__}");
    assert_eq!(text(at(&window, &["flag", "symbol"])), "app.__BL_MULTI_LANGUAGE__");
}

#[test]
fn string_formatting_with_symbol_stays_symbolic() {
    let (window, _) = dump("import localeInfo\nwindow = {\"text\": localeInfo.COST % localeInfo.Money(5).replace(\"Yang\", \"\")}");
    assert_eq!(text(at(&window, &["text", "operator"])), "%");
    assert_eq!(text(at(&window, &["text", "operands", "0", "locale"])), "COST");
    assert_eq!(text(at(&window, &["text", "operands", "1", "call"])), "localeInfo.Money(5).replace");
}

#[test]
fn symbolic_value_turned_into_text_is_marked_and_reported() {
    let (window, evaluation) = dump("x = 1\nwindow = {\"text\": \"w{}\".format(SCREEN_WIDTH)}");
    assert_eq!(text(at(&window, &["text"])), "w${SCREEN_WIDTH}");
    assert_eq!(evaluation.recorder.borrow().warnings[0].line, 2);
}

#[test]
fn loader_dictionary_names() {
    let (window, _) = dump(r#"window = {"limit": PLAYER_NAME_MAX_LEN, "slot": DRAGON_SOUL_EQUIPMENT_SLOT_START + 1, "path": LOCALE_PATH + "/x.sub"}"#);
    assert_eq!(text(at(&window, &["limit", "symbol"])), "chr.CHARACTER_NAME_MAX_LEN");
    assert_eq!(text(at(&window, &["slot", "expression"])), "player.DRAGON_SOUL_EQUIPMENT_SLOT_START + 1");
    assert_eq!(text(at(&window, &["path"])), "locale/tr/x.sub");
}

// -- structure ------------------------------------------------------------------------------------------------------

#[test]
fn keys_order_and_local_constants_are_kept() {
    let (window, _) = dump(
        "START = 90\nwindow = {\"name\": \"W\", \"style\": (\"movable\", \"float\",), \"sytle\": (\"attach\",),\n  \"children\": ({\"name\": \"a\", \"type\": \"slot\", \"index\": START + 1}, {\"name\": \"b\", \"type\": \"text\"})}",
    );
    let JsonValue::Object(entries) = &window else { panic!() };
    assert_eq!(entries.iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>(), vec!["name", "style", "sytle", "children"]);
    assert_eq!(at(&window, &["children", "0", "index"]), &JsonValue::Integer(91));
}

#[test]
fn functions_and_loops_run_as_python() {
    let (window, _) = dump("def make(index):\n    return {\"name\": \"slot%d\" % index, \"x\": index * 32}\nwindow = {\"children\": tuple(make(index) for index in xrange(3))}");
    assert_eq!(text(at(&window, &["children", "2", "name"])), "slot2");
    assert_eq!(at(&window, &["children", "2", "x"]), &JsonValue::Integer(64));
}

#[test]
fn closures_and_function_attributes() {
    let source = "def Recalculate():\n\tINIT_Y = 10\n\tdef Next():\n\t\tret = getattr(Recalculate, \"NEXT_Y\", INIT_Y)\n\t\tsetattr(Recalculate, \"NEXT_Y\", ret + 30)\n\t\treturn ret\n\treturn [Next(), Next(), Next()]\nwindow = {\"ys\": Recalculate()}";
    let (window, _) = dump(source);
    assert_eq!(at(&window, &["ys"]).to_python_json(), "[\n 10,\n 40,\n 70\n]");
}

#[test]
fn statistics_ignore_expression_nodes() {
    let (window, _) = dump(r#"window = {"x": SCREEN_WIDTH - 1, "children": ({"type": "text"}, {"type": "text"}, {"type": "bar"})}"#);
    let (types, keys) = collect_statistics(&window);
    assert_eq!((types["text"], types["bar"], keys["type"]), (2, 1, 3));
    assert!(!keys.contains_key("operator"));
}

#[test]
fn duplicate_dictionary_key_is_reported() {
    let (window, evaluation) = dump(r#"window = {"color": 1, "color": 2}"#);
    assert_eq!(at(&window, &["color"]), &JsonValue::Integer(2));
    assert!(evaluation.recorder.borrow().warnings.iter().any(|warning| warning.message.contains("yinelenen anahtar")));
}

// -- locale keys --------------------------------------------------------------------------------------------------

#[test]
fn locale_key_is_kept_as_key() {
    let (window, evaluation) = dump_with("import uiScriptLocale\nwindow = {\"text\": uiScriptLocale.INVENTORY_TITLE}", Setup { locale_keys: vec!["INVENTORY_TITLE"], ..Setup::default() });
    let window = window.expect("evaluated");
    assert_eq!(text(at(&window, &["text", "locale"])), "INVENTORY_TITLE");
    assert_eq!(evaluation.recorder.borrow().locale_counts[&("uiScriptLocale".to_string(), "INVENTORY_TITLE".to_string())], 1);
}

#[test]
fn path_constants_are_resolved() {
    let (window, evaluation) = dump("import uiScriptLocale\nwindow = {\"image\": uiScriptLocale.LOCALE_UISCRIPT_PATH + \"a.sub\", \"select\": uiScriptLocale.SELECT_PATH + \"b.sub\"}");
    assert_eq!(text(at(&window, &["image"])), "locale/common/ui/a.sub");
    assert_eq!(text(at(&window, &["select"])), "locale/tr/ui/select/b.sub");
    assert!(evaluation.recorder.borrow().path_constants.contains_key("uiScriptLocale.SELECT_PATH"));
}

// -- branches -----------------------------------------------------------------------------------------------------

const BRANCH_SCRIPT: &str = "import app\nif app.ENABLE_THING:\n    window = {\"name\": \"with\"}\nelse:\n    window = {\"name\": \"without\"}\n";

#[test]
fn unknown_flag_is_assumed_true_and_reported() {
    let (window, evaluation) = dump(BRANCH_SCRIPT);
    assert_eq!(text(at(&window, &["name"])), "with");
    let recorder = evaluation.recorder.borrow();
    let branch = &recorder.branches[0];
    assert_eq!((branch.line, branch.condition.as_str(), branch.taken), (2, "app.ENABLE_THING", true));
    assert_eq!(branch.decisions.iter().map(|decision| (decision.expression.as_str(), decision.value, decision.basis)).collect::<Vec<_>>(), vec![("app.ENABLE_THING", true, BASIS_ASSUMED)]);
}

#[test]
fn known_flag_decides_the_branch() {
    let (window, evaluation) = dump_with(BRANCH_SCRIPT, Setup { known_values: known(&[("app.ENABLE_THING", Value::Integer(0), BASIS_CLIENT_SOURCE)]), ..Setup::default() });
    assert_eq!(text(at(&window.expect("evaluated"), &["name"])), "without");
    let recorder = evaluation.recorder.borrow();
    assert!(!recorder.branches[0].taken);
    assert_eq!(recorder.branches[0].decisions[0].basis, BASIS_CLIENT_SOURCE);
}

#[test]
fn flag_missing_from_client_source_has_its_own_basis() {
    let (_, evaluation) = dump_with(BRANCH_SCRIPT, Setup { registered_flags: Some(HashSet::from(["app.OTHER".to_string()])), ..Setup::default() });
    assert_eq!(evaluation.recorder.borrow().branches[0].decisions[0].basis, BASIS_ASSUMED_ABSENT);
}

#[test]
fn negation_and_conjunction() {
    let setup = Setup { known_values: known(&[("app.A", Value::Integer(1), BASIS_CLIENT_SOURCE), ("app.B", Value::Integer(0), BASIS_CLIENT_SOURCE)]), ..Setup::default() };
    let (window, evaluation) = dump_with(
        "import app\nwindow = {}\nif app.A and not app.B:\n    window[\"first\"] = 1\nif not app.A:\n    window[\"second\"] = 1\nwindow[\"third\"] = 5 if app.B else 6\n",
        setup,
    );
    assert_eq!(window.expect("evaluated").to_python_json(), "{\n \"first\": 1,\n \"third\": 6\n}");
    assert_eq!(evaluation.recorder.borrow().branches.iter().map(|branch| branch.taken).collect::<Vec<_>>(), vec![true, false, false]);
}

#[test]
fn screen_comparison_uses_override() {
    let script = r#"window = {"size": "big"} if SCREEN_WIDTH >= 1036 else {"size": "small"}"#;
    let (assumed, _) = dump(script);
    assert_eq!(text(at(&assumed, &["size"])), "big");
    let (decided, evaluation) = dump_with(script, Setup { known_values: known(&[("SCREEN_WIDTH", Value::Integer(800), BASIS_OVERRIDE)]), ..Setup::default() });
    assert_eq!(text(at(&decided.expect("evaluated"), &["size"])), "small");
    assert_eq!(evaluation.recorder.borrow().branches[0].decisions[0].basis, BASIS_OVERRIDE);
}

#[test]
fn plain_conditions_are_not_reported() {
    let (_, evaluation) = dump("ALIGN = \"left\"\nwindow = {\"a\": 1} if ALIGN in (\"left\", \"right\") else {}");
    assert!(evaluation.recorder.borrow().branches.is_empty());
}

#[test]
fn decision_outside_a_condition_is_loose() {
    let (window, evaluation) = dump("import app\nwindow = {\"x\": app.FLAG and 5}");
    assert_eq!(at(&window, &["x"]), &JsonValue::Integer(5));
    let recorder = evaluation.recorder.borrow();
    assert_eq!((recorder.loose_decisions[0].expression.as_str(), recorder.loose_decisions[0].line), ("app.FLAG", 2));
}

// -- Python 2 sources ---------------------------------------------------------------------------------------------

#[test]
fn print_statement_is_fixed_and_listed() {
    let (window, evaluation) = dump("print \"loading\", 1\nwindow = {\"name\": \"W\"}");
    assert_eq!(text(at(&window, &["name"])), "W");
    assert_eq!(evaluation.python2_fixes, vec!["print-statement"]);
    assert_eq!(evaluation.recorder.borrow().printed_lines, vec!["loading 1"]);
}

#[test]
fn mixed_tabs_and_spaces() {
    let (window, evaluation) = dump("if True:\n\twindow = {\"name\": \"W\"}\n        window[\"x\"] = 1\n");
    assert_eq!(window.to_python_json(), "{\n \"name\": \"W\",\n \"x\": 1\n}");
    assert_eq!(evaluation.python2_fixes, vec!["mixed-tabs"]);
}

#[test]
fn has_key_and_except_clause() {
    let (window, _) = dump("data = {\"a\": 1}\ntry:\n    value = data[\"b\"]\nexcept KeyError, error:\n    value = 2\nwindow = {\"has\": data.has_key(\"a\"), \"value\": value}");
    assert_eq!(window.to_python_json(), "{\n \"has\": true,\n \"value\": 2\n}");
}

// -- failures -----------------------------------------------------------------------------------------------------

#[test]
fn errors_are_described_not_raised() {
    for (source, error_type, line) in [
        ("window = {\n", "SyntaxError", 1),
        ("import app\nwindow = {\"x\": undefined_name}", "NameError", 2),
        ("name = \"W\"", "LookupError", 0),
        ("window = {\"x\": open(\"/etc/hostname\")}", "NameError", 1),
        ("def f(a):\n\treturn a[3]\nx = 1\nwindow = {\"x\": f([1])}", "IndexError", 2),
    ] {
        let (window, evaluation) = dump_with(source, Setup::default());
        assert!(window.is_none(), "{source}");
        let error = evaluation.error.expect("failed");
        assert_eq!((error.type_name.as_str(), error.line), (error_type, line), "{source}");
    }
}

#[test]
fn helper_module_functions_are_real() {
    let helper = "class Sandbox(object):\n\tpass\ndef FindElementRef(parent, name):\n\tfor i in range(len(parent)):\n\t\tif parent[i][\"name\"] == name:\n\t\t\treturn parent[i]\n";
    let (window, evaluation) = dump_with(
        "import uiScriptLocale\nfrom utils import FindElementRef\nwindow = {\"children\": [{\"name\": \"board\", \"text\": uiScriptLocale.TITLE}]}\nFindElementRef(window[\"children\"], \"board\")[\"x\"] = 5\n",
        Setup { helper: Some(helper), ..Setup::default() },
    );
    assert!(evaluation.error.is_none(), "{:?}", evaluation.error);
    assert_eq!(at(&window.expect("evaluated"), &["children", "0", "x"]), &JsonValue::Integer(5));
}
