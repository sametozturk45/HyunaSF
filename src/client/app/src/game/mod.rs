//! The game itself: logging in, the world the server describes, the played character and the scene that shows it.
//!
//! * [`network`]: the server connection on its own thread, commands in and events out.
//! * [`world_state`] (pure): who is around and where, the played character's points, the chat.
//! * [`player_movement`] (pure): how the played character walks and what the server is told.
//! * [`player_combat`] (pure): how the played character fights: walking up to an opponent, the combo, the hit.
//! * [`skill_use`] (pure): whether a skill can be used now, on whom, and how long it rests after.
//! * [`player_skill`] (pure): the skill in use: walking up to a far target, the motion, the moments it hits.
//! * [`actor_animation`]: which motion an actor plays (stand, move, attack, flinch, die) and the blended pose.
//! * [`actor_fade`] (pure): how an actor grows solid when it appears and fades away when it leaves.
//! * [`concealment`] (pure): how much is seen of somebody who hides, and by whom.
//! * [`archery`] (pure): how near an archer has to be and what keeps an arrow on the string.
//! * [`area_map`] (pure): the large picture of the whole map: where its marks lie, whom the pointer names.
//! * [`atlas`] (pure): which map a game world position is on.
//! * [`actor_catalog`]: race number -> model file.
//! * [`character_status`] (pure): the fighting numbers the client works out itself (attack, evasion).
//! * [`ground_item_pose`] (pure): how an item falls to the ground and lies there.
//! * [`flying_object`] (pure): how an arrow flies to its target; [`flying_objects`]: the ones in the air and their looks.
//! * [`sent_flight`] (pure): what the server sends flying from one actor to another, and where it starts.
//! * [`effect_mesh_animation`] (pure): which frame of an effect's meshes shows at a moment.
//! * [`particle_effect`] (pure): playing `.mse` effects: particle systems step by step and what they show.
//! * [`frame_rate_counter`] (pure): frames per second for the counter on screen.
//! * [`game_scene`]: the map around the played character, the actors on it and the camera behind the character.
//! * [`skill_book`] (pure): which skills the skill page lists and how their training is shown.
//! * [`skill_tooltip`] (pure): what the pointer on a skill says, with the numbers of the skill at its level.
//! * [`shop`] (pure): what choosing an item in a shop means, what it costs and what a shopkeeper pays.
//! * [`storage`] (pure): what lies in the safebox and the mall, their chat lines and passwords.
//! * [`party`] (pure): who is in the character's party, and what the character may do in it.
//! * [`trade`] (pure): the table between two trading players, and what may be laid on it.
//! * [`chat_history`] (pure): the sent chat lines the arrow keys of the chat input bring back.
//! * [`chat_window`] (pure): whom a typed line is for, the colors of the chat and how its newest lines fade.
//! * [`mouse_controls`] (pure): what the mouse buttons do in the world: walk and attack, attack until it falls, turn the camera.
//! * [`emotions`] (pure): the emotions a character can show, the command that asks for one and the server's answer.
//! * [`quick_slots`] (pure): what the slots of the quick slot bar point at, and the bar's pages.
//! * [`server_list`] (pure): the server the login screen logs in to and its channels.
//! * [`channel_status`]: whether the channels are open, asked on a thread of its own.
//! * [`character_stage`]: the character shown in the character selection.
//! * [`map_names`] (pure): what the player calls a map.
//! * [`menu_interface`]: the themed interface before the game (login, character selection, loading) and what it is about.
//! * [`screens`]: the logic of the themed screens (inventory...); their look is in the theme files.
//! * [`game_client`]: the screens (login, character selection, game) and the input that drives them.

pub mod actor_animation;
pub mod actor_catalog;
pub mod actor_fade;
pub mod actor_sight;
pub mod archery;
pub mod area_map;
pub mod atlas;
pub mod channel_status;
pub mod character_stage;
pub mod character_status;
pub mod chat_history;
pub mod chat_window;
pub mod chest;
pub mod concealment;
pub mod condition_effects;
pub mod dragon_soul;
pub mod dragon_soul_refinement;
pub mod effect_mesh_animation;
pub mod emotions;
pub mod flying_object;
pub mod flying_objects;
pub mod frame_rate_counter;
pub mod game_client;
pub mod game_options;
pub mod game_scene;
pub mod ground_item_pose;
pub mod item_bonus_texts;
pub mod item_on_item;
pub mod item_tooltip;
pub mod map_names;
pub mod menu_interface;
pub mod mini_map;
pub mod monster_elements;
pub mod mouse_controls;
pub mod network;
pub mod particle_effect;
pub mod party;
pub mod passing_effects;
pub mod player_combat;
pub mod player_movement;
pub mod player_skill;
pub mod quest_dialogue;
pub mod quest_log;
pub mod quick_slots;
pub mod screens;
pub mod sent_flight;
pub mod server_list;
pub mod shop;
pub mod shortcuts;
pub mod skill_book;
pub mod skill_tooltip;
pub mod skill_use;
pub mod scripted_input;
pub mod storage;
pub mod trade;
pub mod wardrobe;
pub mod whispers;
pub mod world_state;
