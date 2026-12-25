//! What a management tool gets done to the character of this connection (see [`crate::management`]). Everything is sent
//! to be stored before the answer goes out on the same link: when the tool reads "done", the db service has it.

use bytes::Bytes;
use hyunasf_protocol::generated::headers::game_to_db;
use hyunasf_protocol::management::{BiologistChange, BiologistMission, CharacterOrder, CoreAnswer, HandledItem, ItemEdit, ItemGift, ItemState, ManagementFailure};
use hyunasf_protocol::wire::WireCodec;
use tokio::io::{AsyncRead, AsyncWrite};
use tracing::info;

use super::ClientConnection;
use crate::client_stream::StreamError;
use crate::inventory::ItemChange;
use crate::management::{self, OrderReply};
use crate::player_character::PlayerCharacter;

impl<S: AsyncRead + AsyncWrite + Unpin> ClientConnection<S> {
    pub(super) async fn on_management_order(&mut self, order: CharacterOrder, reply: &OrderReply) -> Result<(), StreamError> {
        // Without a character the reply is dropped unanswered, which says so.
        let Some(character) = &self.character else { return Ok(()) };
        info!(player_id = character.player_id(), ?order, "order of the management");
        match order {
            CharacterOrder::GiveItem { gift } => self.receive_gift(&gift, reply).await,
            CharacterOrder::RemoveItem { item_id } => self.give_up_item(item_id, reply).await,
            CharacterOrder::SetMoney { gold, cheque } => self.set_money(gold, cheque, reply).await,
            CharacterOrder::Kick => {
                self.save_character();
                reply.answer(&CoreAnswer::Kicked);
                self.close().await
            }
            CharacterOrder::EditItem { item_id, edit } => self.edit_item(item_id, &edit, reply).await,
            CharacterOrder::SetBiologist { change, missions } => {
                self.set_biologist(&change, &missions, reply);
                Ok(())
            }
        }
    }

    async fn receive_gift(&mut self, gift: &ItemGift, reply: &OrderReply) -> Result<(), StreamError> {
        let tables = self.context.tables.current();
        let Some(character) = &mut self.character else { return Ok(()) };
        match management::give(character, gift, &self.context.item_ids, tables.as_deref(), &mut self.random) {
            Ok((item, packets, row)) => {
                self.db.send(game_to_db::ITEM_SAVE, Bytes::from(row.to_wire_bytes()));
                reply.answer(&CoreAnswer::ItemGiven { item });
                self.apply_item_change(ItemChange { packets, ..ItemChange::default() }).await
            }
            Err(failure) => {
                reply.answer(&CoreAnswer::Failed { failure });
                Ok(())
            }
        }
    }

    async fn give_up_item(&mut self, item_id: u32, reply: &OrderReply) -> Result<(), StreamError> {
        let tables = self.context.tables.current();
        let Some(character) = &mut self.character else { return Ok(()) };
        if !character.inventory.is_loaded() {
            reply.answer(&CoreAnswer::Failed { failure: ManagementFailure::CharacterBusy });
            return Ok(());
        }
        let Some((item, mut change)) = character.take_away_item(item_id, tables.as_deref()) else {
            reply.answer(&CoreAnswer::Failed { failure: ManagementFailure::ItemNotFound });
            return Ok(());
        };
        for destroyed in std::mem::take(&mut change.destroys) {
            self.destroy_stored_item(destroyed);
        }
        reply.answer(&CoreAnswer::ItemRemoved { item: HandledItem { item_id, vnum: item.vnum, count: item.count } });
        self.apply_item_change(change).await
    }

    async fn edit_item(&mut self, item_id: u32, edit: &ItemEdit, reply: &OrderReply) -> Result<(), StreamError> {
        let tables = self.context.tables.current();
        let Some(character) = &mut self.character else { return Ok(()) };
        let edited = match tables.as_deref() {
            Some(tables) if character.inventory.is_loaded() => character.edit_item(item_id, edit, tables),
            // Until its items arrived nobody knows what it has.
            _ => Err(ManagementFailure::CharacterBusy),
        };
        match edited {
            Ok((before, after, mut change)) => {
                for item in std::mem::take(&mut change.saves) {
                    self.db.send(game_to_db::ITEM_SAVE, Bytes::from(item.to_wire_bytes()));
                }
                reply.answer(&CoreAnswer::ItemEdited { before: ItemState::from(&before), item: ItemState::from(&after) });
                self.apply_item_change(change).await
            }
            Err(failure) => {
                reply.answer(&CoreAnswer::Failed { failure });
                Ok(())
            }
        }
    }

    fn set_biologist(&mut self, change: &BiologistChange, missions: &[BiologistMission], reply: &OrderReply) {
        let Some(character) = &mut self.character else { return };
        match character.set_biologist(change, missions) {
            Ok((before, progress)) => {
                self.save_character();
                reply.answer(&CoreAnswer::BiologistSet { before, progress });
            }
            Err(failure) => reply.answer(&CoreAnswer::Failed { failure }),
        }
    }

    async fn set_money(&mut self, gold: Option<u32>, cheque: Option<u32>, reply: &OrderReply) -> Result<(), StreamError> {
        let Some(character) = &mut self.character else { return Ok(()) };
        let money = character.set_money(gold, cheque);
        self.save_character();
        reply.answer(&CoreAnswer::MoneySet { money });
        let points = self.character.as_ref().map(PlayerCharacter::points_packet);
        match points {
            Some(points) => self.stream.send(&points.to_wire_bytes()).await,
            None => Ok(()),
        }
    }
}
