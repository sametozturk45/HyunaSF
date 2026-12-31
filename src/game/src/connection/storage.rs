//! The storages of the account on this connection: the safebox and the mall (original `ReqSafeboxLoad`, `do_safebox_*`,
//! `do_mall_*`, `CInputMain::SafeboxCheckin` / `SafeboxCheckout` / `SafeboxItemMove`; the rules are in [`crate::safebox`]).

use hyunasf_protocol::generated::client_to_game::{ItemMove, SafeboxCheckin, SafeboxCheckout, SafeboxWrongPassword};
use hyunasf_protocol::generated::constants::PREMIUM_SAFEBOX;
use hyunasf_protocol::generated::tables::{SafeboxChangePasswordPacket, SafeboxChangeSizePacket, SafeboxLoadPacket};

use super::*;
use crate::safebox::{self, Knock, OpeningRefusal, Storage, StorageDoor, StorageKind, StorageRequest};

/// The storages the player has open and what decides about opening them.
#[derive(Default)]
pub(super) struct Storages {
    door: StorageDoor,
    safebox: Option<Storage>,
    mall: Option<Storage>,
}

impl Storages {
    fn slot(&mut self, kind: StorageKind) -> &mut Option<Storage> {
        match kind {
            StorageKind::Safebox => &mut self.safebox,
            StorageKind::Mall => &mut self.mall,
        }
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> ClientConnection<S> {
    pub(super) async fn on_storage_request(&mut self, request: StorageRequest) -> Result<(), StreamError> {
        let now = tokio::time::Instant::now();
        match request {
            StorageRequest::AskPassword(kind) => self.send_command(kind.password_prompt()).await,
            StorageRequest::Open(kind) => {
                let is_open = self.storages.slot(kind).is_some();
                // The button of an open safebox does nothing (original `do_safebox_open`).
                if (is_open && kind == StorageKind::Safebox) || self.is_shut_to_the_dead(kind) {
                    return Ok(());
                }
                match self.storages.door.knock(kind, is_open, now) {
                    Ok(Knock::PasswordNeeded) => self.send_command(kind.password_prompt()).await,
                    Ok(Knock::Ask(password)) => {
                        self.ask_for_storage(kind, password);
                        Ok(())
                    }
                    Err(refusal) => self.refuse_opening(refusal).await,
                }
            }
            StorageRequest::EnterPassword(kind, password) => {
                if self.is_shut_to_the_dead(kind) {
                    return Ok(());
                }
                let is_open = self.storages.slot(kind).is_some();
                match self.storages.door.enter(kind, &password, is_open, now) {
                    Ok(password) => {
                        self.ask_for_storage(kind, password);
                        Ok(())
                    }
                    Err(refusal) => self.refuse_opening(refusal).await,
                }
            }
            StorageRequest::Close(kind) => self.close_storage(kind).await,
            StorageRequest::ChangePassword { old, new } => {
                let (Some(old_password), Some(new_password)) = (safebox::checked_password(&old), safebox::checked_password(&new)) else {
                    return self.send_info(safebox::WRONG_PASSWORD_LINE).await;
                };
                if let Some(account) = &self.account {
                    let change = SafeboxChangePasswordPacket { id: account.id, old_password, new_password };
                    self.db.send(game_to_db::SAFEBOX_CHANGE_PASSWORD, Bytes::from(change.to_wire_bytes()));
                }
                Ok(())
            }
        }
    }

    /// The safebox closes when the character dies, so it does not open for a dead one either. The mall does not mind.
    fn is_shut_to_the_dead(&self, kind: StorageKind) -> bool {
        kind == StorageKind::Safebox && self.character.as_ref().is_none_or(|character| character.vitals.is_dead())
    }

    async fn refuse_opening(&mut self, refusal: OpeningRefusal) -> Result<(), StreamError> {
        match refusal {
            OpeningRefusal::Silent => Ok(()),
            OpeningRefusal::Line(line) => self.send_info(line).await,
        }
    }

    /// A line the client carries out instead of showing it (original `ChatPacket(CHAT_TYPE_COMMAND, ...)`).
    pub(super) async fn send_command(&mut self, command: &str) -> Result<(), StreamError> {
        self.stream.send(&chat::chat_packet(chat::CHAT_TYPE_COMMAND, 0, 0, command)).await
    }

    fn ask_for_storage(&self, kind: StorageKind, password: FixedCString<7>) {
        let Some(account) = &self.account else { return };
        let header = match kind {
            StorageKind::Safebox => game_to_db::SAFEBOX_LOAD,
            StorageKind::Mall => game_to_db::MALL_LOAD,
        };
        self.db.send(header, Bytes::from(SafeboxLoadPacket { id: account.id, login: account.login, password }.to_wire_bytes()));
    }

    /// Original `CInputDB::SafeboxLoad` / `MallLoad`: the items of a storage arrive and its window opens.
    pub(super) async fn on_storage_loaded(&mut self, kind: StorageKind, frame: &DbFrame) -> Result<(), StreamError> {
        // The character may have left the world since it asked.
        let (true, Some(character), Some(account)) = (self.world_member.is_some(), &self.character, &self.account) else { return Ok(()) };
        if !self.storages.door.accept(kind) {
            debug!(?kind, "a storage arrived that nobody waits for");
            return Ok(());
        }
        let Ok((table, items)) = safebox::decode_load(&frame.payload) else {
            warn!(?kind, "malformed answer to a storage request");
            return Ok(());
        };
        if table.id != account.id {
            warn!(asked = account.id, got = table.id, "the storage of another account arrived");
            return Ok(());
        }
        if self.is_shut_to_the_dead(kind) {
            return Ok(());
        }
        if kind == StorageKind::Safebox && (self.open_shop.is_some() || self.is_trading()) {
            return self.send_info(safebox::OTHER_WINDOW_OPEN_LINE).await;
        }
        let has_premium = i64::from(character.table().premium_times[PREMIUM_SAFEBOX as usize]) > unix_seconds();
        let is_large = has_premium || safebox::LARGE_SAFEBOX_ITEM_VNUMS.into_iter().any(|vnum| character.wears_unique_item(vnum));
        let tables = self.context.tables.current();
        let storage = Storage::new(kind, account.id, is_large, items, tables.as_deref());
        let packets = storage.opening_packets(tables.as_deref());
        *self.storages.slot(kind) = Some(storage);
        self.tell_world_of_open_windows();
        for packet in packets {
            self.stream.send(&packet).await?;
        }
        Ok(())
    }

    /// Original `CInputDB::SafeboxWrongPassword`; an account that turns out to have a password is asked for it.
    pub(super) async fn on_storage_password_wrong(&mut self) -> Result<(), StreamError> {
        match self.storages.door.reject() {
            Some(kind) => self.send_command(kind.password_prompt()).await,
            None => self.stream.send(&SafeboxWrongPassword { header: game_to_client::SAFEBOX_WRONG_PASSWORD }.to_wire_bytes()).await,
        }
    }

    /// Original `CInputDB::SafeboxChangePasswordAnswer`.
    pub(super) async fn on_storage_password_changed(&mut self, frame: &DbFrame) -> Result<(), StreamError> {
        let is_changed = frame.payload.first().is_some_and(|flag| *flag != 0);
        if is_changed {
            self.storages.door.password_was_changed();
        }
        self.send_info(if is_changed { safebox::PASSWORD_CHANGED_LINE } else { safebox::PASSWORD_NOT_CHANGED_LINE }).await
    }

    /// Original `CloseSafebox` / `CloseMall`. The items are stored already; the gold of a storage is never touched, so
    /// `GD_SAFEBOX_SAVE`, which writes nothing else, is not sent.
    async fn close_storage(&mut self, kind: StorageKind) -> Result<(), StreamError> {
        if self.storages.slot(kind).take().is_none() {
            return Ok(());
        }
        self.storages.door.closed(kind, tokio::time::Instant::now());
        self.tell_world_of_open_windows();
        self.save_character();
        self.send_command(kind.closing_command()).await
    }

    /// The safebox of somebody who died closes (original `CHARACTER::Dead`).
    pub(super) async fn close_safebox_of_the_dead(&mut self) -> Result<(), StreamError> {
        if self.storages.safebox.is_some() && self.is_shut_to_the_dead(StorageKind::Safebox) { self.close_storage(StorageKind::Safebox).await } else { Ok(()) }
    }

    /// The character leaves the game: its windows are gone with it, and nobody waits for a storage any more.
    pub(super) fn forget_windows(&mut self) {
        self.open_shop = None;
        (self.storages.safebox, self.storages.mall) = (None, None);
        self.storages.door.forget_attempt();
    }

    /// Whether a window is open that rules a trade, a shop and a refine out (original `GetShopOwner() || IsOpenSafebox()`;
    /// the mall never counted).
    pub(super) fn has_exclusive_window(&self) -> bool {
        self.open_shop.is_some() || self.storages.safebox.is_some()
    }

    pub(super) fn has_open_mall(&self) -> bool {
        self.storages.mall.is_some()
    }

    /// The others learn whether this player can be asked for a trade.
    pub(super) fn tell_world_of_open_windows(&self) {
        if let Some(character) = &self.character {
            self.context.world.update_shopping(character.vid(), self.has_exclusive_window());
        }
    }

    /// A quest bought the safebox for the account, or made it larger (`game.set_safebox_level`).
    pub(super) fn set_safebox_size(&self, size: u8) {
        if let Some(account) = &self.account {
            self.db.send(game_to_db::SAFEBOX_CHANGE_SIZE, Bytes::from(SafeboxChangeSizePacket { id: account.id, size }.to_wire_bytes()));
        }
    }

    /// Original `CInputMain::SafeboxCheckin`: an item of the character goes into the safebox. Nothing can be put into the mall.
    pub(super) async fn on_safebox_checkin(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = SafeboxCheckin::decode(&mut &packet.bytes[..]) else { return self.close().await };
        if self.soul_refine_open || self.is_on_trade_table(&[&request.item_pos]) {
            return Ok(());
        }
        let (Some(storage), Some(character), Some(tables)) = (&mut self.storages.safebox, &mut self.character, self.context.tables.current()) else { return Ok(()) };
        if character.vitals.is_dead() {
            return Ok(());
        }
        let Some(slot) = inventory::slot_of_client_cell(&request.item_pos) else { return Ok(()) };
        let Some(item) = character.inventory.get(slot) else { return Ok(()) };
        let checked = storage.check_deposit(item, request.safe_pos, slot.0 != inventory::WINDOW_EQUIPMENT, &tables);
        let refusal = checked.err().or_else(|| character.is_locked(item).then_some(Some(safebox::NOT_TO_STORE_LINE)));
        if let Some(line) = refusal {
            return match line {
                Some(line) => self.send_info(line).await,
                None => Ok(()),
            };
        }
        let (item, mut change) = character.hand_over_item(slot, &tables);
        let stored = item.as_ref().map(event_log::put_into_safebox);
        if let Some(item) = item {
            change.append(storage.put(item, request.safe_pos, Some(&tables)));
        }
        self.record(stored);
        self.apply_item_change(change).await
    }

    /// Original `CInputMain::SafeboxCheckout`: an item of a storage goes to the character.
    pub(super) async fn on_storage_checkout(&mut self, packet: &ClientPacket, kind: StorageKind) -> Result<(), StreamError> {
        let Ok(request) = SafeboxCheckout::decode(&mut &packet.bytes[..]) else { return self.close().await };
        if self.soul_refine_open {
            return Ok(());
        }
        let (Some(storage), Some(character), Some(tables)) = (self.storages.slot(kind), &mut self.character, self.context.tables.current()) else { return Ok(()) };
        // Before its items arrived nobody knows which cells are free.
        if !character.inventory.is_loaded() {
            return Ok(());
        }
        let Some(item) = storage.get(request.safe_pos) else { return Ok(()) };
        let place = match safebox::place_for_withdrawal(&character.inventory, item, &request.item_pos, &tables) {
            Ok(place) => place,
            Err(Some(line)) => return self.send_info(line).await,
            Err(None) => return Ok(()),
        };
        let Some((mut item, removal)) = storage.take(request.safe_pos) else { return Ok(()) };
        safebox::unwrap_item(kind, &mut item, &tables, &mut self.random);
        let (item_id, taken) = (item.id, event_log::taken_from_storage(kind, &item));
        let mut change = ItemChange { packets: vec![removal], ..ItemChange::default() };
        change.append(character.take_over_item(item, place, &tables));
        self.record([taken]);
        self.apply_item_change(change).await?;
        // The storages are not cached: an item that waited in the cache of the inventory could be missing in both.
        self.db.send(game_to_db::ITEM_FLUSH, Bytes::copy_from_slice(&item_id.to_le_bytes()));
        Ok(())
    }

    /// Original `CInputMain::SafeboxItemMove`: an item of the safebox is dragged to another cell of it.
    pub(super) async fn on_safebox_item_move(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = ItemMove::decode(&mut &packet.bytes[..]) else { return self.close().await };
        if self.soul_refine_open {
            return Ok(());
        }
        let (Some(storage), Some(tables)) = (&mut self.storages.safebox, self.context.tables.current()) else { return Ok(()) };
        let change = storage.move_item(request.cell.cell, request.cell_to.cell, request.count, &tables);
        self.apply_item_change(change).await
    }
}
