//! Writing the theme files: the structure file (`<screen>.ui`), the style file (`<screen>.css`) and `common.css`.
//!
//! Original counterpart: the "Writing the theme files" section of `generate-classic-theme.py` (`structure_lines`,
//! `part_rule_lines`, `render_structure`, `render_stylesheet`, `CommonStylesheet`). The format is the Rust client's
//! (`docs/client/ui.md`, "Tema dosyaları").

use std::collections::{BTreeMap, BTreeSet};

use super::formatting::{format_number, quoted};
use super::part::{Declarations, Part};
use super::rules::SHARED_RULES;
use super::translator::ButtonLook;
use super::{COMMON_STYLESHEET_FILE_NAME, GENERATED_FILE_MARK, GENERATOR_NAME};

/// `kind#id.class "text"`.
pub fn part_heading(part: &Part) -> String {
    let mut heading = part.kind.clone();
    if let Some(identifier) = &part.identifier {
        heading.push('#');
        heading.push_str(identifier);
    }
    for class_name in &part.classes {
        heading.push('.');
        heading.push_str(class_name);
    }
    if let Some(text) = &part.text {
        heading.push(' ');
        heading.push_str(&quoted(text));
    }
    heading
}

/// Parts written on their parent's line: helper children without id and without children of their own.
fn is_compact(part: &Part) -> bool {
    part.identifier.is_none() && part.children.is_empty() && part.comment.is_none()
}

fn structure_lines(part: &Part, depth: usize, lines: &mut Vec<String>) {
    let indent = "    ".repeat(depth);
    let heading = part_heading(part);
    let comment = part.comment.as_ref().map(|comment| format!("  // {comment}")).unwrap_or_default();
    if part.children.is_empty() {
        lines.push(format!("{indent}{heading}{comment}"));
        return;
    }
    if part.children.iter().all(is_compact) {
        let children = part.children.iter().map(part_heading).collect::<Vec<_>>().join("  ");
        lines.push(format!("{indent}{heading} {{ {children} }}{comment}"));
        return;
    }
    lines.push(format!("{indent}{heading} {{{comment}"));
    let mut compact_run: Vec<String> = Vec::new();
    for child in &part.children {
        if is_compact(child) {
            compact_run.push(part_heading(child));
            continue;
        }
        if !compact_run.is_empty() {
            lines.push(format!("{indent}    {}", compact_run.join("  ")));
            compact_run.clear();
        }
        structure_lines(child, depth + 1, lines);
    }
    if !compact_run.is_empty() {
        lines.push(format!("{indent}    {}", compact_run.join("  ")));
    }
    lines.push(format!("{indent}}}"));
}

/// Place and size come first in a rule, in this order; the other properties follow as they were set.
const LEADING_PROPERTIES: [&str; 7] = ["left", "top", "right", "bottom", "margin", "width", "height"];

fn declarations_text(declarations: &Declarations) -> String {
    let leading = LEADING_PROPERTIES.iter().filter_map(|name| declarations.get(name).map(|value| (*name, value)));
    let rest = declarations.iter().filter(|(name, _)| !LEADING_PROPERTIES.contains(name));
    leading.chain(rest).map(|(name, value)| format!("{name}: {value};")).collect::<Vec<_>>().join(" ")
}

/// `selector { property: value; ... }`.
pub fn rule_line(selector: &str, declarations: &Declarations) -> String {
    format!("{selector} {{ {} }}", declarations_text(declarations))
}

fn part_rule_lines(part: &Part, lines: &mut Vec<String>) {
    if let Some(identifier) = &part.identifier {
        let selector = format!("#{identifier}");
        if !part.declarations.is_empty() {
            lines.push(rule_line(&selector, &part.declarations));
        }
        for (states, declarations) in &part.state_declarations {
            let selectors = states.split(',').map(|state| format!("{selector}:{}", state.trim())).collect::<Vec<_>>().join(", ");
            lines.push(rule_line(&selectors, declarations));
        }
        for (suffix, declarations) in &part.descendant_rules {
            lines.push(rule_line(&format!("{selector}{suffix}"), declarations));
        }
    }
    for child in &part.children {
        part_rule_lines(child, lines);
    }
}

/// The structure file of one screen.
pub fn render_structure(root: &Part, screen_name: &str, source_path: &str) -> String {
    let mut lines = vec![
        format!("// {screen_name}, klasik tema. {GENERATED_FILE_MARK}: elle düzenlemeyin."),
        format!("// Kaynak: {source_path} ({GENERATOR_NAME})."),
    ];
    structure_lines(root, 0, &mut lines);
    lines.join("\n") + "\n"
}

/// The rules of a button look under `.class_name`.
fn look_rule_lines(class_name: &str, look: &ButtonLook) -> Vec<String> {
    look.rules("")
        .into_iter()
        .map(|(selector, declarations)| {
            let selector = if selector.is_empty() {
                format!(".{class_name}")
            } else {
                selector.split(',').map(|piece| format!(".{class_name}{}", piece.trim())).collect::<Vec<_>>().join(", ")
            };
            rule_line(&selector, &declarations)
        })
        .collect()
}

fn slot_size_rule([width, height]: [f64; 2]) -> String {
    format!("slot {{ width: {}; height: {}; }}", format_number(width), format_number(height))
}

/// What a translated screen tells the common style file and its own style file.
#[derive(Debug, Clone, Default)]
pub struct ScreenStyle {
    pub used_shared_rules: Vec<&'static str>,
    pub slot_size_counts: Vec<([f64; 2], usize)>,
    pub common_slot_size: Option<[f64; 2]>,
    pub button_look_rules: Vec<(String, ButtonLook)>,
    pub draggable_identifiers: Vec<String>,
    pub state_rules: Vec<(String, Declarations)>,
}

/// What `common.css` holds: the rules every screen of the theme gets before its own file.
///
/// * `shared_rule_keys`: the shared rules at least one screen uses.
/// * `slot_size`: the slot size most slots of the theme have; a screen with another usual size overrides it.
/// * `shared_looks`: class name -> button look, for the looks several screens share under the same class name.
/// * `conflicting_looks`: class name -> screens, where the same class name means different looks; those stay in the
///   files of their screens.
#[derive(Debug, Clone, Default)]
pub struct CommonStylesheet {
    pub shared_rule_keys: Vec<&'static str>,
    pub slot_size: Option<[f64; 2]>,
    pub shared_looks: BTreeMap<String, ButtonLook>,
    pub conflicting_looks: BTreeMap<String, Vec<String>>,
}

impl CommonStylesheet {
    /// `screens`: (screen name, style facts) of every screen of the theme, in screen order.
    pub fn from_screens<'a>(screens: impl IntoIterator<Item = (&'a str, &'a ScreenStyle)>) -> Self {
        let screens: Vec<(&str, &ScreenStyle)> = screens.into_iter().collect();
        let used_keys: BTreeSet<&str> = screens.iter().flat_map(|(_, style)| style.used_shared_rules.iter().copied()).collect();
        let shared_rule_keys = SHARED_RULES.iter().map(|rule| rule.key).filter(|key| used_keys.contains(key)).collect();
        let mut slot_sizes: Vec<([f64; 2], usize)> = Vec::new();
        for (_, style) in &screens {
            for (size, count) in &style.slot_size_counts {
                match slot_sizes.iter_mut().find(|(existing, _)| existing == size) {
                    Some(entry) => entry.1 += count,
                    None => slot_sizes.push((*size, *count)),
                }
            }
        }
        // The most frequent; among equals the smallest.
        let slot_size = slot_sizes
            .iter()
            .min_by(|first, second| second.1.cmp(&first.1).then_with(|| first.0.partial_cmp(&second.0).unwrap_or(std::cmp::Ordering::Equal)))
            .map(|(size, _)| *size);
        let mut uses: BTreeMap<&str, Vec<(&str, &ButtonLook)>> = BTreeMap::new();
        for (screen_name, style) in &screens {
            for (class_name, look) in &style.button_look_rules {
                uses.entry(class_name.as_str()).or_default().push((screen_name, look));
            }
        }
        let mut common = Self { shared_rule_keys, slot_size, ..Self::default() };
        for (class_name, screen_looks) in uses {
            if screen_looks.len() < 2 {
                continue;
            }
            let distinct: BTreeSet<ButtonLook> = screen_looks.iter().map(|(_, look)| look.normalized()).collect();
            if distinct.len() == 1 {
                common.shared_looks.insert(class_name.to_string(), screen_looks[0].1.clone());
            } else {
                common.conflicting_looks.insert(class_name.to_string(), screen_looks.iter().map(|(screen, _)| screen.to_string()).collect());
            }
        }
        common
    }

    pub fn holds_look(&self, class_name: &str, look: &ButtonLook) -> bool {
        self.shared_looks.get(class_name).is_some_and(|shared| shared.normalized() == look.normalized())
    }

    pub fn render(&self) -> String {
        let mut lines = vec![
            format!("/* Klasik temanın her ekranında geçerli kurallar. {GENERATED_FILE_MARK}: elle düzenlemeyin."),
            "   Her ekranın stil dosyasından önce yüklenir; ekranın kendi kuralları eşit özgüllükte bunları ezer.".to_string(),
            format!("   Üreten: {GENERATOR_NAME}. */"),
            String::new(),
            "* { position: absolute; }".to_string(),
        ];
        for rule in SHARED_RULES.iter().filter(|rule| self.shared_rule_keys.contains(&rule.key)) {
            lines.extend([String::new(), format!("/* {} */", rule.comment)]);
            lines.extend(rule.lines.iter().cloned());
        }
        if let Some(slot_size) = self.slot_size {
            lines.extend([
                String::new(),
                "/* Temadaki slotların çoğunun boyu; başka boyda slotları olan ekran kendi dosyasında ezer. */".to_string(),
                slot_size_rule(slot_size),
            ]);
        }
        if !self.shared_looks.is_empty() {
            lines.extend([String::new(), "/* --- Birden çok ekranda aynı sınıf adı ve aynı resimlerle geçen düğme görünümleri --- */".to_string()]);
            for (class_name, look) in &self.shared_looks {
                lines.extend(look_rule_lines(class_name, look));
            }
        }
        lines.join("\n") + "\n"
    }
}

/// The style file of one screen: what `common.css` (`common`) does not already say.
pub fn render_stylesheet(root: &Part, style: &ScreenStyle, screen_name: &str, source_path: &str, common: &CommonStylesheet) -> String {
    let mut lines = vec![
        format!("/* {screen_name}, klasik tema. {GENERATED_FILE_MARK}: elle düzenlemeyin."),
        format!("   Kaynak: {source_path} ({GENERATOR_NAME})."),
        format!("   Ortak kurallar (tahta, başlık çubuğu, slot, ipucu, paylaşılan düğme görünümleri): {COMMON_STYLESHEET_FILE_NAME} */"),
    ];
    if let Some(slot_size) = style.common_slot_size
        && Some(slot_size) != common.slot_size
    {
        lines.extend([String::new(), "/* Bu ekrandaki slotların olağan boyu. */".to_string(), slot_size_rule(slot_size)]);
    }
    let own_looks: Vec<&(String, ButtonLook)> = style.button_look_rules.iter().filter(|(class_name, look)| !common.holds_look(class_name, look)).collect();
    if !own_looks.is_empty() {
        lines.extend([String::new(), "/* --- Bu ekranda birden çok düğmenin paylaştığı görünümler --- */".to_string()]);
        for (class_name, look) in own_looks {
            lines.extend(look_rule_lines(class_name, look));
        }
    }
    if !style.draggable_identifiers.is_empty() {
        let selector = style.draggable_identifiers.iter().map(|identifier| format!("#{identifier}")).collect::<Vec<_>>().join(", ");
        lines.extend([
            String::new(),
            "/* Basılıp sürüklenince pencereyi taşıyan parçalar (orijinalde `movable` + `attach`). */".to_string(),
            rule_line(&selector, &Declarations::from([("drag", "window")])),
        ]);
    }
    lines.extend([String::new(), format!("/* --- {screen_name} --- */"), String::new()]);
    part_rule_lines(root, &mut lines);
    if !style.state_rules.is_empty() {
        lines.extend([
            String::new(),
            "/* Ekran mantığının parçalara verdiği sınıflar (orijinalde Python başka resim yükler ya da parçayı taşır). */".to_string(),
        ]);
        lines.extend(style.state_rules.iter().map(|(selector, declarations)| rule_line(selector, declarations)));
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_children_share_their_parent_line() {
        let mut root = Part::new("window", Some("root".into()), &[]);
        let mut bar = Part::new("panel", Some("bar".into()), &["slot-bar"]);
        bar.children.push(Part::new("line", None, &["edge-top"]));
        bar.children.push(Part::new("line", None, &["edge-left"]));
        root.children.push(bar);
        root.children.push(Part::new("line", None, &["edge-top"]));
        let text = render_structure(&root, "test", "uiscript/test.py");
        assert_eq!(
            text.lines().skip(2).collect::<Vec<_>>(),
            vec!["window#root {", "    panel#bar.slot-bar { line.edge-top  line.edge-left }", "    line.edge-top", "}"]
        );
    }

    #[test]
    fn place_and_size_lead_the_declarations() {
        let declarations = Declarations::from([("image", "\"a\""), ("height", "2"), ("left", "1")]);
        assert_eq!(rule_line("#a", &declarations), "#a { left: 1; height: 2; image: \"a\"; }");
    }

    #[test]
    fn state_declarations_become_selectors() {
        let mut part = Part::new("button", Some("ok".into()), &[]);
        part.state_declarations.push(("pressed, selected".into(), Declarations::from([("image", "\"b\"")])));
        let mut lines = Vec::new();
        part_rule_lines(&part, &mut lines);
        assert_eq!(lines, vec!["#ok:pressed, #ok:selected { image: \"b\"; }"]);
    }
}
