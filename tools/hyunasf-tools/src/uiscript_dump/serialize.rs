//! The evaluated `window` value -> JSON, plus the statistics the report and the index need (counterpart of
//! `DumpSerializer`, `collect_statistics` and `collect_non_ascii_texts` in `tools/client-ui/dump-uiscript.py`).
//!
//! Keys and their order are kept; symbolic values become small objects:
//! ```json
//! {"symbol": "item.EQUIPMENT_BODY"}
//! {"locale": "INVENTORY_TITLE", "module": "uiScriptLocale"}
//! {"call": "grp.GenerateColor", "arguments": [...], "expression": "grp.GenerateColor(...)"}
//! {"expression": "SCREEN_WIDTH - 176", "operator": "-", "operands": [...], "linear": {"terms": {...}, "constant": -176}}
//! ```

use std::collections::BTreeMap;

use super::json_text::JsonValue;
use super::python::symbolic::{Fraction, Symbolic, SymbolicKind, linear_form};
use super::python::value::{Value, plain_str, repr, type_name};
use super::recorder::EvaluationRecorder;

/// Deeper structures are cut (a self-referencing list would never end).
const MAXIMUM_SERIALIZATION_DEPTH: usize = 200;

/// Converts values, counting symbols / calls / locale keys into the recorder.
pub struct DumpSerializer<'a> {
    recorder: &'a mut EvaluationRecorder,
}

impl<'a> DumpSerializer<'a> {
    pub fn new(recorder: &'a mut EvaluationRecorder) -> Self {
        Self { recorder }
    }

    pub fn serialize(&mut self, value: &Value) -> JsonValue {
        self.serialize_at(value, 0)
    }

    fn serialize_at(&mut self, value: &Value, depth: usize) -> JsonValue {
        if depth > MAXIMUM_SERIALIZATION_DEPTH {
            self.recorder.warn("çok derin ya da kendine başvuran yapı kesildi", 0);
            return JsonValue::object([("unsupported", JsonValue::text("maximum depth"))]);
        }
        match value {
            Value::Symbolic(symbolic) => self.expression(symbolic, depth),
            Value::None => JsonValue::Null,
            Value::Bool(flag) => JsonValue::Bool(*flag),
            Value::Integer(number) => JsonValue::Integer(*number),
            Value::Text(text) => JsonValue::text(&**text),
            Value::Float(number) if number.is_finite() => JsonValue::Float(*number),
            Value::Float(_) => JsonValue::object([("unsupported", JsonValue::text(repr(value)))]),
            Value::Dictionary(dictionary) => {
                let entries = dictionary.borrow().entries().to_vec();
                let mut object = JsonValue::Object(Vec::new());
                for (key, element) in &entries {
                    let key = self.key(key);
                    let element = self.serialize_at(element, depth + 1);
                    object.insert(&key, element);
                }
                object
            }
            Value::Tuple(elements) => JsonValue::Array(elements.iter().map(|element| self.serialize_at(element, depth + 1)).collect()),
            Value::List(elements) => {
                let elements = elements.borrow().clone();
                JsonValue::Array(elements.iter().map(|element| self.serialize_at(element, depth + 1)).collect())
            }
            other => {
                self.recorder.warn(format!("JSON'a çevrilemeyen değer: {}", python_class_name(other)), 0);
                JsonValue::object([("unsupported", JsonValue::text(repr(other)))])
            }
        }
    }

    fn key(&mut self, key: &Value) -> String {
        if let Value::Text(text) = key {
            return text.to_string();
        }
        self.recorder.warn(format!("metin olmayan sözlük anahtarı metne çevrildi: {}", repr(key)), 0);
        match key {
            Value::Symbolic(symbolic) => symbolic.text.clone(),
            other => plain_str(other),
        }
    }

    fn expression(&mut self, symbolic: &Symbolic, depth: usize) -> JsonValue {
        match &symbolic.kind {
            SymbolicKind::Symbol(name) => {
                *self.recorder.symbol_counts.entry(name.clone()).or_default() += 1;
                JsonValue::object([("symbol", JsonValue::text(name))])
            }
            SymbolicKind::Locale { module, key } => {
                *self.recorder.locale_counts.entry((module.clone(), key.clone())).or_default() += 1;
                JsonValue::object([("locale", JsonValue::text(key)), ("module", JsonValue::text(module))])
            }
            SymbolicKind::Call { function, arguments, keywords } => {
                let mut node = JsonValue::object([
                    ("call", JsonValue::text(&function.text)),
                    ("arguments", JsonValue::Array(arguments.iter().map(|argument| self.serialize_at(argument, depth + 1)).collect())),
                ]);
                if !keywords.is_empty() {
                    let mut keyword_object = JsonValue::Object(Vec::new());
                    for (name, value) in keywords {
                        let value = self.serialize_at(value, depth + 1);
                        keyword_object.insert(name, value);
                    }
                    node.insert("keywords", keyword_object);
                }
                if let SymbolicKind::Symbol(name) = &function.kind {
                    *self.recorder.call_counts.entry(name.clone()).or_default() += 1;
                    *self.recorder.symbol_counts.entry(name.clone()).or_default() += 1;
                } else {
                    let function_node = self.expression(function, depth + 1);
                    node.insert("function", function_node);
                }
                node.insert("expression", JsonValue::text(&symbolic.text));
                node
            }
            SymbolicKind::Attribute { owner, name } => {
                let owner_node = self.expression(owner, depth + 1);
                JsonValue::object([("attribute", JsonValue::text(name)), ("of", owner_node), ("expression", JsonValue::text(&symbolic.text))])
            }
            SymbolicKind::Index { owner, key } => {
                let key_node = self.serialize_at(key, depth + 1);
                let owner_node = self.expression(owner, depth + 1);
                JsonValue::object([("index", key_node), ("of", owner_node), ("expression", JsonValue::text(&symbolic.text))])
            }
            SymbolicKind::Operation { operator, operands } => {
                let mut node = JsonValue::object([
                    ("expression", JsonValue::text(&symbolic.text)),
                    ("operator", JsonValue::text(*operator)),
                    ("operands", JsonValue::Array(operands.iter().map(|operand| self.serialize_at(operand, depth + 1)).collect())),
                ]);
                if let Some(form) = linear_form(&Value::Symbolic(std::rc::Rc::new(symbolic.clone()))) {
                    let terms = form.iter().filter(|(name, coefficient)| name.is_some() && !coefficient.is_zero()).map(|(name, coefficient)| (name.clone().expect("filtered"), plain_number(*coefficient))).collect();
                    let constant = form.iter().find(|(name, _)| name.is_none()).map_or(Fraction::ZERO, |(_, constant)| *constant);
                    node.insert("linear", JsonValue::object([("terms", JsonValue::Object(terms)), ("constant", plain_number(constant))]));
                }
                node
            }
        }
    }
}

/// An integer when the fraction is whole, a float otherwise (`plain_number`).
fn plain_number(fraction: Fraction) -> JsonValue {
    if fraction.is_integer()
        && let Ok(integer) = i64::try_from(fraction.integer())
    {
        return JsonValue::Integer(integer);
    }
    JsonValue::Float(fraction.to_float())
}

/// The Python class name the original printed for a value it could not convert.
fn python_class_name(value: &Value) -> &'static str {
    match value {
        Value::Module(_) => "SymbolicModule",
        Value::Exception(_) => "Exception",
        Value::ExceptionClass(_) => "type",
        other => type_name(other),
    }
}

/// True for the JSON objects this tool produced for symbolic values (not layout elements).
fn is_expression_node(entries: &[(String, JsonValue)]) -> bool {
    let has = |key: &str| entries.iter().any(|(existing, _)| existing == key);
    (entries.len() == 1 && has("symbol"))
        || (entries.len() == 2 && has("locale") && has("module"))
        || (has("expression") && ["operator", "call", "attribute", "index"].iter().any(|key| has(key)))
}

/// `type` value counts and key counts of the layout elements of a serialised window.
pub fn collect_statistics(window: &JsonValue) -> (BTreeMap<String, u32>, BTreeMap<String, u32>) {
    let mut type_counts = BTreeMap::new();
    let mut key_counts = BTreeMap::new();
    visit_statistics(window, &mut type_counts, &mut key_counts);
    (type_counts, key_counts)
}

fn visit_statistics(node: &JsonValue, type_counts: &mut BTreeMap<String, u32>, key_counts: &mut BTreeMap<String, u32>) {
    match node {
        JsonValue::Array(elements) => elements.iter().for_each(|element| visit_statistics(element, type_counts, key_counts)),
        JsonValue::Object(entries) if !is_expression_node(entries) => {
            if let Some(JsonValue::Text(element_type)) = node.get("type") {
                *type_counts.entry(element_type.clone()).or_default() += 1;
            }
            for (key, value) in entries {
                *key_counts.entry(key.clone()).or_default() += 1;
                visit_statistics(value, type_counts, key_counts);
            }
        }
        _ => {}
    }
}

/// Every string (keys included) of a serialised window that has a non-ASCII character.
pub fn collect_non_ascii_texts(node: &JsonValue, texts: &mut Vec<String>) {
    match node {
        JsonValue::Text(text) if !text.is_ascii() => texts.push(text.clone()),
        JsonValue::Array(elements) => elements.iter().for_each(|element| collect_non_ascii_texts(element, texts)),
        JsonValue::Object(entries) => {
            for (key, value) in entries {
                if !key.is_ascii() {
                    texts.push(key.clone());
                }
                collect_non_ascii_texts(value, texts);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statistics_ignore_expression_nodes() {
        let window = JsonValue::object([
            ("x", JsonValue::object([("expression", JsonValue::text("SCREEN_WIDTH - 1")), ("operator", JsonValue::text("-")), ("operands", JsonValue::Array(Vec::new()))])),
            ("children", JsonValue::Array(vec![JsonValue::object([("type", JsonValue::text("text"))]), JsonValue::object([("type", JsonValue::text("text"))]), JsonValue::object([("type", JsonValue::text("bar"))])])),
        ]);
        let (types, keys) = collect_statistics(&window);
        assert_eq!(types, BTreeMap::from([("bar".to_string(), 1), ("text".to_string(), 2)]));
        assert_eq!(keys["type"], 3);
        assert!(!keys.contains_key("operator"));
    }

    #[test]
    fn plain_numbers() {
        assert_eq!(plain_number(Fraction::from_integer(-376)), JsonValue::Integer(-376));
        assert_eq!(plain_number(Fraction::from_float(0.5).expect("finite")), JsonValue::Float(0.5));
    }
}
