//! Structure files (`.ui`): the parts of a screen and how they nest.
//!
//! ```text
//! window#inventory {
//!     panel#board.framed {
//!         text#title "@INVENTORY_TITLE"
//!         slots#bag
//!     }
//! }
//! ```
//!
//! A part is `kind`, optionally `#id`, any number of `.class`, optionally a quoted text, optionally children in
//! braces. Kinds, ids and classes are what the style file selects by; ids are also how screen logic finds its
//! parts, so an id may appear only once in a file. `//` and `/* */` start comments.

use std::collections::HashMap;

use crate::scanner::{Scanner, ThemeError};

/// A part's place in its [`Structure`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ElementId(pub(crate) usize);

impl ElementId {
    /// Position in [`Structure::elements`]; parents come before their children.
    pub fn index(self) -> usize {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    pub kind: String,
    pub id: Option<String>,
    pub classes: Vec<String>,
    /// The part's own text as the file has it. A text starting with `@` names an entry of the interface's
    /// translation table instead of being shown itself.
    pub text: Option<String>,
    pub parent: Option<ElementId>,
    pub children: Vec<ElementId>,
}

/// The parts of one screen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Structure {
    elements: Vec<Element>,
    roots: Vec<ElementId>,
    ids: HashMap<String, ElementId>,
}

impl Structure {
    pub fn parse(source: &str) -> Result<Self, ThemeError> {
        let mut scanner = Scanner::new(source);
        let mut structure = Self::default();
        loop {
            scanner.skip_blank();
            if scanner.is_at_end() {
                return Ok(structure);
            }
            let root = structure.parse_element(&mut scanner, None)?;
            structure.roots.push(root);
        }
    }

    fn parse_element(&mut self, scanner: &mut Scanner<'_>, parent: Option<ElementId>) -> Result<ElementId, ThemeError> {
        let kind = scanner.name("parça türü")?.to_owned();
        let element_id = ElementId(self.elements.len());
        let mut element = Element { kind, id: None, classes: Vec::new(), text: None, parent, children: Vec::new() };
        if scanner.accept('#') {
            let id = scanner.name("kimlik")?.to_owned();
            if self.ids.insert(id.clone(), element_id).is_some() {
                return Err(scanner.error(format!("'#{id}' kimliği iki kez kullanılmış")));
            }
            element.id = Some(id);
        }
        while scanner.accept('.') {
            element.classes.push(scanner.name("sınıf adı")?.to_owned());
        }
        scanner.skip_blank();
        if scanner.peek() == Some('"') {
            element.text = Some(scanner.quoted_text()?);
            scanner.skip_blank();
        }
        self.elements.push(element);
        if scanner.accept('{') {
            loop {
                scanner.skip_blank();
                if scanner.accept('}') {
                    break;
                }
                if scanner.is_at_end() {
                    return Err(scanner.error("'}' eksik"));
                }
                let child = self.parse_element(scanner, Some(element_id))?;
                self.elements[element_id.0].children.push(child);
            }
        }
        Ok(element_id)
    }

    /// Every part, parents before their children.
    pub fn elements(&self) -> &[Element] {
        &self.elements
    }

    pub fn element(&self, element_id: ElementId) -> &Element {
        &self.elements[element_id.0]
    }

    /// The parts at the top of the file (usually one window).
    /// Gives the part the class `class` or takes it away again; says whether that changed anything. The style
    /// file sees such a class like one written in the structure file.
    pub fn set_class(&mut self, element_id: ElementId, class: &str, is_present: bool) -> bool {
        let classes = &mut self.elements[element_id.0].classes;
        let position = classes.iter().position(|existing| existing == class);
        match (position, is_present) {
            (None, true) => classes.push(class.to_owned()),
            (Some(position), false) => drop(classes.remove(position)),
            _ => return false,
        }
        true
    }

    pub fn roots(&self) -> &[ElementId] {
        &self.roots
    }

    pub fn find(&self, id: &str) -> Option<ElementId> {
        self.ids.get(id).copied()
    }

    /// `element_id` and then its ancestors, nearest first.
    pub fn ancestry(&self, element_id: ElementId) -> impl Iterator<Item = ElementId> + '_ {
        std::iter::successors(Some(element_id), |current| self.element(*current).parent)
    }

    /// The first child of `element_id` that is of `kind`.
    pub fn child_of_kind(&self, element_id: ElementId, kind: &str) -> Option<ElementId> {
        self.element(element_id).children.iter().copied().find(|child| self.element(*child).kind == kind)
    }

    /// The ids among `required` this structure does not have: what a theme forgot to provide for a screen.
    pub fn missing_ids<'required>(&self, required: &[&'required str]) -> Vec<&'required str> {
        required.iter().copied().filter(|id| !self.ids.contains_key(*id)).collect()
    }

    /// Every part's text as the file has it, by [`ElementId::index`].
    pub fn texts(&self) -> Vec<Option<String>> {
        self.elements.iter().map(|element| element.text.clone()).collect()
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/ui/structure.rs"]
mod tests;
