//! A kill reaches the quests of the party: two clients, the quest thread and the quest tree of the repository.

#[path = "../common/mod.rs"]
mod common;
use common::*;
use hyunasf_client::events::ServerEvent;
use hyunasf_client::party::{PartyNotice, PartyRequest};
use hyunasf_client::transport::ServerConnection;
use hyunasf_game_service::population::{KillReport, credit_kill};
use hyunasf_protocol::generated::tables::{MobTable, QuestTable};
use tokio::io::DuplexStream;

const HERO_ID: u32 = 900;
const NEIGHBOUR_ID: u32 = 904;
/// The race the horse exam wants dead, a hundred times.
const EXAM_MONSTER_VNUM: u32 = 2105;

/// The number of the state `test` of the quest `horse_upgrade`, from its compiled state file.
fn exam_state() -> i32 {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../data/server/locale/quest/object/state/horse_upgrade");
    let text = std::fs::read_to_string(file).expect("the state file of the quest");
    let after_name = text.split("[\"test\"]").nth(1).expect("the state is listed");
    let number: String = after_name.chars().skip_while(|character| !character.is_ascii_digit() && *character != '-').take_while(|character| character.is_ascii_digit() || *character == '-').collect();
    number.parse().expect("the number of the state")
}

/// The db service knows that both are in the horse exam.
fn store_the_exam(context: &ServiceContext) {
    let row = |player_id: u32, flag: &str, value: i32| QuestTable { pid: player_id, name: FixedCString::from_text("horse_upgrade"), state: FixedCString::from_text(flag), value };
    let state = exam_state();
    let rows = [HERO_ID, NEIGHBOUR_ID].into_iter().flat_map(|player_id| [row(player_id, "__status", state), row(player_id, "limit_time", i32::MAX)]);
    let payload: Vec<u8> = rows.flat_map(|row| row.to_wire_bytes()).collect();
    context.db.send_frame(DbFrame { header: game_to_db::QUEST_SAVE, handle: 0, payload: Bytes::from(payload) });
}

fn kill_by(context: &ServiceContext, killer_vid: u32) {
    let kill = KillReport { vid: 5000, vnum: EXAM_MONSTER_VNUM, level: 1, experience: 0, gold_minimum: 0, gold_maximum: 0, drop_item_vnum: 0, x: 1000, y: 1000, damage_by_player: vec![(killer_vid, 10)], map_index: 1, table: MobTable::default() };
    credit_kill(&context.world, &context.parties, &kill);
}

/// Waits until the quest list says how many monsters are left.
async fn is_told_count(connection: &mut ServerConnection<DuplexStream>, expected: i32) {
    wait_for_event(connection, |event| matches!(event, ServerEvent::QuestChanged(notice) if notice.counter_value == Some(expected)).then_some(())).await;
}

#[tokio::test]
async fn the_kill_of_a_member_counts_for_the_leader_and_a_lone_kill_for_the_killer() {
    let Some((_socket, context)) = connect_with_quests().await else { return };
    store_the_exam(&context);
    let (mut hero, hero_character) = enter_game_as_core(&context).await;
    let (mut neighbour, neighbour_character) = enter_game_as_core_with(&context, NEIGHBOUR_NAME).await;
    // Both have their letter before anything dies.
    is_told_count(&mut hero, 100).await;
    is_told_count(&mut neighbour, 100).await;

    kill_by(&context, neighbour_character.vid);
    is_told_count(&mut neighbour, 99).await;

    hero.send_party(PartyRequest::Invite { vid: neighbour_character.vid }).await.unwrap();
    wait_for_event(&mut neighbour, |event| matches!(event, ServerEvent::PartyNoticed(PartyNotice::Invited { .. })).then_some(())).await;
    neighbour.send_party(PartyRequest::AnswerInvitation { leader_vid: hero_character.vid, is_accepted: true }).await.unwrap();
    wait_for_event(&mut hero, |event| matches!(event, ServerEvent::PartyNoticed(PartyNotice::MemberLinked { player_id: NEIGHBOUR_ID, .. })).then_some(())).await;

    // The member kills twice, the leader once: all of it is the leader's.
    kill_by(&context, neighbour_character.vid);
    is_told_count(&mut hero, 99).await;
    kill_by(&context, neighbour_character.vid);
    is_told_count(&mut hero, 98).await;
    kill_by(&context, hero_character.vid);
    is_told_count(&mut hero, 97).await;

    // On its own again the neighbour goes on where it was: the kills in the party were not its own.
    neighbour.send_party(PartyRequest::Remove { player_id: NEIGHBOUR_ID }).await.unwrap();
    wait_for_event(&mut neighbour, |event| matches!(event, ServerEvent::PartyNoticed(PartyNotice::MemberRemoved { .. })).then_some(())).await;
    kill_by(&context, neighbour_character.vid);
    is_told_count(&mut neighbour, 98).await;
}
