//! Header -> generated packet type, for both directions, so `packet-dump` can decode a packet field by field.
//!
//! The generated protocol crate has the packet structs and the header constants, but no table that joins them for
//! the server -> client direction, and the game's own client packet table (`client_packet_table.rs`) only exposes the
//! size. The joins below were taken from:
//! * client -> game: the original `packet_info.cpp` (`CPacketInfoCG`), the same source as the game's table;
//! * game -> client: the struct each header is sent with in the original game source (`TPacketGC... p; p.header =
//!   HEADER_GC_...`), cross-checked by name with the original client's packet map.
//!
//! The tests compare every entry's wire size with the framing tables ([`super::catalog`]): a fixed size packet must
//! decode with exactly its length, a dynamic one must at least hold the size announcement. A header missing here is
//! still framed and shown as raw bytes.

use std::fmt::Debug;

use hyunasf_protocol::generated::headers::{client_to_game as client_header, game_to_client as server_header};
use hyunasf_protocol::generated::{client_to_game, common_packets, game_to_client};
use hyunasf_protocol::wire::{WireCodec, WireError};

/// Decodes the start of a packet into one generated struct and prints it with `Debug`.
#[derive(Clone, Copy)]
pub struct PacketDecoder {
    /// Path of the generated type (`game_to_client::CharacterAdd`).
    pub type_name: &'static str,
    /// Bytes the type occupies on the wire (header byte included).
    pub wire_size: usize,
    decode: fn(&[u8]) -> Result<String, WireError>,
}

impl Debug for PacketDecoder {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("PacketDecoder").field("type_name", &self.type_name).field("wire_size", &self.wire_size).finish()
    }
}

impl PacketDecoder {
    /// Decodes the first [`PacketDecoder::wire_size`] bytes of `bytes` and returns the `Debug` text of the struct.
    pub fn decode(&self, bytes: &[u8]) -> Result<String, WireError> {
        (self.decode)(bytes)
    }
}

/// The generic decode function behind every registry entry.
fn decode_as<T: WireCodec + Debug>(bytes: &[u8]) -> Result<String, WireError> {
    let mut input = bytes;
    T::decode(&mut input).map(|value| format!("{value:?}"))
}

/// Builds the match from header constants to decoders.
macro_rules! decoder_registry {
    ($(#[$attribute:meta])* $function:ident, $header_module:ident, { $($header:ident => $module:ident :: $type:ident,)* }) => {
        $(#[$attribute])*
        pub fn $function(header: u8) -> Option<PacketDecoder> {
            Some(match header {
                $($header_module::$header => PacketDecoder {
                    type_name: concat!(stringify!($module), "::", stringify!($type)),
                    wire_size: <$module::$type as WireCodec>::WIRE_SIZE,
                    decode: decode_as::<$module::$type>,
                },)*
                _ => return None,
            })
        }
    };
}

decoder_registry!(
    /// The decoder of a client -> game packet header.
    client_to_game_decoder, client_header, {
        TEXT => client_to_game::Text,
        HANDSHAKE => client_to_game::Handshake,
        TIME_SYNC => client_to_game::Handshake,
        MARK_LOGIN => client_to_game::MarkLogin,
        MARK_IDXLIST => client_to_game::MarkIDXList,
        MARK_CRCLIST => client_to_game::MarkCRCList,
        MARK_UPLOAD => client_to_game::MarkUpload,
        KEY_AGREEMENT => common_packets::KeyAgreement,
        GUILD_SYMBOL_UPLOAD => client_to_game::GuildSymbolUpload,
        SYMBOL_CRC => client_to_game::SymbolCRC,
        LOGIN => client_to_game::Login,
        LOGIN2 => client_to_game::Login2,
        LOGIN3 => client_to_game::Login3,
        ATTACK => client_to_game::Attack,
        CHAT => client_to_game::Chat,
        WHISPER => client_to_game::Whisper,
        CHARACTER_SELECT => client_to_game::PlayerSelect,
        CHARACTER_CREATE => client_to_game::PlayerCreate,
        CHARACTER_DELETE => client_to_game::PlayerDelete,
        ENTERGAME => client_to_game::EnterGame,
        ITEM_USE => client_to_game::ItemUse,
        ITEM_DROP => client_to_game::ItemDrop,
        ITEM_DROP2 => client_to_game::ItemDrop2,
        ITEM_DESTROY => client_to_game::ItemDestroy,
        ITEM_MOVE => client_to_game::ItemMove,
        ITEM_PICKUP => client_to_game::ItemPickup,
        QUICKSLOT_ADD => client_to_game::QuickslotAdd,
        QUICKSLOT_DEL => client_to_game::QuickslotDel,
        QUICKSLOT_SWAP => client_to_game::QuickslotSwap,
        SHOP => client_to_game::Shop,
        ON_CLICK => client_to_game::OnClick,
        EXCHANGE => client_to_game::Exchange,
        CHARACTER_POSITION => client_to_game::Position,
        SCRIPT_ANSWER => client_to_game::ScriptAnswer,
        SCRIPT_BUTTON => client_to_game::ScriptButton,
        QUEST_INPUT_STRING => client_to_game::QuestInputString,
        QUEST_CONFIRM => client_to_game::QuestConfirm,
        MOVE => client_to_game::Move,
        SYNC_POSITION => client_to_game::SyncPosition,
        FLY_TARGETING => client_to_game::FlyTargeting,
        ADD_FLY_TARGETING => client_to_game::FlyTargeting,
        SHOOT => client_to_game::Shoot,
        USE_SKILL => client_to_game::UseSkill,
        ITEM_USE_TO_ITEM => client_to_game::ItemUseToItem,
        TARGET => client_to_game::Target,
        WARP => client_to_game::Warp,
        MESSENGER => client_to_game::Messenger,
        PARTY_REMOVE => client_to_game::PartyRemove,
        PARTY_INVITE => client_to_game::PartyInvite,
        PARTY_INVITE_ANSWER => client_to_game::PartyInviteAnswer,
        PARTY_SET_STATE => client_to_game::PartySetState,
        PARTY_USE_SKILL => client_to_game::PartyUseSkill,
        PARTY_PARAMETER => client_to_game::PartyParameter,
        EMPIRE => client_to_game::Empire,
        SAFEBOX_CHECKOUT => client_to_game::SafeboxCheckout,
        SAFEBOX_CHECKIN => client_to_game::SafeboxCheckin,
        SAFEBOX_ITEM_MOVE => client_to_game::ItemMove,
        GUILD => client_to_game::Guild,
        ANSWER_MAKE_GUILD => client_to_game::AnswerMakeGuild,
        FISHING => client_to_game::Fishing,
        ITEM_GIVE => client_to_game::GiveItem,
        HACK => client_to_game::Hack,
        MYSHOP => client_to_game::MyShop,
        REFINE => client_to_game::Refine,
        CHANGE_NAME => client_to_game::ChangeName,
        CLIENT_VERSION2 => client_to_game::ClientVersion2,
        MALL_CHECKOUT => client_to_game::SafeboxCheckout,
        SCRIPT_SELECT_ITEM => client_to_game::ScriptSelectItem,
        SELL_RENEWAL => client_to_game::SellRenewal,
        DRAGON_SOUL_REFINE => client_to_game::DragonSoulRefine,
        CHEST_DROP_INFO => client_to_game::ChestDropInfo,
        TARGET_INFO_LOAD => client_to_game::TargetInfoLoad,
        FLOWER_EVENT_EXCHANGE => client_to_game::FlowerEventSend,
        ACCE => common_packets::Acce,
        NEW_OFFLINESHOP => client_to_game::NewIkarusShop,
        CRAFTING => client_to_game::CraftingSend,
        BIOLOG_MANAGER => client_to_game::BiologManagerAction,
        DUNGEON_INFO_SYSTEM => client_to_game::DungeonInfoSend,
        SWITCHBOT => client_to_game::Switchbot,
        CUBE_RENEWAL => client_to_game::CubeRenewalSend,
        PET_BORN => client_to_game::BornPet,
        PET_RENEW_NAME => client_to_game::RenewPetName,
        OPEN_CHEST => client_to_game::ChestOpen,
        CHANGE_LOOK => client_to_game::ChangeLook,
});

decoder_registry!(
    /// The decoder of a game -> client packet header.
    game_to_client_decoder, server_header, {
        CHARACTER_ADD => game_to_client::CharacterAdd,
        CHARACTER_DEL => game_to_client::CharacterDelete,
        MOVE => game_to_client::Move,
        CHAT => game_to_client::Chat,
        SYNC_POSITION => game_to_client::SyncPosition,
        LOGIN_FAILURE => game_to_client::LoginFailure,
        CHARACTER_CREATE_SUCCESS => game_to_client::PlayerCreateSuccess,
        CHARACTER_CREATE_FAILURE => game_to_client::CreateFailure,
        STUN => game_to_client::Stun,
        DEAD => game_to_client::Dead,
        CHARACTER_POINTS => game_to_client::Points,
        CHARACTER_POINT_CHANGE => game_to_client::PointChange,
        CHANGE_SPEED => game_to_client::ChangeSpeed,
        CHARACTER_UPDATE => game_to_client::CharacterUpdate,
        ITEM_DEL => game_to_client::ItemDelDeprecated,
        ITEM_SET => game_to_client::ItemSet,
        ITEM_USE => common_packets::ItemUse,
        ACHIEVEMENT => game_to_client::Achievement,
        ITEM_UPDATE => game_to_client::ItemUpdate,
        ITEM_GROUND_ADD => game_to_client::ItemGroundAdd,
        ITEM_GROUND_DEL => game_to_client::ItemGroundDel,
        QUICKSLOT_ADD => common_packets::QuickslotAdd,
        QUICKSLOT_DEL => common_packets::QuickslotDel,
        QUICKSLOT_SWAP => common_packets::QuickslotSwap,
        ITEM_OWNERSHIP => game_to_client::ItemOwnership,
        LOGIN_SUCCESS_NEWSLOT => game_to_client::LoginSuccess,
        WHISPER => game_to_client::Whisper,
        MOTION => common_packets::Motion,
        SHOP => game_to_client::Shop,
        SHOP_SIGN => game_to_client::ShopSign,
        DUEL_START => game_to_client::DuelStart,
        PVP => game_to_client::PVP,
        EXCHANGE => common_packets::Exchange,
        PING => game_to_client::Ping,
        SCRIPT => common_packets::Script,
        QUEST_CONFIRM => game_to_client::QuestConfirm,
        EVENT_MANAGER => game_to_client::EventManager,
        CHANGE_LOOK => game_to_client::ChangeLook,
        MOUNT => common_packets::Mount,
        OWNERSHIP => game_to_client::Ownership,
        TARGET => game_to_client::Target,
        WARP => game_to_client::Warp,
        CREATE_FLY => game_to_client::CreateFly,
        FLY_TARGETING => game_to_client::FlyTargeting,
        MESSENGER => game_to_client::Messenger,
        GUILD => game_to_client::Guild,
        SKILL_LEVEL => game_to_client::SkillLevel,
        PARTY_INVITE => game_to_client::PartyInvite,
        PARTY_ADD => game_to_client::PartyAdd,
        PARTY_UPDATE => game_to_client::PartyUpdate,
        PARTY_REMOVE => game_to_client::PartyRemove,
        QUEST_INFO => common_packets::QuestInfo,
        PARTY_PARAMETER => game_to_client::PartyParameter,
        SAFEBOX_WRONG_PASSWORD => client_to_game::SafeboxWrongPassword,
        SAFEBOX_SIZE => client_to_game::SafeboxSize,
        FISHING => game_to_client::Fishing,
        EMPIRE => game_to_client::Empire,
        PARTY_LINK => game_to_client::PartyLink,
        PARTY_UNLINK => game_to_client::PartyLink,
        ITEMSHOP => game_to_client::ItemShop,
        VIEW_EQUIP => common_packets::ViewEquip,
        TIME => game_to_client::Time,
        CHANGE_NAME => game_to_client::ChangeName,
        DUNGEON => game_to_client::Dungeon,
        WALK_MODE => game_to_client::WalkMode,
        SKILL_GROUP => game_to_client::ChangeSkillGroup,
        MAIN_CHARACTER => game_to_client::MainCharacter,
        SEPCIAL_EFFECT => game_to_client::SpecialEffect,
        NPC_POSITION => game_to_client::NPCPosition,
        LOGIN_KEY => game_to_client::LoginKey,
        REFINE_INFORMATION => game_to_client::RefineInformation,
        CHANNEL => game_to_client::Channel,
        MALL_OPEN => client_to_game::SafeboxSize,
        TARGET_UPDATE => game_to_client::TargetUpdate,
        TARGET_DELETE => game_to_client::TargetDelete,
        TARGET_CREATE => game_to_client::TargetCreate,
        AFFECT_ADD => game_to_client::AffectAdd,
        AFFECT_REMOVE => game_to_client::AffectRemove,
        LAND_LIST => game_to_client::LandList,
        LOVER_INFO => game_to_client::LoverInfo,
        LOVE_POINT_UPDATE => game_to_client::LovePointUpdate,
        DIG_MOTION => game_to_client::DigMotion,
        DAMAGE_INFO => game_to_client::DamageInfo,
        CHAR_ADDITIONAL_INFO => game_to_client::CharacterAdditionalInfo,
        MAIN_CHARACTER3_BGM => game_to_client::MainCharacter3BGM,
        MAIN_CHARACTER4_BGM_VOL => game_to_client::MainCharacter4BGMVOL,
        NEW_OFFLINESHOP => game_to_client::NewIkarusShop,
        TARGET_INFO => game_to_client::TargetInfo,
        REFINE_CLOSE => game_to_client::RefineClose,
        AUTH_SUCCESS => game_to_client::AuthSuccess,
        HYBRIDCRYPT_KEYS => game_to_client::HybridCryptKeys,
        HYBRIDCRYPT_SDB => game_to_client::PackageSDB,
        ARENA_LEAGUE => game_to_client::ArenaLeague,
        GUILD_TOKEN => game_to_client::GuildToken,
        CRAFTING => game_to_client::Crafting,
        SWITCHBOT => game_to_client::Switchbot,
        SPECIFIC_EFFECT => game_to_client::SpecificEffect,
        DRAGON_SOUL_REFINE => game_to_client::DragonSoulRefine,
        RANKING => game_to_client::Rank,
        BIOLOG_MANAGER => game_to_client::BiologManager,
        ACCE => common_packets::Acce,
        PVP_DUEL => game_to_client::PvPInfo,
        CHEST_DROP_INFO => game_to_client::ChestDropInfo,
        KINGDOMSWAR => common_packets::KingdomWar,
        BUFFI_SKILL => game_to_client::BuffiSkill,
        KEY_AGREEMENT_COMPLETED => common_packets::KeyAgreementCompleted,
        KEY_AGREEMENT => common_packets::KeyAgreement,
        PHASE => game_to_client::Phase,
        BINDUDP => game_to_client::BindUDP,
        HANDSHAKE => game_to_client::Handshake,
});
