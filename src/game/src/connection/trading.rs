//! The trade window of this connection (original `CInputMain::Exchange`; the rules are in [`crate::trade`]).
//!
//! Both windows are drawn from what the registry says, so its packets go out through the world for both sides, in the
//! order things happened, while the registry is still locked.

use hyunasf_protocol::generated::client_to_game::Exchange;
use hyunasf_protocol::generated::constants::{
    EXCHANGE_SUBHEADER_CG_ACCEPT, EXCHANGE_SUBHEADER_CG_CANCEL, EXCHANGE_SUBHEADER_CG_CHEQUE_ADD, EXCHANGE_SUBHEADER_CG_ELK_ADD, EXCHANGE_SUBHEADER_CG_GEM_ADD, EXCHANGE_SUBHEADER_CG_ITEM_ADD, EXCHANGE_SUBHEADER_CG_ITEM_DEL,
    EXCHANGE_SUBHEADER_CG_START,
};
use hyunasf_protocol::generated::tables::ItemPos;
use tracing::warn;

use super::*;
use crate::trade::{self, Acceptance, Currency, Introduction, MoneyRefusal, Settlement, SettlementReply, SideProblem, StartRefusal, TradeRegistry};
use crate::world::Delivery;

/// How long the other connection may take to say whether its side of a deal is ready. It answers at once unless it is
/// stuck (its client takes no more packets); then the trade ends.
const SETTLEMENT_PATIENCE: std::time::Duration = std::time::Duration::from_secs(5);

impl<S: AsyncRead + AsyncWrite + Unpin> ClientConnection<S> {
    pub(super) async fn on_exchange(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = Exchange::decode(&mut &packet.bytes[..]) else { return self.close().await };
        // Original `CanHandleItem`.
        if self.soul_refine_open {
            return Ok(());
        }
        let Some(vid) = self.character.as_ref().map(PlayerCharacter::vid) else { return Ok(()) };
        self.introduce_to_trade();
        match u32::from(request.sub_header) {
            EXCHANGE_SUBHEADER_CG_START => match u32::try_from(request.arg1) {
                Ok(asked_vid) => self.start_trade(asked_vid).await,
                Err(_) => Ok(()),
            },
            EXCHANGE_SUBHEADER_CG_ITEM_ADD => self.offer_item(&request.pos, request.arg2).await,
            EXCHANGE_SUBHEADER_CG_ITEM_DEL => {
                if let Ok(cell) = u8::try_from(request.arg1) {
                    self.change_trade(|trades| trades.take_item_back(vid, cell));
                }
                Ok(())
            }
            EXCHANGE_SUBHEADER_CG_ELK_ADD => self.offer_money(Currency::Gold, request.arg1).await,
            EXCHANGE_SUBHEADER_CG_CHEQUE_ADD => self.offer_money(Currency::Cheque, request.arg1).await,
            EXCHANGE_SUBHEADER_CG_GEM_ADD => self.offer_money(Currency::Gem, request.arg1).await,
            EXCHANGE_SUBHEADER_CG_ACCEPT => self.accept_trade().await,
            EXCHANGE_SUBHEADER_CG_CANCEL => {
                self.end_trade();
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Whether one of the cells holds an item that lies on the table of a trade: nothing else is done with it (original
    /// `IsExchanging`).
    pub(super) fn is_on_trade_table(&self, cells: &[&ItemPos]) -> bool {
        let Some(character) = &self.character else { return false };
        let item_at = |cell: &&ItemPos| inventory::slot_of_client_cell(cell).and_then(|slot| character.inventory.get(slot));
        cells.iter().filter_map(item_at).any(|item| character.inventory.is_offered(item))
    }

    pub(super) fn is_trading(&self) -> bool {
        self.character.as_ref().is_some_and(|character| self.context.trades.lock().expect("trades poisoned").is_trading(character.vid()))
    }

    /// The trade learns who this side is and what its purse holds.
    pub(super) fn introduce_to_trade(&self) {
        let Some(character) = &self.character else { return };
        let introduction = Introduction { name: character.name(), character_id: character.player_id(), purse: character.purse() };
        self.context.trades.lock().expect("trades poisoned").introduce(character.vid(), introduction);
    }

    /// Changes what lies on the table and tells both sides.
    fn change_trade(&mut self, change: impl FnOnce(&mut TradeRegistry) -> Option<Vec<Delivery>>) {
        {
            let mut trades = self.context.trades.lock().expect("trades poisoned");
            self.context.world.deliver(change(&mut trades).unwrap_or_default());
        }
        self.mark_offered_items();
    }

    /// The inventory learns which of its items lie on the table now.
    pub(super) fn mark_offered_items(&mut self) {
        let Some(character) = &mut self.character else { return };
        let offered = self.context.trades.lock().expect("trades poisoned").offered_by(character.vid());
        character.inventory.set_offered(offered);
    }

    /// Original `ExchangeStart`: the window opens for both at once, nobody is asked first.
    async fn start_trade(&mut self, asked_vid: u32) -> Result<(), StreamError> {
        let Some(character) = &self.character else { return Ok(()) };
        if self.is_trading() {
            return Ok(());
        }
        let Some(candidate) = self.context.world.trade_candidate(asked_vid) else { return Ok(()) };
        let (x, y, _) = character.position();
        let map_index = self.context.regions.map_index_at(x, y);
        let started = trade::check_start(i64::from(character.gold()), self.has_exclusive_window(), map_index, (x, y), &candidate).and_then(|()| {
            let mut trades = self.context.trades.lock().expect("trades poisoned");
            if candidate.block_mode.blocks(BlockMode::EXCHANGE) && !trades.is_trading(asked_vid) {
                return Err(StartRefusal::Line(trade::TRADE_REFUSED_LINE));
            }
            let deliveries = trades.start(character.vid(), asked_vid)?;
            self.context.world.deliver(deliveries);
            Ok(())
        });
        match started {
            Ok(()) => {
                self.introduce_to_trade();
                self.context.world.notify(asked_vid, PlayerEvent::TradeStarted);
                Ok(())
            }
            Err(StartRefusal::Silent) => Ok(()),
            Err(StartRefusal::Line(line)) => self.send_info(line).await,
            Err(StartRefusal::Packet(packet)) => self.stream.send(&packet).await,
        }
    }

    async fn offer_item(&mut self, cell: &ItemPos, table_cell: u8) -> Result<(), StreamError> {
        let (Some(character), Some(tables)) = (&self.character, self.context.tables.current()) else { return Ok(()) };
        let vid = character.vid();
        if !self.is_trading() {
            return Ok(());
        }
        match trade::item_to_offer(&character.inventory, cell, &tables) {
            Ok((item, size)) => {
                self.change_trade(|trades| trades.lay_item(vid, &item, size, table_cell));
                Ok(())
            }
            Err(Some(line)) => self.send_info(line).await,
            Err(None) => Ok(()),
        }
    }

    async fn offer_money(&mut self, currency: Currency, amount: i64) -> Result<(), StreamError> {
        let Some(vid) = self.character.as_ref().map(PlayerCharacter::vid) else { return Ok(()) };
        let mut refusal = None;
        self.change_trade(|trades| trades.lay_money(vid, currency, amount).map_err(|reason| refusal = Some(reason)).ok());
        match refusal {
            None | Some(MoneyRefusal::Silent) => Ok(()),
            Some(MoneyRefusal::TooLittle(packet)) => self.stream.send(&packet).await,
            Some(MoneyRefusal::OtherPurseFull(line)) => self.send_info(line).await,
        }
    }

    /// Original `Accept(true)`; the second acceptance carries the deal out.
    async fn accept_trade(&mut self) -> Result<(), StreamError> {
        let Some(vid) = self.character.as_ref().map(PlayerCharacter::vid) else { return Ok(()) };
        let settlement = {
            let mut trades = self.context.trades.lock().expect("trades poisoned");
            match trades.accept(vid) {
                Acceptance::Nothing => return Ok(()),
                Acceptance::Shown(deliveries) => {
                    self.context.world.deliver(deliveries);
                    return Ok(());
                }
                Acceptance::Settles(settlement) => settlement,
            }
        };
        let outcome = self.settle(&settlement).await;
        self.end_trade();
        outcome
    }

    /// Carries out the own side of the deal once the other side has carried out its own. Nothing else happens to this
    /// character in between, so what was checked before still holds afterwards.
    async fn settle(&mut self, settlement: &Settlement) -> Result<(), StreamError> {
        let (Some(character), Some(tables)) = (&self.character, self.context.tables.current()) else { return Ok(()) };
        let places = match trade::check_side(character, &settlement.giving, &settlement.receiving, &tables) {
            Ok(places) => places,
            Err(problem) => return self.report_problem(problem, true, settlement.partner_vid).await,
        };
        let (reply, mut answer) = SettlementReply::new();
        let operation = event_log::Operation::now();
        self.context.world.notify(settlement.partner_vid, PlayerEvent::TradeSettles { trade_id: settlement.trade_id, operation, reply });
        let answered = match tokio::time::timeout(SETTLEMENT_PATIENCE, &mut answer).await {
            Ok(answered) => answered.ok(),
            Err(_) => {
                // From here on the other side cannot say yes any more; if it just did, that counts.
                answer.close();
                answer.try_recv().ok()
            }
        };
        match answered {
            Some(Ok(())) => self.complete_trade(settlement, &places, operation).await,
            Some(Err(problem)) => self.report_problem(problem, false, settlement.partner_vid).await,
            None => {
                warn!(partner_vid = settlement.partner_vid, "the other side of a trade did not answer, the trade is off");
                Ok(())
            }
        }
    }

    /// The other connection carries the deal out and asks for this side.
    pub(super) async fn on_trade_settles(&mut self, trade_id: u32, operation: event_log::Operation, reply: &SettlementReply) -> Result<(), StreamError> {
        let (Some(character), Some(tables)) = (&self.character, self.context.tables.current()) else { return Ok(()) };
        // Cancelled in the meantime: the reply is dropped, which ends the trade for the other side too.
        let Some(settlement) = self.context.trades.lock().expect("trades poisoned").settlement_for(character.vid(), trade_id) else { return Ok(()) };
        match trade::check_side(character, &settlement.giving, &settlement.receiving, &tables) {
            Ok(places) => {
                if reply.answer(Ok(())) { self.complete_trade(&settlement, &places, operation).await } else { Ok(()) }
            }
            Err(problem) => {
                reply.answer(Err(problem));
                Ok(())
            }
        }
    }

    /// The deal is certain: this side gives and takes. Everything is on its way to the db service before the client
    /// hears of it, so a client that hangs up now loses nothing.
    async fn complete_trade(&mut self, settlement: &Settlement, places: &[inventory::Slot], operation: event_log::Operation) -> Result<(), StreamError> {
        let (Some(character), Some(tables)) = (&mut self.character, self.context.tables.current()) else { return Ok(()) };
        let mut change = trade::carry_out(character, &settlement.giving, &settlement.receiving, places, &tables);
        for item in std::mem::take(&mut change.saves) {
            self.db.send(game_to_db::ITEM_SAVE, Bytes::from(item.to_wire_bytes()));
        }
        if !settlement.giving.money.is_none() || !settlement.receiving.money.is_none() {
            self.save_character();
        }
        self.record_at(operation.happened_at_ms, event_log::trade(settlement, operation.id));
        self.apply_item_change(change).await?;
        self.send_info(&trade::success_line(&settlement.partner.name)).await
    }

    /// Both read why nothing came of it. `is_own` says whose side has the problem.
    async fn report_problem(&mut self, problem: SideProblem, is_own: bool, partner_vid: u32) -> Result<(), StreamError> {
        let (line_there, line_other) = problem.lines();
        let (own_line, partner_line) = if is_own { (line_there, line_other) } else { (line_other, line_there) };
        self.context.world.send_to(partner_vid, chat::chat_packet(chat::CHAT_TYPE_INFO, 0, 0, partner_line));
        self.send_info(own_line).await
    }

    /// The trade is over, whoever ends it and for whatever reason: both windows close and the items are free again.
    pub(super) fn end_trade(&mut self) {
        let Some(vid) = self.character.as_ref().map(PlayerCharacter::vid) else { return };
        let partner_vid = {
            let mut trades = self.context.trades.lock().expect("trades poisoned");
            let partner_vid = trades.partner_of(vid);
            self.context.world.deliver(trades.end(vid));
            partner_vid
        };
        if let Some(partner_vid) = partner_vid {
            self.context.world.notify(partner_vid, PlayerEvent::TradeEnded);
            self.mark_offered_items();
        }
    }

    /// Original `StateMove`: who walks away from the other one ends the trade.
    pub(super) fn end_trade_out_of_reach(&mut self) {
        let Some(character) = &self.character else { return };
        let Some(partner_vid) = self.context.trades.lock().expect("trades poisoned").partner_of(character.vid()) else { return };
        let (x, y, _) = character.position();
        let is_near = self.context.world.trade_candidate(partner_vid).is_some_and(|partner| !trade::is_out_of_reach(self.context.regions.map_index_at(x, y), (x, y), &partner));
        if !is_near {
            self.end_trade();
        }
    }
}
