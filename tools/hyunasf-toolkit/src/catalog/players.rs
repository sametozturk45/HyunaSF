//! Characters as the players page shows them: searching and filtering, Turkish labels, and where the worn items lie on
//! the figure. Pure.

use hyunasf_tools::management::biologist::{BiologistMission, BiologistProgress};
use hyunasf_tools::management::changes::CashChange;
use hyunasf_tools::management::players::{CharacterSummary, STATUS_BLOCKED, race_label};
use hyunasf_tools::management::presence::Presence;

use super::query::fold_for_search;

/// Which characters the list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlayerFilter {
    #[default]
    All,
    Online,
    GameMasters,
    Blocked,
}

impl PlayerFilter {
    pub const ALL: [Self; 4] = [Self::All, Self::Online, Self::GameMasters, Self::Blocked];
    pub const LABELS: [&'static str; 4] = ["Hepsi", "Oyunda", "Yetkili", "Engelli"];

    fn accepts(self, player: &CharacterSummary) -> bool {
        match self {
            Self::All => true,
            Self::Online => matches!(player.presence, Presence::Online { .. }),
            Self::GameMasters => !player.authority.is_empty(),
            Self::Blocked => player.is_blocked(),
        }
    }
}

/// Positions of the characters that match; those in the game first, otherwise in the order they came.
pub fn filter_players(players: &[CharacterSummary], search: &str, filter: PlayerFilter) -> Vec<usize> {
    let wanted = fold_for_search(search.trim());
    let matches = |player: &CharacterSummary| wanted.is_empty() || player.id.to_string() == wanted || [&player.name, &player.login, &player.guild].iter().any(|text| fold_for_search(text).contains(&wanted));
    let mut positions: Vec<usize> = players.iter().enumerate().filter(|(_, player)| filter.accepts(player) && matches(player)).map(|(position, _)| position).collect();
    positions.sort_by_key(|position| !matches!(players[*position].presence, Presence::Online { .. }));
    positions
}

/// "Ninja (kadın) · Seviye 120 · [GM - TEAM]".
pub fn player_caption(player: &CharacterSummary) -> String {
    let guild = if player.guild.is_empty() { String::new() } else { format!(" · {}", player.guild) };
    format!("{} · Seviye {}{guild}", race_label(player.race), player.level)
}

/// The name of a game master rank (`gmlist.mAuthority`).
pub fn authority_label(authority: &str) -> &str {
    match authority {
        "IMPLEMENTOR" => "Baş yönetici",
        "HIGH_WIZARD" => "Kıdemli GM",
        "GOD" => "GM",
        "LOW_WIZARD" => "Yardımcı GM",
        "" | "PLAYER" => "Oyuncu",
        other => other,
    }
}

/// Why an account cannot log in, in words.
pub fn status_label(status: &str) -> String {
    if status == STATUS_BLOCKED { "Engelli".to_string() } else { format!("Girişi kapalı ({status})") }
}

/// Minutes in the game as "42 saat", "3 gün 4 saat".
pub fn playtime_text(minutes: i64) -> String {
    let hours = minutes / 60;
    match hours {
        0 => format!("{minutes} dakika"),
        1..48 => format!("{hours} saat"),
        _ => format!("{} gün {} saat", hours / 24, hours % 24),
    }
}

/// The number in an amount field: digits with any grouping; `None` when there is none or something else is in it.
pub fn parse_amount(text: &str) -> Option<i64> {
    let digits: String = text.trim().chars().filter(|character| !matches!(character, '.' | ',' | ' ')).collect();
    if digits.is_empty() || !digits.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// What the text of an amount field asks for: `Ok(None)` when it still says what was `shown` (that amount is then left
/// alone: the server may know a newer one, and an old one may be above what can be set), `Err` when it is no amount or
/// above `maximum`.
pub fn wanted_amount(text: &str, shown: i64, maximum: u32) -> Result<Option<u32>, ()> {
    let amount = parse_amount(text).ok_or(())?;
    if amount == shown {
        return Ok(None);
    }
    u32::try_from(amount).ok().filter(|amount| *amount <= maximum).map(Some).ok_or(())
}

/// What the amount in the EP window means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CashMode {
    Give,
    Take,
    Set,
}

impl CashMode {
    pub const ALL: [Self; 3] = [Self::Give, Self::Take, Self::Set];
    pub const LABELS: [&'static str; 3] = ["Ekle", "Düş", "Yeni miktar"];
}

/// The change the EP window asks for and the balance after it; `None` when there is nothing to do or it cannot be.
pub fn cash_change(mode: CashMode, text: &str, balance: i64) -> Option<(CashChange, i64)> {
    let amount = parse_amount(text)?;
    let change = match mode {
        CashMode::Give => CashChange::Add(amount),
        CashMode::Take => CashChange::Add(-amount),
        CashMode::Set => CashChange::Set(amount),
    };
    let new = change.applied_to(balance).ok()?;
    (new != balance).then_some((change, new))
}

/// Where a character stands with one mission of the biologist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissionState {
    Done,
    Current,
    Ahead,
}

pub fn mission_state(progress: BiologistProgress, mission: &BiologistMission) -> MissionState {
    match mission.number.cmp(&progress.mission) {
        std::cmp::Ordering::Less => MissionState::Done,
        std::cmp::Ordering::Equal => MissionState::Current,
        std::cmp::Ordering::Greater => MissionState::Ahead,
    }
}

/// When the next item may be handed in: "hemen", "12 dakika sonra".
pub fn wait_text(ready_at: i64, now: i64) -> String {
    match ready_at - now {
        ..=0 => "hemen".to_string(),
        seconds @ 1..7200 => format!("{} dakika sonra", (seconds + 59) / 60),
        seconds => format!("{} saat sonra", (seconds + 3599) / 3600),
    }
}

/// A place on the figure: a wear cell and its rectangle, in the points of the game's inventory window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FigureSlot {
    pub cell: u16,
    pub left: f32,
    pub top: f32,
    pub height: f32,
}

const fn slot(cell: u16, left: f32, top: f32, rows: u16) -> FigureSlot {
    FigureSlot { cell, left, top, height: SLOT_SIDE * rows as f32 }
}

/// Side of one cell and the size of the figure's area in the game (`inventory.css` of the modern theme).
pub const SLOT_SIDE: f32 = 32.0;
pub const FIGURE_SIZE: (f32, f32) = (206.0, 200.0);

/// Where the game's modern theme puts the ordinary equipment. The cells are the server's (`WEAR_*`).
pub const EQUIPMENT_SLOTS: [FigureSlot; 15] = [
    slot(4, 12.0, 8.0, 3),
    slot(1, 62.0, 8.0, 1),
    slot(22, 112.0, 8.0, 1),
    slot(9, 162.0, 8.0, 1),
    slot(0, 62.0, 46.0, 2),
    slot(10, 112.0, 46.0, 1),
    slot(6, 162.0, 46.0, 1),
    slot(3, 112.0, 84.0, 1),
    slot(5, 162.0, 84.0, 1),
    slot(25, 12.0, 122.0, 1),
    slot(24, 62.0, 122.0, 1),
    slot(26, 112.0, 122.0, 1),
    slot(7, 12.0, 160.0, 1),
    slot(2, 62.0, 160.0, 1),
    slot(8, 112.0, 160.0, 1),
];

pub const COSTUME_SLOTS: [FigureSlot; 9] = [slot(23, 28.0, 20.0, 3), slot(20, 87.0, 20.0, 1), slot(21, 146.0, 20.0, 1), slot(19, 87.0, 58.0, 2), slot(30, 146.0, 58.0, 1), slot(31, 146.0, 96.0, 1), slot(27, 28.0, 148.0, 1), slot(28, 87.0, 148.0, 1), slot(29, 146.0, 148.0, 1)];

#[cfg(test)]
mod tests {
    use super::*;
    use hyunasf_tools::management::item_pages::wear_cell_label;

    fn player(id: u32, name: &str) -> CharacterSummary {
        CharacterSummary { id, name: name.to_string(), race: 1, level: 30, gold: 0, cheque: 0, playtime_minutes: 0, map_index: 1, last_play: String::new(), guild: String::new(), account_id: id, login: format!("login{id}"), account_status: "OK".to_string(), authority: String::new(), presence: Presence::Offline }
    }

    #[test]
    fn players_are_found_and_the_connected_come_first() {
        let players = [player(1, "Anna"), CharacterSummary { presence: Presence::Online { since: Some(5) }, ..player(2, "Işıl") }, CharacterSummary { account_status: "BLOCK".to_string(), authority: "GOD".to_string(), ..player(3, "Bora") }];
        assert_eq!(filter_players(&players, "", PlayerFilter::All), [1, 0, 2]);
        assert_eq!(filter_players(&players, "isil", PlayerFilter::All), [1]);
        assert_eq!(filter_players(&players, "LOGIN3", PlayerFilter::All), [2]);
        assert_eq!(filter_players(&players, "3", PlayerFilter::Online), Vec::<usize>::new());
        assert_eq!(filter_players(&players, "", PlayerFilter::Online), [1]);
        assert_eq!(filter_players(&players, "", PlayerFilter::GameMasters), [2]);
        assert_eq!(filter_players(&players, "", PlayerFilter::Blocked), [2]);
    }

    #[test]
    fn amounts_may_be_grouped() {
        assert_eq!(parse_amount(" 2.000.000 "), Some(2_000_000));
        assert_eq!((parse_amount(""), parse_amount("-5"), parse_amount("12a")), (None, None, None));
    }

    #[test]
    fn only_a_changed_amount_is_asked_for() {
        assert_eq!(wanted_amount("1.500", 1500, 1000), Ok(None), "untouched, although above the maximum");
        assert_eq!((wanted_amount("0", 5, 1000), wanted_amount("1000", 5, 1000)), (Ok(Some(0)), Ok(Some(1000))));
        assert_eq!((wanted_amount("1001", 5, 1000), wanted_amount("", 5, 1000), wanted_amount("99999999999", 5, 1000)), (Err(()), Err(()), Err(())));
    }

    #[test]
    fn cash_is_given_taken_or_set() {
        assert_eq!(cash_change(CashMode::Give, "1.000", 500), Some((CashChange::Add(1000), 1500)));
        assert_eq!(cash_change(CashMode::Take, "200", 500), Some((CashChange::Add(-200), 300)));
        assert_eq!(cash_change(CashMode::Set, "0", 500), Some((CashChange::Set(0), 0)));
        assert_eq!((cash_change(CashMode::Take, "501", 500), cash_change(CashMode::Give, "0", 500), cash_change(CashMode::Give, "", 500)), (None, None, None));
        assert_eq!(CashMode::ALL.len(), CashMode::LABELS.len());
    }

    #[test]
    fn missions_are_done_in_a_row() {
        let progress = BiologistProgress { mission: 1, collected: 0, ready_at: 0 };
        let mission = |number: u8| BiologistMission { number, required_level: 30, item_vnum: 1, item_count: 10, cooldown_seconds: 0, chance: 100 };
        assert_eq!([0, 1, 2].map(|number| mission_state(progress, &mission(number))), [MissionState::Done, MissionState::Current, MissionState::Ahead]);
        assert_eq!((wait_text(0, 1000), wait_text(1061, 1000), wait_text(8201, 1000)), ("hemen".to_string(), "2 dakika sonra".to_string(), "3 saat sonra".to_string()));
    }

    #[test]
    fn times_and_ranks_are_readable() {
        assert_eq!((playtime_text(30), playtime_text(2560), playtime_text(6000)), ("30 dakika".to_string(), "42 saat".to_string(), "4 gün 4 saat".to_string()));
        assert_eq!((authority_label("IMPLEMENTOR"), authority_label("X")), ("Baş yönetici", "X"));
        assert_eq!(status_label("BLOCK"), "Engelli");
    }

    #[test]
    fn the_figure_has_every_place_once_inside_its_area() {
        for slots in [EQUIPMENT_SLOTS.as_slice(), COSTUME_SLOTS.as_slice()] {
            for (position, slot) in slots.iter().enumerate() {
                assert!(slot.left + SLOT_SIDE <= FIGURE_SIZE.0 && slot.top + slot.height <= FIGURE_SIZE.1, "{slot:?}");
                assert!(!wear_cell_label(slot.cell).starts_with("Giyilen"), "{slot:?} is a known wear cell");
                for other in &slots[position + 1..] {
                    assert_ne!(slot.cell, other.cell);
                    let apart = slot.left + SLOT_SIDE <= other.left || other.left + SLOT_SIDE <= slot.left || slot.top + slot.height <= other.top || other.top + other.height <= slot.top;
                    assert!(apart, "{slot:?} and {other:?} overlap");
                }
            }
        }
    }
}
