//! The wardrobe on this connection (HyunaSF; the rules are in [`crate::wardrobe`]): what the player asks for, what the db
//! service answers, and what everybody sees of it.

use hyunasf_protocol::wardrobe::headers::GAME_TO_DB_WARDROBE;
use hyunasf_protocol::wardrobe::{BreakRefusal, WardrobeAnswer, WardrobeRequest};

use super::*;
use crate::wardrobe::{self, WardrobeCommand, WardrobeRefusal, WardrobeStep};

impl<S: AsyncRead + AsyncWrite + Unpin> ClientConnection<S> {
    pub(super) async fn on_wardrobe_command(&mut self, command: Result<WardrobeCommand, WardrobeRefusal>) -> Result<(), StreamError> {
        let refusal = match command {
            // A character on its way through a warp is stored already: nothing is changed any more.
            Ok(_) if self.world_member.is_none() => WardrobeRefusal::Busy,
            Ok(WardrobeCommand::Break { cell, vnum }) => match self.take_costume_to_break(cell, vnum) {
                Ok(change) => return self.apply_item_change(change).await,
                Err(refusal) => refusal,
            },
            Ok(command) => return self.change_looks(&command).await,
            Err(refusal) => refusal,
        };
        self.send_command(&refusal.line()).await
    }

    /// The first half of breaking: the item is out of the inventory and the db service is asked. The second is
    /// [`Self::on_wardrobe_answer`].
    fn take_costume_to_break(&mut self, cell: u16, vnum: u32) -> Result<ItemChange, WardrobeRefusal> {
        let is_occupied = self.is_trading() || self.has_exclusive_window() || self.has_open_mall() || self.soul_refine_open || self.open_refine.is_some() || self.breaking.is_some();
        let tables = self.context.tables.current().ok_or(WardrobeRefusal::Busy)?;
        let (Some(character), false) = (&mut self.character, is_occupied) else { return Err(WardrobeRefusal::Busy) };
        let player_id = character.player_id();
        let (item, change) = character.take_costume_to_break(cell, vnum, &tables)?;
        self.ask_wardrobe(&WardrobeRequest::Break { player_id, item_id: item.id, vnum });
        self.breaking = Some(item);
        Ok(change)
    }

    async fn change_looks(&mut self, command: &WardrobeCommand) -> Result<(), StreamError> {
        let (Some(character), Some(tables)) = (&mut self.character, self.context.tables.current()) else { return Ok(()) };
        let pet_look_before = character.pet_look(&tables);
        let step = match character.change_looks(command, &tables) {
            Ok(step) => step,
            Err(refusal) => return self.send_command(&refusal.line()).await,
        };
        self.apply_wardrobe_step(step, pet_look_before).await
    }

    /// Stores, tells and shows what a change of the wardrobe led to; `pet_look_before` is the pet it showed until now.
    async fn apply_wardrobe_step(&mut self, step: WardrobeStep, pet_look_before: Option<u32>) -> Result<(), StreamError> {
        let pet_look = self.character.as_ref().zip(self.context.tables.current()).and_then(|(character, tables)| character.pet_look(&tables));
        if let Some(request) = &step.request {
            self.ask_wardrobe(request);
        }
        self.send_wardrobe_lines(&step.lines).await?;
        self.apply_item_change(step.change).await?;
        if pet_look != pet_look_before {
            self.exchange_shown_pet();
        }
        Ok(())
    }

    /// The character changed its sex (`pc.change_sex`): the new one is stored, everybody who looks for a partner knows it,
    /// and the wardrobe is empty.
    pub(super) async fn on_sex_changed(&mut self) -> Result<(), StreamError> {
        // A costume that is being broken right now goes with the collection it was meant for. Should the db service refuse
        // to break it, the item is still stored where it was and is back at the next login.
        self.breaking = None;
        let tables = self.context.tables.current();
        let Some(character) = &mut self.character else { return Ok(()) };
        info!(name = %character.name(), race = character.job_index(), "sex changed, the wardrobe is emptied");
        self.context.world.attach_race(character.vid(), character.job_index());
        let pet_look_before = tables.as_deref().and_then(|tables| character.pet_look(tables));
        let step = character.empty_wardrobe(tables.as_deref());
        // Before the wardrobe goes: the db service writes what it knows of the character first.
        self.save_character();
        self.apply_wardrobe_step(step, pet_look_before).await
    }

    /// The pet that is out leaves and comes back in its new look. Its item does not notice.
    fn exchange_shown_pet(&mut self) {
        let slot = self.character.as_ref().and_then(|character| character.inventory.slot_of_id(character.active_pet_item?));
        if let (Some(slot), true) = (slot, self.pet.is_some()) {
            self.pet = None;
            self.call_pet(slot);
        }
    }

    fn ask_wardrobe(&self, request: &WardrobeRequest) {
        self.db.send(GAME_TO_DB_WARDROBE, Bytes::from(request.to_message_bytes()));
    }

    /// Tells the client everything that is in the wardrobe. Without a wardrobe nothing is said, and the client asks for
    /// nothing.
    pub(super) async fn send_wardrobe(&mut self) -> Result<(), StreamError> {
        let tables = self.context.tables.current();
        let lines = self.character.as_ref().and_then(|character| Some(character.wardrobe()?.lines(character.job_index(), tables.as_deref()))).unwrap_or_default();
        self.send_wardrobe_lines(&lines).await
    }

    /// Sends the lines in one go: the wardrobe of a game master has about seventy of them.
    async fn send_wardrobe_lines(&mut self, lines: &[String]) -> Result<(), StreamError> {
        let packets: Vec<u8> = lines.iter().flat_map(|line| chat::chat_packet(chat::CHAT_TYPE_COMMAND, 0, 0, line)).collect();
        if packets.is_empty() { Ok(()) } else { self.stream.send(&packets).await }
    }

    pub(super) async fn on_wardrobe_answer(&mut self, frame: &DbFrame) -> Result<(), StreamError> {
        let answer = match WardrobeAnswer::from_message_bytes(&frame.payload) {
            Ok(answer) => answer,
            Err(error) => {
                warn!(%error, "malformed answer about the wardrobe");
                return Ok(());
            }
        };
        match answer {
            WardrobeAnswer::Delivered { wardrobe } => {
                let Some(character) = self.character.as_mut().filter(|character| character.wardrobe().is_none()) else { return Ok(()) };
                character.load_wardrobe(wardrobe);
                // A client that is quick to finish loading is in the game already; the others are told when they enter.
                if self.world_member.is_some() { self.send_wardrobe().await } else { Ok(()) }
            }
            WardrobeAnswer::Broken { item_id, vnum } => {
                let (Some(item), Some(character)) = (self.breaking.take_if(|item| item.id == item_id), &mut self.character) else { return Ok(()) };
                character.collect_look(vnum);
                info!(name = %character.name(), item_id, vnum, "costume broken into a look");
                self.record([EventDraft::new(GameEventKind::ItemDelete).item(event_log::event_item(&item)).detail(event_log::WARDROBE)]);
                self.send_command(&wardrobe::added_line(vnum)).await
            }
            WardrobeAnswer::NotBroken { item_id, refusal } => {
                let Some(item) = self.breaking.take_if(|item| item.id == item_id) else { return Ok(()) };
                // Who left the world meanwhile finds the item where it is stored: where it was.
                let (Some(character), Some(tables), true) = (&mut self.character, self.context.tables.current(), self.world_member.is_some()) else { return Ok(()) };
                if refusal == BreakRefusal::Gone {
                    warn!(name = %character.name(), item_id, vnum = item.vnum, "the db service does not know the item that was to be broken");
                }
                let change = character.return_costume(item, &tables);
                self.apply_item_change(change).await?;
                self.send_command(&WardrobeRefusal::from(refusal).line()).await
            }
        }
    }
}
