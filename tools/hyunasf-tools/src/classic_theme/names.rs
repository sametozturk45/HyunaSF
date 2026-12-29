//! The names table (`tools/client-ui/classic-theme-names.json`): screen file names and the part ids the screen logic
//! relies on.
//!
//! Ids are the contract between the screen logic and the themes (`docs/client/ui.md`, "Kimlik sözleşmesi"). The table
//! is edited by hand; it renames screens and ids, adds parts the scripts lack, centers dialogs and gives the looks of
//! the classes the screen logic sets. Whatever it does not name keeps its generated name.
//!
//! Original counterpart: `NameTable`, `ScreenNames`, `AdditionalPart`, `apply_screen_names`, `center_on_screen` and
//! `count_helper_parts` of `generate-classic-theme.py`.

use std::fmt;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::{COMMON_STYLESHEET_NAME, DumpSourceFolder};
use super::formatting::{format_number, format_share};
use super::part::{Declarations, Part};
use super::python_values::{python_repr, python_str};
use super::render::ScreenStyle;
use super::report::HelperPartCounts;
use super::rules::{BOX_OUTLINE_CLASS, EDGE_LINE_CLASSES, FILL_PART_CLASSES, shared_rule_of_kind, shared_rules_of_class};

/// The names table does not fit the screens (unknown id, clashing new name ...) or is malformed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameTableError(pub String);

impl fmt::Display for NameTableError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for NameTableError {}

fn error<T>(message: String) -> Result<T, NameTableError> {
    Err(NameTableError(message))
}

static IDENTIFIER_PATTERN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9]*(-[a-z0-9]+)*$").expect("valid pattern"));
static WHOLE_NUMBER_PATTERN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+(\.\d+)?$").expect("valid pattern"));

fn is_valid_name(value: &Value) -> bool {
    value.as_str().is_some_and(|text| IDENTIFIER_PATTERN.is_match(text))
}

/// A part the original script does not have and the screen logic needs (an item tooltip, for instance).
///
/// It becomes the last part of its parent (drawn over the others) unless `under_siblings` is set: then it is the first
/// one, drawn under everything else of the parent (what the original draws in the window's own `OnRender`, before its
/// children: the map of the mini map).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AdditionalPart {
    pub parent: String,
    pub kind: String,
    pub identifier: Option<String>,
    pub classes: Vec<String>,
    pub text: Option<String>,
    pub under_siblings: bool,
}

impl AdditionalPart {
    const KNOWN_KEYS: [&'static str; 6] = ["classes", "identifier", "kind", "parent", "text", "under_siblings"];

    /// The part this addition adds.
    pub fn part(&self) -> Part {
        Part {
            kind: self.kind.clone(),
            identifier: self.identifier.clone(),
            classes: self.classes.clone(),
            text: self.text.clone(),
            ..Part::default()
        }
    }
}

/// The names of one screen: its file name, the ids to rename (generated -> new) and the parts to add.
///
/// `centered`: the old client opens the window in the middle of the screen whatever its script says
/// (`SetCenterPosition` in the window's Python class, which the dump does not see): dialogs, mostly.
///
/// `state_rules`: (selector, declarations) the screen's style file gets after its parts' rules. They say what a class
/// the screen's logic gives a part looks like (`#face.sura-male`). The selectors use the new ids.
///
/// `tooltip_texts`: (new id, text) of the parts whose tooltip says something else than the script's: a text key the
/// client's Turkish text file leaves in English, for instance. The part must have a tooltip of its own.
///
/// `texts`: the same for the text a part shows itself: a word the script writes out although the text file has a key
/// for it, for instance. The part must have a text of its own.
///
/// `source_folder`: the dump folder the screen comes from, for a script that lies in several of them while the old
/// client opens another one than the usual rule picks (see [`super::collect_dump_files`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScreenNames {
    pub screen_name: Option<String>,
    pub source_folder: Option<DumpSourceFolder>,
    pub identifiers: Vec<(String, String)>,
    pub additional_parts: Vec<AdditionalPart>,
    pub centered: bool,
    pub state_rules: Vec<(String, Declarations)>,
    pub tooltip_texts: Vec<(String, String)>,
    pub texts: Vec<(String, String)>,
}

impl ScreenNames {
    const KNOWN_KEYS: [&'static str; 8] = ["additional_parts", "centered", "identifiers", "screen", "source", "state_rules", "texts", "tooltip_texts"];

    /// The new id of a generated id (itself when the table does not rename it).
    pub fn renamed<'a>(&'a self, identifier: &'a str) -> &'a str {
        self.identifiers.iter().find(|(old, _)| old == identifier).map_or(identifier, |(_, new)| new.as_str())
    }
}

/// Dump screen name -> [`ScreenNames`], in the table's order.
#[derive(Debug, Clone, Default)]
pub struct NameTable {
    screens: Vec<(String, ScreenNames)>,
}

fn unknown_keys(entries: &serde_json::Map<String, Value>, known: &[&str]) -> Vec<String> {
    let mut unknown: Vec<String> = entries.keys().filter(|key| !known.contains(&key.as_str())).cloned().collect();
    unknown.sort();
    unknown
}

impl NameTable {
    /// Reads the table from its JSON value, checking its shape.
    pub fn from_data(data: &Value) -> Result<Self, NameTableError> {
        let Some(top) = data.as_object().filter(|top| top.get("screens").is_none_or(Value::is_object)) else {
            return error("ad tablosu `{\"screens\": {<ekran>: {...}}}` biçiminde olmalı".to_string());
        };
        let unknown = unknown_keys(top, &["description", "screens"]);
        if !unknown.is_empty() {
            return error(format!("ad tablosunda bilinmeyen anahtar: {}", unknown.join(", ")));
        }
        let mut table = Self::default();
        let empty = serde_json::Map::new();
        for (dump_name, entry) in top.get("screens").and_then(Value::as_object).unwrap_or(&empty) {
            table.screens.push((dump_name.clone(), Self::screen_entry(dump_name, entry)?));
        }
        Ok(table)
    }

    fn screen_entry(dump_name: &str, entry: &Value) -> Result<ScreenNames, NameTableError> {
        let Some(entry) = entry.as_object() else {
            return error(format!("{dump_name}: girdi bir sözlük olmalı"));
        };
        let unknown = unknown_keys(entry, &ScreenNames::KNOWN_KEYS);
        if !unknown.is_empty() {
            return error(format!("{dump_name}: bilinmeyen anahtar: {}", unknown.join(", ")));
        }
        let empty = serde_json::Map::new();
        let identifiers = match entry.get("identifiers") {
            None => &empty,
            Some(value) => match value.as_object() {
                Some(identifiers) => identifiers,
                None => return error(format!("{dump_name}: `identifiers` bir sözlük olmalı")),
            },
        };
        for new_name in identifiers.values().chain(entry.get("screen")) {
            if !is_valid_name(new_name) {
                return error(format!("{dump_name}: geçersiz ad {} (küçük harf, rakam ve tire; harfle başlar)", python_repr(new_name)));
            }
        }
        let source_folder = match entry.get("source") {
            None => None,
            Some(name) => match name.as_str().and_then(DumpSourceFolder::from_script_folder) {
                Some(folder) => Some(folder),
                None => {
                    let known = DumpSourceFolder::ALL.map(DumpSourceFolder::script_folder).join(", ");
                    return error(format!("{dump_name}: `source` şunlardan biri olmalı: {known} ({} yazıyor)", python_repr(name)));
                }
            },
        };
        let mut additions = Vec::new();
        for addition in entry.get("additional_parts").and_then(Value::as_array).into_iter().flatten() {
            additions.push(Self::additional_part(dump_name, addition)?);
        }
        let centered = match entry.get("centered") {
            None => false,
            Some(Value::Bool(centered)) => *centered,
            Some(_) => return error(format!("{dump_name}: `centered` true ya da false olmalı")),
        };
        let mut state_rules = Vec::new();
        for state_rule in entry.get("state_rules").and_then(Value::as_array).into_iter().flatten() {
            state_rules.push(Self::state_rule(dump_name, state_rule)?);
        }
        Ok(ScreenNames {
            screen_name: entry.get("screen").and_then(Value::as_str).map(str::to_string),
            source_folder,
            identifiers: identifiers.iter().map(|(old, new)| (old.clone(), new.as_str().unwrap_or_default().to_string())).collect(),
            additional_parts: additions,
            centered,
            state_rules,
            tooltip_texts: Self::replacement_texts(dump_name, entry, "tooltip_texts")?,
            texts: Self::replacement_texts(dump_name, entry, "texts")?,
        })
    }

    /// The (new id, text) pairs of the entry's field `field_name` (none when the entry lacks it).
    fn replacement_texts(dump_name: &str, entry: &serde_json::Map<String, Value>, field_name: &str) -> Result<Vec<(String, String)>, NameTableError> {
        let Some(value) = entry.get(field_name) else {
            return Ok(Vec::new());
        };
        let Some(texts) = value.as_object() else {
            return error(format!("{dump_name}: `{field_name}` bir sözlük olmalı"));
        };
        let mut replacements = Vec::new();
        for (identifier, text) in texts {
            let Some(text) = text.as_str().filter(|text| !text.is_empty()) else {
                return error(format!("{dump_name}: `{field_name}` içinde `{identifier}` boş olmayan bir metin ister"));
            };
            replacements.push((identifier.clone(), text.to_string()));
        }
        Ok(replacements)
    }

    fn additional_part(dump_name: &str, addition: &Value) -> Result<AdditionalPart, NameTableError> {
        let well_formed = addition.as_object().filter(|fields| {
            unknown_keys(fields, &AdditionalPart::KNOWN_KEYS).is_empty() && fields.contains_key("parent") && fields.contains_key("kind")
        });
        let Some(fields) = well_formed else {
            return error(format!("{dump_name}: ek parça `parent` ve `kind` ister; bilinen anahtarlar: {}", AdditionalPart::KNOWN_KEYS.join(", ")));
        };
        let classes: Vec<&Value> = fields.get("classes").and_then(Value::as_array).into_iter().flatten().collect();
        let words = std::iter::once(&fields["kind"]).chain(fields.get("identifier")).chain(classes.iter().copied());
        for word in words {
            if !is_valid_name(word) {
                return error(format!("{dump_name}: ek parçada geçersiz ad {}", python_repr(word)));
            }
        }
        let under_siblings = match fields.get("under_siblings") {
            None => false,
            Some(Value::Bool(flag)) => *flag,
            Some(_) => return error(format!("{dump_name}: ek parçada `under_siblings` true ya da false olmalı")),
        };
        Ok(AdditionalPart {
            parent: python_str(&fields["parent"]),
            kind: fields["kind"].as_str().unwrap_or_default().to_string(),
            identifier: fields.get("identifier").and_then(Value::as_str).map(str::to_string),
            classes: classes.iter().filter_map(|class| class.as_str()).map(str::to_string).collect(),
            text: fields.get("text").and_then(Value::as_str).map(str::to_string),
            under_siblings,
        })
    }

    fn state_rule(dump_name: &str, state_rule: &Value) -> Result<(String, Declarations), NameTableError> {
        let fields = state_rule.as_object();
        let selector = fields.and_then(|fields| fields.get("selector")).and_then(Value::as_str).map(str::trim).filter(|selector| !selector.is_empty());
        let declarations = fields.and_then(|fields| fields.get("declarations")).and_then(Value::as_object).filter(|declarations| {
            !declarations.is_empty() && declarations.values().all(Value::is_string)
        });
        match (fields, selector, declarations) {
            (Some(fields), Some(selector), Some(declarations)) if fields.len() == 2 => {
                let mut result = Declarations::default();
                for (property, value) in declarations {
                    result.set(property, value.as_str().unwrap_or_default());
                }
                Ok((selector.to_string(), result))
            }
            _ => error(format!("{dump_name}: durum kuralı `selector` (metin) ve `declarations` (özellik -> değer metni) ister")),
        }
    }

    /// Reads the table file.
    pub fn load(path: &Path) -> Result<Self, NameTableError> {
        let text = std::fs::read_to_string(path).map_err(|read_error| NameTableError(format!("{} okunamadı: {read_error}", path.display())))?;
        let data: Value = serde_json::from_str(&text).map_err(|parse_error| NameTableError(format!("{} okunamadı: {parse_error}", path.display())))?;
        Self::from_data(&data)
    }

    /// The names of one dump screen (empty when the table does not mention it).
    pub fn for_screen(&self, dump_name: &str) -> ScreenNames {
        self.screens.iter().find(|(name, _)| name == dump_name).map(|(_, names)| names.clone()).unwrap_or_default()
    }

    /// Dump screen name -> the name its files get, in `dump_names` order. Fails on a screen the dump lacks and on
    /// clashing names.
    pub fn screen_names(&self, dump_names: &[String]) -> Result<Vec<(String, String)>, NameTableError> {
        let unknown: Vec<&str> = self.screens.iter().map(|(name, _)| name.as_str()).filter(|name| !dump_names.iter().any(|dump| dump == name)).collect();
        if !unknown.is_empty() {
            return error(format!("ad tablosundaki ekran dökümde yok: {}", unknown.join(", ")));
        }
        let mut names: Vec<(String, String)> = Vec::new();
        for dump_name in dump_names {
            let name = self.for_screen(dump_name).screen_name.unwrap_or_else(|| dump_name.clone());
            if name == COMMON_STYLESHEET_NAME {
                return error(format!("{dump_name}: `{COMMON_STYLESHEET_NAME}` ekran adı olamaz (ortak stil dosyasının adı)"));
            }
            if let Some((owner, _)) = names.iter().find(|(_, existing)| *existing == name) {
                return error(format!("ekran adı `{name}` iki ekrana düşüyor: {owner} ve {dump_name}"));
            }
            names.push((dump_name.clone(), name));
        }
        Ok(names)
    }
}

/// Places the screen's root in the middle of the screen (`CWindow::SetCenterPosition`), whatever its script says.
fn center_on_screen(root: &mut Part, dump_name: &str) -> Result<(), NameTableError> {
    let sizes = ["width", "height"].map(|name| root.declarations.get(name).unwrap_or_default().to_string());
    if !sizes.iter().all(|size| WHOLE_NUMBER_PATTERN.is_match(size)) {
        let shown = |size: &String| if size.is_empty() { "?".to_string() } else { size.clone() };
        return error(format!("{dump_name}: `centered` için pencerenin eni ve boyu sabit olmalı ({} x {})", shown(&sizes[0]), shown(&sizes[1])));
    }
    root.declarations.remove("right");
    root.declarations.remove("bottom");
    root.set("left", format_share(0.5));
    root.set("top", format_share(0.5));
    // `SetCenterPosition` halves with whole numbers.
    let half = |size: &String| -((size.parse::<f64>().unwrap_or(0.0).trunc() / 2.0).floor());
    root.set("margin", format!("{} 0 0 {}", format_number(half(&sizes[1])), format_number(half(&sizes[0]))));
    Ok(())
}

/// Replaces the script's tooltip texts the names table gives another text for.
fn replace_tooltip_texts(root: &mut Part, names: &ScreenNames, dump_name: &str) -> Result<(), NameTableError> {
    for (identifier, text) in &names.tooltip_texts {
        let Some(part) = root.find_mut(identifier) else {
            return error(format!("{dump_name}: `tooltip_texts` içindeki `{identifier}` ekranda yok"));
        };
        let Some(tooltip) = part.children.iter_mut().find(|child| child.kind == "tooltip" && child.text.is_some()) else {
            return error(format!("{dump_name}: `tooltip_texts` içindeki `{identifier}` parçasının yazılı ipucu yok"));
        };
        tooltip.text = Some(text.clone());
    }
    Ok(())
}

/// Replaces the script's texts the names table gives another text for.
fn replace_texts(root: &mut Part, names: &ScreenNames, dump_name: &str) -> Result<(), NameTableError> {
    for (identifier, text) in &names.texts {
        let Some(part) = root.find_mut(identifier) else {
            return error(format!("{dump_name}: `texts` içindeki `{identifier}` ekranda yok"));
        };
        if part.text.is_none() {
            return error(format!("{dump_name}: `texts` içindeki `{identifier}` parçasının kendi yazısı yok"));
        }
        part.text = Some(text.clone());
    }
    Ok(())
}

/// Renames the ids of a translated screen, replaces texts and tooltip texts and adds its additional parts. Returns (generated id, new id) of the ids the
/// table renames.
pub fn apply_screen_names(root: &mut Part, style: &mut ScreenStyle, names: &ScreenNames, dump_name: &str) -> Result<Vec<(String, String)>, NameTableError> {
    if names.centered {
        center_on_screen(root, dump_name)?;
    }
    let mut identifiers: Vec<String> = Vec::new();
    root.visit(&mut |part| {
        if let Some(identifier) = &part.identifier
            && !identifiers.contains(identifier)
        {
            identifiers.push(identifier.clone());
        }
    });
    let missing: Vec<&str> = names.identifiers.iter().map(|(old, _)| old.as_str()).filter(|old| !identifiers.iter().any(|identifier| identifier == old)).collect();
    if !missing.is_empty() {
        return error(format!("{dump_name}: ad tablosundaki kimlik ekranda yok: {}", missing.join(", ")));
    }
    // new id -> the generated id that takes it
    let mut final_owner: Vec<(String, String)> = Vec::new();
    for identifier in &identifiers {
        let new_identifier = names.renamed(identifier);
        if let Some((_, owner)) = final_owner.iter().find(|(new, _)| new == new_identifier) {
            return error(format!("{dump_name}: yeni ad `{new_identifier}` çakışıyor (`{owner}` ve `{identifier}` aynı kimliğe düşüyor)"));
        }
        final_owner.push((new_identifier.to_string(), identifier.clone()));
    }
    root.visit_mut(&mut |part| {
        if let Some(identifier) = &part.identifier {
            part.identifier = Some(names.renamed(identifier).to_string());
        }
    });
    replace_tooltip_texts(root, names, dump_name)?;
    replace_texts(root, names, dump_name)?;
    style.draggable_identifiers = style.draggable_identifiers.iter().map(|identifier| names.renamed(identifier).to_string()).collect();
    style.state_rules = names.state_rules.clone();
    let mut taken: Vec<String> = final_owner.into_iter().map(|(new, _)| new).collect();
    for addition in &names.additional_parts {
        if !taken.contains(&addition.parent) {
            return error(format!("{dump_name}: ek parçanın üst parçası `{}` ekranda yok", addition.parent));
        }
        if let Some(identifier) = &addition.identifier
            && taken.contains(identifier)
        {
            return error(format!("{dump_name}: ek parçanın kimliği `{identifier}` ekranda zaten var"));
        }
        let parent = root.find_mut(&addition.parent).expect("the parent id is in the tree");
        if addition.under_siblings {
            parent.children.insert(0, addition.part());
        } else {
            parent.children.push(addition.part());
        }
        if let Some(identifier) = &addition.identifier {
            taken.push(identifier.clone());
        }
        if let Some(rule) = shared_rule_of_kind(&addition.kind) {
            use_shared_rule(style, rule);
        }
        for class_name in &addition.classes {
            for rule in shared_rules_of_class(class_name) {
                use_shared_rule(style, rule);
            }
        }
    }
    Ok(names.identifiers.iter().filter(|(old, new)| old != new).cloned().collect())
}

fn use_shared_rule(style: &mut ScreenStyle, key: &str) {
    let key = super::rules::shared_rule(key).key;
    if !style.used_shared_rules.contains(&key) {
        style.used_shared_rules.push(key);
    }
}

/// Counts the parts without an id that stand in for a missing property, by what they stand in for.
pub fn count_helper_parts(root: &Part, counts: &mut HelperPartCounts) {
    root.visit(&mut |part| {
        if part.identifier.is_some() {
            return;
        }
        let has_any = |classes: &[&str]| part.classes.iter().any(|class_name| classes.contains(&class_name.as_str()));
        if has_any(&EDGE_LINE_CLASSES) {
            counts.edge_lines += 1;
        } else if has_any(&[BOX_OUTLINE_CLASS]) {
            counts.box_outlines += 1;
        } else if has_any(&FILL_PART_CLASSES) {
            counts.fills += 1;
        }
    });
}
