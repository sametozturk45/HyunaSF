//! One screen as it is right now: its theme files' parts, what the screen's logic put into them (texts, items,
//! marks), where the user dragged it, and where every part ended up on the surface.
//!
//! The logic names parts by their ids and never sees a position; a name the theme does not have is ignored here
//! (themes are checked against the ids a screen needs when they are loaded, see [`Structure::missing_ids`]).

use std::collections::HashMap;

use crate::kinds;
use crate::list::{BoundScrollBar, ListRow, ListScroll, ScrollBarParts};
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
    /// A password: every character is drawn as a star. The text itself stays what was typed.
    pub is_secret: bool,
}

impl Default for InputRule {
    fn default() -> Self {
        Self { maximum_length: usize::MAX, digits_only: false, is_secret: false }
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
    /// The color a list row gave a part's text ([`ListRow::with_text_color`]); `None` leaves it to the style.
    text_colors: Vec<Option<[f32; 4]>>,
    slot_items: Vec<Vec<SlotItem>>,
    /// The cell each slot part shows in its top left corner ([`Self::set_first_shown_cell`]).
    first_shown_cells: Vec<usize>,
    /// How many cells of each slot part take items ([`Self::set_usable_cell_count`]).
    usable_cell_counts: Vec<Option<usize>>,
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
    /// How tall the logic wants parts to be whose style does not say it, in theme pixels ([`Self::set_content_height`]).
    content_heights: HashMap<ElementId, f32>,
    /// How far along its track the handle of each slider stands, from 0 to 1 ([`Self::set_slider_share`]).
    slider_shares: HashMap<ElementId, f32>,
    /// How far the user dragged the screen from where its theme puts it, in theme pixels.
    offset: [f32; 2],
    hovered: Option<HitTarget>,
    carried_cell: Option<SlotCell>,
    surface: Option<InterfaceSurface>,
    styles: Vec<ComputedStyle>,
    hidden: Vec<bool>,
    /// On the surface, the user's drag included.
    rectangles: Vec<LayoutRectangle>,
    /// How far the user scrolled each list, in theme pixels ([`Self::set_list_scroll`]).
    list_scroll_offsets: HashMap<ElementId, f32>,
    /// How far each list with rows is scrolled and can be, as of the last [`Self::layout`].
    list_scrolls: HashMap<ElementId, ListScroll>,
    /// The lists whose newest row is the last one ([`Self::anchor_list_to_end`]).
    lists_anchored_to_end: Vec<ElementId>,
    /// The scroll bars the logic tied to lists ([`Self::bind_scroll_bar`]).
    scroll_bars: Vec<BoundScrollBar>,
    /// The box each part is cut off at, for the parts of list rows: their list's, on the surface like `rectangles`.
    clips: Vec<Option<LayoutRectangle>>,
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
            text_colors: vec![None; count],
            slot_items: vec![Vec::new(); count],
            first_shown_cells: vec![0; count],
            usable_cell_counts: vec![None; count],
            input_rules: vec![InputRule::default(); count],
            focused_input: None,
            caret: 0,
            is_caret_shown: true,
            hidden_by_logic: vec![false; count],
            filled_shares: vec![1.0; count],
            content_sizes: vec![None; count],
            content_heights: HashMap::new(),
            slider_shares: HashMap::new(),
            offset: [0.0, 0.0],
            hovered: None,
            carried_cell: None,
            surface: None,
            styles: Vec::new(),
            hidden: vec![false; count],
            rectangles: vec![LayoutRectangle::default(); count],
            list_scroll_offsets: HashMap::new(),
            list_scrolls: HashMap::new(),
            lists_anchored_to_end: Vec::new(),
            scroll_bars: Vec::new(),
            clips: vec![None; count],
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

    /// The character of the focused input's text the caret stands before.
    pub fn caret(&self) -> usize {
        self.caret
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

    /// The shown `input` part that comes after the one with the keyboard, in the order they are written and around; the
    /// same one when there is no other. `None` while no input has the keyboard.
    pub(crate) fn input_after_focused(&self) -> Option<ElementId> {
        let focused = self.focused_input?;
        let elements = self.structure.elements();
        let is_shown_input = |index: &usize| kinds::takes_text(&elements[*index].kind) && !self.hidden[*index];
        (focused.index() + 1..elements.len()).chain(0..=focused.index()).find(is_shown_input).map(ElementId)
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

    /// Puts the handle of the slider `id` at `share` of its way: 0 is the left end, 1 the right one. A slider nobody has
    /// moved yet stands at its left end. What the user does with it is told by
    /// [`crate::desktop::InterfaceEvent::SliderMoved`].
    pub fn set_slider_share(&mut self, id: &str, share: f32) {
        if let Some(slider) = self.structure.find(id) {
            self.move_slider(slider, share);
        }
    }

    pub(crate) fn move_slider(&mut self, slider: ElementId, share: f32) {
        let share = if share.is_finite() { share.clamp(0.0, 1.0) } else { 0.0 };
        if self.slider_share(slider) != share {
            self.slider_shares.insert(slider, share);
            self.touch();
        }
    }

    /// How far along its track the handle of `slider` stands, from 0 to 1.
    pub(crate) fn slider_share(&self, slider: ElementId) -> f32 {
        self.slider_shares.get(&slider).copied().unwrap_or(0.0)
    }

    /// The handle of `slider`: its first child.
    pub(crate) fn slider_handle(&self, slider: ElementId) -> Option<ElementId> {
        self.structure.element(slider).children.first().copied()
    }

    /// Where on the handle of `slider` a press at `x` takes hold of it, in physical pixels from the handle's left edge. A
    /// press beside the handle takes it by its middle: it jumps under the pointer.
    pub(crate) fn slider_grip(&self, slider: ElementId, x: f32) -> f32 {
        let handle = self.slider_handle(slider).map(|handle| self.rectangles[handle.index()]).unwrap_or_default();
        let grip = x - handle.left;
        if (0.0..handle.width).contains(&grip) { grip } else { handle.width * 0.5 }
    }

    /// How far along its track the handle of `slider` stands when the pointer at `x` holds it by `grip`; `None` for a
    /// track the handle cannot move on.
    pub(crate) fn slider_share_at(&self, slider: ElementId, x: f32, grip: f32) -> Option<f32> {
        let track = self.rectangles[slider.index()];
        let free_way = track.width - self.rectangles[self.slider_handle(slider)?.index()].width;
        (free_way > 0.0).then(|| ((x - grip - track.left) / free_way).clamp(0.0, 1.0))
    }

    /// Puts the handles of the sliders that were just placed where their shares say.
    fn place_slider_handles(&mut self) {
        for index in 0..self.structure.written_count() {
            let slider = ElementId(index);
            if self.structure.element(slider).kind != kinds::SLIDER || self.hidden[index] {
                continue;
            }
            let Some(handle) = self.slider_handle(slider) else { continue };
            let (track, handle_box) = (self.rectangles[index], self.rectangles[handle.index()]);
            let left = track.left + ((track.width - handle_box.width).max(0.0) * self.slider_share(slider)).round();
            self.shift(handle, [left - handle_box.left, 0.0]);
        }
    }

    /// Says how large what the program draws inside the part `id` is (`content: <name>`), in the part's own
    /// units (pixels at interface scale 1); `None` when there is nothing to draw. The part takes that width and
    /// height wherever its style sets none (or `auto`), as a part with a picture takes the picture's: this is how a window
    /// can be as large as a map picture that differs from map to map.
    pub fn set_content_size(&mut self, id: &str, size: Option<[f32; 2]>) {
        let Some(element) = self.structure.find(id) else { return };
        if self.content_sizes[element.index()] != size {
            self.content_sizes[element.index()] = size;
            self.touch();
        }
    }

    /// Makes the part `id` this tall (theme pixels) wherever its style sets no height: for a part the user may make
    /// taller, whose height the logic therefore keeps. `None` leaves the height to the layout again.
    pub fn set_content_height(&mut self, id: &str, height: Option<f32>) {
        let Some(element) = self.structure.find(id) else { return };
        let previous = match height {
            Some(height) => self.content_heights.insert(element, height),
            None => self.content_heights.remove(&element),
        };
        if previous != height {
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

    /// Lets only the first `count` cells the slot part `id` shows take items: the others are drawn as locked (the
    /// style's `cell-lock`). `None`, as in the beginning, locks none. What a locked cell means for an item that is put
    /// down on it is the screen logic's business.
    pub fn set_usable_cell_count(&mut self, id: &str, count: Option<usize>) {
        let Some(element) = self.structure.find(id) else { return };
        if self.usable_cell_counts[element.index()] != count {
            self.usable_cell_counts[element.index()] = count;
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

    /// Gives the list `id` these rows, replacing the ones it had ([`ListRow`]). Rows that are the same sorts of
    /// rows in the same order as before only change what they show: whatever the pointer is doing on them goes on.
    pub fn set_list_rows(&mut self, id: &str, rows: Vec<ListRow>) {
        let Some(list) = self.structure.find(id).filter(|list| self.structure.element(*list).kind == kinds::LIST) else { return };
        let previous = self.structure.list_rows(list);
        if previous == rows {
            return;
        }
        let keeps_shape = previous.len() == rows.len() && previous.iter().zip(&rows).all(|(previous, row)| previous.template == row.template);
        let written_count = self.structure.written_count();
        if !keeps_shape {
            // The parts of the rows will be other parts: nothing known about the old ones holds.
            self.set_hovered(None);
        }
        let copied_parts = self.structure.set_list_rows(list, rows);
        let count = written_count + copied_parts.len();
        if !keeps_shape {
            self.focused_input = self.focused_input.filter(|input| input.index() < written_count);
            self.carried_cell = self.carried_cell.filter(|(slots, _)| slots.index() < written_count);
            self.resize_parts(written_count);
            self.resize_parts(count);
        }
        for (index, part) in copied_parts.into_iter().enumerate() {
            // A part the row does not name shows its template's text, translated like every written text.
            self.texts[written_count + index] = part.text.or_else(|| self.texts[part.source.index()].clone());
            self.text_colors[written_count + index] = part.text_color.map(|color| color.map(|channel| f32::from(channel) / 255.0));
            self.filled_shares[written_count + index] = part.filled_percent.map_or(1.0, |percent| f32::from(percent) / 100.0);
            self.hidden_by_logic[written_count + index] = part.is_left_out;
        }
        self.touch();
    }

    /// Makes room in everything kept by part for `count` parts; new parts start like parts of a fresh screen.
    fn resize_parts(&mut self, count: usize) {
        self.states.resize(count, ElementState::default());
        self.texts.resize(count, None);
        self.text_colors.resize(count, None);
        self.slot_items.resize(count, Vec::new());
        self.first_shown_cells.resize(count, 0);
        self.usable_cell_counts.resize(count, None);
        self.input_rules.resize(count, InputRule::default());
        self.hidden_by_logic.resize(count, false);
        self.filled_shares.resize(count, 1.0);
        self.content_sizes.resize(count, None);
        self.styles.resize(count, ComputedStyle::default());
        self.hidden.resize(count, false);
        self.rectangles.resize(count, LayoutRectangle::default());
        self.clips.resize(count, None);
    }

    /// Whether `element` is a part of this screen as it is now (the parts of list rows come and go).
    pub fn contains(&self, element: ElementId) -> bool {
        element.index() < self.structure.elements().len()
    }

    /// The id of the list and the number of the row `element` is, or is inside of: how the logic learns which
    /// row a clicked part belongs to. `None` for a part of no row.
    pub fn list_row_of(&self, element: ElementId) -> Option<(&str, usize)> {
        let (list, row) = self.contains(element).then(|| self.structure.list_row_of(element)).flatten()?;
        Some((self.id_of(list)?, row))
    }

    /// Whether the row part `element`, or a part it is inside of up to its row, has the class `class`: how the
    /// logic tells what of a row was clicked.
    pub fn is_inside_class(&self, element: ElementId, class: &str) -> bool {
        self.contains(element) && self.structure.ancestry(element).take_while(|part| self.structure.element(*part).kind != kinds::LIST).any(|part| self.structure.element(part).classes.iter().any(|existing| existing == class))
    }

    /// Ties the scroll bar with these parts to the list `list_id`: from then on the bar shows how far the list
    /// is scrolled and scrolls it ([`ScrollBarParts`]). A theme without the bar or its handle has no scroll bar;
    /// the wheel scrolls the list all the same.
    pub fn bind_scroll_bar(&mut self, list_id: &str, parts: ScrollBarParts<'_>) {
        let find = |id: &str| self.structure.find(id);
        let (Some(list), Some(bar), Some(handle)) = (find(list_id), find(parts.bar), find(parts.handle)) else { return };
        let bound = BoundScrollBar { list, bar, handle, up_button: parts.up_button.and_then(find), down_button: parts.down_button.and_then(find) };
        if self.scroll_bars.contains(&bound) {
            return;
        }
        self.scroll_bars.retain(|existing| existing.bar != bar);
        self.scroll_bars.push(bound);
        self.touch();
    }

    /// How far the list `id` is scrolled and can be, as of the last [`Self::layout`].
    pub fn list_scroll(&self, id: &str) -> ListScroll {
        self.structure.find(id).and_then(|list| self.list_scrolls.get(&list)).copied().unwrap_or_default()
    }

    /// Scrolls the list `id` so that `offset` theme pixels of its rows are above its box (as far as the rows go).
    pub fn set_list_scroll(&mut self, id: &str, offset: f32) {
        if let Some(list) = self.structure.find(id) {
            self.scroll_list_to(list, offset);
        }
    }

    /// Makes the list `id` one that is read from its end (a chat): few rows stand at the bottom of its box, and a
    /// list that is scrolled to its end stays there when rows are added. One the user scrolled back stays where
    /// it is.
    pub fn anchor_list_to_end(&mut self, id: &str) {
        if let Some(list) = self.structure.find(id).filter(|list| !self.lists_anchored_to_end.contains(list)) {
            self.lists_anchored_to_end.push(list);
            self.scroll_list_to_end(id);
        }
    }

    /// Scrolls the list `id` to its last row.
    pub fn scroll_list_to_end(&mut self, id: &str) {
        if let Some(list) = self.structure.find(id) {
            // How far that is shows when the rows have their places; the layout takes the largest offset there is.
            self.list_scroll_offsets.insert(list, f32::MAX);
            self.touch();
        }
    }

    fn scroll_list_to(&mut self, list: ElementId, offset: f32) {
        let scale = self.surface.map_or(1.0, |surface| surface.scale);
        let maximum = self.list_scrolls.get(&list).map_or(f32::MAX, |scroll| scroll.maximum / scale);
        let offset = if offset.is_finite() { offset.clamp(0.0, maximum) } else { 0.0 };
        if self.list_scroll_offsets.get(&list).copied().unwrap_or(0.0) != offset {
            self.list_scroll_offsets.insert(list, offset);
            self.touch();
        }
    }

    /// Scrolls `list` by `distance` theme pixels, towards its end for a positive one.
    pub(crate) fn scroll_list_by(&mut self, list: ElementId, distance: f32) {
        self.scroll_list_to(list, self.list_scroll_offsets.get(&list).copied().unwrap_or(0.0) + distance);
    }

    /// The list a turn of the wheel over `element` scrolls: the nearest list around it, or the list of the
    /// nearest scroll bar around it. Only a list that has something to scroll takes the wheel.
    pub(crate) fn scrolled_list_at(&self, element: ElementId) -> Option<ElementId> {
        if !self.contains(element) {
            return None;
        }
        let list = self.structure.ancestry(element).find_map(|part| if self.structure.element(part).kind == kinds::LIST { Some(part) } else { self.scroll_bars.iter().find(|bar| bar.bar == part).map(|bar| bar.list) })?;
        self.list_scrolls.get(&list).is_some_and(|scroll| scroll.maximum > 0.0).then_some(list)
    }

    /// The scroll bar whose handle `element` is, or is inside of.
    pub(crate) fn scroll_bar_of_handle(&self, element: ElementId) -> Option<BoundScrollBar> {
        self.contains(element).then(|| self.structure.ancestry(element).find_map(|part| self.scroll_bars.iter().copied().find(|bar| bar.handle == part))).flatten()
    }

    /// The list the button `button` scrolls by a step, and the direction of the step (1 towards the end).
    pub(crate) fn scroll_button_step(&self, button: ElementId) -> Option<(ElementId, f32)> {
        self.scroll_bars.iter().find_map(|bar| if bar.up_button == Some(button) { Some((bar.list, -1.0)) } else if bar.down_button == Some(button) { Some((bar.list, 1.0)) } else { None })
    }

    /// Where the handle of `bar` may be: the top and the bottom of its way, in physical pixels.
    fn handle_way(&self, bar: BoundScrollBar) -> (f32, f32) {
        let bar_box = self.rectangles[bar.bar.index()];
        let top = bar.up_button.map(|button| self.rectangles[button.index()]).map_or(bar_box.top, |button| button.top + button.height);
        let bottom = bar.down_button.map(|button| self.rectangles[button.index()]).map_or(bar_box.top + bar_box.height, |button| button.top);
        (top, bottom)
    }

    /// The handle of `bar` was dragged `distance` physical pixels along the bar: its list follows.
    pub(crate) fn drag_scroll_handle(&mut self, bar: BoundScrollBar, distance: f32) {
        let (Some(scroll), Some(surface)) = (self.list_scrolls.get(&bar.list).copied(), self.surface) else { return };
        let (top, bottom) = self.handle_way(bar);
        let free_way = bottom - top - self.rectangles[bar.handle.index()].height;
        if free_way > 0.0 && surface.scale > 0.0 {
            self.scroll_list_by(bar.list, distance / free_way * scroll.maximum / surface.scale);
        }
    }

    /// Moves `element` and everything inside it by `distance` physical pixels, right and down.
    fn shift(&mut self, element: ElementId, distance: [f32; 2]) {
        for index in element.index()..self.rectangles.len() {
            if self.structure.ancestry(ElementId(index)).any(|part| part == element) {
                self.rectangles[index].left += distance[0];
                self.rectangles[index].top += distance[1];
            }
        }
    }

    /// Scrolls the rows of the lists that were just placed, notes where they are cut off, and puts the handles
    /// of the scroll bars where their lists are (a bar whose list has nothing to scroll is not shown).
    fn place_list_rows(&mut self, scale: f32) {
        let count = self.structure.elements().len();
        self.clips = vec![None; count];
        let previous_scrolls = std::mem::take(&mut self.list_scrolls);
        let written_count = self.structure.written_count();
        let owners: Vec<Option<ElementId>> = (written_count..count).map(|index| self.structure.list_row_of(ElementId(index)).map(|(list, _)| list)).collect();
        // How far below each list's box its last row ends, and how far above it that of a list read from its end.
        let mut rooms_below: HashMap<ElementId, f32> = HashMap::new();
        for (index, owner) in (written_count..count).zip(&owners) {
            let Some(list) = owner.filter(|list| !self.hidden[list.index()] && self.structure.element(ElementId(index)).list_row.is_some()) else { continue };
            let (row, list_box) = (self.rectangles[index], self.rectangles[list.index()]);
            let room_below = list_box.top + list_box.height - (row.top + row.height);
            if self.lists_anchored_to_end.contains(&list) {
                let smallest_room = rooms_below.entry(list).or_insert(f32::MAX);
                *smallest_room = smallest_room.min(room_below);
            }
            let overhang = (-room_below).max(0.0);
            let scroll = self.list_scrolls.entry(list).or_default();
            scroll.maximum = scroll.maximum.max(overhang.ceil());
        }
        for (list, scroll) in &mut self.list_scrolls {
            let wanted_offset = (self.list_scroll_offsets.get(list).copied().unwrap_or(0.0) * scale).round();
            let was_at_end = self.lists_anchored_to_end.contains(list) && previous_scrolls.get(list).is_none_or(|previous| wanted_offset >= previous.maximum);
            let wanted_offset = if was_at_end { scroll.maximum } else { wanted_offset };
            scroll.offset = wanted_offset.clamp(0.0, scroll.maximum);
            // What the user scrolled beyond the rows that are left is forgotten.
            if scale > 0.0 {
                self.list_scroll_offsets.insert(*list, scroll.offset / scale);
            }
        }
        for (index, owner) in (written_count..count).zip(&owners) {
            let Some(list) = owner else { continue };
            self.rectangles[index].top += rooms_below.get(list).copied().unwrap_or(0.0).max(0.0) - self.list_scrolls.get(list).map_or(0.0, |scroll| scroll.offset);
            self.clips[index] = Some(self.rectangles[list.index()]);
        }
        for bar in self.scroll_bars.clone() {
            let scroll = self.list_scrolls.get(&bar.list).copied().unwrap_or_default();
            if scroll.maximum <= 0.0 {
                for index in bar.bar.index()..count {
                    if self.structure.ancestry(ElementId(index)).any(|part| part == bar.bar) {
                        // Like a part with `display: none`: not shown, and without a place.
                        self.hidden[index] = true;
                        self.rectangles[index] = LayoutRectangle::default();
                    }
                }
                continue;
            }
            let (top, bottom) = self.handle_way(bar);
            let handle = self.rectangles[bar.handle.index()];
            let handle_top = top + ((bottom - top - handle.height).max(0.0) * scroll.share()).round();
            self.shift(bar.handle, [0.0, handle_top - handle.top]);
        }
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
        // Moving the whole screen changes no part's size or style: the rectangles move along, and so do the boxes the
        // rows of lists are cut off at (left behind, they would cut the rows where the list no longer is).
        for rectangle in self.rectangles.iter_mut().chain(self.clips.iter_mut().flatten()) {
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
        // A part takes the size of what the program draws in it wherever its style is silent; `auto` leaves it open, too
        // (a rule that takes back the size another one gave).
        for (style, content_size) in self.styles.iter_mut().zip(&self.content_sizes).filter_map(|(style, size)| Some((style, (*size)?))) {
            for (property, length) in [("width", content_size[0]), ("height", content_size[1])] {
                if style.values(property).is_empty() || style.keyword(property) == Some("auto") {
                    style.set(property, vec![Value::Number(length)]);
                }
            }
        }
        for (element, height) in &self.content_heights {
            if let Some(style) = self.styles.get_mut(element.index()).filter(|style| style.values("height").is_empty()) {
                style.set("height", vec![Value::Number(*height)]);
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
        self.place_list_rows(surface.scale);
        self.place_slider_handles();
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
        Some(PaintInput { structure: &self.structure, styles: &self.styles, rectangles: &self.rectangles, hidden: &self.hidden, texts: &self.texts, input_rules: &self.input_rules, text_colors: &self.text_colors, slot_items: &self.slot_items, first_shown_cells: &self.first_shown_cells, usable_cell_counts: &self.usable_cell_counts, clips: &self.clips, hovered_cell, carried_cell: self.carried_cell, caret: self.focused_input.filter(|_| self.is_caret_shown).map(|input| (input, self.caret)), scale: self.surface?.scale })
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
