//! Phase flow of one account: auth login, login by key at a channel core, character selection, entering the game.
//!
//! Each function drives one connection that already finished the handshake ([`crate::handshake`]).

use hyunasf_protocol::generated::client_to_game::{Attack as ClientAttack, FlyTargeting as ClientFlyTargeting, Shoot as ClientShoot, UseSkill as ClientUseSkill, Chat as ClientChat, DragonSoulRefine, Empire as ClientEmpire, EnterGame, ItemDestroy, ItemDrop2, ItemMove, ItemPickup, ItemUse, ItemUseToItem, Login2, Login3, Move as ClientMove, OnClick, PlayerCreate, PlayerDelete, PlayerSelect, QuestInputString, QuickslotAdd as ClientQuickslotAdd, QuickslotDel as ClientQuickslotDel, QuickslotSwap as ClientQuickslotSwap, ScriptAnswer, ScriptButton, SellRenewal, Shop as ClientShop, Target as ClientTarget, Whisper as ClientWhisper};
use hyunasf_protocol::generated::headers::game_to_client as server_header;
use hyunasf_protocol::generated::constants::{DRAGON_SOUL_REFINE_GRID_SIZE, DS_SUB_HEADER_CLOSE, DS_SUB_HEADER_DO_REFINE_GRADE, DS_SUB_HEADER_DO_REFINE_STEP, DS_SUB_HEADER_DO_REFINE_STRENGTH, INVENTORY, PHASE_AUTH, PHASE_GAME, PHASE_LOADING, PHASE_LOGIN, SHOP_SUBHEADER_CG_BUY, SHOP_SUBHEADER_CG_END};
use hyunasf_protocol::generated::headers::client_to_game as header;
use hyunasf_protocol::generated::tables::SimplePlayer;
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use tokio::io::{AsyncRead, AsyncWrite};

use crate::chest::ChestRequest;
use crate::error::{ClientError, ClientResult};
use crate::events::{ItemPlace, QuickSlotContent, ServerEvent, decode_server_packet};
use crate::party::PartyRequest;
use crate::storage::StorageRequest;
use crate::trade::TradeRequest;
use crate::transport::ServerConnection;

/// Key material the server stores per login; any value is accepted (the original sent per-client random data).
const CLIENT_KEY: [u32; 4] = [1, 2, 3, 4];

/// What a new character starts with unless the player picks otherwise on the creation screen: the first entry of
/// each list the server accepts (`game/src/character_creation.rs`).
const DEFAULT_STARTING_MOUNT: u32 = 71_300;
const DEFAULT_STARTING_PET: u32 = 53_348;
const DEFAULT_STARTING_COSTUME_ARMOR: u32 = 49_007;
const DEFAULT_STARTING_COSTUME_HAIR: u32 = 49_008;
const DEFAULT_STARTING_COSTUME_WEAPON: u32 = 40_192;

/// How many items the refining of dragon stones takes at most.
pub const DRAGON_SOUL_REFINE_CELL_COUNT: usize = DRAGON_SOUL_REFINE_GRID_SIZE as usize;
/// An empty cell of the refining window as the old client sends it (the default `TItemPos`): no cell of any window.
const EMPTY_REFINE_CELL: ItemPlace = ItemPlace { window: INVENTORY as u8, cell: u16::MAX };

/// The request `sub_type` of the refining window with what lies in its cells.
fn dragon_soul_refine_packet(sub_type: u8, cells: [Option<ItemPlace>; DRAGON_SOUL_REFINE_CELL_COUNT]) -> Vec<u8> {
    let item_grid = cells.map(|place| place.unwrap_or(EMPTY_REFINE_CELL).to_wire());
    DragonSoulRefine { header: header::DRAGON_SOUL_REFINE, sub_type, item_grid }.to_wire_bytes()
}

/// The number the old client writes before the cell of a bought item; the server does not look at it (a cell of a shop is
/// always bought whole).
const BOUGHT_COUNT: u8 = 1;

/// The request `subheader` of a shop with the bytes that belong to it.
fn shop_packet(subheader: u32, body: &[u8]) -> Vec<u8> {
    let mut packet = ClientShop { header: header::SHOP, subheader: subheader as i16 }.to_wire_bytes();
    packet.extend_from_slice(body);
    packet
}

/// A whisper to the player `name`: the fixed part, the text and the NUL byte that ends it.
fn whisper_packet(name: &str, text: &[u8]) -> ClientResult<Vec<u8>> {
    let size = u16::try_from(ClientWhisper::WIRE_SIZE + text.len() + 1).map_err(|_| ClientError::MessageTooLong)?;
    let mut packet = ClientWhisper { header: header::WHISPER, size, name_to: FixedCString::from_text(name) }.to_wire_bytes();
    packet.extend_from_slice(text);
    packet.push(0);
    Ok(packet)
}

/// What of dragon stones is refined.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DragonSoulRefinement {
    /// Several stones of a grade become one of the next.
    Grade,
    /// Several stones of a grade and a step (purity) become one of the next step.
    Step,
    /// A refining material raises the strength of one stone.
    Strength,
}

impl DragonSoulRefinement {
    fn sub_type(self) -> u8 {
        (match self {
            Self::Grade => DS_SUB_HEADER_DO_REFINE_GRADE,
            Self::Step => DS_SUB_HEADER_DO_REFINE_STEP,
            Self::Strength => DS_SUB_HEADER_DO_REFINE_STRENGTH,
        }) as u8
    }
}

/// The answer to a page of a quest's talk that means "go on" instead of an entry of a choice (the old client's
/// script sends 254; the server takes everything above 250 for it).
pub const QUEST_NEXT_ANSWER: u8 = 254;
/// Set in the index of a script button when the click was on a quest of the quest list: the quest then tells what
/// it is about instead of doing what its letter does (`event.QuestButtonClick(-2147483648 + index)`).
pub const QUEST_INFO_BUTTON_BIT: u32 = 0x8000_0000;

/// A character slot of the select phase.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CharacterSummary {
    pub slot: u8,
    pub player_id: u32,
    pub name: String,
    pub level: u8,
    /// The race number, as in [`PlayedCharacter::race`].
    pub race: u32,
    pub play_minutes: u32,
    /// Empty for a character without a guild.
    pub guild_name: String,
    pub vitality: u8,
    pub intelligence: u8,
    pub strength: u8,
    pub dexterity: u8,
    pub clothes: CharacterClothes,
}

/// What a character of the list wears, as the server tells it there. A costume (an item number, 0 for none) hides the
/// plain part of the same place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CharacterClothes {
    pub body: u32,
    pub hair: u32,
    pub sash: u32,
    pub costume_body: u32,
    pub costume_hair: u32,
    pub costume_weapon: u32,
}

impl CharacterSummary {
    fn from_slot(slot: usize, player: &SimplePlayer, guild_name: String) -> Self {
        Self {
            slot: slot as u8,
            player_id: player.id,
            name: player.name.to_text_lossy(),
            level: player.level,
            race: u32::from(player.job),
            play_minutes: player.play_minutes,
            guild_name,
            vitality: player.ht,
            intelligence: player.iq,
            strength: player.st,
            dexterity: player.dx,
            clothes: CharacterClothes { body: player.main_part, hair: player.hair_part, sash: player.acce_part, costume_body: player.costume_armor, costume_hair: player.costume_hair, costume_weapon: player.costume_weapon },
        }
    }
}

/// What the server tells a client after a login by key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectPhaseInfo {
    /// 0 while the account still has to choose an empire.
    pub empire: u8,
    pub characters: Vec<CharacterSummary>,
}

/// The character this client plays after selecting a slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayedCharacter {
    pub vid: u32,
    /// The race number: 0..7 are the playable jobs, each as man and woman.
    pub race: u32,
    pub name: String,
    /// The skill group the character has taken: 0 is none, 1 and 2 are the job's two schools.
    pub skill_group: u8,
    pub x: i32,
    pub y: i32,
}

impl<S: AsyncRead + AsyncWrite + Unpin> ServerConnection<S> {
    /// Waits for the next packet and decodes it.
    pub async fn next_event(&mut self) -> ClientResult<ServerEvent> {
        decode_server_packet(self.next_packet().await?)
    }

    /// Reads events until `matches` picks one; events before it are dropped.
    async fn wait_for<T>(&mut self, phase: &'static str, mut matches: impl FnMut(ServerEvent) -> Option<T>) -> ClientResult<T> {
        loop {
            let event = self.next_event().await?;
            if let ServerEvent::LoginRefused { status } = &event {
                return Err(ClientError::LoginRefused(status.clone()));
            }
            if let Some(found) = matches(event) {
                return Ok(found);
            }
            tracing::trace!(phase, "skipped a server event while waiting");
        }
    }

    async fn wait_for_phase(&mut self, name: &'static str, expected: u32) -> ClientResult<()> {
        self.wait_for(name, |event| matches!(event, ServerEvent::PhaseChanged(phase) if u32::from(phase) == expected).then_some(())).await
    }

    /// Auth core: logs in with account name and password and returns the key for the channel cores.
    pub async fn authenticate(&mut self, login: &str, password: &str) -> ClientResult<u32> {
        self.wait_for_phase("auth", PHASE_AUTH).await?;
        let request = Login3 { header: header::LOGIN3, login: FixedCString::from_text(login), passwd: FixedCString::from_text(password), client_key: CLIENT_KEY };
        self.send(&request.to_wire_bytes()).await?;
        self.wait_for("auth", |event| if let ServerEvent::AuthAccepted { login_key } = event { Some(login_key) } else { None }).await
    }

    /// Channel core: presents the key of [`Self::authenticate`] and returns the character list.
    pub async fn login_with_key(&mut self, login: &str, login_key: u32) -> ClientResult<SelectPhaseInfo> {
        self.wait_for_phase("login", PHASE_LOGIN).await?;
        let request = Login2 { header: header::LOGIN2, login: FixedCString::from_text(login), login_key, client_key: CLIENT_KEY };
        self.send(&request.to_wire_bytes()).await?;

        let mut empire = 0;
        let list = self
            .wait_for("login", |event| match event {
                ServerEvent::Empire(chosen) => {
                    empire = chosen;
                    None
                }
                ServerEvent::CharacterList(list) => Some(list),
                _ => None,
            })
            .await?;
        let characters = list.players.iter().zip(&list.guild_name).enumerate().filter(|(_, (player, _))| player.id != 0).map(|(slot, (player, guild_name))| CharacterSummary::from_slot(slot, player, guild_name.to_text_lossy())).collect();
        Ok(SelectPhaseInfo { empire, characters })
    }

    /// Select phase: chooses the empire of an account that has none yet (1 ..= 3). The server answers with the
    /// empire and the character list again.
    pub async fn choose_empire(&mut self, empire: u8) -> ClientResult<()> {
        self.send(&ClientEmpire { header: header::EMPIRE, empire }.to_wire_bytes()).await?;
        self.wait_for("empire", |event| matches!(event, ServerEvent::Empire(chosen) if chosen == empire).then_some(())).await
    }

    /// Select phase: creates a character of `race` (0 ..= 7: warrior, assassin, sura, shaman, then the same four of
    /// the other sex) called `name` in `slot`, with the server's first choice of the starting mount, pet and
    /// costumes. Returns whether the server made it (a name that is taken or not allowed is refused).
    pub async fn create_character(&mut self, slot: u8, name: &str, race: u16) -> ClientResult<bool> {
        let request = PlayerCreate {
            header: header::CHARACTER_CREATE,
            index: slot,
            name: FixedCString::from_text(name),
            job: race,
            mount: DEFAULT_STARTING_MOUNT,
            pet: DEFAULT_STARTING_PET,
            costume_armor: DEFAULT_STARTING_COSTUME_ARMOR,
            costume_hair: DEFAULT_STARTING_COSTUME_HAIR,
            costume_weapon: DEFAULT_STARTING_COSTUME_WEAPON,
            ..PlayerCreate::default()
        };
        self.send(&request.to_wire_bytes()).await?;
        self.wait_for("create", |event| match event {
            ServerEvent::Other { header, .. } if header == server_header::CHARACTER_CREATE_SUCCESS => Some(true),
            ServerEvent::Other { header, .. } if header == server_header::CHARACTER_CREATE_FAILURE => Some(false),
            _ => None,
        })
        .await
    }

    /// Select phase: deletes the character in `slot` for good. `private_code` is the account's code for this (the last
    /// characters of its social id). Returns whether the server did it; it refuses a wrong code and a level outside
    /// its limits alike, without saying which it was.
    pub async fn delete_character(&mut self, slot: u8, private_code: &str) -> ClientResult<bool> {
        self.send(&PlayerDelete { header: header::CHARACTER_DELETE, index: slot, private_code: FixedCString::from_text(private_code) }.to_wire_bytes()).await?;
        self.wait_for("delete", |event| match event {
            ServerEvent::Other { header, .. } if header == server_header::CHARACTER_DELETE_SUCCESS => Some(true),
            ServerEvent::Other { header, .. } if header == server_header::CHARACTER_DELETE_WRONG_SOCIAL_ID => Some(false),
            _ => None,
        })
        .await
    }

    /// Select phase (entered by [`Self::login_with_key`], which already consumed the phase announcement): chooses a
    /// slot; the server loads the character and answers with the loading phase.
    pub async fn select_character(&mut self, slot: u8) -> ClientResult<PlayedCharacter> {
        self.send(&PlayerSelect { header: header::CHARACTER_SELECT, index: slot, country: FixedCString::default() }.to_wire_bytes()).await?;
        self.wait_for_phase("loading", PHASE_LOADING).await?;
        self.wait_for("loading", |event| if let ServerEvent::MainCharacter(main) = event { Some(PlayedCharacter { vid: main.vid, race: main.race_num, name: main.name.to_text_lossy(), skill_group: main.skill_group, x: main.lx, y: main.ly }) } else { None }).await
    }

    /// Loading phase: tells the server the client is ready. The server answers with the packets of the loading
    /// phase (points, skills, inventory, ...) and then the game phase; a caller that wants to keep them reads them
    /// with [`Self::next_event`].
    pub async fn request_enter_game(&mut self) -> ClientResult<()> {
        self.send(&EnterGame { header: header::ENTERGAME }.to_wire_bytes()).await
    }

    /// Loading phase: tells the server the client is ready and waits for the game phase, dropping the packets of
    /// the loading phase (enough for bots that only act in the game phase).
    pub async fn enter_game(&mut self) -> ClientResult<()> {
        self.request_enter_game().await?;
        self.wait_for_phase("game", PHASE_GAME).await
    }

    /// Game phase: says `text` in the given chat channel (`CHAT_TYPE_*`).
    pub async fn send_chat(&mut self, kind: u8, text: &str) -> ClientResult<()> {
        let size = u16::try_from(ClientChat::WIRE_SIZE + text.len() + 1).map_err(|_| ClientError::MessageTooLong)?;
        let mut packet = ClientChat { header: header::CHAT, size, kind }.to_wire_bytes();
        packet.extend_from_slice(text.as_bytes());
        packet.push(0);
        self.send(&packet).await
    }

    /// Game phase: says `text` to the player `name` alone. The text is in the encoding of the server's locale files; the
    /// server does not send it back.
    pub async fn send_whisper(&mut self, name: &str, text: &[u8]) -> ClientResult<()> {
        self.send(&whisper_packet(name, text)?).await
    }

    /// Game phase: reports a movement (`func` and `arg` as in the original move packet; 1 = walk).
    pub async fn send_move(&mut self, func: u8, arg: u8, rotation: u8, x: i32, y: i32, time: u32) -> ClientResult<()> {
        self.send(&ClientMove { header: header::MOVE, func, arg, rot: rotation, x, y, time }.to_wire_bytes()).await
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> ServerConnection<S> {
    /// Game phase: attacks `victim_vid`. `kind` 0 is the normal melee attack, other values are skill numbers.
    pub async fn send_attack(&mut self, kind: u8, victim_vid: u32) -> ClientResult<()> {
        self.send(&ClientAttack { header: header::ATTACK, kind, vid: victim_vid, crc_magic_cube_proc_piece: 0, crc_magic_cube_file_piece: 0 }.to_wire_bytes()).await
    }

    /// Game phase: starts the skill `skill_vnum` on `target_vid` (0: on nobody). The server takes the cost and
    /// starts the cool down; the hits of an attack skill follow as attacks with the skill's number.
    pub async fn send_use_skill(&mut self, skill_vnum: u32, target_vid: u32) -> ClientResult<()> {
        self.send(&ClientUseSkill { header: header::USE_SKILL, vnum: skill_vnum, vid: target_vid }.to_wire_bytes()).await
    }

    /// Game phase: names `target_vid`, standing at this place, as the one the next shot flies at.
    pub async fn send_fly_targeting(&mut self, target_vid: u32, x: i32, y: i32) -> ClientResult<()> {
        self.send(&ClientFlyTargeting { header: header::FLY_TARGETING, target_vid, x, y }.to_wire_bytes()).await
    }

    /// Game phase: fires the shot of the skill `kind` at whoever was named with [`Self::send_fly_targeting`].
    pub async fn send_shoot(&mut self, kind: u8) -> ClientResult<()> {
        self.send(&ClientShoot { header: header::SHOOT, kind }.to_wire_bytes()).await
    }

    /// Game phase: selects `target_vid`; the server answers a monster's selection with its health
    /// ([`ServerEvent::TargetUpdated`]).
    pub async fn send_target(&mut self, target_vid: u32) -> ClientResult<()> {
        self.send(&ClientTarget { header: header::TARGET, vid: target_vid }.to_wire_bytes()).await
    }

    /// Game phase: picks the ground item `item_vid` up. The server refuses silently when the character stands too
    /// far away or the item still belongs to somebody else.
    pub async fn send_item_pickup(&mut self, item_vid: u32) -> ClientResult<()> {
        self.send(&ItemPickup { header: header::ITEM_PICKUP, vid: item_vid }.to_wire_bytes()).await
    }

    /// Game phase: uses the item at `place` (what a secondary click on it does): equipment is put on or taken off,
    /// a potion is drunk. The server answers with the item packets of whatever changed.
    pub async fn send_item_use(&mut self, place: ItemPlace) -> ClientResult<()> {
        self.send(&ItemUse { header: header::ITEM_USE, cell: place.to_wire() }.to_wire_bytes()).await
    }

    /// Game phase: moves `count` of the item at `from` to `to`; a count of zero moves the whole stack. The server
    /// refuses silently what cannot be done.
    pub async fn send_item_move(&mut self, from: ItemPlace, to: ItemPlace, count: u16) -> ClientResult<()> {
        self.send(&ItemMove { header: header::ITEM_MOVE, cell: from.to_wire(), cell_to: to.to_wire(), count: i16::try_from(count).unwrap_or(i16::MAX) }.to_wire_bytes()).await
    }

    /// Game phase: uses the item at `place` on the item at `target` (a refine scroll on a weapon, a stone on an
    /// armor; `SendItemUseToItemPacket`). The server says in the chat what cannot be done.
    pub async fn send_item_use_to_item(&mut self, place: ItemPlace, target: ItemPlace) -> ClientResult<()> {
        self.send(&ItemUseToItem { header: header::ITEM_USE_TO_ITEM, cell: place.to_wire(), target_cell: target.to_wire() }.to_wire_bytes()).await
    }

    /// Game phase: refines the dragon stones (and the material) that lie in the cells of the refining window; `None`
    /// is an empty cell (`SendDragonSoulRefinePacket`). The server answers with what came out.
    pub async fn send_dragon_soul_refine(&mut self, refinement: DragonSoulRefinement, cells: [Option<ItemPlace>; DRAGON_SOUL_REFINE_CELL_COUNT]) -> ClientResult<()> {
        self.send(&dragon_soul_refine_packet(refinement.sub_type(), cells)).await
    }

    /// Game phase: the player closed the refining window (the server keeps other item actions back while it is open).
    pub async fn send_dragon_soul_refine_close(&mut self) -> ClientResult<()> {
        self.send(&dragon_soul_refine_packet(DS_SUB_HEADER_CLOSE as u8, [None; DRAGON_SOUL_REFINE_CELL_COUNT])).await
    }

    /// Game phase: buys what lies in the cell `cell` of the open shop (`SendShopBuyPacket`). The server answers with the
    /// item and the new points, or says why not.
    pub async fn send_shop_buy(&mut self, cell: u8) -> ClientResult<()> {
        self.send(&shop_packet(SHOP_SUBHEADER_CG_BUY, &[BOUGHT_COUNT, cell])).await
    }

    /// Game phase: sells `count` of the item in the cell `cell` of the inventory window to a shopkeeper
    /// (`SendShopSellPacketNew`; the extended inventory has a packet of its own because its cells need 16 bits).
    pub async fn send_shop_sell(&mut self, cell: u16, count: u16) -> ClientResult<()> {
        self.send(&SellRenewal { header: header::SELL_RENEWAL, slot: cell, count: i16::try_from(count).unwrap_or(i16::MAX) }.to_wire_bytes()).await
    }

    /// Game phase: the player left the shop (`SendShopEndPacket`). Until it is told so the server opens no other shop.
    pub async fn send_shop_end(&mut self) -> ClientResult<()> {
        self.send(&shop_packet(SHOP_SUBHEADER_CG_END, &[])).await
    }

    /// Game phase: asks for something about a trade with another player. The server tells both sides what came of it, or
    /// stays silent about what it does not allow.
    pub async fn send_trade(&mut self, request: TradeRequest) -> ClientResult<()> {
        self.send(&request.to_wire_bytes()).await
    }

    /// Game phase: puts an item into a storage of the account, takes one out or moves it in there. The server answers with
    /// what lies where then, with a chat line, or stays silent. The storages are opened and closed with chat commands.
    pub async fn send_storage(&mut self, request: StorageRequest) -> ClientResult<()> {
        self.send(&request.to_wire_bytes()).await
    }

    /// Game phase: asks what is in a chest ([`crate::events::ServerEvent::ChestContentsShown`]), or for several to be opened. The
    /// server answers with the items that came out, with a chat line why not, or stays silent about a number it does not allow.
    pub async fn send_chest(&mut self, request: ChestRequest) -> ClientResult<()> {
        self.send(&request.to_wire_bytes()).await
    }

    /// Game phase: asks for something about the character's party. What came of it is told to all its members; what is not
    /// allowed is refused with a chat line or silently.
    pub async fn send_party(&mut self, request: PartyRequest) -> ClientResult<()> {
        self.send(&request.to_wire_bytes()).await
    }

    /// Game phase: throws `count` of the item at `place` onto the ground at the character's feet, where anybody
    /// may take it; a count of zero throws the whole stack (`SendItemDropPacketNew`). The server refuses what
    /// cannot be dropped, with a chat line or silently.
    pub async fn send_item_drop(&mut self, place: ItemPlace, count: u16) -> ClientResult<()> {
        // The same packet throws gold; none is thrown here.
        self.send(&ItemDrop2 { header: header::ITEM_DROP2, cell: place.to_wire(), gold: 0, count: i16::try_from(count).unwrap_or(i16::MAX) }.to_wire_bytes()).await
    }

    /// Game phase: puts `content` into the slot `position` of the quick slot bar (`SendQuickSlotAddPacket`). The
    /// server answers with the slots that changed; only that answer makes the bar show it.
    pub async fn send_quick_slot_set(&mut self, position: u8, content: QuickSlotContent) -> ClientResult<()> {
        self.send(&ClientQuickslotAdd { header: header::QUICKSLOT_ADD, pos: position, slot: content.to_wire() }.to_wire_bytes()).await
    }

    /// Game phase: empties the slot `position` of the quick slot bar (`SendQuickSlotDelPacket`).
    pub async fn send_quick_slot_clear(&mut self, position: u8) -> ClientResult<()> {
        self.send(&ClientQuickslotDel { header: header::QUICKSLOT_DEL, pos: position }.to_wire_bytes()).await
    }

    /// Game phase: lets two slots of the quick slot bar change places (`SendQuickSlotMovePacket`).
    pub async fn send_quick_slot_swap(&mut self, first: u8, second: u8) -> ClientResult<()> {
        self.send(&ClientQuickslotSwap { header: header::QUICKSLOT_SWAP, pos: first, change_pos: second }.to_wire_bytes()).await
    }

    /// Game phase: throws the item at `place` away for good (`SendItemDestroyPacket`).
    pub async fn send_item_destroy(&mut self, place: ItemPlace) -> ClientResult<()> {
        self.send(&ItemDestroy { header: header::ITEM_DESTROY, cell: place.to_wire() }.to_wire_bytes()).await
    }

    /// Game phase: tells the server that the played character clicked the character `vid` to talk to it
    /// (`SendOnClickPacket`): the quests of an NPC answer with a page of their talk, a shopkeeper opens its shop.
    pub async fn send_click(&mut self, vid: u32) -> ClientResult<()> {
        self.send(&OnClick { header: header::ON_CLICK, vid }.to_wire_bytes()).await
    }

    /// Game phase: answers the page of a quest's talk (`SendScriptAnswerPacket`): the number of the chosen entry
    /// of a choice counted from zero, or [`QUEST_NEXT_ANSWER`] for "go on".
    pub async fn send_script_answer(&mut self, answer: u8) -> ClientResult<()> {
        self.send(&ScriptAnswer { header: header::SCRIPT_ANSWER, answer }.to_wire_bytes()).await
    }

    /// Game phase: clicks the button of a quest (`SendScriptButtonPacket`): the number the server knows the quest
    /// by, with [`QUEST_INFO_BUTTON_BIT`] set when the click was on the quest in the quest list.
    pub async fn send_script_button(&mut self, index: u32) -> ClientResult<()> {
        self.send(&ScriptButton { header: header::SCRIPT_BUTTON, idx: index }.to_wire_bytes()).await
    }

    /// Game phase: hands the text a quest asked for to it (`SendQuestInputStringPacket`).
    pub async fn send_quest_input(&mut self, text: &str) -> ClientResult<()> {
        self.send(&QuestInputString { header: header::QUEST_INPUT_STRING, msg: FixedCString::from_text(text) }.to_wire_bytes()).await
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/core/session.rs"]
mod tests;
