//! Item shop: `GD_ITEMSHOP` and its sub packets (catalog reload, purchase log, purchase, gift codes), and the
//! catalog replay to a registering core.

use bytes::{BufMut, Bytes, BytesMut};
use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::constants::{ITEMSHOP_BUY, ITEMSHOP_GIFTCODE, ITEMSHOP_LOG, ITEMSHOP_RELOAD, ITEMSHOP_UPDATE_ITEM};
use hyunasf_protocol::generated::game_to_db::Setup;
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::generated::tables::IShopLogData;
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use tracing::{debug, error, warn};

use super::guild::unix_now;
use crate::dispatch::{FrameHandler, HandlerContext, HandlerError, HandlerRegistry};
use crate::calendar::format_unix_time;
use crate::item_shop::{ItemShopCatalog, MAX_PURCHASE_COUNT, total_price};
use crate::repository::item_shop::{GiftRow, LimitWindow};
use crate::state::{DbState, PeerLifecycleListener};

/// Result codes of a purchase answer.
const BUY_NOT_ENOUGH_CASH: u8 = 0;
const BUY_WEEK_LIMIT: u8 = 1;
const BUY_MONTH_LIMIT: u8 = 2;
const BUY_DONE: u8 = 3;
const BUY_SOLD_OUT: u8 = 4;

/// Result codes of a gift code redemption.
const GIFT_OK: u8 = 99;
const GIFT_NOT_STARTED: u8 = 2;
const GIFT_EXPIRED: u8 = 3;
const GIFT_USED_UP: u8 = 4;
const GIFT_ALREADY_REDEEMED: u8 = 5;
const GIFT_UNKNOWN: u8 = 6;

/// Reads the catalog from SQL and replaces the live one. A failed read leaves an empty catalog (the original
/// treated errors like "no rows").
pub async fn initialize_item_shop(state: &DbState) {
    let rows = state.item_shop_store.load_catalog_rows().await.unwrap_or_else(|error| {
        warn!(%error, "reading the item shop failed");
        Vec::new()
    });
    let now = i32::try_from(unix_now()).unwrap_or(i32::MAX);
    *state.item_shop.lock().expect("item shop poisoned") = ItemShopCatalog::from_rows(rows, now);
}

fn reply(context: &HandlerContext, handle: u32, payload: BytesMut) {
    context.peer.send_raw(db_to_game::ITEMSHOP, handle, payload.freeze());
}

fn sub_header(sub: u32, extra: usize) -> BytesMut {
    let mut payload = BytesMut::with_capacity(1 + extra);
    payload.put_u8(sub as u8);
    payload
}

/// `GD_ITEMSHOP`: the first byte selects the operation.
pub struct ItemShopHandler;

impl FrameHandler for ItemShopHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let mut input = &frame.payload[..];
            let sub = u32::from(u8::decode(&mut input)?);
            match sub {
                ITEMSHOP_LOG => send_purchase_log(context, frame.handle, u32::decode(&mut input)?).await,
                ITEMSHOP_RELOAD => {
                    initialize_item_shop(&context.state).await;
                    let payload = context.state.item_shop.lock().expect("item shop poisoned").encode_load(true);
                    context.state.peers.forward(db_to_game::ITEMSHOP, &payload, None, 0);
                }
                ITEMSHOP_GIFTCODE => redeem_gift_code(context, frame.handle, &mut input).await?,
                ITEMSHOP_BUY => buy(context, frame.handle, &mut input).await?,
                other => debug!(sub = other, "unhandled item shop sub packet"),
            }
            Ok(())
        })
    }
}

/// `ITEMSHOP_LOG`: every purchase of the account.
async fn send_purchase_log(context: &HandlerContext, handle: u32, account_id: u32) {
    let logs = context.state.item_shop_store.load_logs(account_id).await.unwrap_or_else(|error| {
        error!(account_id, %error, "reading the purchase log failed");
        Vec::new()
    });
    let mut payload = sub_header(ITEMSHOP_LOG, 4);
    payload.put_i32_le(i32::try_from(logs.len()).unwrap_or(i32::MAX));
    for log in &logs {
        log.encode(&mut payload);
    }
    reply(context, handle, payload);
}

/// `ITEMSHOP_GIFTCODE` (`u32 account`, `u32 unique id`, `u32 player id`, 25 byte name, `u32 gift id`): redeems a
/// gift code once per account and machine.
async fn redeem_gift_code(context: &HandlerContext, handle: u32, input: &mut &[u8]) -> Result<(), HandlerError> {
    let account_id = u32::decode(input)?;
    let unique_id = u32::decode(input)?;
    let player_id = u32::decode(input)?;
    let player_name = FixedCString::<25>::decode(input)?;
    let gift_id = u32::decode(input)?;
    let state = &context.state;

    let mut result = GIFT_UNKNOWN;
    let mut granted = (0u8, 0u32, 0u32);
    match state.item_shop_store.find_gift(gift_id).await {
        Err(error) => error!(gift_id, %error, "reading the gift code failed"),
        Ok(None) => {}
        Ok(Some(gift)) => {
            result = evaluate_gift(state, &gift, account_id, unique_id, player_id, player_name.as_bytes()).await;
            if result == GIFT_OK {
                granted = (gift.gift_type, gift.gift_value, gift.gift_count);
            }
        }
    }
    let mut payload = sub_header(ITEMSHOP_GIFTCODE, 14);
    payload.put_u8(result);
    payload.put_u32_le(player_id);
    payload.put_u8(granted.0);
    payload.put_u32_le(granted.1);
    payload.put_u32_le(granted.2);
    reply(context, handle, payload);
    Ok(())
}

/// Checks a gift in the original order (time window, total uses, account, machine) and, when it is valid,
/// records the redemption (moving a used up gift to the trash table).
async fn evaluate_gift(state: &DbState, gift: &GiftRow, account_id: u32, unique_id: u32, player_id: u32, player_name: &[u8]) -> u8 {
    let now = unix_now();
    if now < gift.start_date {
        return GIFT_NOT_STARTED;
    }
    if now > gift.expire_date {
        return GIFT_EXPIRED;
    }
    let (total, by_account, by_machine) = match state.item_shop_store.gift_uses(gift.id, account_id, unique_id).await {
        Ok(uses) => uses,
        Err(error) => {
            error!(gift_id = gift.id, %error, "counting gift redemptions failed");
            return GIFT_UNKNOWN;
        }
    };
    if total >= i64::from(gift.total_usage_limit) {
        return GIFT_USED_UP;
    }
    if by_account > 0 || by_machine > 0 {
        return GIFT_ALREADY_REDEEMED;
    }
    if let Err(error) = state.item_shop_store.insert_gift_log(gift, account_id, unique_id, player_id, player_name).await {
        error!(gift_id = gift.id, %error, "recording the gift redemption failed");
    }
    if total + 1 >= i64::from(gift.total_usage_limit) && let Err(error) = state.item_shop_store.archive_gift(gift.id).await {
        error!(gift_id = gift.id, %error, "archiving the used up gift failed");
    }
    GIFT_OK
}

/// `ITEMSHOP_BUY` (`u32 account`, 25 byte name, 16 byte ip, `i32 item id`, `i32 count`, `bool log is open`).
///
/// Checks in the original order: item known, price positive, stock, cash, weekly and monthly limits. Unknown
/// items and bad counts get no answer at all. DEVIATION: the original lowered the (in memory) stock before the
/// cash and limit checks, so a refused purchase still used up a piece; the stock now drops only after a purchase.
async fn buy(context: &HandlerContext, handle: u32, input: &mut &[u8]) -> Result<(), HandlerError> {
    let account_id = u32::decode(input)?;
    let player_name = FixedCString::<25>::decode(input)?;
    let ip_address = FixedCString::<16>::decode(input)?;
    let item_id = i32::decode(input)?;
    let count = i32::decode(input)?;
    let log_is_open = u8::decode(input)? != 0;
    let state = &context.state;
    if !(1..=MAX_PURCHASE_COUNT).contains(&count) {
        return Ok(());
    }
    let Ok(item_id) = u32::try_from(item_id) else { return Ok(()) };

    // One purchase at a time: stock, limits and the balance must not change between check and use.
    let _purchase = state.item_shop_lock.lock().await;
    let Some(item) = state.item_shop.lock().expect("item shop poisoned").find_mut(item_id).map(|item| item.clone()) else { return Ok(()) };
    let price = total_price(item.item_price, item.discount, count);
    if price <= 0 {
        return Ok(());
    }
    let refuse = |code: u8, limit: Option<i32>| {
        let mut payload = sub_header(ITEMSHOP_BUY, 5);
        payload.put_u8(code);
        if let Some(limit) = limit {
            payload.put_i32_le(limit);
        }
        reply(context, handle, payload);
    };
    if item.max_sell_count == 0 {
        refuse(BUY_SOLD_OUT, None);
        return Ok(());
    }
    let cash = state.wallet.cash(account_id).await.unwrap_or_else(|error| {
        error!(account_id, %error, "reading the cash balance failed");
        0
    });
    if price > cash {
        refuse(BUY_NOT_ENOUGH_CASH, None);
        return Ok(());
    }
    for (limit, window, code) in [(item.week_limit, LimitWindow::Week, BUY_WEEK_LIMIT), (item.month_limit, LimitWindow::Month, BUY_MONTH_LIMIT)] {
        if limit <= 0 {
            continue;
        }
        let bought = state.item_shop_store.purchased_within(account_id, item_id, window).await.unwrap_or(0);
        if bought >= i64::from(limit) || bought + i64::from(count) > i64::from(limit) {
            refuse(code, Some(limit));
            return Ok(());
        }
    }
    match state.wallet.spend_cash(account_id, price).await {
        Ok(true) => {}
        outcome => {
            debug!(account_id, ?outcome, "the cash was spent in the meantime");
            refuse(BUY_NOT_ENOUGH_CASH, None);
            return Ok(());
        }
    }

    let now = unix_now();
    let log = IShopLogData {
        account_id,
        player_name,
        buy_date: FixedCString::from_text(&format_unix_time(now)),
        buy_time: i32::try_from(now).unwrap_or(i32::MAX),
        ip_adress: ip_address,
        // The original left the item id of the answered log entry uninitialized.
        item_id,
        item_vnum: item.item_vnum,
        item_count: count,
        item_price: price,
    };
    if let Err(error) = state.item_shop_store.insert_log(&log).await {
        error!(account_id, item_id, %error, "storing the purchase failed");
    }
    let updated = {
        let mut catalog = state.item_shop.lock().expect("item shop poisoned");
        catalog.find_mut(item_id).map(|stored| {
            stored.sell_count += 1;
            if stored.max_sell_count != -1 {
                stored.max_sell_count -= 1;
            }
            stored.clone()
        })
    };
    let limited_stock = item.max_sell_count != -1;
    if let Some(updated) = &updated && let Err(error) = state.item_shop_store.save_sales(item_id, updated.sell_count, updated.max_sell_count).await {
        error!(item_id, %error, "storing the sales counters failed");
    }

    let mut payload = sub_header(ITEMSHOP_BUY, 40);
    payload.put_u8(BUY_DONE);
    payload.put_u8(u8::from(log_is_open));
    payload.put_u32_le(log.item_vnum);
    payload.put_i32_le(log.item_count);
    payload.put_i64_le(log.item_price);
    for socket in item.sockets {
        payload.put_i32_le(socket);
    }
    for attribute in &item.attr {
        attribute.encode(&mut payload);
    }
    if log_is_open {
        log.encode(&mut payload);
    }
    reply(context, handle, payload);

    // Only the buyer hears about the new stock of a limited item (other cores learn at the next reload).
    if limited_stock && let Some(updated) = updated {
        let mut payload = sub_header(ITEMSHOP_UPDATE_ITEM, 128);
        updated.encode(&mut payload);
        reply(context, handle, payload);
    }
    Ok(())
}

/// Registers the item shop handler.
pub fn register(registry: &mut HandlerRegistry) {
    registry.register(game_to_db::ITEMSHOP, ItemShopHandler);
}

/// Sends the catalog to a core that just registered (original `SendItemShopData(peer)`).
pub struct ItemShopSetupListener;

impl PeerLifecycleListener for ItemShopSetupListener {
    fn on_peer_setup<'a>(&'a self, context: &'a HandlerContext, _setup: &'a Setup, _trailing: &'a [u8]) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let payload: Bytes = context.state.item_shop.lock().expect("item shop poisoned").encode_load(false);
            context.peer.send_raw(db_to_game::ITEMSHOP, 0, payload);
            Ok(())
        })
    }
}
