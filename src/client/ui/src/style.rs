//! Which declarations apply to a part: the states a part can be in, the properties a theme may set, and the
//! outcome of matching a style sheet against a structure ([`ComputedStyle`]).
//!
//! As in CSS, a more specific rule wins over a less specific one (ids, then classes and states, then kinds), and
//! among equals the later rule wins. Unlike CSS nothing is inherited: a part has exactly what its own rules say.

use std::collections::HashMap;

use crate::structure::{ElementId, Structure};
use crate::stylesheet::{Compound, Rule, Selector, StyleSheet};
use crate::value::Value;

/// What the user is doing with a part, and how the game marked it. Style rules select on these with `:hover`,
/// `:pressed`, `:disabled`, `:selected` and `:focus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ElementState {
    pub hovered: bool,
    pub pressed: bool,
    pub disabled: bool,
    pub selected: bool,
    /// The part has the keyboard: what the user types goes into it.
    pub focused: bool,
}

impl ElementState {
    /// The state a selector word asks for (`hover` in `button:hover`).
    pub(crate) fn from_selector_word(word: &str) -> Option<Self> {
        let none = Self::default();
        match word {
            "hover" => Some(Self { hovered: true, ..none }),
            "pressed" => Some(Self { pressed: true, ..none }),
            "disabled" => Some(Self { disabled: true, ..none }),
            "selected" => Some(Self { selected: true, ..none }),
            "focus" => Some(Self { focused: true, ..none }),
            _ => None,
        }
    }

    pub(crate) fn union(self, other: Self) -> Self {
        Self { hovered: self.hovered || other.hovered, pressed: self.pressed || other.pressed, disabled: self.disabled || other.disabled, selected: self.selected || other.selected, focused: self.focused || other.focused }
    }

    /// Whether every state `required` asks for is set here.
    pub(crate) fn includes(self, required: Self) -> bool {
        self.union(required) == self
    }

    pub(crate) fn count(self) -> u32 {
        u32::from(self.hovered) + u32::from(self.pressed) + u32::from(self.disabled) + u32::from(self.selected) + u32::from(self.focused)
    }
}

/// Every property a style file may set. A name outside this list is a mistake in the file (most often a typo) and
/// is reported when the file is read.
pub const KNOWN_PROPERTIES: &[&str] = &[
    // Where the part is and how its children are arranged (`layout.rs`).
    "display", "position", "left", "top", "right", "bottom", "width", "height", "min-width", "min-height", "max-width", "max-height", "margin", "padding", "direction", "wrap", "gap", "align", "justify", "align-self", "grow", "shrink", "basis", "columns", "rows", "cell-size",
    // What the part looks like (`paint.rs`).
    "image", "image-fit", "frame", "frame-corners", "frame-edges", "frame-fill", "color", "background", "border-color", "border-width", "radius", "shadow", "opacity", "font-size", "text-color", "text-align", "text-wrap", "line-height", "cell-background", "cell-border-color", "cell-border-width", "cell-radius", "cell-highlight", "item-mark", "item-dim", "item-rest", "item-filter", "item-fit", "cell-lock", "fill-axis", "content", "caret-color",
    // How the part answers the pointer (`desktop.rs`).
    "pointer", "drag",
    // What the pointer looks like while the logic lends it the look of the part (`desktop.rs`).
    "pointer-image", "pointer-hotspot",
];

/// How narrowly a selector picks: ids, classes and states, kinds. Compared in that order.
pub(crate) type Specificity = (u32, u32, u32);

impl Compound {
    fn specificity(&self) -> Specificity {
        (u32::from(self.id.is_some()), self.classes.len() as u32 + self.state.count(), u32::from(self.kind.is_some()))
    }

    fn matches(&self, structure: &Structure, element_id: ElementId, states: &[ElementState]) -> bool {
        let element = structure.element(element_id);
        self.kind.as_ref().is_none_or(|kind| *kind == element.kind)
            && self.id.as_ref().is_none_or(|id| element.id.as_ref() == Some(id))
            && self.classes.iter().all(|class| element.classes.contains(class))
            && states.get(element_id.index()).copied().unwrap_or_default().includes(self.state)
    }
}

impl Selector {
    pub(crate) fn specificity(&self) -> Specificity {
        self.compounds.iter().map(Compound::specificity).fold((0, 0, 0), |sum, part| (sum.0 + part.0, sum.1 + part.1, sum.2 + part.2))
    }

    /// Whether the selector picks `element_id`: its last part must match the element itself, the parts before it
    /// some chain of the element's ancestors, nearest last.
    fn matches(&self, structure: &Structure, element_id: ElementId, states: &[ElementState]) -> bool {
        let Some((subject, ancestors)) = self.compounds.split_last() else { return false };
        if !subject.matches(structure, element_id, states) {
            return false;
        }
        let mut candidate = structure.element(element_id).parent;
        for compound in ancestors.iter().rev() {
            loop {
                let Some(ancestor) = candidate else { return false };
                candidate = structure.element(ancestor).parent;
                if compound.matches(structure, ancestor, states) {
                    break;
                }
            }
        }
        true
    }
}

/// The declarations that apply to one part, by property name.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ComputedStyle {
    declarations: HashMap<String, Vec<Value>>,
}

impl ComputedStyle {
    /// The values of `property`; empty when no rule sets it.
    pub fn values(&self, property: &str) -> &[Value] {
        self.declarations.get(property).map_or(&[], Vec::as_slice)
    }

    fn first(&self, property: &str) -> Option<&Value> {
        self.values(property).first()
    }

    pub fn number(&self, property: &str) -> Option<f32> {
        self.first(property)?.as_number()
    }

    pub fn keyword(&self, property: &str) -> Option<&str> {
        self.first(property)?.as_keyword()
    }

    pub fn text(&self, property: &str) -> Option<&str> {
        self.first(property)?.as_text()
    }

    pub fn color(&self, property: &str) -> Option<[f32; 4]> {
        self.first(property)?.as_color()
    }

    /// Sets `property` over whatever the style files say (what the screen's logic decides, like hiding a part).
    pub(crate) fn set(&mut self, property: &str, values: Vec<Value>) {
        self.declarations.insert(property.to_owned(), values);
    }

    /// The values of a four sided property (`margin`, `padding`) in the order top, right, bottom, left, by CSS's
    /// shorthand rules: one value for all sides, two for vertical and horizontal, four for each side.
    pub fn sides(&self, property: &str) -> [Option<&Value>; 4] {
        match self.values(property) {
            [all] => [Some(all); 4],
            [vertical, horizontal] => [Some(vertical), Some(horizontal), Some(vertical), Some(horizontal)],
            [top, right, bottom, left, ..] => [Some(top), Some(right), Some(bottom), Some(left)],
            _ => [None; 4],
        }
    }

    /// A four sided property whose sides are plain lengths, as top, right, bottom, left; zero where the style says
    /// nothing (or gives a share).
    pub fn side_lengths(&self, property: &str) -> [f32; 4] {
        self.sides(property).map(|side| side.and_then(Value::as_number).unwrap_or(0.0))
    }
}

impl StyleSheet {
    /// The style of one part. `states` holds the state of every part by [`ElementId::index`] (parts beyond its end
    /// are in no state): a rule like `button:hover text` looks at an ancestor's state.
    pub fn computed_style(&self, structure: &Structure, element_id: ElementId, states: &[ElementState]) -> ComputedStyle {
        let mut matching: Vec<&Rule> = self.rules().iter().filter(|rule| rule.selector.matches(structure, element_id, states)).collect();
        // Stable: rules of equal specificity keep their order in the file, so the later one is applied last.
        matching.sort_by_key(|rule| rule.selector.specificity());
        let mut style = ComputedStyle::default();
        for rule in matching {
            for declaration in &rule.declarations {
                style.declarations.insert(declaration.property.clone(), declaration.values.clone());
            }
        }
        style
    }

    /// The style of every part of `structure`, by [`ElementId::index`].
    pub fn computed_styles(&self, structure: &Structure, states: &[ElementState]) -> Vec<ComputedStyle> {
        (0..structure.elements().len()).map(|index| self.computed_style(structure, ElementId(index), states)).collect()
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/ui/style.rs"]
mod tests;
