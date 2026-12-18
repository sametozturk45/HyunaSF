//! Unit tests of `src/client/app/src/game/quest_dialogue.rs`; compiled into that module as its `tests` child.

use hyunasf_client::quest_script::parse_script;

use super::*;

struct Names;

impl DialogueNames for Names {
    fn item_name(&self, vnum: u32) -> Option<String> {
        (vnum == 27_001).then(|| "Kırmızı İksir (K)".to_owned())
    }

    fn monster_name(&self, vnum: u32) -> Option<String> {
        (vnum == 101).then(|| "Yabani Köpek".to_owned())
    }
}

fn page(skin: u8, script: &str) -> DialoguePage {
    DialoguePage::read(skin, &parse_script(script).unwrap(), &Names)
}

fn line(text: &str, color: [u8; 3]) -> DialogueLine {
    DialogueLine { text: text.to_owned(), color, is_centered: false }
}

fn texts(page: &DialoguePage) -> Vec<&str> {
    page.lines.iter().map(|line| line.text.as_str()).collect()
}

const TITLE_COLOR: [u8; 3] = [255, 230, 186];
const TEXT_COLOR: [u8; 3] = [196, 196, 196];

#[test]
fn letters_fill_lines_that_end_with_enter() {
    // What `say_title` and `say` of the quest library write: a line has the color its last letter was written in,
    // so the color set after the title only counts for the next line.
    let talk = page(skin::NORMAL, "[COLOR256 r;255|g;230|b;186]Balıkçı[COLOR256 r;196|g;196|b;196][ENTER]Bana bir olta getir.[ENTER][ENTER]Sonra konuşuruz.[ENTER][DONE]");
    assert_eq!(talk.lines, [line("Balıkçı", TITLE_COLOR), line("Bana bir olta getir.", TEXT_COLOR), line("", PLAIN_LINE_COLOR), line("Sonra konuşuruz.", TEXT_COLOR)]);
    assert_eq!((talk.button, talk.choices.len(), talk.asks_text), (Some(DialogueButton::Done), 0, false));
    assert!(talk.opens_window());
    // A line that never ended is shown all the same; shares of one and the end of a color work, too.
    let unfinished = page(skin::NORMAL, "[COLOR r;1|g;0.5|b;0]Bir[/COLOR][ENTER]iki");
    assert_eq!(unfinished.lines, [line("Bir", [255, 128, 0]), line("iki", PLAIN_LINE_COLOR)]);
    // The commands that pace the old client's writing change nothing.
    assert_eq!(texts(&page(skin::NORMAL, "[DELAY value;30]Ya[SLEEP value;500]vaş[/DELAY][WAIT]")), ["Yavaş"]);
}

#[test]
fn a_full_line_ends_by_itself() {
    let long = "a".repeat(LINE_LENGTH + 5);
    let talk = page(skin::NORMAL, &long);
    assert_eq!(texts(&talk), ["a".repeat(LINE_LENGTH).as_str(), "aaaaa"]);
    // Letters are counted, not bytes; the scroll skin has shorter lines.
    let turkish = "ğ".repeat(SCROLL_LINE_LENGTH + 1);
    assert_eq!(texts(&page(skin::NORMAL, &turkish)), [turkish.as_str()]);
    assert_eq!(texts(&page(skin::SCROLL, &turkish)), ["ğ".repeat(SCROLL_LINE_LENGTH).as_str(), "ğ"]);
}

#[test]
fn names_are_written_by_number() {
    let talk = page(skin::NORMAL, "[COLOR256 r;196|g;196|b;196]Bana [ITEM value;27001] getir, [MOB value;101] öldür.[ENTER][MOB value;101][ITEM value;9][ENTER]");
    // The name of an item colors its line until the next letter is written; a monster's name takes the line's color.
    assert_eq!(talk.lines, [line("Bana Kırmızı İksir (K) getir, Yabani Köpek öldür.", TEXT_COLOR), line("Yabani Köpek", PLAIN_LINE_COLOR)]);
    assert_eq!(page(skin::NORMAL, "Al: [ITEM value;27001]").lines, [line("Al: Kırmızı İksir (K)", [255, 51, 51])]);
}

#[test]
fn a_page_says_what_it_can_be_answered_with() {
    let choice = page(skin::NORMAL, "Ne istersin?[ENTER][QUESTION 1;Dükkan|2;Görev|3;Kapat]");
    assert_eq!((choice.choices.as_slice(), choice.button), (["Dükkan".to_owned(), "Görev".to_owned(), "Kapat".to_owned()].as_slice(), None));
    let next = page(skin::NORMAL, "Devamı var.[ENTER][NEXT]");
    assert_eq!(next.button, Some(DialogueButton::Next));
    // A page that asks for a text ends its line and has the button that hands the text in.
    let input = page(skin::NORMAL, "Adın ne?[INPUT]");
    assert_eq!((texts(&input), input.asks_text, input.button), (vec!["Adın ne?"], true, Some(DialogueButton::Done)));
    assert_eq!(page(skin::NORMAL, "Bekle.[CONFIRM_WAIT timeout;10]").button, Some(DialogueButton::Cancel));
}

#[test]
fn the_server_is_told_what_an_answer_means() {
    let script_answer = |answer: u8| vec![DialogueReply::ScriptAnswer(answer)];
    let choice = page(skin::NORMAL, "[QUESTION 1;Dükkan|2;Görev|3;Kapat]");
    assert_eq!(choice.replies_to(DialogueAnswer::Choice(1), ""), script_answer(1));
    // Closing a choice takes its last entry; an entry that is not there says nothing.
    assert_eq!(choice.replies_to(DialogueAnswer::Close, ""), script_answer(2));
    assert_eq!(choice.replies_to(DialogueAnswer::Choice(3), ""), []);
    // "Next" and "cancel" go on with the talk however the window closes; "done" says nothing.
    for script in ["a[NEXT]", "a[CONFIRM_WAIT timeout;5]"] {
        let talk = page(skin::NORMAL, script);
        assert_eq!((talk.replies_to(DialogueAnswer::Button, ""), talk.replies_to(DialogueAnswer::Close, "")), (script_answer(QUEST_NEXT_ANSWER), script_answer(QUEST_NEXT_ANSWER)));
    }
    let done = page(skin::NORMAL, "a[DONE]");
    assert_eq!((done.replies_to(DialogueAnswer::Button, ""), done.replies_to(DialogueAnswer::Close, "")), (vec![], vec![]));
    // A page that asked for a text hands in what was typed whenever its window closes, at most as long as the
    // old input allowed.
    let input = page(skin::NORMAL, "Adın ne?[INPUT]");
    assert_eq!(input.replies_to(DialogueAnswer::Button, "Hyuna"), [DialogueReply::Text("Hyuna".to_owned())]);
    assert_eq!(input.replies_to(DialogueAnswer::Close, &"x".repeat(40)), [DialogueReply::Text("x".repeat(MAXIMUM_INPUT_LENGTH))]);
    // A page without anything to answer with says nothing.
    assert_eq!(page(skin::NORMAL, "a").replies_to(DialogueAnswer::Close, ""), []);
}

#[test]
fn a_page_without_a_window_only_carries_commands() {
    let letter = page(skin::NO_WINDOW, "[QUESTBUTTON idx;42|name;Balıkçının İsteği][QUESTBUTTON_CLOSE idx;7][SELECT_ITEM]");
    assert_eq!(letter.effects, [DialogueEffect::QuestLetterShown { index: 42, name: "Balıkçının İsteği".to_owned() }, DialogueEffect::QuestLetterHidden { index: 7 }, DialogueEffect::ItemChoiceAsked]);
    assert!(!letter.opens_window());
    // Neither does a page with a window skin and nothing on it, nor text sent without a window.
    assert!(!page(skin::NORMAL, "").opens_window() && !page(skin::NO_WINDOW, "Selam[DONE]").opens_window());
}

#[test]
fn what_the_client_does_not_act_on_is_remembered_once() {
    let talk = page(skin::NORMAL, "[WINDOW_SIZE width;400|height;350][IMAGE x;1|y;2|src;a.tga][IMAGE x;3|y;4|src;b.tga][FADE_OUT speed;1][NO_SUCH_COMMAND]Selam[TEXT_HORIZONTAL_ALIGN_CENTER][ENTER]Orta[ENTER][INSERT_IMAGE image_type;item|idx;27001|title;İksir|desc;|index;0|total;1][CLEAR]Yeni");
    assert_eq!(talk.ignored_commands, ["IMAGE", "FADE_OUT", "NO_SUCH_COMMAND", "INSERT_IMAGE"]);
    assert_eq!(talk.window_size, Some((400, 350)));
    // `[CLEAR]` drops what was written; lines stay centered once that was asked for.
    assert_eq!(talk.lines, [DialogueLine { text: "Yeni".to_owned(), color: PLAIN_LINE_COLOR, is_centered: true }]);
    let centered = page(skin::NORMAL, "Sol[ENTER]Or[TEXT_HORIZONTAL_ALIGN_CENTER]ta[ENTER][INSERT_IMAGE title;İksir]");
    assert_eq!(centered.lines.iter().map(|line| (line.text.as_str(), line.is_centered)).collect::<Vec<_>>(), [("Sol", false), ("Orta", true), ("İksir", true)]);
}

#[test]
fn the_summary_reads_like_the_page() {
    assert_eq!(page(skin::NORMAL, "Balıkçı[ENTER][ENTER]Olta getir.[ENTER][QUESTION 1;Tamam|2;Kapat]").summary(), "Balıkçı / Olta getir. · seçenekler: Tamam | Kapat");
    assert_eq!(page(skin::NORMAL, "Adın ne?[INPUT]").summary(), "Adın ne? · metin istiyor · [tamam]");
    assert_eq!(page(skin::NORMAL, "[NEXT]").summary(), "[ileri]");
}

#[test]
fn names_marked_by_number_are_written_out_anywhere_in_a_text() {
    assert_eq!(write_out_names("[MN;101] için [IN;27001] ve [IN;9] ([MN;x])", &Names), "Yabani Köpek için Kırmızı İksir (K) ve [IN;9] ([MN;x])");
    assert_eq!(write_out_names("Selam[ENTER]", &Names), "Selam[ENTER]");
}
