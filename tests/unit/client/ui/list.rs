//! Unit tests of `src/client/ui/src/list.rs` and of what the view and the desktop do with lists; compiled into
//! that module as its `tests` child.

use super::*;
use crate::desktop::{Desktop, InterfaceEvent, PointerButton, ScreenRole};
use crate::paint::PaintContent;
use crate::view::ScreenView;
use crate::view::tests::{FixedSizes, SURFACE, view_of};

// The surface's scale is 2: a theme pixel is two physical ones.
const STRUCTURE: &str = "window#log { list#quests { button.category { text.title \"@GROUP\" } button.quest { text.title text.counter } } panel#bar { button#up panel#handle button#down } }";
const STYLE: &str = "* { position: absolute; }\n#log { left: 0; top: 0; width: 120; height: 100; }\n#quests { left: 0; top: 0; width: 100; height: 50; }\n.category, .quest, .title, .counter { position: flow; }\n.category { height: 20; }\n.quest { height: 30; }\n.quest.open { height: 40; }\n#bar { left: 100; top: 0; width: 10; height: 50; }\n#up { left: 0; top: 0; width: 10; height: 10; }\n#down { left: 0; bottom: 0; width: 10; height: 10; }\n#handle { left: 0; top: 10; width: 10; height: 10; }";

const BAR: ScrollBarParts<'static> = ScrollBarParts { bar: "bar", handle: "handle", up_button: Some("up"), down_button: Some("down") };

fn quest(title: &str) -> ListRow {
    ListRow::new("quest").with_text("title", title)
}

/// Four rows, 100 theme pixels tall together, in a list 50 high.
fn long_rows() -> Vec<ListRow> {
    vec![ListRow::new("category"), quest("Kurt Avı").with_text("counter", "3"), quest("Kayıp Mektup"), ListRow::new("category").with_text("title", "Yan")]
}

fn log_view() -> ScreenView {
    let mut view = view_of(STRUCTURE, STYLE);
    view.translate_texts(&|key| (key == "GROUP").then(|| "Ana".to_owned()));
    view.bind_scroll_bar("quests", BAR);
    view
}

/// The tops of the list's rows, in physical pixels.
fn row_tops(view: &ScreenView) -> Vec<f32> {
    view.structure().elements().iter().enumerate().filter(|(_, element)| element.list_row.is_some()).map(|(index, _)| view.rectangle(ElementId(index)).top).collect()
}

fn shown_texts(view: &ScreenView) -> Vec<String> {
    view.paint(&FixedSizes).into_iter().filter_map(|command| if let PaintContent::Text { text, .. } = command.content { Some(text) } else { None }).collect()
}

#[test]
fn rows_are_copies_of_their_templates_with_the_texts_the_logic_gives() {
    let mut view = log_view();
    // Without rows the templates show nothing and take no room.
    assert_eq!((shown_texts(&view), row_tops(&view)), (vec![], vec![]));
    view.set_list_rows("quests", vec![ListRow::new("category"), quest("Kurt Avı").with_text("counter", "3"), ListRow::new("no-such-template"), quest("Kayıp Mektup").with_class("open", true)]);
    view.layout(SURFACE, &FixedSizes);
    // A part the row does not name keeps its template's text (translated); a row of no template is left out.
    // (The third row starts where the list's box ends, so it is not drawn.)
    assert_eq!(shown_texts(&view), ["Ana", "Kurt Avı", "3"]);
    assert_eq!(row_tops(&view), [0.0, 40.0, 100.0]);
    // A class of the row is styled like a written one.
    let last_row = ElementId(view.structure().elements().iter().rposition(|element| element.list_row.is_some()).unwrap());
    assert_eq!(view.rectangle(last_row).height, 80.0);
    // Every part of a row knows its row; written parts belong to none.
    let title_of_last_row = view.structure().element(last_row).children[0];
    assert_eq!((view.list_row_of(last_row), view.list_row_of(title_of_last_row)), (Some(("quests", 2)), Some(("quests", 2))));
    assert!(view.is_inside_class(title_of_last_row, "quest") && view.is_inside_class(title_of_last_row, "title") && !view.is_inside_class(title_of_last_row, "category"));
    assert_eq!(view.list_row_of(view.structure().find("quests").unwrap()), None);
    // Fewer rows: the others are gone.
    view.set_list_rows("quests", vec![quest("Tek")]);
    view.layout(SURFACE, &FixedSizes);
    assert_eq!((shown_texts(&view), row_tops(&view)), (vec!["Tek".to_owned()], vec![0.0]));
}

#[test]
fn rows_that_do_not_fit_are_scrolled_and_cut_off_at_the_list() {
    let mut view = log_view();
    view.set_list_rows("quests", long_rows());
    view.layout(SURFACE, &FixedSizes);
    // The rows keep their heights; 100 physical pixels of them reach below the list's box.
    assert_eq!(row_tops(&view), [0.0, 40.0, 100.0, 160.0]);
    assert_eq!(view.list_scroll("quests"), ListScroll { offset: 0.0, maximum: 100.0 });
    assert_eq!(shown_texts(&view), ["Ana", "Kurt Avı", "3"], "a row below the box is not drawn");
    let list_box = view.rectangle(view.structure().find("quests").unwrap());
    assert!(view.paint(&FixedSizes).iter().filter(|command| matches!(command.content, PaintContent::Text { .. })).all(|command| command.clip == Some(list_box)));

    view.set_list_scroll("quests", 25.0);
    view.layout(SURFACE, &FixedSizes);
    assert_eq!(row_tops(&view), [-50.0, -10.0, 50.0, 110.0]);
    assert_eq!(view.list_scroll("quests").share(), 0.5);
    // A row scrolled out of the box cannot be clicked, one inside it can.
    assert_eq!(view.hit_test([10.0, 120.0]).and_then(|target| view.list_row_of(target.element)), None);
    assert_eq!(view.hit_test([10.0, 60.0]).and_then(|target| view.list_row_of(target.element)), Some(("quests", 2)));
    // Scrolling ends with the rows; with fewer rows the list comes back.
    view.set_list_scroll("quests", 900.0);
    view.layout(SURFACE, &FixedSizes);
    assert_eq!(view.list_scroll("quests"), ListScroll { offset: 100.0, maximum: 100.0 });
    view.set_list_rows("quests", vec![ListRow::new("category"), quest("Kurt Avı"), ListRow::new("category")]);
    view.layout(SURFACE, &FixedSizes);
    assert_eq!((view.list_scroll("quests"), row_tops(&view)), (ListScroll { offset: 40.0, maximum: 40.0 }, vec![-40.0, 0.0, 60.0]));
}

#[test]
fn rows_of_a_dragged_screen_are_cut_off_where_the_list_is_now() {
    let mut view = log_view();
    view.set_list_rows("quests", long_rows());
    view.set_list_scroll("quests", 25.0);
    view.layout(SURFACE, &FixedSizes);
    let list = view.structure().find("quests").unwrap();
    let (box_before, commands_before) = (view.rectangle(list), view.paint(&FixedSizes));

    // Farther than the list is large, both ways, without a new layout: dragging does not cause one.
    for offset in [[300.0, 200.0], [-300.0, -200.0]] {
        view.set_offset(offset);
        let moved = [offset[0] * SURFACE.scale, offset[1] * SURFACE.scale];
        let list_box = view.rectangle(list);
        assert_eq!([list_box.left, list_box.top], [box_before.left + moved[0], box_before.top + moved[1]]);
        let commands = view.paint(&FixedSizes);
        assert_eq!(commands.len(), commands_before.len(), "no row is skipped at {offset:?}");
        for (command, before) in commands.iter().zip(&commands_before) {
            assert_eq!(command.clip, before.clip.map(|_| list_box), "at {offset:?}");
        }
        assert_eq!(shown_texts(&view), ["Kurt Avı", "3", "Kayıp Mektup"]);
        // What a new layout would say is the same.
        let mut placed_anew = log_view().with_offset_of(&view);
        placed_anew.set_list_rows("quests", long_rows());
        placed_anew.set_list_scroll("quests", 25.0);
        placed_anew.layout(SURFACE, &FixedSizes);
        assert_eq!(commands, placed_anew.paint(&FixedSizes));
    }
}

#[test]
fn the_scroll_bar_shows_how_far_its_list_is_scrolled_and_hides_while_everything_fits() {
    let mut view = log_view();
    let (bar, handle) = (view.structure().find("bar").unwrap(), view.structure().find("handle").unwrap());
    view.set_list_rows("quests", vec![quest("Tek")]);
    view.layout(SURFACE, &FixedSizes);
    assert_eq!(view.hit_test([210.0, 50.0]).map(|target| target.element), view.structure().find("log"), "the bar is not there");
    view.set_list_rows("quests", long_rows());
    view.layout(SURFACE, &FixedSizes);
    assert_eq!(view.hit_test([210.0, 50.0]).map(|target| target.element), Some(bar));
    // The handle travels between the buttons: from 20 to 60 physical pixels for its top.
    assert_eq!(view.rectangle(handle).top, 20.0);
    view.set_list_scroll("quests", 25.0);
    view.layout(SURFACE, &FixedSizes);
    assert_eq!(view.rectangle(handle).top, 40.0);
    view.set_list_scroll("quests", 50.0);
    view.layout(SURFACE, &FixedSizes);
    assert_eq!(view.rectangle(handle).top, 60.0);
}

fn desktop_with_log() -> (Desktop, crate::desktop::ScreenHandle) {
    let mut view = log_view();
    view.set_list_rows("quests", long_rows());
    let mut desktop = Desktop::new();
    let screen = desktop.open(view, ScreenRole::Window);
    desktop.layout(SURFACE, &FixedSizes);
    (desktop, screen)
}

fn click(desktop: &mut Desktop, position: [f32; 2]) {
    desktop.pointer_moved(Some(position));
    desktop.pointer_button_changed(PointerButton::Primary, true);
    desktop.pointer_button_changed(PointerButton::Primary, false);
    desktop.layout(SURFACE, &FixedSizes);
}

fn offset(desktop: &Desktop, screen: crate::desktop::ScreenHandle) -> f32 {
    desktop.view(screen).unwrap().list_scroll("quests").offset
}

#[test]
fn the_wheel_the_buttons_and_the_handle_scroll_the_list() {
    let (mut desktop, screen) = desktop_with_log();
    // The wheel over the list: a notch towards the user scrolls a step towards the end.
    desktop.pointer_moved(Some([20.0, 20.0]));
    assert!(desktop.scrolled(-1.0));
    desktop.layout(SURFACE, &FixedSizes);
    assert_eq!(offset(&desktop, screen), SCROLL_STEP * 2.0);
    assert!(desktop.scrolled(1.0));
    desktop.layout(SURFACE, &FixedSizes);
    assert_eq!(offset(&desktop, screen), 0.0);
    // Beside every list the wheel is not the interface's.
    desktop.pointer_moved(Some([20.0, 150.0]));
    assert!(!desktop.scrolled(-1.0));

    // The buttons of the bar scroll by a step each and tell the logic nothing.
    click(&mut desktop, [210.0, 90.0]);
    assert_eq!(offset(&desktop, screen), SCROLL_STEP * 2.0);
    click(&mut desktop, [210.0, 10.0]);
    assert_eq!(offset(&desktop, screen), 0.0);
    assert_eq!(desktop.take_events(), []);

    // The handle is dragged: half of its free way (40 physical pixels) is half of the list's.
    desktop.pointer_moved(Some([210.0, 30.0]));
    desktop.pointer_button_changed(PointerButton::Primary, true);
    desktop.pointer_moved(Some([210.0, 50.0]));
    desktop.layout(SURFACE, &FixedSizes);
    assert_eq!(offset(&desktop, screen), 50.0);
    desktop.pointer_moved(Some([210.0, 500.0]));
    desktop.pointer_button_changed(PointerButton::Primary, false);
    desktop.layout(SURFACE, &FixedSizes);
    assert_eq!(offset(&desktop, screen), 100.0);
}

#[test]
fn a_row_that_is_a_button_is_clicked_and_tells_its_row() {
    let (mut desktop, screen) = desktop_with_log();
    click(&mut desktop, [20.0, 60.0]);
    let events = desktop.take_events();
    let [InterfaceEvent::ButtonClicked { button, .. }] = events.as_slice() else { panic!("not one click: {events:?}") };
    assert_eq!(desktop.view(screen).unwrap().list_row_of(*button), Some(("quests", 1)));

    // Rows of the same sorts keep what the pointer does on them: new texts between press and release are a click.
    desktop.pointer_moved(Some([20.0, 60.0]));
    desktop.pointer_button_changed(PointerButton::Primary, true);
    let mut rows = long_rows();
    rows[1] = quest("Kurt Avı").with_text("counter", "4");
    desktop.view_mut(screen).unwrap().set_list_rows("quests", rows);
    desktop.layout(SURFACE, &FixedSizes);
    desktop.pointer_button_changed(PointerButton::Primary, false);
    assert_eq!(desktop.take_events().len(), 1);
    // Other rows between press and release: the pressed part is gone, nothing is clicked and nothing breaks.
    desktop.pointer_button_changed(PointerButton::Primary, true);
    desktop.view_mut(screen).unwrap().set_list_rows("quests", vec![]);
    desktop.layout(SURFACE, &FixedSizes);
    desktop.pointer_button_changed(PointerButton::Primary, false);
    assert_eq!(desktop.take_events(), []);
}

#[test]
fn a_row_gives_the_text_of_a_part_its_own_color() {
    let text_colors = |view: &ScreenView| -> Vec<(String, [f32; 4])> { view.paint(&FixedSizes).into_iter().filter_map(|command| if let PaintContent::Text { text, color, .. } = command.content { Some((text, color)) } else { None }).collect() };
    let mut view = view_of(STRUCTURE, &format!("{STYLE}\n.title {{ text-color: #ff0000; }}"));
    view.set_list_rows("quests", vec![quest("Kurt Avı").with_text_color("title", [0, 255, 0, 255]), ListRow::new("category").with_text("title", "Yan")]);
    view.layout(SURFACE, &FixedSizes);
    // The named part has the row's color; every other part keeps the color of its style.
    assert_eq!(text_colors(&view), [("Kurt Avı".to_owned(), [0.0, 1.0, 0.0, 1.0]), ("Yan".to_owned(), [1.0, 0.0, 0.0, 1.0])]);
    // Rows of the same sorts that only change their colors are written in place.
    view.set_list_rows("quests", vec![quest("Kurt Avı"), ListRow::new("category").with_text("title", "Yan").with_text_color("title", [0, 0, 255, 255])]);
    view.layout(SURFACE, &FixedSizes);
    assert_eq!(text_colors(&view), [("Kurt Avı".to_owned(), [1.0, 0.0, 0.0, 1.0]), ("Yan".to_owned(), [0.0, 0.0, 1.0, 1.0])]);
}

#[test]
fn a_list_read_from_its_end_stands_at_the_bottom_and_follows_new_rows_unless_scrolled_back() {
    let mut view = log_view();
    view.anchor_list_to_end("quests");
    view.set_list_rows("quests", vec![quest("one")]);
    view.layout(SURFACE, &FixedSizes);
    // One row of 60 in a box of 100.
    assert_eq!(row_tops(&view), [40.0]);
    view.set_list_rows("quests", long_rows());
    view.layout(SURFACE, &FixedSizes);
    assert_eq!((view.list_scroll("quests").offset, view.list_scroll("quests").maximum), (100.0, 100.0));
    let longer = |count: usize| long_rows().into_iter().chain((0..count).map(|_| quest("new"))).collect::<Vec<_>>();
    view.set_list_rows("quests", longer(1));
    view.layout(SURFACE, &FixedSizes);
    assert_eq!(view.list_scroll("quests").offset, 160.0);
    // Scrolled back, the user reads on in peace.
    view.set_list_scroll("quests", 20.0);
    view.layout(SURFACE, &FixedSizes);
    view.set_list_rows("quests", longer(2));
    view.layout(SURFACE, &FixedSizes);
    assert_eq!((view.list_scroll("quests").offset, view.list_scroll("quests").maximum), (40.0, 220.0));
    view.scroll_list_to_end("quests");
    view.layout(SURFACE, &FixedSizes);
    assert_eq!(view.list_scroll("quests").offset, 220.0);
}

#[test]
fn a_row_shows_only_the_filled_share_of_its_gauge() {
    let mut view = view_of("window#party { list#members { panel.member { panel.health } } }", "* { position: absolute; }\n#party, #members { left: 0; top: 0; width: 100; height: 100; }\n.member { position: flow; height: 20; }\n.health { left: 0; top: 0; width: 80; height: 10; }");
    let widths = |view: &ScreenView| (view.structure().written_count()..view.structure().elements().len()).map(ElementId).filter(|part| view.is_inside_class(*part, "health")).map(|part| view.rectangle(part).width).collect::<Vec<_>>();
    let member = |percent: u8| ListRow::new("member").with_filled_percent("health", percent);
    view.set_list_rows("members", vec![member(25), ListRow::new("member"), member(200)]);
    view.layout(SURFACE, &FixedSizes);
    assert_eq!(widths(&view), [40.0, 160.0, 160.0], "a part that is not named is full, and nothing is fuller than full");
    // The same rows with other health; the one that is not named any more is full again.
    view.set_list_rows("members", vec![ListRow::new("member"), member(50), member(0)]);
    view.layout(SURFACE, &FixedSizes);
    assert_eq!(widths(&view), [160.0, 80.0, 0.0]);
}

#[test]
fn a_row_does_without_the_parts_it_leaves_out() {
    let mut view = view_of("window#party { list#members { panel.member { button.expel button.call } } }", "#party, #members { width: 100; height: 100; }\n.member { height: 20; direction: row; }\n.expel, .call { width: 30; height: 10; }");
    let shown = |view: &ScreenView, class: &str| (view.structure().written_count()..view.structure().elements().len()).map(ElementId).filter(|part| view.is_inside_class(*part, class)).map(|part| (view.rectangle(part).left, view.rectangle(part).width)).collect::<Vec<_>>();
    view.set_list_rows("members", vec![ListRow::new("member").without_part("expel", true), ListRow::new("member").without_part("expel", false)]);
    view.layout(SURFACE, &FixedSizes);
    assert_eq!(shown(&view, "expel").iter().map(|(_, width)| *width).collect::<Vec<_>>(), [0.0, 60.0]);
    assert_eq!(shown(&view, "call"), [(0.0, 60.0), (60.0, 60.0)], "it takes no room");
    // The same rows the other way round.
    view.set_list_rows("members", vec![ListRow::new("member"), ListRow::new("member").without_part("expel", true)]);
    view.layout(SURFACE, &FixedSizes);
    assert_eq!(shown(&view, "expel").iter().map(|(_, width)| *width).collect::<Vec<_>>(), [60.0, 0.0]);
}
