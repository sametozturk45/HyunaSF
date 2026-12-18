//! Unit tests of `src/client/app/src/game/screens/quest_dialog_screen.rs`; compiled into that module as its
//! `tests` child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_client::quest_script::{parse_script, skin};
use hyunasf_client::session::QUEST_NEXT_ANSWER;
use hyunasf_ui::{ContentMeasurer, ElementId, InterfaceSurface, PaintContent};

use super::*;
use crate::game::quest_dialogue::DialogueNames;
use crate::interface_theme::ThemeLibrary;

/// Sizes for texts and pictures without a renderer: enough for parts to get places.
struct RoughSizes;

impl ContentMeasurer for RoughSizes {
    fn text_size(&self, text: &str, size_pixels: f32) -> [f32; 2] {
        [text.chars().count() as f32 * size_pixels * 0.5, size_pixels]
    }

    fn picture_size(&self, _path: &str) -> Option<[f32; 2]> {
        Some([32.0, 32.0])
    }
}

struct NoNames;

impl DialogueNames for NoNames {
    fn item_name(&self, _vnum: u32) -> Option<String> {
        None
    }

    fn monster_name(&self, _vnum: u32) -> Option<String> {
        None
    }
}

const SURFACE: InterfaceSurface = InterfaceSurface { viewport_size: [1280.0, 800.0], scale: 1.0 };
/// Every theme of the repository has to behave the same under this screen's logic.
const THEME_NAMES: [&str; 3] = ["classic", "modern", "neo"];

fn quest_dialog(theme_name: &str) -> (InterfaceHost, QuestDialogScreen) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory(theme_name), InterfaceTexts::default());
    let dialog = QuestDialogScreen::open(&mut host).unwrap();
    (host, dialog)
}

fn page(script: &str) -> DialoguePage {
    DialoguePage::read(skin::NORMAL, &parse_script(script).unwrap(), &NoNames)
}

fn is_shown(host: &InterfaceHost, dialog: &QuestDialogScreen) -> bool {
    host.desktop.is_shown(dialog.handle)
}

/// Whether the part `id` is there for the user: laid out with a size.
fn is_visible(host: &mut InterfaceHost, dialog: &QuestDialogScreen, id: &str) -> bool {
    host.desktop.layout(SURFACE, &RoughSizes);
    let view = host.desktop.view(dialog.handle).unwrap();
    let rectangle = view.rectangle(view.structure().find(id).unwrap());
    rectangle.width > 0.0 && rectangle.height > 0.0
}

/// The parts that are rows of the list, in their order.
fn rows(host: &InterfaceHost, dialog: &QuestDialogScreen) -> Vec<ElementId> {
    let view = host.desktop.view(dialog.handle).unwrap();
    let list = view.structure().find(DIALOGUE_LIST_ID).unwrap();
    view.structure().element(list).children.iter().copied().filter(|child| view.structure().element(*child).list_row.is_some()).collect()
}

/// Every text the window draws with its color.
fn drawn_texts(host: &mut InterfaceHost, dialog: &QuestDialogScreen) -> Vec<(String, [f32; 4])> {
    host.desktop.layout(SURFACE, &RoughSizes);
    host.desktop.view(dialog.handle).unwrap().paint(&RoughSizes).into_iter().filter_map(|command| if let PaintContent::Text { text, color, .. } = command.content { Some((text, color)) } else { None }).collect()
}

fn click(host: &mut InterfaceHost, dialog: &mut QuestDialogScreen, button: ElementId) -> Option<Vec<DialogueReply>> {
    dialog.handle_event(host, &InterfaceEvent::ButtonClicked { screen: dialog.handle, button })
}

fn click_id(host: &mut InterfaceHost, dialog: &mut QuestDialogScreen, button_id: &str) -> Option<Vec<DialogueReply>> {
    let button = host.desktop.view(dialog.handle).unwrap().structure().find(button_id).unwrap();
    click(host, dialog, button)
}

/// What the logic makes of everything the user did since the last look.
fn replies(host: &mut InterfaceHost, dialog: &mut QuestDialogScreen) -> Vec<Vec<DialogueReply>> {
    host.desktop.take_events().iter().filter_map(|event| dialog.handle_event(host, event)).collect()
}

#[test]
fn a_page_opens_the_window_with_its_lines_and_its_button() {
    for theme_name in THEME_NAMES {
        let (mut host, mut dialog) = quest_dialog(theme_name);
        assert!(!is_shown(&host, &dialog) && dialog.page().is_none(), "{theme_name}: starts hidden");
        dialog.show(&mut host, page("[COLOR256 r;255|g;0|b;0]Balıkçı[ENTER][/COLOR256]Olta getir.[ENTER][DONE]"));
        assert!(is_shown(&host, &dialog), "{theme_name}");
        // A line the quest colored has that color; the other one has the color of the theme.
        let drawn = drawn_texts(&mut host, &dialog);
        let color_of = |text: &str| drawn.iter().find(|(drawn_text, _)| drawn_text == text).map(|(_, color)| *color);
        assert_eq!(color_of("Balıkçı"), Some([1.0, 0.0, 0.0, 1.0]), "{theme_name}");
        assert!(color_of("Olta getir.").is_some_and(|color| color != [1.0, 0.0, 0.0, 1.0]), "{theme_name}");
        // Of the three buttons the page's one is there; nothing is typed into.
        let visible = [NEXT_ID, DONE_ID, CANCEL_ID, INPUT_ID].map(|id| is_visible(&mut host, &dialog, id));
        assert_eq!(visible, [false, true, false, false], "{theme_name}");
        assert!(!host.desktop.holds_keyboard() && dialog.takes_enter_key(), "{theme_name}");
        // "Done" says nothing to the server and closes the window.
        assert_eq!(click_id(&mut host, &mut dialog, DONE_ID), Some(vec![]), "{theme_name}");
        assert!(!is_shown(&host, &dialog) && dialog.page().is_none(), "{theme_name}");
        // The page after it: "next" goes on with the talk.
        dialog.show(&mut host, page("Devamı var.[ENTER][NEXT]"));
        assert_eq!([NEXT_ID, DONE_ID, CANCEL_ID].map(|id| is_visible(&mut host, &dialog, id)), [true, false, false], "{theme_name}");
        assert_eq!(click_id(&mut host, &mut dialog, NEXT_ID), Some(vec![DialogueReply::ScriptAnswer(QUEST_NEXT_ANSWER)]), "{theme_name}");
        // A click that comes after the window closed means nothing.
        assert_eq!(click_id(&mut host, &mut dialog, NEXT_ID), None, "{theme_name}");
    }
}

#[test]
fn a_click_on_an_entry_of_a_choice_answers_with_its_number() {
    for theme_name in THEME_NAMES {
        let (mut host, mut dialog) = quest_dialog(theme_name);
        let choice = "Ne istersin?[ENTER][ENTER][QUESTION 1;Dükkan|2;Görev|3;Kapat]";
        dialog.show(&mut host, page(choice));
        // Two lines, then the three entries; no button, so the Enter key is not the window's.
        let row_parts = rows(&host, &dialog);
        assert_eq!(row_parts.len(), 5, "{theme_name}");
        assert_eq!([NEXT_ID, DONE_ID, CANCEL_ID].map(|id| is_visible(&mut host, &dialog, id)), [false; 3], "{theme_name}");
        assert!(!dialog.takes_enter_key(), "{theme_name}");
        // A line is nothing to click; the second entry answers with 1.
        assert_eq!(click(&mut host, &mut dialog, row_parts[0]), None, "{theme_name}");
        assert_eq!(click(&mut host, &mut dialog, row_parts[3]), Some(vec![DialogueReply::ScriptAnswer(1)]), "{theme_name}");
        assert!(!is_shown(&host, &dialog), "{theme_name}");
        // The Escape key takes the last entry.
        dialog.show(&mut host, page(choice));
        assert!(host.desktop.escape_pressed(), "{theme_name}");
        assert_eq!(replies(&mut host, &mut dialog), [vec![DialogueReply::ScriptAnswer(2)]], "{theme_name}");
        assert!(!is_shown(&host, &dialog) && dialog.page().is_none(), "{theme_name}");
    }
}

#[test]
fn a_page_that_asks_for_a_text_hands_in_what_was_typed() {
    for theme_name in THEME_NAMES {
        let (mut host, mut dialog) = quest_dialog(theme_name);
        dialog.show(&mut host, page("Adın ne?[INPUT]"));
        assert!(host.desktop.holds_keyboard(), "{theme_name}: the input has the keyboard");
        assert_eq!([DONE_ID, INPUT_ID].map(|id| is_visible(&mut host, &dialog, id)), [true, true], "{theme_name}");
        // At most as many letters as the old input took.
        host.desktop.text_typed(&"a".repeat(MAXIMUM_INPUT_LENGTH + 5));
        assert!(host.desktop.enter_pressed(), "{theme_name}");
        assert_eq!(replies(&mut host, &mut dialog), [vec![DialogueReply::Text("a".repeat(MAXIMUM_INPUT_LENGTH))]], "{theme_name}");
        assert!(!is_shown(&host, &dialog) && !host.desktop.holds_keyboard(), "{theme_name}");
        // Asked again the input is empty; the button and the Escape key hand the text in, too.
        dialog.show(&mut host, page("Adın ne?[INPUT]"));
        host.desktop.text_typed("Hyuna");
        assert_eq!(click_id(&mut host, &mut dialog, DONE_ID), Some(vec![DialogueReply::Text("Hyuna".to_owned())]), "{theme_name}");
        dialog.show(&mut host, page("Adın ne?[INPUT]"));
        assert!(host.desktop.escape_pressed(), "{theme_name}");
        assert_eq!(replies(&mut host, &mut dialog), [vec![DialogueReply::Text(String::new())]], "{theme_name}");
    }
}

#[test]
fn a_new_page_takes_the_place_of_the_open_one() {
    for theme_name in THEME_NAMES {
        let (mut host, mut dialog) = quest_dialog(theme_name);
        dialog.show(&mut host, page("Bir[ENTER][NEXT]"));
        dialog.show(&mut host, page("İki[ENTER][QUESTION 1;Tamam]"));
        assert!(is_shown(&host, &dialog), "{theme_name}");
        assert_eq!(dialog.page().map(|page| page.lines[0].text.as_str()), Some("İki"), "{theme_name}");
        assert_eq!(rows(&host, &dialog).len(), 2, "{theme_name}");
        // Taken back, the window closes without an answer.
        dialog.withdraw(&mut host);
        assert!(!is_shown(&host, &dialog) && dialog.page().is_none(), "{theme_name}");
        assert_eq!(replies(&mut host, &mut dialog), Vec::<Vec<DialogueReply>>::new(), "{theme_name}");
    }
}

#[test]
fn the_look_can_be_read_anew_while_a_page_is_open() {
    let (mut host, mut dialog) = quest_dialog("classic");
    dialog.show(&mut host, page("Selam[ENTER][QUESTION 1;Tamam|2;Kapat]"));
    host.set_theme_directory(ThemeLibrary::discover().unwrap().theme_directory("modern")).unwrap();
    dialog.refresh(&mut host);
    assert!(is_shown(&host, &dialog));
    let row_parts = rows(&host, &dialog);
    assert_eq!(row_parts.len(), 3);
    assert_eq!(click(&mut host, &mut dialog, row_parts[1]), Some(vec![DialogueReply::ScriptAnswer(0)]));
}
