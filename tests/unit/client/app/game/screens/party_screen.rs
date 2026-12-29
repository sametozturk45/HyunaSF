//! Unit tests of `src/client/app/src/game/screens/party_screen.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::code_page::CodePage;
use hyunasf_client::party::{MemberState, PartyNotice};
use hyunasf_ui::{ContentMeasurer, InterfaceSurface};

use super::*;
use crate::interface_theme::ThemeLibrary;

/// Sizes for texts and pictures without a renderer: enough for parts to get places.
struct RoughSizes;

impl ContentMeasurer for RoughSizes {
    fn text_size(&self, text: &str, size_pixels: f32) -> [f32; 2] {
        [text.chars().count() as f32 * size_pixels * 0.5, size_pixels]
    }

    fn picture_size(&self, _path: &str) -> Option<[f32; 2]> {
        Some([20.0, 20.0])
    }
}

const SURFACE: InterfaceSurface = InterfaceSurface { viewport_size: [1280.0, 800.0], scale: 1.0 };
const THEME_NAMES: [&str; 2] = ["classic", "modern"];
const HERO: u32 = 900;
const HERO_VID: u32 = 1;
const FRIEND: u32 = 904;
const FRIEND_VID: u32 = 2;
/// The places of the two in the party.
const HERO_ROW: usize = 0;
const FRIEND_ROW: usize = 1;

fn texts() -> InterfaceTexts {
    let mut texts = InterfaceTexts::default();
    texts.add_file("PARTY_MEMBER_OFFLINE\t[Yok]\nPARTY_LEAVE\tTerket\nPARTY_BREAK_UP\tSil\nPARTY_BONUS_ATTACKER\tSaldırı: +%d\tSA\n".as_bytes(), CodePage::Windows1254);
    texts
}

fn opened(theme_name: &str) -> (InterfaceHost, PartyScreen) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory(theme_name), texts());
    let screen = PartyScreen::open(&mut host).unwrap();
    (host, screen)
}

fn state(role: PartyRole, health_percent: Option<u8>, attack: i16) -> MemberState {
    MemberState { role, health_percent, bonuses: PartyBonuses { attack, ..PartyBonuses::default() }, ..MemberState::default() }
}

/// The hero and a friend; `leader` leads.
fn party(leader: u32) -> Party {
    let mut party = Party::default();
    for (player_id, name, vid) in [(HERO, "Kahraman", HERO_VID), (FRIEND, "Cabbar", FRIEND_VID)] {
        party.apply(&PartyNotice::MemberAdded { player_id, name: name.to_owned() }, Some(HERO_VID));
        party.apply(&PartyNotice::MemberLinked { player_id, vid }, Some(HERO_VID));
        let role = if player_id == leader { PartyRole::Leader } else { PartyRole::Normal };
        party.apply(&PartyNotice::MemberChanged { player_id, state: state(role, Some(50), 0) }, Some(HERO_VID));
    }
    party
}

/// The part with the class `class` in the row `row`.
fn part_of_row(host: &InterfaceHost, screen: &PartyScreen, row: usize, class: &str) -> ElementId {
    let view = host.desktop.view(screen.handle).unwrap();
    let is_it = |part: &ElementId| view.list_row_of(*part).is_some_and(|(_, number)| number == row) && view.structure().element(*part).classes.iter().any(|existing| existing == class);
    let parts = std::iter::successors(Some(view.structure().roots().to_vec()), |parents| Some(parents.iter().flat_map(|parent| view.structure().element(*parent).children.iter().copied()).collect::<Vec<_>>()).filter(|children| !children.is_empty()));
    parts.flatten().find(is_it).unwrap_or_else(|| panic!("no {class} in row {row}"))
}

/// How wide the part is drawn; a hidden one has no width.
fn width(host: &mut InterfaceHost, screen: &PartyScreen, row: usize, class: &str) -> f32 {
    host.desktop.layout(SURFACE, &RoughSizes);
    host.desktop.view(screen.handle).unwrap().rectangle(part_of_row(host, screen, row, class)).width
}

fn click_in_row(host: &mut InterfaceHost, screen: &mut PartyScreen, row: usize, class: &str) -> Option<PartyAction> {
    let button = part_of_row(host, screen, row, class);
    let handle = screen.handle;
    screen.handle_event(host, &InterfaceEvent::ButtonClicked { screen: handle, button })
}

fn click(host: &mut InterfaceHost, screen: &mut PartyScreen, button_id: &str) -> Option<PartyAction> {
    let handle = screen.handle;
    let button = host.desktop.view(handle).unwrap().structure().find(button_id).unwrap();
    screen.handle_event(host, &InterfaceEvent::ButtonClicked { screen: handle, button })
}

#[test]
fn the_panel_is_there_while_there_is_a_party() {
    for theme_name in THEME_NAMES {
        let (mut host, mut screen) = opened(theme_name);
        assert!(!host.desktop.is_shown(screen.handle), "{theme_name}");
        screen.show_party(&mut host, &party(HERO), 0);
        assert!(host.desktop.is_shown(screen.handle), "{theme_name}");
        assert_eq!(host.desktop.view(screen.handle).unwrap().text(LEAVE_TEXT_ID), Some("Sil"), "{theme_name}");
        screen.show_party(&mut host, &party(FRIEND), 0);
        assert_eq!(host.desktop.view(screen.handle).unwrap().text(LEAVE_TEXT_ID), Some("Terket"), "{theme_name}");
        screen.show_party(&mut host, &Party::default(), 0);
        assert!(!host.desktop.is_shown(screen.handle), "{theme_name}");
    }
}

#[test]
fn a_row_shows_the_health_and_the_bonuses_that_are_there() {
    for theme_name in THEME_NAMES {
        let (mut host, mut screen) = opened(theme_name);
        let mut party = party(HERO);
        party.apply(&PartyNotice::MemberChanged { player_id: HERO, state: state(PartyRole::Leader, Some(100), 12) }, Some(HERO_VID));
        screen.show_party(&mut host, &party, 0);
        let full_width = width(&mut host, &screen, HERO_ROW, HEALTH_CLASS);
        assert!(full_width > 20.0, "{theme_name}");
        assert!((width(&mut host, &screen, FRIEND_ROW, HEALTH_CLASS) - full_width / 2.0).abs() <= 1.0, "{theme_name}");
        assert!(width(&mut host, &screen, HERO_ROW, "attack") > 0.0, "{theme_name}");
        assert_eq!((width(&mut host, &screen, HERO_ROW, "defense"), width(&mut host, &screen, FRIEND_ROW, "attack")), (0.0, 0.0), "{theme_name}");
        for bonus in &BONUSES {
            part_of_row(&host, &screen, HERO_ROW, bonus.text_class);
        }
        // Out of the game: no name, no health, no bonuses.
        party.apply(&PartyNotice::MemberAdded { player_id: FRIEND, name: String::new() }, Some(HERO_VID));
        screen.show_party(&mut host, &party, 0);
        assert_eq!(width(&mut host, &screen, FRIEND_ROW, HEALTH_BOARD_CLASS), 0.0, "{theme_name}");
        let row = screen.row_of(party.member(FRIEND).unwrap(), host.texts());
        assert!(row.texts.contains(&(NAME_CLASS.to_owned(), "[Yok]".to_owned())) && row.classes.contains(&AWAY_CLASS.to_owned()));
        let row = screen.row_of(party.member(HERO).unwrap(), host.texts());
        assert!(row.texts.contains(&("attack-text".to_owned(), "Saldırı: +12".to_owned())));
    }
}

#[test]
fn the_leader_opens_the_orders_and_gives_one() {
    for theme_name in THEME_NAMES {
        let (mut host, mut screen) = opened(theme_name);
        screen.show_party(&mut host, &party(HERO), 20);
        assert_eq!(width(&mut host, &screen, FRIEND_ROW, "expel"), 0.0, "{theme_name}: closed");
        assert_eq!(click_in_row(&mut host, &mut screen, FRIEND_ROW, ROLE_CLASS), None, "{theme_name}");
        let offered: Vec<&str> = ORDERS.into_iter().map(order_class).filter(|class| width(&mut host, &screen, FRIEND_ROW, class) > 0.0).collect();
        assert_eq!(offered, ["give-attacker", "give-haste", "give-tanker", "call", "expel"], "{theme_name}");
        let given = click_in_row(&mut host, &mut screen, FRIEND_ROW, "give-tanker");
        assert_eq!(given, Some(PartyAction::Ask(vec![PartyRequest::GiveRole { player_id: FRIEND, role: PartyRole::Tanker }])), "{theme_name}");
        assert_eq!(width(&mut host, &screen, FRIEND_ROW, "expel"), 0.0, "{theme_name}: an order closes them");
        // An order that is not offered is not given, whatever the theme shows.
        assert_eq!(click_in_row(&mut host, &mut screen, FRIEND_ROW, "give-defender"), None, "{theme_name}");
        // The orders close when the leadership goes.
        click_in_row(&mut host, &mut screen, FRIEND_ROW, ROLE_CLASS);
        screen.show_party(&mut host, &party(FRIEND), 20);
        assert_eq!(screen.ordered_member, None, "{theme_name}");
    }
}

#[test]
fn a_click_on_a_member_selects_it() {
    for theme_name in THEME_NAMES {
        let (mut host, mut screen) = opened(theme_name);
        screen.show_party(&mut host, &party(FRIEND), 40);
        for class in [CARD_CLASS, ROLE_CLASS] {
            assert_eq!(click_in_row(&mut host, &mut screen, FRIEND_ROW, class), Some(PartyAction::Select { vid: FRIEND_VID }), "{theme_name}");
        }
    }
}

#[test]
fn everybody_may_leave_and_only_the_leader_chooses_the_sharing() {
    for theme_name in THEME_NAMES {
        let (mut host, mut screen) = opened(theme_name);
        screen.show_party(&mut host, &party(FRIEND), 0);
        assert_eq!(click(&mut host, &mut screen, LEAVE_BUTTON_ID), Some(PartyAction::Ask(vec![PartyRequest::Remove { player_id: HERO }])), "{theme_name}");
        assert_eq!(click(&mut host, &mut screen, SHARE_EQUALLY_BUTTON_ID), None, "{theme_name}");
        screen.show_party(&mut host, &party(HERO), 0);
        assert_eq!(click(&mut host, &mut screen, SHARE_EQUALLY_BUTTON_ID), Some(PartyAction::Ask(vec![PartyRequest::ShareExperience(ExperienceSharing::Equally)])), "{theme_name}");
        assert_eq!(click(&mut host, &mut screen, SHARE_BY_LEVEL_BUTTON_ID), None, "{theme_name}: it is shared that way already");
    }
}

#[test]
fn a_new_theme_is_told_what_is_open() {
    let (mut host, mut screen) = opened("classic");
    screen.show_party(&mut host, &party(HERO), 10);
    click(&mut host, &mut screen, MENU_BUTTON_ID);
    click_in_row(&mut host, &mut screen, FRIEND_ROW, ROLE_CLASS);
    host.set_theme_directory(ThemeLibrary::discover().unwrap().theme_directory("modern")).unwrap();
    screen.refresh(&mut host);
    assert!(width(&mut host, &screen, FRIEND_ROW, "expel") > 0.0);
    let view = host.desktop.view(screen.handle).unwrap();
    assert!(view.rectangle(view.structure().find(SHARE_EQUALLY_BUTTON_ID).unwrap()).width > 0.0);
}
