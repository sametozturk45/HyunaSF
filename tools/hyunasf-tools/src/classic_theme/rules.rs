//! Fixed knowledge about the original client's parts: the shared style rules of the ready made parts, the thin
//! board looks, which original type becomes which theme kind and which keys every type reads.
//!
//! Original counterpart: the tables at the top of `generate-classic-theme.py`, which in turn come from `root/ui.py`
//! (`PythonScriptLoader.LoadChildren` / `LoadElement*`, the part classes `Board`, `TitleBar`, `ThinBoard`, ...) and
//! `EterPythonLib/PythonWindow.cpp` (`CBar3D`, `CBox`).

use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

pub const PATTERN_FOLDER: &str = "d:/ymir work/ui/pattern/";
pub const PUBLIC_FOLDER: &str = "d:/ymir work/ui/public/";
pub const SLIDER_BAR_PICTURE: &str = "d:/ymir work/ui/game/windows/sliderbar.sub";
pub const SLIDER_CURSOR_PICTURE: &str = "d:/ymir work/ui/game/windows/sliderbar_cursor.sub";
pub const THIN_SCROLL_BAR_BUTTON_PICTURE: &str = "d:/ymir work/ui/public/scrollbar_thin_up_button_01.sub";
pub const CLOSE_BUTTON_IDENTIFIER: &str = "close";
pub const CLOSE_TOOLTIP_TEXT: &str = "@UI_CLOSE";

/// Text colors of the original: `LoadElementText` (0.8549) and the C++ default of a text line (0.78).
pub const SCRIPT_TEXT_COLOR: &str = "#dadada";
pub const PLAIN_TEXT_COLOR: &str = "#c7c7c7";
pub const DEFAULT_FONT_SIZE: i64 = 12;
pub const LARGE_FONT_SIZE: f64 = 14.0;

const CORNER_NAMES: [&str; 4] = ["lefttop", "righttop", "rightbottom", "leftbottom"];
const EDGE_NAMES: [&str; 4] = ["top", "right", "bottom", "left"];

/// The four quoted pictures `folder + prefix + <name> + suffix` of a frame, separated by spaces.
fn frame_pictures(folder: &str, prefix: &str, suffix: &str, names: [&str; 4]) -> String {
    names.map(|name| format!("\"{folder}{prefix}{name}{suffix}\"")).join(" ")
}

/// One shared rule: its key, the comment written above it in `common.css` and its rule lines.
#[derive(Debug, Clone)]
pub struct SharedRule {
    pub key: &'static str,
    pub comment: &'static str,
    pub lines: Vec<String>,
}

/// The rules shared by the screens, in the order `common.css` writes them. A screen uses only some of them.
pub static SHARED_RULES: LazyLock<Vec<SharedRule>> = LazyLock::new(build_shared_rules);

fn rule(key: &'static str, comment: &'static str, lines: Vec<String>) -> SharedRule {
    SharedRule { key, comment, lines }
}

fn build_shared_rules() -> Vec<SharedRule> {
    let pattern = PATTERN_FOLDER;
    let public = PUBLIC_FOLDER;
    let gold_folder = format!("{pattern}thinboardgold/");
    let circle_folder = format!("{pattern}thinboardcircle/");
    vec![
        rule("board", "Pencere tahtası: köşeler kendi boyunda, kenarlar ve dolgu döşenir (ui.py, Board).", vec![format!(
            ".board {{\n    frame-corners: {};\n    frame-edges: {};\n    frame-fill: \"{pattern}board_base.tga\";\n}}",
            frame_pictures(pattern, "board_corner_", ".tga", CORNER_NAMES),
            frame_pictures(pattern, "board_line_", ".tga", EDGE_NAMES)
        )]),
        rule("title-bar", "Başlık çubuğu: iki uç resmi, arası döşenir (ui.py, TitleBar).", vec![format!(
            ".title-bar {{ height: 23; frame-edges: none \"{pattern}titlebar_right.tga\" none \"{pattern}titlebar_left.tga\"; frame-fill: \"{pattern}titlebar_center.tga\"; }}"
        )]),
        rule("close-button", "Kapatma düğmesi (ui.py, TitleBar.MakeTitleBar).", vec![
            format!(".close-button         {{ right: 3; top: 3; image: \"{public}close_button_01.sub\"; }}"),
            format!(".close-button:hover   {{ image: \"{public}close_button_02.sub\"; }}"),
            format!(".close-button:pressed {{ image: \"{public}close_button_03.sub\"; }}"),
        ]),
        rule("horizontal-bar", "Yatay çubuk: iki uç resmi, arası döşenir (ui.py, HorizontalBar).", vec![format!(
            ".horizontal-bar {{ height: 17; frame-edges: none \"{pattern}horizontalbar_right.tga\" none \"{pattern}horizontalbar_left.tga\"; frame-fill: \"{pattern}horizontalbar_center.tga\"; }}"
        )]),
        rule("thin-board", "İnce tahta: resimli çerçeve (ui.py, ThinBoard).", vec![format!(
            ".thin-board {{\n    frame-corners: {};\n    frame-edges: {};\n}}",
            frame_pictures(pattern, "thinboard_corner_", ".tga", CORNER_NAMES),
            frame_pictures(pattern, "thinboard_line_", ".tga", EDGE_NAMES)
        )]),
        rule("thin-board-fill-color", "İnce tahtanın içi: köşe ve kenarların bıraktığı alan yarı saydam siyah (ui.py, ThinBoard.Base).", vec![
            ".thin-board { frame-fill: #00000082; }".to_string(),
        ]),
        rule("thin-board-fill-part", "İnce tahtanın içi: çerçevenin bıraktığı alanla örtüşmediği için ayrı parça (ui.py, ThinBoard.Base).", vec![
            ".thin-board-fill { left: 16; top: 16; right: 16; bottom: 16; background: #00000082; pointer: none; }".to_string(),
        ]),
        rule("thin-board-gold", "Altın ince tahta: resimli çerçeve (ui.py, ThinBoardGold).", vec![format!(
            ".thin-board-gold {{\n    frame-corners: {};\n    frame-edges: {};\n}}",
            frame_pictures(&gold_folder, "thinboard_corner_", "_gold.tga", CORNER_NAMES),
            frame_pictures(&gold_folder, "thinboard_line_", "_gold.tga", EDGE_NAMES)
        )]),
        rule("thin-board-gold-fill-part", "Altın ince tahtanın içi: 0,8 saydamlıkta resim; `frame-fill` saydamlık taşımadığı için ayrı parça.", vec![format!(
            ".thin-board-gold-fill {{ left: 16; top: 16; right: 16; bottom: 16; width: auto; height: auto; image: \"{pattern}board_base.tga\"; image-fit: tile; opacity: 0.8; pointer: none; }}"
        )]),
        rule("thin-board-circle", "Yuvarlak köşeli ince tahta: resimli çerçeve (ui.py, ThinBoardCircle).", vec![format!(
            ".thin-board-circle {{\n    frame-corners: {};\n    frame-edges: {};\n}}",
            frame_pictures(&circle_folder, "thinboard_corner_", "_circle.tga", CORNER_NAMES),
            frame_pictures(&circle_folder, "thinboard_line_", "_circle.tga", EDGE_NAMES)
        )]),
        rule("thin-board-circle-fill-color", "Yuvarlak köşeli ince tahtanın içi: köşe ve kenarların bıraktığı alan siyah (ui.py, ThinBoardCircle.Base).", vec![
            ".thin-board-circle { frame-fill: #000000; }".to_string(),
        ]),
        rule("thin-board-circle-fill-part", "Yuvarlak köşeli ince tahtanın içi: çerçevenin bıraktığı alanla örtüşmediği için ayrı parça.", vec![
            ".thin-board-circle-fill { left: 4; top: 4; right: 4; bottom: 4; background: #000000; pointer: none; }".to_string(),
        ]),
        rule(
            "edge-lines",
            "Kabartma çizgileri (PythonWindow.cpp, CBar3D::OnRender): üst ve sol çizgi dikdörtgenin içinde, alt ve sağ çizgi bir piksel dışındadır (`RenderLine2d(left, bottom, right, bottom)`); iç kenarlıkla (`border-color`) aynı pikseller değil.",
            vec![
                ".edge-top    { left: 0; top: 0; width: 100%; height: 1; pointer: none; }".to_string(),
                ".edge-left   { left: 0; top: 0; width: 1; height: 100%; pointer: none; }".to_string(),
                ".edge-bottom { left: 0; top: 100%; width: 100%; height: 1; pointer: none; }".to_string(),
                ".edge-right  { left: 100%; top: 0; width: 1; height: 100%; pointer: none; }".to_string(),
            ],
        ),
        rule("slot-bar", "Slot çubuğu: siyah zemin, üst ve sol kenar koyu, alt ve sağ kenar açık çizgi (PythonWindow.cpp, CBar3D).", vec![
            ".slot-bar { background: #000000; }".to_string(),
            ".slot-bar .edge-top, .slot-bar .edge-left { background: #333333; }".to_string(),
            ".slot-bar .edge-bottom, .slot-bar .edge-right { background: #b3b3b3; }".to_string(),
        ]),
        rule(
            "box-outline",
            "Çerçeve (PythonWindow.cpp, CBox -> GrpScreen.cpp, RenderBox3d): dört çizgi parçadan bir piksel geniş ve yüksek bir dikdörtgenin iç kenarlığına düşer; rengi parçanın kendi kuralında.",
            vec![".box-outline { left: 0; top: 0; right: -1; bottom: -1; pointer: none; }".to_string()],
        ),
        rule("gauge", "Ölçer: yuva (iki uç + döşenen orta) ve içindeki dolgu (ui.py, Gauge). Dolgu tam dolu yazılır.", vec![
            format!(".gauge {{ height: 7; frame-edges: none \"{pattern}gauge_slot_right.tga\" none \"{pattern}gauge_slot_left.tga\"; frame-fill: \"{pattern}gauge_slot_center.tga\"; }}"),
            ".gauge-fill { left: 12; top: 0; right: 12; width: auto; height: 7; image-fit: tile; pointer: none; }".to_string(),
        ]),
        rule("scroll-bar", "Kaydırma çubuğu: iki düğme, yuva ve tutamak (ui.py, ScrollBar). Davranışı yok.", vec![
            ".scroll-bar { width: 17; }".to_string(),
            ".scroll-bar-track { left: 0; top: 17; width: 15; bottom: 19; background: #000000; }".to_string(),
            ".scroll-bar-track .edge-top, .scroll-bar-track .edge-left { background: #333333; }".to_string(),
            ".scroll-bar-track .edge-bottom, .scroll-bar-track .edge-right { background: #b3b3b3; }".to_string(),
            format!(".scroll-bar-handle {{ left: 5; top: 20; width: 10; height: 12; frame-edges: \"{pattern}scrollbar_top.tga\" none \"{pattern}scrollbar_bottom.tga\" none; frame-fill: \"{pattern}scrollbar_middle.tga\"; }}"),
            format!(".scroll-bar-up           {{ left: 0; top: 0; image: \"{public}scrollbar_up_button_01.sub\"; }}"),
            format!(".scroll-bar-up:hover     {{ image: \"{public}scrollbar_up_button_02.sub\"; }}"),
            format!(".scroll-bar-up:pressed   {{ image: \"{public}scrollbar_up_button_03.sub\"; }}"),
            format!(".scroll-bar-down         {{ left: 0; bottom: 0; image: \"{public}scrollbar_down_button_01.sub\"; }}"),
            format!(".scroll-bar-down:hover   {{ image: \"{public}scrollbar_down_button_02.sub\"; }}"),
            format!(".scroll-bar-down:pressed {{ image: \"{public}scrollbar_down_button_03.sub\"; }}"),
        ]),
        rule("thin-scroll-bar", "İnce kaydırma çubuğu: üç düğme (ui.py, ThinScrollBar). Davranışı yok.", vec![
            format!(".thin-scroll-bar-up             {{ left: 0; top: 0; image: \"{public}scrollbar_thin_up_button_01.sub\"; }}"),
            format!(".thin-scroll-bar-up:hover       {{ image: \"{public}scrollbar_thin_up_button_02.sub\"; }}"),
            format!(".thin-scroll-bar-up:pressed     {{ image: \"{public}scrollbar_thin_up_button_03.sub\"; }}"),
            format!(".thin-scroll-bar-down           {{ left: 0; bottom: 0; image: \"{public}scrollbar_thin_down_button_01.sub\"; }}"),
            format!(".thin-scroll-bar-down:hover     {{ image: \"{public}scrollbar_thin_down_button_02.sub\"; }}"),
            format!(".thin-scroll-bar-down:pressed   {{ image: \"{public}scrollbar_thin_down_button_03.sub\"; }}"),
            format!(".thin-scroll-bar-handle         {{ left: 0; image: \"{public}scrollbar_thin_middle_button_01.sub\"; }}"),
            format!(".thin-scroll-bar-handle:hover   {{ image: \"{public}scrollbar_thin_middle_button_02.sub\"; }}"),
            format!(".thin-scroll-bar-handle:pressed {{ image: \"{public}scrollbar_thin_middle_button_03.sub\"; }}"),
        ]),
        rule("slider", "Sürgü: zemin resmi ve imleci (ui.py, SliderBar). Davranışı yok.", vec![
            format!(".slider {{ image: \"{SLIDER_BAR_PICTURE}\"; }}"),
            format!(".slider-cursor {{ left: 0; top: 0; image: \"{SLIDER_CURSOR_PICTURE}\"; }}"),
        ]),
        rule("button-label", "Düğme yazısı düğmenin ortasında (ui.py, Button.SetText).", vec![format!(
            ".button-label {{ left: 0; top: 0; width: 100%; height: 100%; text-align: center center; text-color: {PLAIN_TEXT_COLOR}; }}"
        )]),
        rule("button-label-left", "Liste düğmesi yazısı: soldan, dikeyde ortada (ui.py, Button.SetListText).", vec![format!(
            ".button-label-left {{ top: 0; height: 100%; text-align: start center; text-color: {PLAIN_TEXT_COLOR}; }}"
        )]),
        rule("text", "Yazılar fareyi tutmaz (orijinalde yazı parçasının boyu sıfırdır).", vec![format!(
            "text {{ text-color: {SCRIPT_TEXT_COLOR}; pointer: none; }}"
        )]),
        rule("slot", "Slotlar (elle yazılmış envanter örneğindeki değerler).", vec![
            "slot, slots { cell-highlight: #ffffff30; item-mark: \"d:/ymir work/ui/public/slotactiveeffect/00.sub\"; item-rest: #00000080; font-size: 11; }".to_string(),
        ]),
        rule("tooltip", "İpucu imlecin yanında çizilir (elle yazılmış envanter örneğindeki değerler).", vec![
            "tooltip { left: 0; top: 22; padding: 5 8; background: #000000d0; radius: 3; text-color: #ffffff; }".to_string(),
        ]),
        rule(
            "item-tooltip",
            "Eşya ipucu (uitooltip.py, ItemToolTip): ince tahta, en az 190 genişlik, ortalı satırlar, satır aralığı 17, gruplar arası 5 boşluk. Satır sınıflarını ekran mantığı verir (item_tooltip.rs), renkleri orijinaldeki sabitlerdir; yalnız eklenmiş efsunun iki rengi (bonus, rare-bonus) bilerek farklıdır, temel efsundan ayırt edilsin diye (kullanıcı isteği, 2026-12-27). Soket sınıfları resimli girdidir (paint.rs, tooltip_commands).",
            vec![
                ".item-tooltip { min-width: 190; padding: 10 10 5 10; line-height: 17; gap: 5; text-align: center; background: #00000000; radius: 0; text-color: #c2c2c2; }".to_string(),
                ".item-tooltip .title         { text-color: #f2e7c1; }".to_string(),
                ".item-tooltip .special-title { text-color: #ffc800; }".to_string(),
                ".item-tooltip .description   { text-color: #c2c2c2; }".to_string(),
                ".item-tooltip .condition     { text-color: #beb47d; }".to_string(),
                ".item-tooltip .normal        { text-color: #c2c2c2; }".to_string(),
                ".item-tooltip .positive      { text-color: #8ab98e; }".to_string(),
                // Deliberately not the original's colors (user request, 2026-12-27): its #b0dfb4 and #e1fae1 are hard to
                // tell from the green of the item's own bonuses. Every theme uses these two.
                ".item-tooltip .bonus         { text-color: #8fb8ff; }".to_string(),
                ".item-tooltip .rare-bonus    { text-color: #d3a4ff; }".to_string(),
                ".item-tooltip .negative      { text-color: #e67976; }".to_string(),
                ".item-tooltip .disabled      { text-color: #e67976; }".to_string(),
                ".item-tooltip .look-title    { text-color: #a3b5d9; }".to_string(),
                ".item-tooltip .look-name     { text-color: #c6d874; }".to_string(),
                // Socket: the frame lies one pixel left of and above the line (9, -1), the stone in the middle of the
                // frame, the name at 50 and 2 lower, what it gives below at 16 apart; a socket is at least 35 high
                // (`__AppendMetinSlotInfo_AppendMetinSocketData`).
                ".item-tooltip .socket        { image: \"d:/ymir work/ui/game/windows/metin_slot_silver.sub\"; left: -1; top: -1; padding: 2 0 1 40; height: 35; line-height: 16; text-align: start; text-color: #c2c2c2; }".to_string(),
                ".item-tooltip .gold-socket   { image: \"d:/ymir work/ui/game/windows/metin_slot_gold.sub\"; left: -1; top: -1; padding: 2 0 1 40; height: 35; line-height: 16; text-align: start; text-color: #c2c2c2; }".to_string(),
            ],
        ),
    ]
}

/// The shared rule named `key`. Panics on an unknown key: the keys are fixed in this file.
pub fn shared_rule(key: &str) -> &'static SharedRule {
    SHARED_RULES.iter().find(|rule| rule.key == key).unwrap_or_else(|| panic!("no shared rule {key:?}"))
}

/// The shared rules an additional part whose class is the key uses (names table, `additional_parts`).
pub fn shared_rules_of_class(class_name: &str) -> &'static [&'static str] {
    match class_name {
        "item-tooltip" => &["thin-board", "thin-board-fill-color", "item-tooltip"],
        _ => &[],
    }
}

/// The shared rule that selects a kind; a part added through the names table gets the rule of its kind.
pub fn shared_rule_of_kind(kind: &str) -> Option<&'static str> {
    match kind {
        "tooltip" => Some("tooltip"),
        "text" => Some("text"),
        "slot" | "slots" => Some("slot"),
        _ => None,
    }
}

static SHARED_RULE_PICTURE_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""([^"]+\.(?:tga|sub|dds|png|jpg))""#).expect("valid pattern"));

/// The pictures a rule line names (their presence in the packs is checked like any other picture).
pub fn pictures_in_rule_line(line: &str) -> impl Iterator<Item = &str> {
    SHARED_RULE_PICTURE_PATTERN.captures_iter(line).filter_map(|captures| captures.get(1)).map(|found| found.as_str())
}

/// Class names the shared rules use; a button look may not take one of them.
pub static RESERVED_CLASS_NAMES: LazyLock<BTreeSet<String>> = LazyLock::new(|| {
    let class_pattern = Regex::new(r"\.([a-z][a-z0-9\-]*)").expect("valid pattern");
    SHARED_RULES
        .iter()
        .flat_map(|rule| rule.lines.iter())
        .flat_map(|line| {
            let selector = line.split('{').next().unwrap_or_default().to_string();
            class_pattern.captures_iter(&selector).map(|captures| captures[1].to_string()).collect::<Vec<_>>()
        })
        .collect()
});

/// How one of the thin boards of `ui.py` is built: its frame pictures and the bar or picture inside it.
#[derive(Debug, Clone)]
pub struct ThinBoardLook {
    pub class_name: &'static str,
    pub corner_pictures: [String; 4],
    /// top, right, bottom, left
    pub edge_pictures: [String; 4],
    /// How far `Base` lies inside the board on every side (`CORNER_WIDTH` / `CORNER_HEIGHT` of the class).
    pub fill_inset: f64,
    /// A color can be written as `frame-fill`; a picture drawn at 0.8 opacity cannot.
    pub fill_is_plain_color: bool,
    pub minimum_size: f64,
}

impl ThinBoardLook {
    fn new(class_name: &'static str, folder: &str, suffix: &str, fill_inset: f64, fill_is_plain_color: bool, minimum_size: f64) -> Self {
        Self {
            class_name,
            corner_pictures: CORNER_NAMES.map(|name| format!("{folder}thinboard_corner_{name}{suffix}.tga")),
            edge_pictures: EDGE_NAMES.map(|name| format!("{folder}thinboard_line_{name}{suffix}.tga")),
            fill_inset,
            fill_is_plain_color,
            minimum_size,
        }
    }

    /// Whether `Base` covers exactly what the frame leaves free, so `frame-fill` can replace the helper part.
    ///
    /// The client leaves free, on every side, the thickness of that side's edge picture (`paint.rs`, `paint_frame`).
    /// Unknown picture sizes mean "no": the helper part is always right.
    pub fn fill_fits_frame(&self, picture_size_of: impl Fn(&str) -> Option<[f64; 2]>) -> bool {
        if !self.fill_is_plain_color {
            return false;
        }
        let sizes: Vec<_> = self.edge_pictures.iter().map(|path| picture_size_of(path)).collect();
        let [Some(top), Some(right), Some(bottom), Some(left)] = [sizes[0], sizes[1], sizes[2], sizes[3]] else {
            return false;
        };
        [top[1], right[0], bottom[1], left[0]] == [self.fill_inset; 4]
    }
}

/// The thin board look of an original type (`thinboard`, `thinboard_gold`, `thinboard_circle`).
pub fn thin_board_look(source_type: &str) -> Option<&'static ThinBoardLook> {
    THIN_BOARD_LOOKS.iter().find(|(name, _)| *name == source_type).map(|(_, look)| look)
}

pub static THIN_BOARD_LOOKS: LazyLock<[(&'static str, ThinBoardLook); 3]> = LazyLock::new(|| {
    [
        ("thinboard", ThinBoardLook::new("thin-board", PATTERN_FOLDER, "", 16.0, true, 32.0)),
        ("thinboard_gold", ThinBoardLook::new("thin-board-gold", &format!("{PATTERN_FOLDER}thinboardgold/"), "_gold", 16.0, false, 32.0)),
        ("thinboard_circle", ThinBoardLook::new("thin-board-circle", &format!("{PATTERN_FOLDER}thinboardcircle/"), "_circle", 4.0, true, 8.0)),
    ]
});

/// Classes of the helper parts (parts without an id that only exist because the format lacks a property).
pub const EDGE_LINE_CLASSES: [&str; 4] = ["edge-top", "edge-right", "edge-bottom", "edge-left"];
pub const BOX_OUTLINE_CLASS: &str = "box-outline";
pub const FILL_PART_CLASSES: [&str; 3] = ["thin-board-fill", "thin-board-gold-fill", "thin-board-circle-fill"];

/// Border of `BoxedBoard` (`DEFAULT_BORDER_COLOR`, 0.3 gray): four bars along the inside of the board, one pixel thick.
pub const BOXED_BOARD_BORDER_CHANNELS: [f64; 4] = [0.3, 0.3, 0.3, 1.0];

/// Kind name of the plain box an original type becomes.
pub fn box_kind_name(source_type: &str) -> &'static str {
    match source_type {
        "window" | "board" | "board_with_titlebar" | "board_with_titlebar_without_button" | "titlebar" | "horizontalbar" | "thinboard"
        | "thinboard_gold" | "thinboard_circle" | "boxed_board" | "slotbar" | "bar" | "box" => "panel",
        "line" => "line",
        "image" | "expanded_image" | "ani_image" => "image",
        "mark" => "mark",
        "gauge" => "gauge",
        "scrollbar" | "thin_scrollbar" | "scrollbar_flat" | "new_scrollbar" => "scrollbar",
        "sliderbar" => "slider",
        "listbox" | "listbox2" | "listboxex" | "candidate_list" => "list",
        "editline" | "editline_centered" => "input",
        "checkbox_biolog" => "checkbox",
        "render_target" => "viewport",
        _ => "panel",
    }
}

pub const BUTTON_TYPES: [&str; 3] = ["button", "radio_button", "toggle_button"];
pub const SELECTABLE_BUTTON_TYPES: [&str; 2] = ["radio_button", "toggle_button"];
/// Types `PythonScriptLoader.LoadChildren` has no branch for: the original never builds them (nor their children).
pub const TYPES_THE_ORIGINAL_SKIPS: [&str; 3] = ["base_button", "middleboard", "horizontal_separator"];

/// What the theme format has no counterpart for, by original type: what is needed.
pub fn unsupported_type_need(source_type: &str) -> Option<&'static str> {
    Some(match source_type {
        "editline_centered" => "ortalanmış metin kutusu",
        "scrollbar" => "kaydırma çubuğu davranışı (tutamağı sürükleme, düğmeler, tekerlek); görünümü yazıldı",
        "thin_scrollbar" => "ince kaydırma çubuğu davranışı; düğmeleri yazıldı",
        "scrollbar_flat" => "düz kaydırma çubuğu (görünümü de yazılmadı, yalnız yeri)",
        "new_scrollbar" => "yeni kaydırma çubuğu (görünümü de yazılmadı, yalnız yeri)",
        "sliderbar" => "sürgü davranışı (imleci sürükleme, değer); zemini ve imleci yazıldı",
        "gauge" => "ölçer: dolgunun genişliğini orana göre ayarlama (tam dolu yazıldı)",
        "ani_image" => "animasyonlu resim (kare listesi + gecikme); yalnız ilk kare yazıldı",
        "listbox" => "liste kutusu (satırlar, seçim)",
        "listbox2" => "çok sütunlu liste kutusu",
        "listboxex" => "öğe pencereli liste kutusu",
        "candidate_list" => "IME aday listesi",
        "mark" => "lonca işareti resmi (çalışırken yüklenen resim)",
        "render_target" => "3B model görüntüsü (render target)",
        "checkbox_biolog" => "onay kutusu (işaretli / işaretsiz resim + yazı); yalnız yeri yazıldı",
        _ => return None,
    })
}

/// Keys every type may carry and that are handled in one place.
pub const COMMON_KEYS: [&str; 8] = ["name", "type", "x", "y", "children", "style", "horizontal_align", "vertical_align"];

const BUTTON_KEYS: &[&str] = &[
    "width", "height", "default_image", "over_image", "down_image", "disable_image", "text", "text_x", "text_color", "tooltip_text", "tooltip_x", "tooltip_y",
];
const EDIT_LINE_KEYS: &[&str] = &[
    "width", "height", "input_limit", "secret_flag", "only_number", "text", "enable_codepage", "with_codepage", "limit_width", "multi_line", "info_text", "r", "g", "b", "color",
];

/// Keys an original type reads (`None`: a type the original loader does not know).
pub fn type_keys(source_type: &str) -> Option<&'static [&'static str]> {
    Some(match source_type {
        "window" | "board" | "thinboard" | "thinboard_gold" | "thinboard_circle" | "slotbar" | "listboxex" => &["width", "height"],
        "board_with_titlebar" | "board_with_titlebar_without_button" => &["width", "height", "title"],
        "titlebar" | "horizontalbar" => &["width"],
        "boxed_board" => &["width", "height", "base_color"],
        "bar" | "box" | "line" => &["width", "height", "color"],
        "image" => &["image"],
        "expanded_image" => &["image", "x_scale", "y_scale", "rect"],
        "ani_image" => &["images", "delay", "x_scale", "y_scale", "width", "height"],
        "button" | "radio_button" | "toggle_button" => BUTTON_KEYS,
        "slot" => &["width", "height", "slot", "image", "image_r", "image_g", "image_b", "image_a"],
        "grid_table" => &["start_index", "x_count", "y_count", "x_step", "y_step", "x_blank", "y_blank", "image", "image_r", "image_g", "image_b", "image_a"],
        "text" => &["text", "text_horizontal_align", "text_vertical_align", "all_align", "r", "g", "b", "color", "fontsize", "fontname", "outline"],
        "editline" | "editline_centered" => EDIT_LINE_KEYS,
        "gauge" => &["width", "color"],
        "scrollbar" | "thin_scrollbar" | "scrollbar_flat" | "new_scrollbar" => &["size"],
        "sliderbar" | "mark" | "checkbox_biolog" => &[],
        "listbox" => &["width", "height", "item_align"],
        "listbox2" => &["width", "height", "item_align", "row_count"],
        "candidate_list" => &["item_xsize", "item_ysize", "item_step"],
        "render_target" => &["width", "height", "index"],
        _ => return None,
    })
}

/// The picture of a gauge's fill color (`ui.py`, `Gauge.SetBarColor`).
pub fn gauge_picture(color_name: &str) -> String {
    format!("{PATTERN_FOLDER}gauge_{color_name}.tga")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_rule_keys_are_unique() {
        let mut keys: Vec<_> = SHARED_RULES.iter().map(|rule| rule.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), SHARED_RULES.len());
    }

    #[test]
    fn reserved_class_names_come_from_the_selectors() {
        assert!(RESERVED_CLASS_NAMES.contains("board"));
        assert!(RESERVED_CLASS_NAMES.contains("edge-top"));
        assert!(RESERVED_CLASS_NAMES.contains("socket"));
        assert!(!RESERVED_CLASS_NAMES.contains("ymir"));
    }

    #[test]
    fn rule_pictures_are_found() {
        let pictures: Vec<_> = pictures_in_rule_line(&shared_rule("title-bar").lines[0]).collect();
        assert_eq!(pictures.len(), 3);
        assert!(pictures[0].ends_with("titlebar_right.tga"));
    }

    #[test]
    fn thin_board_fill_fits_when_every_edge_is_as_thick_as_the_inset() {
        let look = thin_board_look("thinboard").unwrap();
        assert!(look.fill_fits_frame(|_| Some([16.0, 16.0])));
        assert!(!look.fill_fits_frame(|_| Some([15.0, 16.0])));
        assert!(!look.fill_fits_frame(|_| None));
        assert!(!thin_board_look("thinboard_gold").unwrap().fill_fits_frame(|_| Some([16.0, 16.0])));
    }
}
