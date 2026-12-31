//! Packet handlers, one module per slice of the original `ClientManager`.

pub mod account;
pub mod boot;
pub mod building;
pub mod channel_status;
pub mod character;
pub mod core_relay;
pub mod core_reports;
pub mod economy;
pub mod event_flag;
pub mod event_manager;
pub mod guild;
pub mod guild_reservation;
pub mod guild_war;
pub mod horse_name;
pub mod item;
pub mod item_award;
pub mod item_shop;
pub mod login;
pub mod marriage;
pub mod monarch;
pub mod player;
pub mod party;
pub mod price_list;
pub mod priv_handlers;
pub mod safebox;
pub mod setup;
pub mod wardrobe;

use hyunasf_protocol::generated::headers::game_to_db;

use crate::dispatch::HandlerRegistry;

/// Registers every handler ported so far.
pub fn register_all(registry: &mut HandlerRegistry) {
    registry.register(game_to_db::SETUP, setup::SetupHandler);

    registry.register(game_to_db::AUTH_LOGIN, login::AuthLoginHandler);
    registry.register(game_to_db::LOGIN_BY_KEY, login::LoginByKeyHandler);
    registry.register(game_to_db::LOGOUT, login::LogoutHandler);
    registry.register(game_to_db::DC, login::DisconnectHandler);
    registry.register(game_to_db::VALID_LOGOUT, login::ValidLogoutHandler);
    registry.register(game_to_db::PLAYER_COUNT, login::PlayerCountHandler);

    registry.register(game_to_db::BOOT, boot::BootHandler);
    registry.register(game_to_db::RELOAD_PROTO, boot::ReloadProtoHandler);
    registry.register(game_to_db::REQ_SPARE_ITEM_ID_RANGE, boot::SpareItemIdRangeHandler);

    registry.register(game_to_db::PLAYER_CREATE, character::PlayerCreateHandler);
    registry.register(game_to_db::PLAYER_DELETE, character::PlayerDeleteHandler);
    registry.register(game_to_db::PLAYER_LOAD, player::PlayerLoadHandler);
    registry.register(game_to_db::PLAYER_SAVE, player::PlayerSaveHandler);
    registry.register(game_to_db::QUEST_SAVE, player::QuestSaveHandler);
    registry.register(game_to_db::ADD_AFFECT, player::AddAffectHandler);
    registry.register(game_to_db::REMOVE_AFFECT, player::RemoveAffectHandler);

    registry.register(game_to_db::ITEM_SAVE, item::ItemSaveHandler);
    registry.register(game_to_db::ITEM_DESTROY, item::ItemDestroyHandler);
    registry.register(game_to_db::ITEM_FLUSH, item::ItemFlushHandler);

    registry.register(game_to_db::DELETE_AWARDID, item_award::DeleteAwardIdHandler);
    registry.register(game_to_db::UPDATE_HORSE_NAME, horse_name::UpdateHorseNameHandler);
    registry.register(game_to_db::REQ_HORSE_NAME, horse_name::RequestHorseNameHandler);
    registry.register(game_to_db::SET_EVENT_FLAG, event_flag::SetEventFlagHandler);
    registry.register(game_to_db::UPDATE_CHANNELSTATUS, channel_status::UpdateChannelStatusHandler);
    registry.register(game_to_db::REQUEST_CHANNELSTATUS, channel_status::RequestChannelStatusHandler);
    registry.register(game_to_db::MONEY_LOG, economy::MoneyLogHandler);
    registry.register(game_to_db::REQUEST_CHARGE_CASH, economy::ChargeCashHandler);
    registry.register(game_to_db::MYSHOP_PRICELIST_UPDATE, price_list::PriceListUpdateHandler);
    registry.register(game_to_db::MYSHOP_PRICELIST_REQ, price_list::PriceListRequestHandler);
    registry.register(game_to_db::REQUEST_GUILD_PRIV, priv_handlers::GuildPrivHandler);
    registry.register(game_to_db::REQUEST_EMPIRE_PRIV, priv_handlers::EmpirePrivHandler);
    registry.register(game_to_db::REQUEST_CHARACTER_PRIV, priv_handlers::CharacterPrivHandler);
    registry.register(game_to_db::BLOCK_CHAT, player::BlockChatHandler);

    registry.register(game_to_db::SAFEBOX_LOAD, safebox::SafeboxLoadHandler);
    registry.register(game_to_db::MALL_LOAD, safebox::MallLoadHandler);
    registry.register(game_to_db::SAFEBOX_SAVE, safebox::SafeboxSaveHandler);
    registry.register(game_to_db::SAFEBOX_CHANGE_SIZE, safebox::SafeboxChangeSizeHandler);
    registry.register(game_to_db::SAFEBOX_CHANGE_PASSWORD, safebox::SafeboxChangePasswordHandler);

    core_reports::register(registry);
    core_relay::register(registry);
    wardrobe::register(registry);
    party::register(registry);
    guild::register(registry);
    guild_war::register(registry);
    marriage::register(registry);
    monarch::register(registry);
    building::register(registry);
    item_shop::register(registry);
    event_manager::register(registry);
    registry.register(game_to_db::GUILD_WAR_BET, guild_reservation::GuildWarBetHandler);

    registry.register(game_to_db::EMPIRE_SELECT, account::EmpireSelectHandler);
    registry.register(game_to_db::CHANGE_NAME, account::ChangeNameHandler);
}
