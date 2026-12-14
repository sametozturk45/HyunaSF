//! One part of a theme structure file (`.ui`) together with the declarations of its own style rules (`.css`).
//!
//! Original counterpart: `Part` of `generate-classic-theme.py`. Declarations keep the order they were first set in
//! (setting a property again changes its value, not its place), like the `OrderedDict` of the original.

use super::formatting::format_number;

/// `property: value` pairs in the order they were first set.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Declarations(Vec<(String, String)>);

impl Declarations {
    /// Sets `property` to `value`; an existing property keeps its place.
    pub fn set(&mut self, property: &str, value: impl Into<String>) {
        let value = value.into();
        match self.0.iter_mut().find(|(name, _)| name == property) {
            Some(entry) => entry.1 = value,
            None => self.0.push((property.to_string(), value)),
        }
    }

    pub fn get(&self, property: &str) -> Option<&str> {
        self.0.iter().find(|(name, _)| name == property).map(|(_, value)| value.as_str())
    }

    pub fn contains(&self, property: &str) -> bool {
        self.get(property).is_some()
    }

    /// Removes `property` (the others keep their order).
    pub fn remove(&mut self, property: &str) {
        self.0.retain(|(name, _)| name != property);
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(name, value)| (name.as_str(), value.as_str()))
    }

    /// Sets every declaration of `other` (`dict.update`).
    pub fn update(&mut self, other: &Declarations) {
        for (name, value) in other.iter() {
            self.set(name, value);
        }
    }
}

impl<const COUNT: usize> From<[(&str, &str); COUNT]> for Declarations {
    fn from(pairs: [(&str, &str); COUNT]) -> Self {
        let mut declarations = Declarations::default();
        for (name, value) in pairs {
            declarations.set(name, value);
        }
        declarations
    }
}

/// One part of a structure file.
#[derive(Debug, Clone, Default)]
pub struct Part {
    /// `panel`, `text`, `button`, `slot`, ...
    pub kind: String,
    pub identifier: Option<String>,
    pub classes: Vec<String>,
    /// The quoted text after the heading (`text#title "@INVENTORY_TITLE"`).
    pub text: Option<String>,
    pub children: Vec<Part>,
    pub declarations: Declarations,
    /// State name (`hover`, `pressed, selected`, ...) -> declarations.
    pub state_declarations: Vec<(String, Declarations)>,
    /// (selector text after the part's own selector, declarations).
    pub descendant_rules: Vec<(String, Declarations)>,
    /// A `// ...` comment after the part's heading.
    pub comment: Option<String>,
}

impl Part {
    pub fn new(kind: &str, identifier: Option<String>, classes: &[&str]) -> Self {
        Self { kind: kind.to_string(), identifier, classes: classes.iter().map(|class| class.to_string()).collect(), ..Self::default() }
    }

    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }

    /// Sets a declaration to a text value.
    pub fn set(&mut self, property: &str, value: impl Into<String>) {
        self.declarations.set(property, value);
    }

    /// Sets a declaration to a number, written the theme way ([`format_number`]).
    pub fn set_number(&mut self, property: &str, value: f64) {
        self.declarations.set(property, format_number(value));
    }

    /// Every part of the tree (this one first, then the children depth first).
    pub fn visit<'a>(&'a self, visitor: &mut impl FnMut(&'a Part)) {
        visitor(self);
        for child in &self.children {
            child.visit(visitor);
        }
    }

    /// Every part of the tree, mutably, in the same order as [`Part::visit`].
    pub fn visit_mut(&mut self, visitor: &mut impl FnMut(&mut Part)) {
        visitor(self);
        for child in &mut self.children {
            child.visit_mut(visitor);
        }
    }

    /// The last part of the tree (in [`Part::visit`] order) with `identifier`.
    pub fn find_mut(&mut self, identifier: &str) -> Option<&mut Part> {
        if let Some(index) = self.children.iter().rposition(|child| child.contains(identifier)) {
            return self.children[index].find_mut(identifier);
        }
        (self.identifier.as_deref() == Some(identifier)).then_some(self)
    }

    /// Whether this part or one of its descendants has `identifier`.
    pub fn contains(&self, identifier: &str) -> bool {
        self.identifier.as_deref() == Some(identifier) || self.children.iter().any(|child| child.contains(identifier))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declarations_keep_the_first_place() {
        let mut declarations = Declarations::default();
        declarations.set("left", "1");
        declarations.set("top", "2");
        declarations.set("left", "3");
        assert_eq!(declarations.iter().collect::<Vec<_>>(), vec![("left", "3"), ("top", "2")]);
        declarations.remove("left");
        assert_eq!(declarations.iter().collect::<Vec<_>>(), vec![("top", "2")]);
    }

    #[test]
    fn parts_are_found_by_identifier() {
        let mut root = Part::new("window", Some("root".into()), &[]);
        root.children.push(Part::new("panel", Some("board".into()), &["board"]));
        root.children[0].children.push(Part::new("text", Some("title".into()), &[]));
        assert_eq!(root.find_mut("title").map(|part| part.kind.clone()).as_deref(), Some("text"));
        assert!(root.find_mut("missing").is_none());
        let mut seen = Vec::new();
        root.visit(&mut |part| seen.push(part.identifier.clone().unwrap_or_default()));
        assert_eq!(seen, ["root", "board", "title"]);
    }
}
