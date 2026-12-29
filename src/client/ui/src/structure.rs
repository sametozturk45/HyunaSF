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

use crate::kinds;
use crate::list::ListRow;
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
    /// The part is a row template of a list, or inside one: it is never shown itself, rows are copies of it.
    pub is_template: bool,
    /// For a row of a list (a copy of a template): its number among the list's rows.
    pub list_row: Option<usize>,
}

/// A part that came from a row template: what the copy was made of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopiedPart {
    /// The part of the template this one is a copy of.
    pub source: ElementId,
    /// The text the row gives the part; `None` when it keeps its template's.
    pub text: Option<String>,
    /// The color the row gives the part's text; `None` when its style decides.
    pub text_color: Option<[u8; 4]>,
    /// How many hundredths of the part the row shows; `None` for all of it.
    pub filled_percent: Option<u8>,
    /// The row does without the part.
    pub is_left_out: bool,
}

/// The parts of one screen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Structure {
    elements: Vec<Element>,
    roots: Vec<ElementId>,
    ids: HashMap<String, ElementId>,
    /// How many parts the file has; the rows of the lists follow them in [`Self::elements`].
    written_count: usize,
    /// The rows of each list that has any, by the list's place.
    list_rows: std::collections::BTreeMap<usize, Vec<ListRow>>,
}

impl Structure {
    pub fn parse(source: &str) -> Result<Self, ThemeError> {
        let mut scanner = Scanner::new(source);
        let mut structure = Self::default();
        loop {
            scanner.skip_blank();
            if scanner.is_at_end() {
                structure.written_count = structure.elements.len();
                return Ok(structure);
            }
            let root = structure.parse_element(&mut scanner, None)?;
            structure.roots.push(root);
        }
    }

    fn parse_element(&mut self, scanner: &mut Scanner<'_>, parent: Option<ElementId>) -> Result<ElementId, ThemeError> {
        let kind = scanner.name("parça türü")?.to_owned();
        let element_id = ElementId(self.elements.len());
        // What stands inside a list is a row template, and so is everything inside that.
        let is_template = parent.is_some_and(|parent| self.elements[parent.0].is_template || self.elements[parent.0].kind == kinds::LIST);
        let mut element = Element { kind, id: None, classes: Vec::new(), text: None, parent, children: Vec::new(), is_template, list_row: None };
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

    /// How many parts the structure file has. The parts after them in [`Self::elements`] are the rows of the
    /// lists, which come and go.
    pub fn written_count(&self) -> usize {
        self.written_count
    }

    /// The rows the list `list` has right now.
    pub fn list_rows(&self, list: ElementId) -> &[ListRow] {
        self.list_rows.get(&list.0).map(Vec::as_slice).unwrap_or_default()
    }

    /// Gives the list `list` these rows, replacing the ones it had: every row becomes a copy of the template
    /// whose first class is the row's `template` (a row naming no template of the list is left out). The rows of
    /// all lists are made anew, so the places of row parts handed out before are void. Returns what each part
    /// after the written ones is a copy of, in their order.
    pub fn set_list_rows(&mut self, list: ElementId, rows: Vec<ListRow>) -> Vec<CopiedPart> {
        self.list_rows.insert(list.0, rows);
        self.elements.truncate(self.written_count);
        let written_count = self.written_count;
        for element in &mut self.elements {
            element.children.retain(|child| child.0 < written_count);
        }
        let mut copied_parts = Vec::new();
        let lists: Vec<(usize, Vec<ListRow>)> = self.list_rows.iter().map(|(list, rows)| (*list, rows.clone())).collect();
        for (list, rows) in lists {
            let templates: Vec<ElementId> = self.elements[list].children.clone();
            let shown_rows = rows.iter().filter_map(|row| Some((row, templates.iter().copied().find(|template| self.elements[template.0].classes.first() == Some(&row.template))?)));
            for (row_number, (row, template)) in shown_rows.collect::<Vec<_>>().into_iter().enumerate() {
                let copy = self.copy_template(template, ElementId(list), row, &mut copied_parts);
                self.elements[copy.0].list_row = Some(row_number);
                self.elements[copy.0].classes.extend(row.classes.iter().cloned());
                self.elements[list].children.push(copy);
            }
        }
        copied_parts
    }

    /// Copies the template part `source` and everything inside it for `row`, as a part inside `parent`.
    fn copy_template(&mut self, source: ElementId, parent: ElementId, row: &ListRow, copied_parts: &mut Vec<CopiedPart>) -> ElementId {
        let template = self.elements[source.0].clone();
        let copy = ElementId(self.elements.len());
        let text = row.texts.iter().find(|(part_class, _)| template.classes.contains(part_class)).map(|(_, text)| text.clone());
        let text_color = row.text_colors.iter().find(|(part_class, _)| template.classes.contains(part_class)).map(|(_, color)| *color);
        let filled_percent = row.filled_percents.iter().find(|(part_class, _)| template.classes.contains(part_class)).map(|(_, percent)| *percent);
        let is_left_out = row.left_out_parts.iter().any(|part_class| template.classes.contains(part_class));
        copied_parts.push(CopiedPart { source, text, text_color, filled_percent, is_left_out });
        self.elements.push(Element { id: None, parent: Some(parent), children: Vec::new(), is_template: false, list_row: None, ..template.clone() });
        for child in template.children {
            let child_copy = self.copy_template(child, copy, row, copied_parts);
            self.elements[copy.0].children.push(child_copy);
        }
        copy
    }

    /// The list and the number of the row `element_id` is, or is inside of; `None` for a part of no row.
    pub fn list_row_of(&self, element_id: ElementId) -> Option<(ElementId, usize)> {
        self.ancestry(element_id).find_map(|element| Some((self.element(element).parent?, self.element(element).list_row?)))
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
