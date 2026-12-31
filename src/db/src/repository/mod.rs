//! SQL access, one repository per aggregate. Handlers never write SQL themselves.

pub mod account;
pub mod affect;
pub mod boot;
pub mod building;
pub mod character;
pub mod columns;
pub mod event_manager;
pub mod game_log;
pub mod guild;
pub mod guild_war;
pub mod horse_name;
pub mod item;
pub mod marriage;
pub mod item_award;
pub mod item_shop;
pub mod monarch;
pub mod player;
pub mod price_list;
pub mod priv_settings;
pub mod quest;
pub mod safebox;
pub mod wallet;
pub mod wardrobe;
