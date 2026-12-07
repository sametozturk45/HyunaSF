//! One screen as it is right now: its theme files' parts, what the screen's logic put into them (texts, items,
//! marks), where the user dragged it, and where every part ended up on the surface.
//!
//! The logic names parts by their ids and never sees a position; a name the theme does not have is ignored here
//! (themes are checked against the ids a screen needs when they are loaded, see [`Structure::missing_ids`]).

use crate::kinds;
use crate::layout::{ContentMeasurer, LayoutRectangle, compute_layout, hidden_elements};
use crate::paint::{PaintCommand, PaintInput, SlotCell, paint_commands, tooltip_commands};
use crate::slots::{SlotGridStyle, SlotItem, TooltipLine};
use crate::structure::{ElementId, Structure};
use crate::style::{ComputedStyle, ElementState};
use crate::stylesheet::StyleSheet;
use crate::value::Value;

/// Marks a text of a structure file as a key of the translation table instead of the text to show.
pub const TRANSLATION_KEY_MARK: char = '@';

/// The surface screens are laid out on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InterfaceSurface {
    /// Width and height in physical pixels.
    pub viewport_size: [f32; 2],
    /// The interface scale: how many physical pixels one theme pixel is.
    pub scale: f32,
}

/// What lies at a point of a screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HitTarget {
    /// The topmost part there.
    pub element: ElementId,
    /// The cell there when that part is a slot part.
    pub cell: Option<usize>,
}

/// What the user may type into an `input` part. The screen's logic sets it: it is what the text is for (a count,
/// a name), not a look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputRule {
    /// The most characters the text may have.
    pub maximum_length: usize,
    /// Only the digits 0 to 9 are taken.
    pub digits_only: bool,
}

impl Default for InputRule {
    fn default() -> Self {
        Self { maximum_length: usize::MAX, digits_only: false }
    }
}

/// A key that changes the text of the input that has the keyboard, or moves its caret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEditKey {
    /// Removes the character before the caret.
    Backspace,
    /// Removes the character at the caret.
    Delete,
    Left,
    Right,
    Home,
    End,
}

pub struct ScreenView {
    structure: Structure,
    style_sheet: StyleSheet,
    /// By [`ElementId::index`], like everything below.
    states: Vec<ElementState>,
    texts: Vec<Option<String>>,
    slot_items: Vec<Vec<SlotItem>>,
    /// The cell each slot part shows in its top left corner ([`Self::set_first_shown_cell`]).
    first_shown_cells: Vec<usize>,
    input_rules: Vec<InputRule>,
    /// The `input` part that has the keyboard.
    focused_input: Option<ElementId>,
    /// The character of the focused input's text the caret stands before.
    caret: usize,
    /// Whether the caret is drawn right now (it blinks).
    is_caret_shown: bool,
    /// Parts the screen's logic took away (the pages of a window that are not the open one).
    hidden_by_logic: Vec<bool>,
    /// How much of each part's own size is kept: 1 for all of it ([`Self::set_filled_share`]).
    filled_shares: Vec<f32>,
    /// How large what the program draws inside each part is, at interface scale 1 ([`Self::set_content_size`]).
    content_sizes: Vec<Option<[f32; 2]>>,
    /// How far the user dragged the screen from where its theme puts it, in theme pixels.
    offset: [f32; 2],
    hovered: Option<HitTarget>,
    carried_cell: Option<SlotCell>,
    surface: Option<InterfaceSurface>,
    styles: Vec<ComputedStyle>,
    hidden: Vec<bool>,
    /// On the surface, the user's drag included.
    rectangles: Vec<LayoutRectangle>,
    /// Something the layout depends on changed since [`Self::layout`] ran.
    is_layout_stale: bool,
    revision: u64,
}

impl ScreenView {
    pub fn new(structure: Structure, style_sheet: StyleSheet) -> Self {
        let count = structure.elements().len();
        Self {
            states: vec![ElementState::default(); count],
            texts: structure.texts(),
            slot_items: vec![Vec::new(); count],
            first_shown_cells: vec![0; count],
            input_rules: vec![InputRule::default(); count],
            focused_input: None,
            caret: 0,
            is_caret_shown: true,
            hidden_by_logic: vec![false; count],
            filled_shares: vec![1.0; count],
            content_sizes: vec![None; count],
            offset: [0.0, 0.0],
            hovered: None,
            carried_cell: None,
            surface: None,
            styles: Vec::new(),
            hidden: vec![false; count],
            rectangles: vec![LayoutRectangle::default(); count],
            is_layout_stale: true,
            revision: 0,
            structure,
            style_sheet,
        }
    }

    pub fn structure(&self) -> &Structure {
        &self.structure
    }

    /// The id of a part, if its theme gave it one.
    pub fn id_of(&self, element: ElementId) -> Option<&str> {
        self.structure.element(element).id.as_deref()
    }

    /// Goes up with every change of what the screen looks like; drawing prepared for an older number is out of date.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn touch(&mut self) {
        self.is_layout_stale = true;
        self.revision += 1;
    }

    /// Replaces every text that is a translation key (`@NAME`) with what `translate` knows for `NAME`; unknown
    /// keys stay as they are, so a missing translation is visible.
    pub fn translate_texts(&mut self, translate: &dyn Fn(&str) -> Option<String>) {
        for text in self.texts.iter_mut().flatten() {
            if let Some(translated) = text.strip_prefix(TRANSLATION_KEY_MARK).and_then(translate) {
                *text = translated;
            }
        }
        self.touch();
    }

    /// Shows `text` in the part `id`.
    pub fn set_text(&mut self, id: &str, text: impl Into<String>) {
        let Some(element) = self.structure.find(id) else { return };
        let text = Some(text.into());
        if self.texts[element.index()] != text {
            self.texts[element.index()] = text;
            if self.focused_input == Some(element) {
                self.caret = self.text_length(element);
            }
            self.touch();
        }
    }

    /// The text the part `id` shows right now (what the user typed, for an `input` part).
    pub fn text(&self, id: &str) -> Option<&str> {
        self.texts[self.structure.find(id)?.index()].as_deref()
    }

    /// Says what the user may type into the `input` part `id`.
    pub fn set_input_rule(&mut self, id: &str, rule: InputRule) {
        if let Some(element) = self.structure.find(id) {
            self.input_rules[element.index()] = rule;
        }
    }

    fn text_length(&self, element: ElementId) -> usize {
        self.texts[element.index()].as_deref().map_or(0, |text| text.chars().count())
    }

    pub fn focused_input(&self) -> Option<ElementId> {
        self.focused_input
    }

    /// Gives the keyboard to the `input` part `input`, the caret after its text, or takes it from the screen.
    pub(crate) fn set_focused_input(&mut self, input: Option<ElementId>) {
        let input = input.filter(|input| kinds::takes_text(&self.structure.element(*input).kind));
        if self.focused_input == input {
            return;
        }
        if let Some(previous) = self.focused_input {
            self.states[previous.index()].focused = false;
        }
        if let Some(input) = input {
            self.states[input.index()].focused = true;
            self.caret = self.text_length(input);
        }
        self.focused_input = input;
        self.touch();
    }

    /// Shows or hides the caret of the focused input (the desktop makes it blink).
    pub(crate) fn set_caret_shown(&mut self, is_shown: bool) {
        if self.is_caret_shown != is_shown {
            self.is_caret_shown = is_shown;
            if self.focused_input.is_some() {
                self.revision += 1;
            }
        }
    }

    /// Puts what the user typed into the focused input at the caret, as far as its rule lets it. Returns whether
    /// an input took the keyboard's text (even when its rule refused all of it).
    pub(crate) fn type_text(&mut self, typed: &str) -> bool {
        let Some(input) = self.focused_input else { return false };
        let rule = self.input_rules[input.index()];
        let mut characters: Vec<char> = self.texts[input.index()].as_deref().unwrap_or_default().chars().collect();
        let mut caret = self.caret.min(characters.len());
        for character in typed.chars().filter(|character| !character.is_control() && (!rule.digits_only || character.is_ascii_digit())) {
            if characters.len() >= rule.maximum_length {
                break;
            }
            characters.insert(caret, character);
            caret += 1;
        }
        self.replace_input_text(input, characters, caret);
        true
    }

    /// Applies an editing key to the focused input. Returns whether an input had the keyboard.
    pub(crate) fn edit_text(&mut self, key: TextEditKey) -> bool {
        let Some(input) = self.focused_input else { return false };
        let mut characters: Vec<char> = self.texts[input.index()].as_deref().unwrap_or_default().chars().collect();
        let mut caret = self.caret.min(characters.len());
        match key {
            TextEditKey::Backspace if caret > 0 => {
                caret -= 1;
                characters.remove(caret);
            }
            TextEditKey::Delete if caret < characters.len() => {
                characters.remove(caret);
            }
            TextEditKey::Left => caret = caret.saturating_sub(1),
            TextEditKey::Right => caret = (caret + 1).min(characters.len()),
            TextEditKey::Home => caret = 0,
            TextEditKey::End => caret = characters.len(),
            TextEditKey::Backspace | TextEditKey::Delete => {}
        }
        self.replace_input_text(input, characters, caret);
        true
    }

    fn replace_input_text(&mut self, input: ElementId, characters: Vec<char>, caret: usize) {
        let text: String = characters.into_iter().collect();
        if self.texts[input.index()].as_deref() != Some(text.as_str()) || self.caret != caret {
            self.texts[input.index()] = Some(text);
            self.caret = caret;
            self.touch();
        }
    }

    fn update_state(&mut self, element: ElementId, update: impl FnOnce(&mut ElementState)) {
        let mut state = self.states[element.index()];
        update(&mut state);
        if state != self.states[element.index()] {
            self.states[element.index()] = state;
            self.touch();
        }
    }

    /// Marks the part `id` as the chosen one of its group (`:selected` in the style file).
    pub fn set_selected(&mut self, id: &str, selected: bool) {
        if let Some(element) = self.structure.find(id) {
            self.update_state(element, |state| state.selected = selected);
        }
    }

    /// Makes the part `id` unusable (`:disabled`); a disabled button does not answer clicks.
    pub fn set_disabled(&mut self, id: &str, disabled: bool) {
        if let Some(element) = self.structure.find(id) {
            self.update_state(element, |state| state.disabled = disabled);
        }
    }

    /// Gives the part `id` the class `class` (or takes it away), for the style file to say what that looks like:
    /// this is how a screen's logic chooses between looks of a part (the face of the character's race) without
    /// knowing any picture or position itself.
    pub fn set_class(&mut self, id: &str, class: &str, is_present: bool) {
        let Some(element) = self.structure.find(id) else { return };
        if self.structure.set_class(element, class, is_present) {
            self.touch();
        }
    }

    /// Whether the part `id` has the class `class` right now.
    pub fn has_class(&self, id: &str, class: &str) -> bool {
        self.structure.find(id).is_some_and(|element| self.structure.element(element).classes.iter().any(|existing| existing == class))
    }

    /// Takes the part `id` and everything inside it away, as `display: none` in the style file would, or brings
    /// it back. This is how a screen's logic shows one page of several.
    pub fn set_hidden(&mut self, id: &str, hidden: bool) {
        let Some(element) = self.structure.find(id) else { return };
        if self.hidden_by_logic[element.index()] != hidden {
            self.hidden_by_logic[element.index()] = hidden;
            self.touch();
        }
    }

    /// Says how full the part `id` is, from 0 (empty) to 1 (full): this is how a screen's logic shows an amount
    /// (the hit points of a gauge). The part keeps that share of the size its style gives it, along the axis the
    /// style names (`fill-axis`): `horizontal` (the default) keeps its left end, `vertical` its bottom end. A
    /// picture that is repeated at its own size (`image-fit: tile`) is cut off there instead of squeezed.
    pub fn set_filled_share(&mut self, id: &str, share: f32) {
        let Some(element) = self.structure.find(id) else { return };
        let share = if share.is_finite() { share.clamp(0.0, 1.0) } else { 0.0 };
        if self.filled_shares[element.index()] != share {
            self.filled_shares[element.index()] = share;
            self.touch();
        }
    }

    /// Says how large what the program draws inside the part `id` is (`content: <name>`), in the part's own
    /// units (pixels at interface scale 1); `None` when there is nothing to draw. The part takes that width and
    /// height wherever its style sets none, as a part with a picture takes the picture's: this is how a window
    /// can be as large as a map picture that differs from map to map.
    pub fn set_content_size(&mut self, id: &str, size: Option<[f32; 2]>) {
        let Some(element) = self.structure.find(id) else { return };
        if self.content_sizes[element.index()] != size {
            self.content_sizes[element.index()] = size;
            self.touch();
        }
    }

    /// Where `point` (physical pixels on the surface) lies inside the part `id`, from the part's top left corner
    /// in the part's own units (pixels at interface scale 1); `None` when the point is outside the part or the
    /// part is not shown. The places of what the program draws inside a part are told the same way.
    pub fn point_inside(&self, id: &str, point: [f32; 2]) -> Option<[f32; 2]> {
        let element = self.structure.find(id)?;
        let (rectangle, scale) = (self.rectangles[element.index()], self.surface?.scale);
        let local = [point[0] - rectangle.left, point[1] - rectangle.top];
        let is_inside = local[0] >= 0.0 && local[1] >= 0.0 && local[0] < rectangle.width && local[1] < rectangle.height;
        (is_inside && !self.hidden[element.index()] && scale > 0.0).then(|| [local[0] / scale, local[1] / scale])
    }

    pub fn is_disabled(&self, element: ElementId) -> bool {
        self.states[element.index()].disabled
    }

    /// Whether the part is marked as the chosen one of its group (`:selected`).
    pub fn is_selected(&self, element: ElementId) -> bool {
        self.states[element.index()].selected
    }

    /// Puts `items` into the slot part `id`, replacing what was there.
    pub fn set_slot_items(&mut self, id: &str, items: Vec<SlotItem>) {
        let Some(element) = self.structure.find(id) else { return };
        if self.slot_items[element.index()] != items {
            self.slot_items[element.index()] = items;
            self.touch();
        }
    }

    /// Makes the slot part `id` show its cells from `cell` on: the part is one page of more cells than it has
    /// room for, and `cell` is the first one of the open page (a multiple of the part's `columns`). The items
    /// and the cells keep their numbers whatever page is open, so an item the user carries stays the same item
    /// when the page is turned under it.
    pub fn set_first_shown_cell(&mut self, id: &str, cell: usize) {
        let Some(element) = self.structure.find(id) else { return };
        if self.first_shown_cells[element.index()] != cell {
            self.first_shown_cells[element.index()] = cell;
            self.touch();
        }
    }

    /// The cell the slot part `slots` shows in its top left corner ([`Self::set_first_shown_cell`]).
    pub fn first_shown_cell(&self, slots: ElementId) -> usize {
        self.first_shown_cells[slots.index()]
    }

    /// The item covering `cell` of the slot part `slots`, whether its page is the open one or not.
    pub fn item_at(&self, (slots, cell): SlotCell) -> Option<&SlotItem> {
        SlotGridStyle::from_style(self.styles.get(slots.index())?).item_covering(&self.slot_items[slots.index()], cell)
    }

    /// How far the user dragged the screen, in theme pixels. Screen logic keeps this across theme changes.
    pub fn offset(&self) -> [f32; 2] {
        self.offset
    }

    pub fn set_offset(&mut self, offset: [f32; 2]) {
        let scale = self.surface.map_or(1.0, |surface| surface.scale);
        let moved = [(offset[0] - self.offset[0]) * scale, (offset[1] - self.offset[1]) * scale];
        if moved == [0.0, 0.0] {
            return;
        }
        self.offset = offset;
        // Moving the whole screen changes no part's size or style: the rectangles move along.
        for rectangle in &mut self.rectangles {
            rectangle.left += moved[0];
            rectangle.top += moved[1];
        }
        self.revision += 1;
    }

    /// Takes over where the user dragged `previous` to. A screen read anew from a theme stands in for the one it
    /// replaces: the theme decides where a screen starts, the user where it is now.
    pub fn with_offset_of(mut self, previous: &ScreenView) -> Self {
        self.offset = previous.offset;
        // The places worked out so far, if any, do not have the drag in them.
        self.touch();
        self
    }

    /// Places every part on `surface`. Cheap when nothing changed since the last call.
    pub fn layout(&mut self, surface: InterfaceSurface, content_measurer: &dyn ContentMeasurer) {
        if !self.is_layout_stale && self.surface == Some(surface) {
            return;
        }
        self.styles = self.style_sheet.computed_styles(&self.structure, &self.states);
        for (style, _) in self.styles.iter_mut().zip(&self.hidden_by_logic).filter(|(_, hidden)| **hidden) {
            style.set("display", vec![Value::Keyword("none".to_owned())]);
        }
        // A part takes the size of what the program draws in it wherever its style is silent.
        for (style, content_size) in self.styles.iter_mut().zip(&self.content_sizes).filter_map(|(style, size)| Some((style, (*size)?))) {
            for (property, length) in [("width", content_size[0]), ("height", content_size[1])] {
                if style.values(property).is_empty() {
                    style.set(property, vec![Value::Number(length)]);
                }
            }
        }
        self.hidden = hidden_elements(&self.structure, &self.styles);
        self.rectangles = compute_layout(&self.structure, &self.styles, &self.texts, surface.viewport_size, surface.scale, content_measurer);
        for ((rectangle, style), share) in self.rectangles.iter_mut().zip(&self.styles).zip(&self.filled_shares).filter(|(_, share)| **share < 1.0) {
            if style.keyword("fill-axis") == Some("vertical") {
                let kept_height = (rectangle.height * share).round();
                (rectangle.top, rectangle.height) = (rectangle.top + rectangle.height - kept_height, kept_height);
            } else {
                rectangle.width = (rectangle.width * share).round();
            }
        }
        let moved = self.offset.map(|distance| distance * surface.scale);
        for (rectangle, hidden) in self.rectangles.iter_mut().zip(&self.hidden) {
            if !hidden {
                rectangle.left += moved[0];
                rectangle.top += moved[1];
            }
        }
        self.surface = Some(surface);
        self.is_layout_stale = false;
        self.revision += 1;
    }

    /// Where the part is on the surface, as of the last [`Self::layout`].
    pub fn rectangle(&self, element: ElementId) -> LayoutRectangle {
        self.rectangles[element.index()]
    }

    pub fn style(&self, element: ElementId) -> Option<&ComputedStyle> {
        self.styles.get(element.index())
    }

    /// The topmost part at `point` (physical pixels): the last drawn one that is shown, has an area and does not
    /// let the pointer through (`pointer: none`). Tooltips are never hit.
    pub fn hit_test(&self, point: [f32; 2]) -> Option<HitTarget> {
        let contains = |rectangle: &LayoutRectangle| point[0] >= rectangle.left && point[0] < rectangle.left + rectangle.width && point[1] >= rectangle.top && point[1] < rectangle.top + rectangle.height;
        // A part that sticks out of the part it is in cannot be reached there, as in the old client
        // (`CWindow::PickWindow` does not look into a child the point is not in): boxes of the generated classic
        // theme do stick out and would otherwise take the clicks of what lies under them. The screen's root is
        // the exception: it only places the screen, whatever its own size.
        let is_inside_ancestors = |index: usize| self.structure.ancestry(ElementId(index)).skip(1).all(|ancestor| self.structure.element(ancestor).parent.is_none() || contains(&self.rectangles[ancestor.index()]));
        let index = (0..self.structure.elements().len()).rev().find(|index| {
            let kind = &self.structure.elements()[*index].kind;
            !self.hidden[*index] && kind != kinds::TOOLTIP && contains(&self.rectangles[*index]) && self.styles.get(*index).is_some_and(|style| style.keyword("pointer") != Some("none")) && is_inside_ancestors(*index)
        })?;
        let cell = if kinds::holds_items(&self.structure.elements()[index].kind) { SlotGridStyle::from_style(&self.styles[index]).resolve(self.rectangles[index], self.surface?.scale).cell_at(point).map(|cell| cell + self.first_shown_cells[index]) } else { None };
        Some(HitTarget { element: ElementId(index), cell })
    }

    /// Tells the screen what of it is under the pointer: that part and everything it is inside of are `:hover`.
    pub(crate) fn set_hovered(&mut self, hovered: Option<HitTarget>) {
        if self.hovered == hovered {
            return;
        }
        let chain_of = |target: Option<HitTarget>| target.map(|target| self.structure.ancestry(target.element).collect::<Vec<_>>()).unwrap_or_default();
        let (previous_chain, chain) = (chain_of(self.hovered), chain_of(hovered));
        for element in previous_chain {
            self.states[element.index()].hovered = false;
        }
        for element in chain {
            self.states[element.index()].hovered = true;
        }
        self.hovered = hovered;
        self.touch();
    }

    pub(crate) fn set_pressed(&mut self, element: ElementId, pressed: bool) {
        self.update_state(element, |state| state.pressed = pressed);
    }

    /// The cell whose item the user carries at the pointer (drawn faded in its place).
    pub(crate) fn set_carried_cell(&mut self, carried_cell: Option<SlotCell>) {
        if self.carried_cell != carried_cell {
            self.carried_cell = carried_cell;
            self.revision += 1;
        }
    }

    fn paint_input(&self) -> Option<PaintInput<'_>> {
        let hovered_cell = self.hovered.and_then(|target| Some((target.element, target.cell?)));
        Some(PaintInput { structure: &self.structure, styles: &self.styles, rectangles: &self.rectangles, hidden: &self.hidden, texts: &self.texts, slot_items: &self.slot_items, first_shown_cells: &self.first_shown_cells, hovered_cell, carried_cell: self.carried_cell, caret: self.focused_input.filter(|_| self.is_caret_shown).map(|input| (input, self.caret)), scale: self.surface?.scale })
    }

    /// The screen's drawing steps, back to front, as of the last [`Self::layout`].
    pub fn paint(&self, content_measurer: &dyn ContentMeasurer) -> Vec<PaintCommand> {
        self.paint_input().map_or_else(Vec::new, |input| paint_commands(&input, content_measurer))
    }

    /// The tooltip part to show for what is under the pointer, and its text: the `tooltip` child of the nearest
    /// part around the pointer that has one (so one tooltip part can serve every slot inside its parent). Over an
    /// item of a slot part the text is the item's.
    fn hovered_tooltip(&self) -> Option<(ElementId, Vec<TooltipLine>)> {
        let target = self.hovered?;
        let tooltip = self.structure.ancestry(target.element).find_map(|element| self.structure.child_of_kind(element, kinds::TOOLTIP))?;
        let item_lines = target.cell.and_then(|cell| self.item_at((target.element, cell))).map(|item| item.tooltip.clone()).filter(|lines| !lines.is_empty());
        let lines = item_lines.or_else(|| self.texts[tooltip.index()].as_deref().map(TooltipLine::lines_of)).filter(|lines| !lines.is_empty())?;
        (!self.hidden[tooltip.index()]).then_some((tooltip, lines))
    }

    /// The drawing steps of the tooltip for a pointer at `pointer`; empty when nothing under it has one.
    pub fn paint_tooltip(&self, pointer: [f32; 2], content_measurer: &dyn ContentMeasurer) -> Vec<PaintCommand> {
        let (Some(input), Some((tooltip, lines)), Some(surface)) = (self.paint_input(), self.hovered_tooltip(), self.surface) else { return Vec::new() };
        tooltip_commands(&input, tooltip, &lines, pointer, surface.viewport_size, content_measurer)
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/ui/view.rs"]
pub(crate) mod tests;
