//! The dungeons for this connection (original `CDungeonInfo::Command`, `DungeonCreate` and `CDungeon::IncMember`). The
//! rules are in [`crate::dungeon_catalog`], what happens inside is decided by [`crate::dungeon_runs`].

use super::*;
use crate::commands::DungeonCommand;
use crate::dungeon_catalog::{self, Dungeon, ENTRANCE_FEE, Visitor};
use crate::population::HitReport;

/// The dungeon window asks at most this often (original `cooldown_click_dungeoninfo`).
const REQUEST_INTERVAL: std::time::Duration = std::time::Duration::from_secs(5);
/// "Request sent."
const REQUEST_SENT_LINE: &str = "[LS;4095]";
const TEST_DUNGEON_NOTICE: &str = "This is a test dungeon.";
/// Not ported yet: the leader opens the dungeon for the whole party (F4.39c).
const PARTY_DUNGEON_LINE: &str = "Dungeons for parties are not open yet.";
/// Not ported yet: the dungeon is opened by another core of the channel (F4.39c). Also when every number is taken.
const NOT_HERE_LINE: &str = "This dungeon cannot be opened from here.";

impl<S: AsyncRead + AsyncWrite + Unpin> ClientConnection<S> {
    pub(super) async fn run_dungeon_command(&mut self, command: DungeonCommand) -> Result<(), StreamError> {
        let DungeonCommand::Enter { boss_vnum, is_test } = command;
        // The original let everybody in who knew the command for a test, free of charge; the window has no button for it.
        if is_test && !self.character.as_ref().is_some_and(|character| character.gm_level().is_game_master()) {
            return self.send_info(NO_SUCH_COMMAND_LINE).await;
        }
        let now = tokio::time::Instant::now();
        if let Some(wait) = self.dungeon_request_after.map(|after| after.saturating_duration_since(now)).filter(|wait| !wait.is_zero()) {
            return self.send_info(&format!("[LS;4097;{}]", wait.as_millis().div_ceil(1000))).await;
        }
        self.dungeon_request_after = Some(now + REQUEST_INTERVAL);
        self.send_info(REQUEST_SENT_LINE).await?;
        let context = Arc::clone(&self.context);
        match context.dungeons.get().and_then(|dungeons| dungeons.dungeon(boss_vnum)) {
            Some(dungeon) => self.enter_dungeon(dungeon, is_test).await,
            None => {
                debug!(boss_vnum, "there is no dungeon with this boss");
                Ok(())
            }
        }
    }

    /// Opens the dungeon and takes the character in. It pays when the dungeon is open and nothing can stop it any more
    /// (the original took the money first and kept it when no dungeon could be opened).
    async fn enter_dungeon(&mut self, dungeon: &Dungeon, is_test: bool) -> Result<(), StreamError> {
        if let Some(refusal) = self.dungeon_refusal(dungeon, is_test) {
            return self.send_info(&refusal).await;
        }
        let MapPlace { map_index, x, y } = dungeon.entrance;
        let opened = self.context.map_instances.lock().expect("map instances poisoned").open(map_index, now_ms());
        let Some(instance) = opened else { return self.send_info(NOT_HERE_LINE).await };
        self.context.dungeon_runs.lock().expect("dungeon runs poisoned").begin(instance, dungeon.boss_vnum, is_test, dungeon.time_limit_seconds, now_ms());
        let monsters = self.fill_dungeon(dungeon, instance, is_test);
        info!(instance, dungeon = %dungeon.name, is_test, monsters, "a dungeon was opened");
        if !is_test {
            self.pay_dungeon(dungeon).await?;
        }
        self.warp_to(WarpPlace { x, y, instance: Some(instance) }).await
    }

    /// Why the character stays outside, as a line for it.
    fn dungeon_refusal(&self, dungeon: &Dungeon, is_test: bool) -> Option<String> {
        let character = self.character.as_ref()?;
        if dungeon.is_for_parties {
            return Some(PARTY_DUNGEON_LINE.to_string());
        }
        // Not ported yet: the ten seconds after a trade, a refine or the safebox in which nobody warps.
        let is_occupied = self.is_trading() || self.has_exclusive_window() || self.soul_refine_open || self.open_refine.is_some();
        let visitor = Visitor { level: character.level_value(), gold: character.gold(), inventory: &character.inventory, quests: &character.quests, is_occupied, now_unix_seconds: unix_seconds() };
        let refusal = if is_test { Ok(()) } else { dungeon.check_entry(&visitor) };
        refusal.err().map(|refusal| refusal.line()).or_else(|| self.core_to_warp_to(dungeon.entrance.map_index).err().map(str::to_string))
    }

    /// The monsters of the dungeon appear in its private map. Returns how many.
    fn fill_dungeon(&self, dungeon: &Dungeon, instance: i32, is_test: bool) -> usize {
        let spawns = self.context.dungeons.get().map(|dungeons| dungeons.spawns_of(dungeon.boss_vnum)).unwrap_or_default();
        let mut population = self.context.population.lock().expect("population poisoned");
        if is_test {
            population.withhold_rewards_on(instance);
        }
        let (monsters, unknown) = population.spawn_rules_on(&self.context.world, instance, spawns, now_ms(), || self.context.next_vid());
        if !unknown.is_empty() {
            warn!(boss_vnum = dungeon.boss_vnum, ?unknown, "the monsters of the dungeon name vnums that do not exist");
        }
        monsters
    }

    /// The fee, the tickets, and the time until the next visit (none for a game master).
    async fn pay_dungeon(&mut self, dungeon: &Dungeon) -> Result<(), StreamError> {
        let tables = self.context.tables.current();
        let Some(character) = &mut self.character else { return Ok(()) };
        let before = Holdings::of(character);
        character.add_gold(-i64::from(ENTRANCE_FEE));
        let mut paid = ItemChange::default();
        for ticket in &dungeon.tickets {
            paid.append(character.remove_items(ticket.vnum, ticket.count, tables.as_deref()).0);
        }
        if dungeon.cooldown_seconds > 0 && !character.gm_level().is_game_master() {
            let next_visit = unix_seconds() + i64::from(dungeon.cooldown_seconds);
            character.quests.set_flag(&dungeon_catalog::cooldown_flag(dungeon.boss_vnum), i32::try_from(next_visit).unwrap_or(i32::MAX));
        }
        let points = character.points_packet().to_wire_bytes();
        let change = self.change_since(Some(&before));
        let fee = EventDraft::new(GameEventKind::GoldChange).gold(change.gold);
        self.record(event_log::items_lost(GameEventKind::ItemUse, &change).into_iter().chain([fee]).map(|draft| draft.detail(event_log::DUNGEON_ENTRANCE).counterpart(Some(dungeon.boss_vnum))));
        self.stream.send(&points).await?;
        self.apply_item_change(paid).await
    }

    /// The character came into the game inside a dungeon: from here it goes out to where the dungeon says, also when its
    /// player leaves the game.
    pub(super) async fn enter_dungeon_view(&mut self) -> Result<(), StreamError> {
        let context = Arc::clone(&self.context);
        let Some(character) = &mut self.character else { return Ok(()) };
        let Some(run) = context.dungeon_runs.lock().expect("dungeon runs poisoned").run_in(character.map_index()) else { return Ok(()) };
        if let Some(dungeon) = context.dungeons.get().and_then(|dungeons| dungeons.dungeon(run.boss_vnum)) {
            character.set_exit_place(dungeon.exit);
        }
        if run.is_test {
            self.stream.send(&chat::chat_packet(chat::CHAT_TYPE_NOTICE, 0, 0, TEST_DUNGEON_NOTICE)).await?;
        }
        Ok(())
    }

    pub(super) fn on_dungeon_cleared(&mut self, boss_vnum: u32, seconds: i32) {
        if let Some(character) = &mut self.character {
            dungeon_catalog::record_completion(&mut character.quests, boss_vnum, seconds);
        }
    }

    /// The visit is over (original `CDungeon::ExitAll`).
    pub(super) async fn leave_instance(&mut self, instance: i32) -> Result<(), StreamError> {
        // It may be on its way already.
        let Some(character) = self.character.as_ref().filter(|character| character.map_index() == instance && self.world_member.is_some()) else { return Ok(()) };
        let MapPlace { x, y, .. } = character.exit_place();
        self.warp_to(WarpPlace::shared(x, y)).await
    }

    /// The hardest hit against the boss of a dungeon is kept.
    pub(super) fn record_dungeon_damage(&mut self, report: &HitReport) {
        let is_boss = self.context.dungeons.get().is_some_and(|dungeons| dungeons.dungeon(report.victim_vnum).is_some());
        if let Some(character) = self.character.as_mut().filter(|_| is_boss) {
            dungeon_catalog::record_damage(&mut character.quests, report.victim_vnum, report.damage);
        }
    }
}
