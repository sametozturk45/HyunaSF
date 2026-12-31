//! Wire protocol definitions shared between the db, auth and game services.
//!
//! * [`apply_types`]: the item apply types added to the original list (Owsap numbers).
//! * [`carried_cells`]: the inventory cells HyunaSF adds (the costume pages).
//! * [`core_relay`]: what players on different cores tell each other (HyunaSF).
//! * [`db_frame`]: framing of the game/auth <-> db link.
//! * [`game_events`]: what a game core reports to the db service for the log database (HyunaSF).
//! * [`management`]: interventions in the running game, between tools, the db service and the cores (HyunaSF).
//! * [`message_codec`]: the form of the messages HyunaSF adds between its own programs.
//! * [`item_id_space`]: who gives out which item ids.
//! * [`wardrobe`]: the collected looks, between the db service and the cores (HyunaSF).
//! * [`wire`]: serialisation primitives.
//! * [`generated`]: packet structs, header ids and constants produced from the
//!   original C++ headers by `tools/protocol-gen`. Do not edit by hand.

pub mod apply_types;
pub mod battle_codes;
pub mod carried_cells;
pub mod core_relay;
pub mod db_frame;
pub mod game_events;
pub mod generated;
pub mod item_id_space;
pub mod management;
pub mod message_codec;
pub mod wardrobe;
pub mod wire;
