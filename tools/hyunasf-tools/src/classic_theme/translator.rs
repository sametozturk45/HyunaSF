//! Turns the dumped `window` of one screen into theme parts.
//!
//! Original counterpart: `ScreenTranslator` of `generate-classic-theme.py`, which follows the original client:
//! `root/ui.py` (`PythonScriptLoader.LoadChildren` / `LoadElement*`: which keys every type reads; the part classes:
//! which pictures they are made of and how large they are) and `EterPythonLib/PythonWindow.cpp`
//! (`CWindow::UpdateRect` for alignment, `CExpandedImageBox` for scale and rendering rectangle, `CBar3D`, `CBox`,
//! `PythonGridSlotWindow.cpp` `ArrangeGridSlot`).
//!
//! The order of every call that hands out an id or counts something in the report is the original's: ids get
//! `-2`, `-3` ... in document order and the report keeps the first example of everything.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::formatting::{
    IdentifierRegistry, color_of, dashed_name, format_channel_color, format_number, format_share, picture_value, quoted, starts_with_letter, tidy_number,
};
use super::part::{Declarations, Part};
use super::pictures::{PictureCatalogue, PictureSize};
use super::python_values::{
    collapse_whitespace, is_truthy_at, non_empty_text_at, number_at, number_of, objects_at, python_round, python_str, python_str_at,
};
use super::render::ScreenStyle;
use super::report::GenerationReport;
use super::rules::{
    BOX_OUTLINE_CLASS, BOXED_BOARD_BORDER_CHANNELS, BUTTON_TYPES, CLOSE_BUTTON_IDENTIFIER, CLOSE_TOOLTIP_TEXT, COMMON_KEYS, DEFAULT_FONT_SIZE,
    EDGE_LINE_CLASSES, LARGE_FONT_SIZE, PLAIN_TEXT_COLOR, RESERVED_CLASS_NAMES, SELECTABLE_BUTTON_TYPES, SLIDER_BAR_PICTURE,
    THIN_SCROLL_BAR_BUTTON_PICTURE, TYPES_THE_ORIGINAL_SKIPS, box_kind_name, gauge_picture, shared_rule, thin_board_look, type_keys,
    unsupported_type_need,
};
use super::screen_length::{HORIZONTAL, NotALength, REFERENCE_SCREEN_SIZE, ScreenLength, VERTICAL, evaluate_at, expression_text, screen_length};

/// A size or placement pair (`[horizontal, vertical]`) where either side may be unknown.
pub type LengthPair = [Option<ScreenLength>; 2];

const UNKNOWN_PAIR: LengthPair = [None, None];
const INEXACT_DIVISION_NOTE: &str = "aşağı yuvarlayan bölme pay olarak yazıldı (en çok 1 piksel fark)";
const GRID_ALIGNMENT_NOTE: &str = "`slot` / `grid_table` hizalama anahtarı: orijinal yükleyici okumaz, uygulanmadı";

fn known(length: ScreenLength) -> Option<ScreenLength> {
    Some(length)
}

fn constant_pair(size: PictureSize) -> LengthPair {
    [known(ScreenLength::constant(size[0])), known(ScreenLength::constant(size[1]))]
}

/// The pictures of a button and whether it can be selected (radio / toggle button); buttons with the same look share
/// a class.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ButtonLook {
    /// default, over, down, disable
    pub pictures: [Option<String>; 4],
    pub is_selectable: bool,
}

impl ButtonLook {
    fn of(node: &Value, source_type: &str) -> Self {
        let pictures = ["default_image", "over_image", "down_image", "disable_image"].map(|key| non_empty_text_at(node, key).map(str::to_string));
        Self { pictures, is_selectable: SELECTABLE_BUTTON_TYPES.contains(&source_type) }
    }

    /// The look with its picture paths spelled one way, to compare the looks of different screens.
    pub fn normalized(&self) -> Self {
        Self { pictures: self.pictures.clone().map(|picture| picture.map(|path| PictureCatalogue::key(&path))), is_selectable: self.is_selectable }
    }

    /// (selector, declarations) of the look: plain, hover, pressed (and selected), disabled.
    pub fn rules(&self, selector: &str) -> Vec<(String, Declarations)> {
        let [default_picture, over_picture, down_picture, disabled_picture] = &self.pictures;
        let image = |path: &str| Declarations::from([("image", picture_value(path).as_str())]);
        let mut rules = Vec::new();
        if let Some(default_picture) = default_picture {
            rules.push((selector.to_string(), image(default_picture)));
        }
        let over_differs = over_picture.is_some() && over_picture != default_picture;
        if let Some(over_picture) = over_picture
            && over_differs
        {
            rules.push((format!("{selector}:hover"), image(over_picture)));
        }
        if let Some(down_picture) = down_picture
            && (Some(down_picture) != default_picture.as_ref() || over_differs)
        {
            let pressed = if self.is_selectable { format!("{selector}:pressed, {selector}:selected") } else { format!("{selector}:pressed") };
            rules.push((pressed, image(down_picture)));
        }
        if let Some(disabled_picture) = disabled_picture {
            rules.push((format!("{selector}:disabled"), image(disabled_picture)));
        }
        rules
    }
}

/// `os.path.splitext(os.path.basename(path))[0]` for a path with forward slashes.
fn file_stem(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name.rfind('.') {
        Some(dot) if name[..dot].chars().any(|character| character != '.') => &name[..dot],
        _ => name,
    }
}

static LOOK_NAME_SUFFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)[_\-]?(0?1|up|default|normal|off|n)$").expect("valid pattern"));

/// The translation of one screen.
pub struct ScreenTranslator<'catalogue> {
    pub screen_name: String,
    pictures: &'catalogue PictureCatalogue,
    /// What this screen adds to the report (merged into the run's report when the screen is written).
    pub findings: GenerationReport,
    identifiers: IdentifierRegistry,
    /// Keys of the shared rules the screen uses, in first use order.
    pub used_shared_rules: Vec<&'static str>,
    pub draggable_identifiers: Vec<String>,
    button_look_names: HashMap<ButtonLook, String>,
    button_look_counts: HashMap<ButtonLook, usize>,
    /// (class name, look) of the looks several buttons of the screen share, in first use order.
    pub button_look_rules: Vec<(String, ButtonLook)>,
    /// The slot size most slots of the screen have.
    pub common_slot_size: Option<[f64; 2]>,
    /// (width, height) of a slot entry -> how many entries of the screen have it, in first seen order.
    pub slot_size_counts: Vec<([f64; 2], usize)>,
}

impl<'catalogue> ScreenTranslator<'catalogue> {
    pub fn new(screen_name: &str, pictures: &'catalogue PictureCatalogue) -> Self {
        Self {
            screen_name: screen_name.to_string(),
            pictures,
            findings: GenerationReport::default(),
            identifiers: IdentifierRegistry::default(),
            used_shared_rules: Vec::new(),
            draggable_identifiers: Vec::new(),
            button_look_names: HashMap::new(),
            button_look_counts: HashMap::new(),
            button_look_rules: Vec::new(),
            common_slot_size: None,
            slot_size_counts: Vec::new(),
        }
    }

    /// What the translated screen tells the style files (moved out of the translator).
    pub fn take_style(&mut self) -> ScreenStyle {
        ScreenStyle {
            used_shared_rules: std::mem::take(&mut self.used_shared_rules),
            slot_size_counts: std::mem::take(&mut self.slot_size_counts),
            common_slot_size: self.common_slot_size,
            button_look_rules: std::mem::take(&mut self.button_look_rules),
            draggable_identifiers: std::mem::take(&mut self.draggable_identifiers),
            // Filled from the names table.
            state_rules: Vec::new(),
        }
    }

    // -- small helpers ----------------------------------------------------------------------------------------------

    pub fn use_shared_rule(&mut self, key: &str) {
        let key = shared_rule(key).key;
        if !self.used_shared_rules.contains(&key) {
            self.used_shared_rules.push(key);
        }
    }

    fn note_unsupported(&mut self, feature: &str, example: &str) {
        self.findings.unsupported_features.add(feature, &self.screen_name, Some(example));
    }

    fn note(&mut self, note: &str, example: &str) {
        self.findings.notes.add(note, &self.screen_name, Some(example));
    }

    /// The size of a picture; a picture no pack has is counted in the report.
    pub fn picture_size(&mut self, path: Option<&str>) -> Option<PictureSize> {
        let path = path.filter(|path| !path.is_empty())?;
        let size = self.pictures.size(path);
        if size.is_none() {
            self.findings.missing_pictures.add(path, &self.screen_name, None);
        }
        size
    }

    /// The [`ScreenLength`] of a size or position key; expressions without one are evaluated at the reference size.
    fn length(&mut self, node: &Value, key: &str) -> ScreenLength {
        let Some(value) = node.get(key) else {
            return ScreenLength::constant(0.0);
        };
        match screen_length(value) {
            Ok(length) => length,
            Err(NotALength) => {
                let number = evaluate_at(value, REFERENCE_SCREEN_SIZE).unwrap_or(0.0);
                let example = format!("{}.{key}", python_str_at(node, "name"));
                self.findings.reference_fallbacks.add(&expression_text(Some(value)), &self.screen_name, Some(&example));
                ScreenLength::constant(if ["x", "y", "width", "height"].contains(&key) { number.trunc() } else { number })
            }
        }
    }

    /// The constant of a key; a screen dependent value is evaluated at the reference size (and reported).
    fn number(&mut self, node: &Value, key: &str) -> f64 {
        let length = self.length(node, key);
        if !length.is_constant() {
            let example = format!("{}.{key}", python_str_at(node, "name"));
            self.findings.reference_fallbacks.add(&expression_text(node.get(key)), &self.screen_name, Some(&example));
            return length.value_at(REFERENCE_SCREEN_SIZE);
        }
        length.constant
    }

    fn flags(node: &Value) -> Vec<String> {
        node.get("style").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
    }

    /// The text a theme file shows for a dumped text: locale keys as `@KEY`, placeholders empty.
    fn text_value(&mut self, value: Option<&Value>, location: &str) -> String {
        let Some(value) = value else {
            return String::new();
        };
        if value.is_object() {
            if let Some(locale) = value.get("locale")
                && value.get("operator").is_none()
            {
                return format!("@{}", python_str(locale));
            }
            self.note_unsupported("hesaplanan yazı (ifade); boş bırakıldı", &format!("{location}: {}", expression_text(Some(value))));
            return String::new();
        }
        if let Some(number) = number_of(value) {
            return format_number(number);
        }
        let Some(text) = value.as_str() else {
            return String::new();
        };
        if !text.is_ascii() {
            self.findings.blanked_texts.add("ASCII dışı yer tutucu metin", &self.screen_name, Some(location));
            return String::new();
        }
        if text.contains('\n') || text.contains('\r') {
            self.note_unsupported("çok satırlı yazı; tek satıra indirildi", location);
            return collapse_whitespace(text);
        }
        text.to_string()
    }

    // -- sizes ------------------------------------------------------------------------------------------------------

    fn keyed_size(&mut self, node: &Value, minimum_width: Option<f64>, minimum_height: Option<f64>) -> [ScreenLength; 2] {
        let mut sizes = [self.length(node, "width"), self.length(node, "height")];
        for (axis, minimum) in [(HORIZONTAL, minimum_width), (VERTICAL, minimum_height)] {
            if let Some(minimum) = minimum
                && sizes[axis].is_constant()
            {
                sizes[axis] = ScreenLength::constant(minimum.max(sizes[axis].constant.trunc()));
            }
        }
        sizes
    }

    fn keyed_pair(&mut self, node: &Value) -> LengthPair {
        self.keyed_size(node, None, None).map(known)
    }

    /// Size of an expanded picture: its own size times `x_scale` / `y_scale` (`CExpandedImageBox::SetScale`).
    fn scaled_picture_size(&mut self, node: &Value, path: Option<&str>) -> LengthPair {
        let Some(size) = self.picture_size(path) else {
            return UNKNOWN_PAIR;
        };
        if node.get("x_scale").is_some() && node.get("y_scale").is_some() {
            let scales = [self.length(node, "x_scale"), self.length(node, "y_scale")];
            let mut result = UNKNOWN_PAIR;
            for axis in [HORIZONTAL, VERTICAL] {
                let scaled = scales[axis].times(size[axis]);
                result[axis] = Some(if scaled.is_constant() { ScreenLength::constant(scaled.constant.trunc()) } else { scaled });
            }
            return result;
        }
        constant_pair(size)
    }

    // -- placement --------------------------------------------------------------------------------------------------

    /// `CWindow::UpdateRect` for one axis, as (share of the parent, pixels).
    fn placement_along(
        &mut self,
        axis: usize,
        position: ScreenLength,
        alignment: Option<&str>,
        own_length: Option<ScreenLength>,
        parent_length: Option<ScreenLength>,
        location: &str,
    ) -> (f64, f64) {
        let own_known = own_length.filter(ScreenLength::is_constant);
        let parent_known = parent_length.filter(ScreenLength::is_constant);
        let alignment = alignment.unwrap_or("");
        if let Some(parent) = parent_known
            && ["center", "bottom", "right"].contains(&alignment)
            && position.is_constant()
            && (alignment != "center" || own_known.is_some())
        {
            let parent_pixels = parent.constant.trunc();
            let own_pixels = own_known.map_or(0.0, |own| own.constant.trunc());
            let offset = position.constant;
            if alignment != "center" {
                return (0.0, parent_pixels - offset);
            }
            if axis == HORIZONTAL {
                return (0.0, (parent_pixels / 2.0).trunc() - (own_pixels / 2.0).trunc() + offset);
            }
            return (0.0, ((parent_pixels - own_pixels) / 2.0).trunc() + offset);
        }
        let mut share = 0.0;
        let mut offset = position;
        if alignment == "bottom" || alignment == "right" {
            share = 1.0;
            offset = position.times(-1.0);
        } else if alignment == "center" {
            share = 0.5;
            match own_length {
                None => self.note("ortalanan parçanın boyu bilinmiyor (0 sayıldı)", location),
                Some(own) if own.is_constant() => offset = position.plus(&ScreenLength::constant((own.constant / 2.0).trunc()), -1.0),
                Some(own) => offset = position.plus(&own.times(0.5), -1.0),
            }
        }
        let mut pixels = offset.constant;
        if let Some(parent) = parent_known {
            pixels += share * parent.constant;
            share = 0.0;
        }
        let (factor, other_factor) = (offset.factors[axis], offset.factors[1 - axis]);
        if factor != 0.0 || other_factor != 0.0 {
            let parent_factor = parent_length.map_or(0.0, |parent| parent.factors[axis]);
            match parent_length {
                Some(parent) if other_factor == 0.0 && parent_factor != 0.0 && parent.factors[1 - axis] == 0.0 => {
                    let extra_share = factor / parent_factor;
                    share += extra_share;
                    pixels -= extra_share * parent.constant;
                }
                _ => {
                    pixels = offset.value_at(REFERENCE_SCREEN_SIZE);
                    self.findings.reference_fallbacks.add("konum üst parçanın payı olarak yazılamadı", &self.screen_name, Some(location));
                }
            }
        }
        if !offset.is_exact {
            self.findings.inexact_positions.add(INEXACT_DIVISION_NOTE, &self.screen_name, Some(location));
        }
        (share, pixels)
    }

    /// Writes `left` / `top` / `right` / `bottom` / `margin` and, for `drawn_size`, `width` / `height`.
    fn place(&mut self, part: &mut Part, node: &Value, own_size: LengthPair, parent_size: LengthPair, drawn_size: LengthPair, alignments: Option<[&str; 2]>) {
        let location = python_str_at(node, "name");
        let alignments: [Option<String>; 2] = match alignments {
            Some(pair) => pair.map(|alignment| Some(alignment.to_string())),
            None => ["horizontal_align", "vertical_align"].map(|key| node.get(key).and_then(Value::as_str).map(str::to_string)),
        };
        let positions = [self.length(node, "x"), self.length(node, "y")];
        const START_NAMES: [&str; 2] = ["left", "top"];
        const END_NAMES: [&str; 2] = ["right", "bottom"];
        const SIZE_NAMES: [&str; 2] = ["width", "height"];
        let mut margins = [0.0, 0.0];
        for axis in [HORIZONTAL, VERTICAL] {
            let (share, pixels) = self.placement_along(axis, positions[axis], alignments[axis].as_deref(), own_size[axis], parent_size[axis], &location);
            let (share, pixels) = (python_round(share, 6), tidy_number(pixels));
            let (own_length, parent_length, drawn_length) = (own_size[axis], parent_size[axis], drawn_size[axis]);
            if share == 0.0 {
                part.set_number(START_NAMES[axis], pixels);
            } else if let Some(own) = own_length.filter(|own| share == 1.0 && own.is_constant() && drawn_length.is_none_or(|drawn| drawn.is_constant())) {
                // `SCREEN_WIDTH - 176` with a width of 176: measured from the far edge instead.
                part.set_number(END_NAMES[axis], tidy_number(-pixels - own.constant));
            } else {
                part.set(START_NAMES[axis], format_share(share));
                margins[axis] = pixels;
            }
            let Some(drawn) = drawn_length else {
                continue;
            };
            let mut size_done = false;
            if drawn.is_constant() {
                part.set_number(SIZE_NAMES[axis], tidy_number(drawn.constant));
                size_done = true;
            } else if let Some(parent) = parent_length
                && parent.factors[axis] != 0.0
                && drawn.factors[1 - axis] == 0.0
                && parent.factors[1 - axis] == 0.0
            {
                let size_share = drawn.factors[axis] / parent.factors[axis];
                let rest = tidy_number(drawn.constant - size_share * parent.constant);
                if rest == 0.0 {
                    part.set(SIZE_NAMES[axis], format_share(size_share));
                    size_done = true;
                } else if python_round(size_share, 6) == 1.0 && share == 0.0 {
                    // As wide as the parent less a fixed amount: both edges are given instead of a width. `auto` keeps
                    // a part with a picture from taking the picture's size instead.
                    part.set_number(END_NAMES[axis], tidy_number(-rest - pixels));
                    part.set(SIZE_NAMES[axis], "auto");
                    size_done = true;
                }
            }
            if !size_done {
                part.set_number(SIZE_NAMES[axis], tidy_number(drawn.value_at(REFERENCE_SCREEN_SIZE).trunc()));
                self.findings.reference_fallbacks.add("boy üst parçanın payı olarak yazılamadı", &self.screen_name, Some(&location));
            }
            if !drawn.is_exact {
                self.findings.inexact_positions.add(INEXACT_DIVISION_NOTE, &self.screen_name, Some(&location));
            }
        }
        if margins != [0.0, 0.0] {
            part.set("margin", format!("{} 0 0 {}", format_number(margins[VERTICAL]), format_number(margins[HORIZONTAL])));
        }
    }

    /// `not_pick` and the `movable` / `attach` pair. Returns whether pressing this part drags the screen.
    fn apply_flags(&mut self, part: &mut Part, node: &Value, is_root: bool, parent_drags: bool, implied_flags: &[&str]) -> bool {
        let mut flags = Self::flags(node);
        flags.extend(implied_flags.iter().map(|flag| flag.to_string()));
        let location = python_str_at(node, "name");
        if node.get("sytle").is_some() {
            self.note("`sytle` yazım hatası: orijinal yükleyici bu anahtarı okumaz, bayraklar uygulanmadı", &location);
        }
        for flag in &flags {
            if !["movable", "attach", "not_pick", "float", "ltr"].contains(&flag.as_str()) {
                self.note(&format!("`style` bayrağı `{flag}` karşılıksız (yok sayıldı)"), &location);
            }
        }
        let has = |name: &str| flags.iter().any(|flag| flag == name);
        if has("not_pick") {
            part.set("pointer", "none");
            return false;
        }
        let drags = if is_root { has("movable") } else { has("attach") && parent_drags };
        if drags && let Some(identifier) = &part.identifier {
            self.draggable_identifiers.push(identifier.clone());
        }
        drags
    }

    // -- translation ------------------------------------------------------------------------------------------------

    /// The root part of the screen.
    pub fn translate(&mut self, window: &Value) -> Part {
        self.count_button_looks(window);
        self.common_slot_size = self.most_common_slot_size(window);
        // A root without a name is named after its screen.
        let name = window.get("name");
        let screen_name_value = Value::String(self.screen_name.clone());
        let dashed = dashed_name(&name.map_or_else(String::new, python_str));
        let root_name = if IdentifierRegistry::is_unnamed(&dashed) { Some(&screen_name_value) } else { name };
        let mut root = Part::new("window", Some(self.identifiers.for_part(root_name, None, "window")), &[]);
        let size = self.keyed_pair(window);
        let screen_size = [known(ScreenLength::new(0.0, 1.0, 0.0)), known(ScreenLength::new(0.0, 0.0, 1.0))];
        self.note_ignored_keys(window, "window", "<kök>");
        self.place(&mut root, window, size, screen_size, size, None);
        let drags = self.apply_flags(&mut root, window, true, false, &[]);
        self.add_children(&mut root, window, size, drags);
        let screen = self.screen_name.clone();
        self.findings.renamed_identifiers.extend(self.identifiers.renamed.iter().map(|(name, identifier)| (screen.clone(), name.clone(), identifier.clone())));
        self.findings.unnamed_identifiers.extend(self.identifiers.unnamed.iter().map(|identifier| (screen.clone(), identifier.clone())));
        root
    }

    fn add_children(&mut self, part: &mut Part, node: &Value, size: LengthPair, drags: bool) {
        let parent_identifier = part.identifier.clone();
        for child in objects_at(node, "children") {
            let translated = self.translate_part(child, size, drags, parent_identifier.as_deref());
            part.children.extend(translated);
        }
    }

    fn note_ignored_keys(&mut self, node: &Value, source_type: &str, shown_type: &str) {
        let type_known = type_keys(source_type).unwrap_or(&[]);
        let location = python_str_at(node, "name");
        for key in node.as_object().into_iter().flat_map(|entries| entries.keys()) {
            if !COMMON_KEYS.contains(&key.as_str()) && !type_known.contains(&key.as_str()) && key != "sytle" {
                self.findings.ignored_keys.add(&format!("{shown_type} / {key}"), &self.screen_name, Some(&location));
            }
        }
    }

    /// The theme parts of one dumped part (usually one; a slot window becomes one part per slot).
    fn translate_part(&mut self, node: &Value, parent_size: LengthPair, parent_drags: bool, parent_identifier: Option<&str>) -> Vec<Part> {
        let source_type = match node.get("type") {
            None => "window".to_string(),
            Some(value) => python_str(value),
        };
        self.findings.source_types.add(&source_type, &self.screen_name, None);
        if TYPES_THE_ORIGINAL_SKIPS.contains(&source_type.as_str()) || type_keys(&source_type).is_none() {
            let location = python_str_at(node, "name");
            self.findings.skipped_types.add(&source_type, &self.screen_name, Some(&location));
            return Vec::new();
        }
        self.note_ignored_keys(node, &source_type, &source_type);
        if unsupported_type_need(&source_type).is_some() {
            self.findings.unsupported_types.add(&source_type, &self.screen_name, None);
        }
        match source_type.as_str() {
            "slot" => self.translate_slot_window(node, parent_identifier),
            "text" => vec![self.translate_text(node, parent_size, parent_identifier)],
            _ if BUTTON_TYPES.contains(&source_type.as_str()) => vec![self.translate_button(node, &source_type, parent_size, parent_drags, parent_identifier)],
            "grid_table" => vec![self.translate_grid(node, parent_identifier)],
            _ => vec![self.translate_box(node, &source_type, parent_size, parent_drags, parent_identifier)],
        }
    }

    fn new_part(&mut self, node: &Value, kind: &str, parent_identifier: Option<&str>) -> Part {
        Part::new(kind, Some(self.identifiers.for_part(node.get("name"), parent_identifier, kind)), &[])
    }

    fn edge_lines(&mut self) -> Vec<Part> {
        self.use_shared_rule("edge-lines");
        EDGE_LINE_CLASSES.iter().map(|class_name| Part::new("line", None, &[class_name])).collect()
    }

    fn translate_box(&mut self, node: &Value, source_type: &str, parent_size: LengthPair, parent_drags: bool, parent_identifier: Option<&str>) -> Part {
        let mut part = self.new_part(node, box_kind_name(source_type), parent_identifier);
        let identifier = part.identifier.clone().unwrap_or_default();
        let mut size = UNKNOWN_PAIR;
        let mut drawn_size = UNKNOWN_PAIR;
        let mut implied_flags: &[&str] = &[];
        let mut first_children = Vec::new();
        let location = python_str_at(node, "name");
        match source_type {
            "window" | "listbox" | "listbox2" | "listboxex" | "render_target" | "editline" | "editline_centered" => {
                size = self.keyed_pair(node);
                drawn_size = size;
                if source_type.starts_with("editline") {
                    let limit = node.get("input_limit");
                    let limit_text = match limit.and_then(number_of) {
                        Some(number) => format_number(number),
                        None => expression_text(limit),
                    };
                    let mut details = vec![format!("input_limit {limit_text}")];
                    details.extend(["secret_flag", "only_number", "multi_line"].iter().filter(|key| is_truthy_at(node, key)).map(|key| key.to_string()));
                    if let Some(text) = node.get("text").filter(|text| !text.is_null() && text.as_str() != Some("")) {
                        details.push(format!("text {}", quoted(&self.text_value(Some(text), &location))));
                    }
                    part.comment = Some(details.join(", "));
                }
            }
            "board" | "board_with_titlebar" | "board_with_titlebar_without_button" => {
                let keyed = self.keyed_size(node, Some(64.0), Some(64.0));
                size = keyed.map(known);
                drawn_size = size;
                part.classes.push("board".into());
                self.use_shared_rule("board");
                if source_type != "board" {
                    // Both types build a `BoardWithTitleBar`, close button included (`LoadChildren`).
                    first_children = vec![self.board_title_bar(node, &identifier, keyed[HORIZONTAL])];
                }
            }
            "titlebar" => {
                size = [known(self.keyed_size(node, Some(64.0), None)[HORIZONTAL]), known(ScreenLength::constant(23.0))];
                drawn_size = [size[HORIZONTAL], None];
                part.classes.push("title-bar".into());
                self.use_shared_rule("title-bar");
                implied_flags = &["attach"];
                first_children = vec![self.close_button(&identifier)];
            }
            "horizontalbar" => {
                size = [known(self.keyed_size(node, Some(96.0), None)[HORIZONTAL]), known(ScreenLength::constant(17.0))];
                drawn_size = [size[HORIZONTAL], None];
                part.classes.push("horizontal-bar".into());
                self.use_shared_rule("horizontal-bar");
                implied_flags = &["attach"];
            }
            "thinboard" | "thinboard_gold" | "thinboard_circle" => {
                let look = thin_board_look(source_type).expect("thin board type");
                size = self.keyed_size(node, Some(look.minimum_size), Some(look.minimum_size)).map(known);
                drawn_size = size;
                part.classes.push(look.class_name.into());
                self.use_shared_rule(look.class_name);
                let pictures = self.pictures;
                if look.fill_fits_frame(|path| pictures.size(path)) {
                    self.use_shared_rule(&format!("{}-fill-color", look.class_name));
                } else {
                    self.use_shared_rule(&format!("{}-fill-part", look.class_name));
                    first_children = vec![Part::new("panel", None, &[&format!("{}-fill", look.class_name)])];
                }
            }
            "slotbar" => {
                size = self.keyed_pair(node);
                drawn_size = size;
                part.classes.push("slot-bar".into());
                self.use_shared_rule("slot-bar");
                // The lower and right lines of `CBar3D` fall one pixel outside the bar: not an inner border.
                first_children = self.edge_lines();
            }
            "bar" => {
                size = self.keyed_pair(node);
                drawn_size = size;
                if let Some(color) = color_of(node.get("color")) {
                    part.set("background", color);
                }
            }
            "box" => {
                // `RenderBox3d` draws the outline of a rectangle one pixel wider and higher than the part: a helper of
                // that size carries it as its inner border.
                size = self.keyed_pair(node);
                drawn_size = size;
                self.use_shared_rule("box-outline");
                first_children = vec![Part::new("panel", None, &[BOX_OUTLINE_CLASS])];
                let color = color_of(node.get("color")).unwrap_or_else(|| "#ffffff".to_string());
                part.descendant_rules.push((format!(" .{BOX_OUTLINE_CLASS}"), Declarations::from([("border-color", color.as_str())])));
            }
            "boxed_board" => {
                // `BoxedBoard.UpdateBoard`: four bars along the inside of the board and a base inside them, which is
                // what an (opaque) inner border over the background draws.
                size = self.keyed_size(node, Some(3.0), Some(3.0)).map(known);
                drawn_size = size;
                part.set("background", color_of(node.get("base_color")).unwrap_or_else(|| format_channel_color(0.0, 0.0, 0.0, 0.5)));
                let [red, green, blue, alpha] = BOXED_BOARD_BORDER_CHANNELS;
                part.set("border-color", format_channel_color(red, green, blue, alpha));
            }
            "line" => {
                size = self.keyed_pair(node);
                let (width, height) = (self.number(node, "width"), self.number(node, "height"));
                let color = color_of(node.get("color")).unwrap_or_else(|| "#ffffff".to_string());
                if width != 0.0 && height != 0.0 {
                    self.note_unsupported("eğik çizgi (`line`, hem genişliği hem yüksekliği var)", &location);
                } else {
                    drawn_size = [known(ScreenLength::constant(width.trunc().abs().max(1.0))), known(ScreenLength::constant(height.trunc().abs().max(1.0)))];
                    part.set("background", color);
                    part.set("pointer", "none");
                }
            }
            "image" => {
                size = self.picture_size(node.get("image").and_then(Value::as_str)).map_or(UNKNOWN_PAIR, constant_pair);
                if let Some(path) = non_empty_text_at(node, "image") {
                    part.set("image", picture_value(path));
                }
            }
            "expanded_image" => (size, drawn_size) = self.expanded_picture(&mut part, node),
            "ani_image" => (size, drawn_size) = self.animated_picture(&mut part, node),
            "gauge" => {
                size = [known(self.length(node, "width")), known(ScreenLength::constant(7.0))];
                drawn_size = [size[HORIZONTAL], None];
                part.classes.push("gauge".into());
                self.use_shared_rule("gauge");
                let mut fill = Part::new("image", Some(self.identifiers.unique(&format!("{identifier}-fill"))), &["gauge-fill"]);
                let picture = gauge_picture(&python_str_at(node, "color"));
                fill.set("image", picture_value(&picture));
                self.picture_size(Some(&picture));
                first_children = vec![fill];
            }
            "scrollbar" | "thin_scrollbar" | "scrollbar_flat" | "new_scrollbar" => {
                (size, drawn_size, first_children) = self.scroll_bar(&mut part, node, source_type);
            }
            "sliderbar" => {
                size = self.picture_size(Some(SLIDER_BAR_PICTURE)).map_or(UNKNOWN_PAIR, constant_pair);
                part.classes.push("slider".into());
                self.use_shared_rule("slider");
                first_children = vec![Part::new("image", Some(self.identifiers.unique(&format!("{identifier}-cursor"))), &["slider-cursor"])];
            }
            "mark" | "candidate_list" | "checkbox_biolog" => size = [known(ScreenLength::constant(0.0)), known(ScreenLength::constant(0.0))],
            _ => {}
        }
        self.place(&mut part, node, size, parent_size, drawn_size, None);
        let drags = self.apply_flags(&mut part, node, false, parent_drags, implied_flags);
        part.children.extend(first_children);
        self.add_children(&mut part, node, size, drags);
        part
    }

    /// The close button `TitleBar.MakeTitleBar` adds. The first one of a screen gets the id that hides it.
    fn close_button(&mut self, owner_identifier: &str) -> Part {
        let identifier = if self.identifiers.taken.contains(CLOSE_BUTTON_IDENTIFIER) {
            let identifier = self.identifiers.unique(&format!("{owner_identifier}-close"));
            self.note("ekranda birden çok kapatma düğmesi: sonrakiler `<başlık çubuğu>-close` adını aldı", &identifier);
            identifier
        } else {
            self.identifiers.unique(CLOSE_BUTTON_IDENTIFIER)
        };
        let mut button = Part::new("button", Some(identifier), &["close-button"]);
        button.children.push(Part::new("tooltip", None, &[]).with_text(CLOSE_TOOLTIP_TEXT));
        self.use_shared_rule("close-button");
        self.use_shared_rule("tooltip");
        button
    }

    /// The title bar and title of `BoardWithTitleBar`: at (8, 7), 15 narrower than the board.
    fn board_title_bar(&mut self, node: &Value, board_identifier: &str, board_width: ScreenLength) -> Part {
        let title_bar_identifier = self.identifiers.unique(&format!("{board_identifier}-title-bar"));
        let mut title_bar = Part::new("panel", Some(title_bar_identifier.clone()), &["title-bar"]);
        self.use_shared_rule("title-bar");
        title_bar.set_number("left", 8.0);
        title_bar.set_number("top", 7.0);
        let title_left = if board_width.is_constant() {
            let width = board_width.constant.trunc() - 15.0;
            title_bar.set_number("width", width);
            format_number((width / 2.0).trunc())
        } else {
            title_bar.set_number("right", 7.0);
            "50%".to_string()
        };
        let close = self.close_button(&title_bar_identifier);
        title_bar.children.push(close);
        let title_identifier = self.identifiers.unique(&format!("{board_identifier}-title"));
        let title_text = self.text_value(node.get("title"), board_identifier);
        let mut title = Part::new("text", Some(title_identifier), &[]).with_text(title_text);
        self.use_shared_rule("text");
        title.set("left", title_left);
        title.set_number("top", 4.0);
        title.set_number("width", 0.0);
        title.set("text-align", "center");
        title.set("text-color", PLAIN_TEXT_COLOR);
        title_bar.children.push(title);
        title_bar
    }

    /// `expanded_image`: scale stretches the picture, the rendering rectangle repeats or crops it.
    fn expanded_picture(&mut self, part: &mut Part, node: &Value) -> (LengthPair, LengthPair) {
        let path = node.get("image").and_then(Value::as_str);
        let location = python_str_at(node, "name");
        let natural = self.picture_size(path);
        let size = self.scaled_picture_size(node, path);
        let mut drawn_size = UNKNOWN_PAIR;
        if let Some(path) = path.filter(|path| !path.is_empty()) {
            part.set("image", picture_value(path));
        }
        let has_scale = node.get("x_scale").is_some() && node.get("y_scale").is_some();
        let rectangle = node.get("rect").and_then(Value::as_array).filter(|edges| edges.len() == 4);
        let Some(natural) = natural else {
            if has_scale || rectangle.is_some() {
                self.note_unsupported("resmi bulunamayan `expanded_image` ölçeği / kırpması uygulanamadı", &location);
            }
            return (size, drawn_size);
        };
        if has_scale {
            drawn_size = size;
        }
        if let Some(rectangle) = rectangle {
            let mut edges = Vec::with_capacity(4);
            for value in rectangle {
                edges.push(screen_length(value).unwrap_or_else(|NotALength| {
                    self.findings.reference_fallbacks.add(&expression_text(Some(value)), &self.screen_name, Some(&format!("{location}.rect")));
                    ScreenLength::constant(0.0)
                }));
            }
            let is_zero = |edge: &ScreenLength| edge.is_constant() && edge.constant == 0.0;
            let (left, top, right, bottom) = (edges[0], edges[1], edges[2], edges[3]);
            if !(is_zero(&left) && is_zero(&top)) {
                self.note_unsupported("`expanded_image` `rect`: sol / üst kenardan kırpma ya da uzatma (resmin başlangıcını kaydırma)", &location);
            }
            if has_scale && !edges.iter().all(is_zero) {
                self.note_unsupported("`expanded_image`: ölçek ile `rect` birlikte", &location);
            } else if !(is_zero(&right) && is_zero(&bottom)) {
                // The drawn rectangle grows (repeating the picture) or shrinks (cropping it) at the right and bottom.
                let grown = [
                    ScreenLength::constant(natural[0]).plus(&right.times(natural[0]), 1.0),
                    ScreenLength::constant(natural[1]).plus(&bottom.times(natural[1]), 1.0),
                ];
                drawn_size = grown.map(|length| known(if length.is_constant() { ScreenLength::constant(tidy_number(length.constant)) } else { length }));
                part.set("image-fit", "tile");
            }
        }
        (size, drawn_size)
    }

    fn animated_picture(&mut self, part: &mut Part, node: &Value) -> (LengthPair, LengthPair) {
        let frames: Vec<&str> = node.get("images").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
        let first = frames.first().copied();
        let mut size = self.scaled_picture_size(node, first);
        let mut drawn_size = UNKNOWN_PAIR;
        if let Some(first) = first.filter(|first| !first.is_empty()) {
            part.set("image", picture_value(first));
        }
        if node.get("x_scale").is_some() && node.get("y_scale").is_some() && size[0].is_some() {
            drawn_size = size;
        }
        if node.get("width").is_some() && node.get("height").is_some() {
            // `SetSize` after the frames: the window is this large, the frames keep their own size.
            size = self.keyed_pair(node);
        }
        let delay = self.number(node, "delay");
        part.comment = Some(format!("{} kare, gecikme {}", frames.len(), format_number(delay)));
        (size, drawn_size)
    }

    fn scroll_bar(&mut self, part: &mut Part, node: &Value, source_type: &str) -> (LengthPair, LengthPair, Vec<Part>) {
        let height = self.length(node, "size");
        let identifier = part.identifier.clone().unwrap_or_default();
        if source_type == "scrollbar" {
            part.classes.push("scroll-bar".into());
            self.use_shared_rule("scroll-bar");
            let mut track = Part::new("panel", None, &["scroll-bar-track"]);
            track.children.extend(self.edge_lines());
            let handle = Part::new("panel", Some(self.identifiers.unique(&format!("{identifier}-handle"))), &["scroll-bar-handle"]);
            let up = Part::new("button", Some(self.identifiers.unique(&format!("{identifier}-up"))), &["scroll-bar-up"]);
            let down = Part::new("button", Some(self.identifiers.unique(&format!("{identifier}-down"))), &["scroll-bar-down"]);
            return ([known(ScreenLength::constant(17.0)), known(height)], [None, known(height)], vec![track, handle, up, down]);
        }
        if source_type == "thin_scrollbar" {
            self.use_shared_rule("thin-scroll-bar");
            let button_size = self.picture_size(Some(THIN_SCROLL_BAR_BUTTON_PICTURE)).unwrap_or([0.0, 0.0]);
            let mut handle = Part::new("button", Some(self.identifiers.unique(&format!("{identifier}-handle"))), &["thin-scroll-bar-handle"]);
            handle.set_number("top", button_size[1]);
            let up = Part::new("button", Some(self.identifiers.unique(&format!("{identifier}-up"))), &["thin-scroll-bar-up"]);
            let down = Part::new("button", Some(self.identifiers.unique(&format!("{identifier}-down"))), &["thin-scroll-bar-down"]);
            let width = known(ScreenLength::constant(button_size[0]));
            return ([width, known(height)], [width, known(height)], vec![handle, up, down]);
        }
        let width = known(ScreenLength::constant(if source_type == "scrollbar_flat" { 11.0 } else { 17.0 }));
        ([width, known(height)], [width, known(height)], Vec::new())
    }

    // -- text -------------------------------------------------------------------------------------------------------

    /// Color, size and the looks the format lacks (`LoadElementText`).
    fn text_look(&mut self, part: &mut Part, node: &Value, location: &str) {
        let channels: Vec<f64> = ["r", "g", "b"].iter().filter_map(|key| number_at(node, key)).collect();
        if channels.len() == 3 {
            part.set("text-color", format_channel_color(channels[0], channels[1], channels[2], 1.0));
        } else if let Some(color) = node.get("color").and_then(|color| color_of(Some(color))) {
            part.set("text-color", color);
        }
        if node.get("fontsize").and_then(Value::as_str) == Some("LARGE") {
            part.set_number("font-size", LARGE_FONT_SIZE);
        } else if let Some(font_name) = node.get("fontname").and_then(Value::as_str).filter(|name| name.contains(':')) {
            let (family, size_text) = font_name.rsplit_once(':').expect("contains a colon");
            if !size_text.is_empty()
                && size_text.chars().all(|character| character.is_ascii_digit())
                && let Ok(size) = size_text.parse::<i64>()
                && size != DEFAULT_FONT_SIZE
            {
                part.set_number("font-size", size as f64);
            }
            if family.to_lowercase() != "tahoma" {
                self.note_unsupported("yazı tipi ailesi (`fontname`)", &format!("{location}: {font_name}"));
            }
        }
        if is_truthy_at(node, "outline") {
            self.note_unsupported("yazı dış çizgisi (`outline`)", location);
        }
    }

    fn translate_text(&mut self, node: &Value, parent_size: LengthPair, parent_identifier: Option<&str>) -> Part {
        let location = python_str_at(node, "name");
        let mut part = self.new_part(node, "text", parent_identifier);
        let empty = Value::String(String::new());
        part.text = Some(self.text_value(Some(node.get("text").unwrap_or(&empty)), &location));
        self.use_shared_rule("text");
        self.text_look(&mut part, node, &location);
        let point = [known(ScreenLength::constant(0.0)), known(ScreenLength::constant(0.0))];
        let has_children = objects_at(node, "children").next().is_some();
        let mut across = match node.get("text_horizontal_align").and_then(Value::as_str) {
            Some("center") => "center",
            Some("right") => "end",
            _ => "start",
        };
        let mut down = match node.get("text_vertical_align").and_then(Value::as_str) {
            Some("center") => "center",
            Some("bottom") => "end",
            _ => "start",
        };
        let all_align = is_truthy_at(node, "all_align");
        if all_align {
            across = "center";
            down = "center";
        }
        if across != "start" || all_align {
            part.set_number("width", 0.0);
        }
        if down != "start" {
            part.set_number("height", 0.0);
        }
        if across != "start" || down != "start" {
            part.set("text-align", if down == "start" { across.to_string() } else { format!("{across} {down}") });
        }
        for flag in Self::flags(node) {
            if !["ltr", "not_pick", "attach", "float"].contains(&flag.as_str()) {
                self.note(&format!("`style` bayrağı `{flag}` karşılıksız (yok sayıldı)"), &location);
            }
        }
        let center: Option<[&str; 2]> = all_align.then_some(["center", "center"]);
        if !has_children {
            let coordinate = |key: &str| match node.get(key) {
                None => Some(0.0),
                Some(value) => number_of(value),
            };
            if all_align && let (Some(x), Some(y)) = (coordinate("x"), coordinate("y")) {
                // A point in the middle of the parent: the same as a text centered in a box as large as the parent.
                part.set_number("left", x);
                part.set_number("top", y);
                part.set("width", "100%");
                part.set("height", "100%");
                return part;
            }
            self.place(&mut part, node, point, parent_size, UNKNOWN_PAIR, center);
            return part;
        }
        // A text part is a leaf in the theme format: the text and its children share a box without size at its place.
        let anchor_identifier = self.identifiers.unique(&format!("{}-anchor", part.identifier.as_deref().unwrap_or_default()));
        let mut anchor = Part::new("panel", Some(anchor_identifier), &[]);
        self.note("alt parçalı yazı: `<kimlik>-anchor` kutusuna alındı", &location);
        self.place(&mut anchor, node, point, parent_size, point, center);
        part.set_number("left", 0.0);
        part.set_number("top", 0.0);
        anchor.children.push(part);
        self.add_children(&mut anchor, node, point, false);
        anchor
    }

    // -- buttons ----------------------------------------------------------------------------------------------------

    fn count_button_looks(&mut self, node: &Value) {
        if let Some(source_type) = node.get("type").and_then(Value::as_str)
            && BUTTON_TYPES.contains(&source_type)
        {
            let look = ButtonLook::of(node, source_type);
            if look.pictures[0].is_some() {
                *self.button_look_counts.entry(look).or_default() += 1;
            }
        }
        for child in objects_at(node, "children") {
            self.count_button_looks(child);
        }
    }

    /// The class of a look several buttons of the screen share, named after its first picture.
    fn button_look_class(&mut self, look: &ButtonLook) -> String {
        if let Some(name) = self.button_look_names.get(look) {
            return name.clone();
        }
        let first_picture = look.pictures[0].as_deref().unwrap_or_default().replace('\\', "/");
        let stem = file_stem(&first_picture);
        let stripped = LOOK_NAME_SUFFIX.replace_all(stem, "");
        let base_name = if stripped.is_empty() { stem.to_string() } else { stripped.into_owned() };
        let mut class_name = dashed_name(&base_name);
        if class_name.is_empty() {
            class_name = "button-look".to_string();
        }
        if !starts_with_letter(&class_name) {
            class_name = format!("look-{class_name}");
        }
        if look.is_selectable {
            // The same pictures on a radio or toggle button are another look (it also has `:selected`); the name says
            // so, which keeps one class name from meaning two looks in different screens.
            class_name.push_str("-selectable");
        }
        let is_taken = |candidate: &str| self.button_look_names.values().any(|name| name == candidate) || RESERVED_CLASS_NAMES.contains(candidate);
        let mut candidate = class_name.clone();
        let mut counter = 1;
        while is_taken(&candidate) {
            counter += 1;
            candidate = format!("{class_name}-{counter}");
        }
        self.button_look_names.insert(look.clone(), candidate.clone());
        self.button_look_rules.push((candidate.clone(), look.clone()));
        candidate
    }

    fn translate_button(&mut self, node: &Value, source_type: &str, parent_size: LengthPair, parent_drags: bool, parent_identifier: Option<&str>) -> Part {
        let location = python_str_at(node, "name");
        let mut part = self.new_part(node, "button", parent_identifier);
        let identifier = part.identifier.clone().unwrap_or_default();
        let look = ButtonLook::of(node, source_type);
        let mut size = UNKNOWN_PAIR;
        let mut drawn_size = UNKNOWN_PAIR;
        for path in &look.pictures {
            self.picture_size(path.as_deref());
        }
        if let Some(default_picture) = look.pictures[0].clone() {
            if let Some(picture) = self.picture_size(Some(&default_picture)) {
                size = constant_pair(picture);
            }
            if self.button_look_counts.get(&look).copied().unwrap_or(0) >= 2 {
                let class_name = self.button_look_class(&look);
                part.classes.push(class_name);
            } else {
                for (selector, declarations) in look.rules("") {
                    if selector.is_empty() {
                        part.declarations.update(&declarations);
                    } else {
                        let states = selector.split(',').map(|piece| piece.trim().trim_start_matches(':')).collect::<Vec<_>>().join(", ");
                        match part.state_declarations.iter_mut().find(|(existing, _)| *existing == states) {
                            Some(entry) => entry.1 = declarations,
                            None => part.state_declarations.push((states, declarations)),
                        }
                    }
                }
            }
        } else {
            if look.pictures[1..].iter().any(Option::is_some) {
                self.note("`default_image` olmayan düğmenin öbür resimleri yazılmadı", &location);
            }
            if node.get("width").is_some() && node.get("height").is_some() {
                size = self.keyed_pair(node);
                drawn_size = size;
            }
        }
        self.place(&mut part, node, size, parent_size, drawn_size, None);
        self.apply_flags(&mut part, node, false, parent_drags, &[]);
        if let Some(text) = node.get("text") {
            let mut label = Part::new("text", None, &[]).with_text(self.text_value(Some(text), &location));
            if node.get("text_x").is_some() {
                label.classes.push("button-label-left".into());
                self.use_shared_rule("button-label-left");
                label.identifier = Some(self.identifiers.unique(&format!("{identifier}-label")));
                let left = self.number(node, "text_x");
                label.set_number("left", tidy_number(left));
            } else {
                label.classes.push("button-label".into());
                self.use_shared_rule("button-label");
            }
            if let Some(color) = node.get("text_color").and_then(|color| color_of(Some(color))) {
                if label.identifier.is_none() {
                    label.identifier = Some(self.identifiers.unique(&format!("{identifier}-label")));
                }
                label.set("text-color", color);
            }
            if label.text.as_deref() == Some("") && label.identifier.is_none() {
                // A placeholder the screen's logic writes over while the game runs: it needs a name.
                label.identifier = Some(self.identifiers.unique(&format!("{identifier}-label")));
            }
            self.use_shared_rule("text");
            part.children.push(label);
        }
        self.add_children(&mut part, node, size, false);
        if let Some(tooltip_text) = node.get("tooltip_text") {
            let text = self.text_value(Some(tooltip_text), &location);
            part.children.push(Part::new("tooltip", None, &[]).with_text(text));
            self.use_shared_rule("tooltip");
            if node.get("tooltip_x").is_some() || node.get("tooltip_y").is_some() {
                self.note_unsupported("düğme ipucunun düğmeye göre yeri (`tooltip_x` / `tooltip_y`); ipucu imleçte çizilir", &location);
            }
        }
        part
    }

    // -- slots ------------------------------------------------------------------------------------------------------

    fn most_common_slot_size(&mut self, window: &Value) -> Option<[f64; 2]> {
        fn visit(node: &Value, sizes: &mut Vec<([f64; 2], usize)>) {
            if node.get("type").and_then(Value::as_str) == Some("slot") {
                for entry in objects_at(node, "slot") {
                    if let (Some(width), Some(height)) = (number_at(entry, "width"), number_at(entry, "height")) {
                        match sizes.iter_mut().find(|(size, _)| *size == [width, height]) {
                            Some(found) => found.1 += 1,
                            None => sizes.push(([width, height], 1)),
                        }
                    }
                }
            }
            for child in objects_at(node, "children") {
                visit(child, sizes);
            }
        }
        let mut sizes = Vec::new();
        visit(window, &mut sizes);
        // The first of the most frequent (`Counter.most_common(1)`).
        let most_common = sizes.iter().fold(None::<&([f64; 2], usize)>, |best, entry| match best {
            Some(best) if best.1 >= entry.1 => Some(best),
            _ => Some(entry),
        });
        let result = most_common.map(|(size, _)| *size);
        self.slot_size_counts = sizes;
        result
    }

    /// `item.EQUIPMENT_BODY` -> `equipment-body`; `item.X + 1` -> `x-plus-1`; 3 -> `<window>-slot-3`.
    fn slot_identifier_base(index: Option<&Value>, window_identifier: &str) -> String {
        let prefix = if window_identifier.ends_with("slot") { window_identifier.to_string() } else { format!("{window_identifier}-slot") };
        let Some(index) = index else {
            return format!("{prefix}-expression");
        };
        if let Some(number) = number_of(index) {
            return format!("{prefix}-{}", number.trunc() as i64);
        }
        if index.is_object() {
            if let Some(symbol) = index.get("symbol") {
                return dashed_name(python_str(symbol).rsplit('.').next().unwrap_or_default());
            }
            let linear = index.get("linear");
            let terms = linear.and_then(|linear| linear.get("terms")).and_then(Value::as_object);
            let constant = linear.and_then(|linear| linear.get("constant")).and_then(number_of).unwrap_or(0.0);
            if let Some(terms) = terms
                && terms.len() == 1
                && let Some((symbol, factor)) = terms.iter().next()
                && number_of(factor) == Some(1.0)
                && constant == constant.trunc()
            {
                let symbol_name = dashed_name(symbol.rsplit('.').next().unwrap_or_default());
                let constant = constant as i64;
                if constant == 0 {
                    return symbol_name;
                }
                return format!("{symbol_name}-{}-{}", if constant > 0 { "plus" } else { "minus" }, constant.abs());
            }
        }
        format!("{prefix}-expression")
    }

    fn base_picture_color(node: &Value) -> Option<String> {
        let channels: Vec<f64> = ["image_r", "image_g", "image_b", "image_a"].iter().filter_map(|key| number_at(node, key)).collect();
        if channels.len() != 4 {
            return None;
        }
        let color = format_channel_color(channels[0], channels[1], channels[2], channels[3]);
        (color != "#ffffff").then_some(color)
    }

    /// A `slot` window: one `slot` part per entry, placed in the window's parent (the window itself is not written).
    fn translate_slot_window(&mut self, node: &Value, parent_identifier: Option<&str>) -> Vec<Part> {
        let location = python_str_at(node, "name");
        let mut window_identifier = node.get("name").and_then(Value::as_str).map(dashed_name).unwrap_or_default();
        if IdentifierRegistry::is_unnamed(&window_identifier) {
            window_identifier = format!("{}-slot", parent_identifier.unwrap_or("screen"));
        }
        let origin = [self.number(node, "x"), self.number(node, "y")];
        let base_picture = non_empty_text_at(node, "image");
        let base_size = base_picture.and_then(|picture| self.picture_size(Some(picture)));
        let color = Self::base_picture_color(node);
        if is_truthy_at(node, "children") {
            self.note("`slot` penceresinin alt parçaları yazılmadı", &location);
        }
        if node.get("horizontal_align").is_some() || node.get("vertical_align").is_some() {
            self.note(GRID_ALIGNMENT_NOTE, &location);
        }
        let mut parts = Vec::new();
        self.use_shared_rule("slot");
        for entry in objects_at(node, "slot") {
            let base = Self::slot_identifier_base(entry.get("index"), &window_identifier);
            let mut part = Part::new("slot", Some(self.identifiers.unique(&base)), &[]);
            let (x, y) = (self.number(entry, "x"), self.number(entry, "y"));
            part.set_number("left", tidy_number(origin[0] + x));
            part.set_number("top", tidy_number(origin[1] + y));
            let entry_size = [self.number(entry, "width"), self.number(entry, "height")];
            if Some(entry_size) != self.common_slot_size {
                part.set_number("width", tidy_number(entry_size[0]));
                part.set_number("height", tidy_number(entry_size[1]));
            }
            if let Some(base_picture) = base_picture {
                part.set("image", picture_value(base_picture));
                if base_size.is_some_and(|size| size != entry_size) {
                    part.set("image-fit", "tile");
                    self.note("slot zemin resmi hücreden farklı boyda: döşenerek yazıldı (orijinal bir kez, kendi boyunda çizer)", &location);
                }
                if let Some(color) = &color {
                    part.set("color", color.clone());
                }
            }
            parts.push(part);
        }
        parts
    }

    /// `grid_table`: a grid of equal cells (`CGridSlotWindow::ArrangeGridSlot`).
    fn translate_grid(&mut self, node: &Value, parent_identifier: Option<&str>) -> Part {
        let location = python_str_at(node, "name");
        let mut part = self.new_part(node, "slots", parent_identifier);
        self.use_shared_rule("slot");
        let (columns, rows) = (self.number(node, "x_count").trunc(), self.number(node, "y_count").trunc());
        let cell = [self.number(node, "x_step"), self.number(node, "y_step")];
        let blank = [self.number(node, "x_blank"), self.number(node, "y_blank")];
        let (left, top) = (self.number(node, "x"), self.number(node, "y"));
        part.set_number("left", tidy_number(left));
        part.set_number("top", tidy_number(top));
        part.set_number("columns", columns);
        part.set_number("rows", rows);
        let cell_size = if cell[0] == cell[1] { format_number(cell[0]) } else { format!("{} {}", format_number(cell[0]), format_number(cell[1])) };
        part.set("cell-size", cell_size);
        if blank != [0.0, 0.0] {
            // `gap` is row gap, then column gap.
            part.set("gap", format!("{} {}", format_number(blank[1]), format_number(blank[0])));
        }
        if node.get("horizontal_align").is_some() || node.get("vertical_align").is_some() {
            self.note(GRID_ALIGNMENT_NOTE, &location);
        }
        if let Some(style) = node.get("style").and_then(Value::as_str) {
            self.note(&format!("`grid_table` `style: {style}` (seçim görünümü) karşılıksız"), &location);
        }
        if let Some(base_picture) = non_empty_text_at(node, "image") {
            part.set("image", picture_value(base_picture));
            part.set("image-fit", "tile");
            let base_size = self.picture_size(Some(base_picture));
            if blank != [0.0, 0.0] || base_size.is_some_and(|size| size != cell) {
                self.note_unsupported(
                    "slot ızgarasında hücre başına zemin resmi (aralıklı ızgara ya da hücreden farklı boyda resim); döşeme tam oturmaz",
                    &location,
                );
            }
            if let Some(color) = Self::base_picture_color(node) {
                part.set("color", color);
            }
        }
        let size = [known(ScreenLength::constant(columns * (cell[0] + blank[0]))), known(ScreenLength::constant(rows * (cell[1] + blank[1])))];
        self.add_children(&mut part, node, size, false);
        part
    }
}

#[cfg(test)]
#[path = "translator_tests.rs"]
mod tests;
