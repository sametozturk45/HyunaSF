//! The party panel at the left edge of the screen: a row for every member and, behind a button, the party's menu. It is
//! the old client's `uiparty.py` (`PartyWindow`, `PartyMemberInfoBoard`, `PartyMenu`) and there only while the character is
//! in a party.
//!
//! What a theme has to give it: the list [`MEMBERS_ID`] and [`LEAVE_BUTTON_ID`]. The list's row template is
//! [`MEMBER_TEMPLATE`]; the parts the logic knows in it, by their classes:
//! * [`CARD_CLASS`]: a button, selects the member;
//! * [`ROLE_CLASS`]: a button that shows the member's role (the row has the class `role-…` of it, [`role_class`]); the leader
//!   opens and closes the orders for the member with it, for everybody else it selects the member;
//! * [`NAME_CLASS`]: a text; [`HEALTH_CLASS`]: as full as the member's health, inside [`HEALTH_BOARD_CLASS`], which is
//!   hidden while the health is not known;
//! * [`BONUSES`]: a picture for each, hidden without such a bonus, and a tooltip in it with the class of [`Bonus::text_class`];
//! * [`ORDERS_CLASS`]: the box around the buttons of the orders, hidden unless opened, with a button for each of
//!   [`order_class`]. An order the server would not follow is there with the row's class `no-…` and does nothing.
//!
//! A member that is not on the character's core has the row class [`AWAY_CLASS`].
//!
//! The menu: [`MENU_BUTTON_ID`] opens and closes [`MENU_ID`]; a theme that shows the menu's parts all the time leaves both
//! out. How the experience is shared is the leader's to choose, as in the old client: the buttons do nothing for others.

use anyhow::Result;
use hyunasf_assets::formats::interface_texts::{InterfaceTexts, TextArgument};
use hyunasf_client::party::{ExperienceSharing, PartyBonuses, PartyRequest, PartyRole};
use hyunasf_ui::{ElementId, InterfaceEvent, ListRow, ScreenHandle, ScreenRole};

use super::ThemedScreen;
use crate::game::party::{MemberOrder, Party, PartyMember};
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "party";
pub const MEMBERS_ID: &str = "party-members";
/// Leaves the party; the leader ends it that way.
const LEAVE_BUTTON_ID: &str = "leave-button";
/// Says which of the two the button does. A theme may leave this and everything below out.
const LEAVE_TEXT_ID: &str = "leave-text";
const MENU_BUTTON_ID: &str = "menu-button";
const MENU_ID: &str = "party-menu";
/// The way the experience is shared: the one in use is selected.
const SHARE_BY_LEVEL_BUTTON_ID: &str = "share-by-level-button";
const SHARE_EQUALLY_BUTTON_ID: &str = "share-equally-button";

/// The first class of the list's row template.
pub const MEMBER_TEMPLATE: &str = "member";
pub const CARD_CLASS: &str = "card";
pub const ROLE_CLASS: &str = "role";
pub const NAME_CLASS: &str = "name";
pub const HEALTH_BOARD_CLASS: &str = "health-board";
pub const HEALTH_CLASS: &str = "health";
pub const ORDERS_CLASS: &str = "orders";
/// On the row while the orders for the member are open.
pub const OPEN_CLASS: &str = "open";
pub const AWAY_CLASS: &str = "away";

const LEAVE_KEY: &str = "PARTY_LEAVE";
const BREAK_UP_KEY: &str = "PARTY_BREAK_UP";
const OFFLINE_KEY: &str = "PARTY_MEMBER_OFFLINE";

/// One of the bonuses a member has of being near its leader.
pub struct Bonus {
    /// The class of its picture in the row.
    pub class: &'static str,
    /// The class of the tooltip in that picture.
    pub text_class: &'static str,
    /// The format of its tooltip (`PartyMemberInfoBoard.AFFECT_STRING_DICT`).
    text_key: &'static str,
    value: fn(&PartyBonuses) -> i16,
}

pub const BONUSES: [Bonus; 7] = [
    Bonus { class: "experience", text_class: "experience-text", text_key: "PARTY_BONUS_EXP", value: |bonuses| bonuses.experience },
    Bonus { class: "attack", text_class: "attack-text", text_key: "PARTY_BONUS_ATTACKER", value: |bonuses| bonuses.attack },
    Bonus { class: "hit-points", text_class: "hit-points-text", text_key: "PARTY_BONUS_TANKER", value: |bonuses| bonuses.hit_points },
    Bonus { class: "support", text_class: "support-text", text_key: "PARTY_BONUS_BUFFER", value: |bonuses| bonuses.support_seconds },
    Bonus { class: "spell-points", text_class: "spell-points-text", text_key: "PARTY_BONUS_SKILL_MASTER", value: |bonuses| bonuses.spell_points },
    Bonus { class: "attack-speed", text_class: "attack-speed-text", text_key: "PARTY_BONUS_BERSERKER", value: |bonuses| bonuses.attack_speed },
    Bonus { class: "defense", text_class: "defense-text", text_key: "PARTY_BONUS_DEFENDER", value: |bonuses| bonuses.defense },
];

/// Every order a row may have a button for.
const ORDERS: [MemberOrder; 9] = [
    MemberOrder::GiveRole(PartyRole::Attacker),
    MemberOrder::GiveRole(PartyRole::Haste),
    MemberOrder::GiveRole(PartyRole::Tanker),
    MemberOrder::GiveRole(PartyRole::Buffer),
    MemberOrder::GiveRole(PartyRole::SkillMaster),
    MemberOrder::GiveRole(PartyRole::Defender),
    MemberOrder::TakeRole,
    MemberOrder::Call,
    MemberOrder::Expel,
];

/// The row's class for the member's role.
pub fn role_class(role: PartyRole) -> &'static str {
    match role {
        PartyRole::Normal => "role-normal",
        PartyRole::Leader => "role-leader",
        PartyRole::Attacker => "role-attacker",
        PartyRole::Tanker => "role-tanker",
        PartyRole::Buffer => "role-buffer",
        PartyRole::SkillMaster => "role-skill-master",
        PartyRole::Haste => "role-haste",
        PartyRole::Defender => "role-defender",
    }
}

/// The class of the order's button, and the row's class while the server would not follow the order.
fn order_classes(order: MemberOrder) -> (&'static str, &'static str) {
    match order {
        MemberOrder::GiveRole(PartyRole::Attacker) => ("give-attacker", "no-attacker"),
        MemberOrder::GiveRole(PartyRole::Haste) => ("give-haste", "no-haste"),
        MemberOrder::GiveRole(PartyRole::Tanker) => ("give-tanker", "no-tanker"),
        MemberOrder::GiveRole(PartyRole::Buffer) => ("give-buffer", "no-buffer"),
        MemberOrder::GiveRole(PartyRole::SkillMaster) => ("give-skill-master", "no-skill-master"),
        MemberOrder::GiveRole(PartyRole::Defender) => ("give-defender", "no-defender"),
        // Nobody is made a leader or a plain member this way; the button would be that of taking the role back.
        MemberOrder::GiveRole(PartyRole::Normal | PartyRole::Leader) | MemberOrder::TakeRole => ("take-role", "no-take-role"),
        MemberOrder::Call => ("call", "no-call"),
        MemberOrder::Expel => ("expel", "no-expel"),
    }
}

/// The class of the order's button.
pub fn order_class(order: MemberOrder) -> &'static str {
    order_classes(order).0
}

/// What the user asks for on the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartyAction {
    /// Select the member's actor.
    Select { vid: u32 },
    /// Ask the server for these, in this order.
    Ask(Vec<PartyRequest>),
}

pub struct PartyScreen {
    handle: ScreenHandle,
    /// The party as the panel shows it; an empty one hides the panel.
    party: Party,
    /// How well the played character leads.
    leadership: u8,
    /// The member whose orders are open.
    ordered_member: Option<u32>,
    is_menu_open: bool,
}

impl PartyScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: SCREEN_NAME, required_ids: vec![MEMBERS_ID, LEAVE_BUTTON_ID] }
    }

    /// Reads the screen from the theme in use. It is a fixture, hidden while there is no party.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Fixture)?;
        let screen = Self { handle, party: Party::default(), leadership: 0, ordered_member: None, is_menu_open: false };
        screen.refresh(host);
        Ok(screen)
    }

    /// Shows the party as it is now; called every frame.
    pub fn show_party(&mut self, host: &mut InterfaceHost, party: &Party, leadership: u8) {
        if self.party == *party && self.leadership == leadership {
            return;
        }
        self.party.clone_from(party);
        self.leadership = leadership;
        // The orders close with the leadership of the party and with the member; the next party starts with a closed menu.
        self.ordered_member = self.ordered_member.filter(|player_id| !party.orders_for(*player_id, leadership).is_empty());
        self.is_menu_open &= !party.is_empty();
        self.refresh(host);
    }

    /// The member whose row the button is in.
    fn member_of_button(&self, host: &InterfaceHost, button: ElementId) -> Option<&PartyMember> {
        let (_, row_number) = host.desktop.view(self.handle)?.list_row_of(button).filter(|(list_id, _)| *list_id == MEMBERS_ID)?;
        self.party.members().get(row_number)
    }

    /// Acts on something the user did; events of other screens are ignored. Returns what has to happen for it, if anything.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<PartyAction> {
        let InterfaceEvent::ButtonClicked { screen, button } = event else { return None };
        let view = host.desktop.view((*screen == self.handle).then_some(self.handle)?)?;
        match view.id_of(*button) {
            Some(MENU_BUTTON_ID) => {
                self.is_menu_open = !self.is_menu_open;
                self.refresh(host);
                return None;
            }
            Some(LEAVE_BUTTON_ID) => return self.party.leaving_request().map(|request| PartyAction::Ask(vec![request])),
            Some(SHARE_BY_LEVEL_BUTTON_ID) => return self.share(ExperienceSharing::ByLevel),
            Some(SHARE_EQUALLY_BUTTON_ID) => return self.share(ExperienceSharing::Equally),
            _ => {}
        }
        let member = self.member_of_button(host, *button)?;
        let (player_id, vid) = (member.player_id, member.vid);
        let orders = self.party.orders_for(player_id, self.leadership);
        if view.is_inside_class(*button, ROLE_CLASS) && !orders.is_empty() {
            self.ordered_member = if self.ordered_member == Some(player_id) { None } else { Some(player_id) };
            self.refresh(host);
            return None;
        }
        if view.is_inside_class(*button, ROLE_CLASS) || view.is_inside_class(*button, CARD_CLASS) {
            return vid.map(|vid| PartyAction::Select { vid });
        }
        let order = orders.into_iter().find(|order| view.is_inside_class(*button, order_class(*order)))?;
        let requests = self.party.requests_of(player_id, order, self.leadership);
        if requests.is_empty() {
            return None;
        }
        self.ordered_member = None;
        self.refresh(host);
        Some(PartyAction::Ask(requests))
    }

    /// The choice shows once the server says so.
    fn share(&self, sharing: ExperienceSharing) -> Option<PartyAction> {
        (self.party.is_led_by_player() && self.party.sharing != sharing).then(|| PartyAction::Ask(vec![PartyRequest::ShareExperience(sharing)]))
    }

    fn row_of(&self, member: &PartyMember, texts: &InterfaceTexts) -> ListRow {
        let is_open = self.ordered_member == Some(member.player_id);
        let is_away = member.vid.is_none();
        let name = if member.name.is_empty() { texts.get(OFFLINE_KEY).unwrap_or(OFFLINE_KEY).to_owned() } else { member.name.clone() };
        let health_percent = member.state.health_percent.filter(|_| !is_away);
        let mut row = ListRow::new(MEMBER_TEMPLATE)
            .with_text(NAME_CLASS, name)
            .with_class(role_class(member.state.role), true)
            .with_class(AWAY_CLASS, is_away)
            .with_class(OPEN_CLASS, is_open)
            .without_part(HEALTH_BOARD_CLASS, health_percent.is_none())
            .with_filled_percent(HEALTH_CLASS, health_percent.unwrap_or(0))
            .without_part(ORDERS_CLASS, !is_open);
        for bonus in &BONUSES {
            let value = (bonus.value)(&member.state.bonuses);
            let is_there = value > 0 && !is_away;
            row = row.without_part(bonus.class, !is_there);
            if is_there {
                row = row.with_text(bonus.text_class, texts.format(bonus.text_key, &[TextArgument::Integer(i64::from(value))]).unwrap_or_else(|| format!("{}: {value}", bonus.text_key)));
            }
        }
        let orders = if is_open { self.party.orders_for(member.player_id, self.leadership) } else { Vec::new() };
        for order in ORDERS {
            let (button_class, refused_class) = order_classes(order);
            let is_offered = orders.contains(&order);
            row = row.without_part(button_class, !is_offered).with_class(refused_class, is_offered && !self.party.can_be_followed(order, self.leadership));
        }
        row
    }

    /// The panel in one line, for runs without a window.
    pub fn summary(&self) -> String {
        if self.party.is_empty() {
            return "grup yok".to_owned();
        }
        let members = self.party.members().iter().map(|member| {
            let name = if member.name.is_empty() { "(çevrimdışı)" } else { member.name.as_str() };
            let health = member.state.health_percent.map_or_else(|| "can bilinmiyor".to_owned(), |percent| format!("can %{percent}"));
            format!("{name} [{:?}, {health}{}]", member.state.role, if member.vid.is_none() { ", uzakta" } else { "" })
        });
        let sharing = match self.party.sharing {
            ExperienceSharing::ByLevel => "seviyeye göre",
            ExperienceSharing::Equally => "eşit",
        };
        format!("{} üye: {} · tecrübe {sharing} · {}{}", self.party.members().len(), members.collect::<Vec<_>>().join(", "), if self.party.is_led_by_player() { "lider" } else { "üye" }, if self.is_menu_open { " · menü açık" } else { "" })
    }
}

impl ThemedScreen for PartyScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        host.desktop.set_shown(self.handle, !self.party.is_empty());
        if self.party.is_empty() {
            return;
        }
        let rows = self.party.members().iter().map(|member| self.row_of(member, host.texts())).collect();
        let leave_key = if self.party.is_led_by_player() { BREAK_UP_KEY } else { LEAVE_KEY };
        let leave_text = host.texts().get(leave_key).unwrap_or(leave_key).to_owned();
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        view.set_list_rows(MEMBERS_ID, rows);
        view.set_hidden(MENU_ID, !self.is_menu_open);
        view.set_selected(MENU_BUTTON_ID, self.is_menu_open);
        view.set_text(LEAVE_TEXT_ID, leave_text);
        view.set_class(LEAVE_BUTTON_ID, "break-up", self.party.is_led_by_player());
        view.set_selected(SHARE_BY_LEVEL_BUTTON_ID, self.party.sharing == ExperienceSharing::ByLevel);
        view.set_selected(SHARE_EQUALLY_BUTTON_ID, self.party.sharing == ExperienceSharing::Equally);
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/party_screen.rs"]
mod tests;
