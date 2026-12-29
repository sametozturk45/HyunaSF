//! Typed view of the server packets the client understands so far; everything else stays raw.

use bytes::Bytes;
use hyunasf_protocol::generated::game_to_client::{AffectAdd, AffectRemove, AuthSuccess, ChangeSkillGroup, CharacterAdd, CharacterAdditionalInfo, CharacterDelete, CharacterUpdate, Chat, CreateFly, DamageInfo, Dead, DragonSoulRefine, Empire, FlyTargeting, ItemDelDeprecated, ItemGroundAdd, ItemGroundDel, ItemOwnership, ItemSet, ItemUpdate, LoginFailure, LoginSuccess, MainCharacter, Move, Phase, PointChange, Points, SkillLevel, SpecialEffect, SpecificEffect, Target, WalkMode, Warp};
use hyunasf_protocol::generated::common_packets::{QuickslotAdd, QuickslotDel, QuickslotSwap};
use hyunasf_protocol::generated::constants::{DS_SUB_HEADER_OPEN, DS_SUB_HEADER_REFINE_FAIL, DS_SUB_HEADER_REFINE_FAIL_INVALID_MATERIAL, DS_SUB_HEADER_REFINE_FAIL_MAX_REFINE, DS_SUB_HEADER_REFINE_FAIL_NOT_ENOUGH_MATERIAL, DS_SUB_HEADER_REFINE_FAIL_NOT_ENOUGH_MONEY, DS_SUB_HEADER_REFINE_FAIL_TOO_MUCH_MATERIAL, DS_SUB_HEADER_REFINE_SUCCEED, QUICKSLOT_TYPE_COMMAND, QUICKSLOT_TYPE_ITEM, QUICKSLOT_TYPE_SKILL, SE_AUTO_HPUP, SE_AUTO_SPUP, SE_CRITICAL, SE_DXUP_PURPLE, SE_HPUP_RED, SE_PENETRATE, SE_SPEEDUP_GREEN, SE_SPUP_BLUE, WALKMODE_RUN};
use hyunasf_protocol::generated::headers::game_to_client as header;
use hyunasf_protocol::generated::tables::{ItemPos, PlayerItemApplyRandom, PlayerItemAttribute, Quickslot};
use hyunasf_protocol::wire::WireCodec;

use crate::chest::ChestContents;
use crate::error::ClientResult;
use crate::party::PartyNotice;
use crate::quest_notice::QuestNotice;
use crate::quest_script::QuestScript;
use crate::shop::ShopNotice;
use crate::storage::StorageNotice;
use crate::trade::TradeNotice;
use crate::whisper::WhisperNotice;

/// Sockets and bonuses an item carries (`ITEM_SOCKET_MAX_NUM`, `ITEM_ATTRIBUTE_MAX_NUM` of this server).
pub const ITEM_SOCKET_COUNT: usize = 6;
pub const ITEM_ATTRIBUTE_COUNT: usize = 7;
/// Bonus rows of the item table (`ITEM_APPLY_MAX_NUM`); each may be a random one, rolled when the item was made.
pub const ITEM_APPLY_COUNT: usize = 3;

/// What `GC_SPECIAL_EFFECT` shows on somebody for a moment (`SE_*`), as far as the client plays it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpecialEffectKind {
    HitPointsUp,
    SpellPointsUp,
    SpeedUp,
    DexterityUp,
    /// The one who carries the effect was hit critically.
    CriticalHit,
    /// The one who carries the effect was hit through its defence.
    PenetratingHit,
    AutomaticHitPointsUp,
    AutomaticSpellPointsUp,
}

impl SpecialEffectKind {
    /// `None` for the kinds the client does not play yet (fireworks, rings, sashes, pets...).
    fn from_number(number: u8) -> Option<Self> {
        Some(match u32::from(number) {
            SE_HPUP_RED => Self::HitPointsUp,
            SE_SPUP_BLUE => Self::SpellPointsUp,
            SE_SPEEDUP_GREEN => Self::SpeedUp,
            SE_DXUP_PURPLE => Self::DexterityUp,
            SE_CRITICAL => Self::CriticalHit,
            SE_PENETRATE => Self::PenetratingHit,
            SE_AUTO_HPUP => Self::AutomaticHitPointsUp,
            SE_AUTO_SPUP => Self::AutomaticSpellPointsUp,
            _ => return None,
        })
    }
}

/// Where an item of the played character lies: a window (`INVENTORY`, `DRAGON_SOUL_INVENTORY`, ...) and a cell of
/// it. Worn items lie in the inventory window, behind the carried cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ItemPlace {
    pub window: u8,
    pub cell: u16,
}

impl ItemPlace {
    pub(crate) fn from_wire(position: &ItemPos) -> Self {
        Self { window: position.window_type, cell: position.cell }
    }

    pub(crate) fn to_wire(self) -> ItemPos {
        ItemPos { window_type: self.window, cell: self.cell }
    }
}

/// What the server says about refining dragon stones (`GC_DRAGON_SOUL_REFINE`, `DS_SUB_HEADER_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragonSoulRefineAnswer {
    /// The alchemist opened the refining window for the character.
    Opened,
    /// The stones were refined; the item at this place is what came out.
    Succeeded(ItemPlace),
    /// The refining went wrong and used the stones up; the item at this place is what is left of them, if anything.
    Failed(ItemPlace),
    /// Nothing was refined and nothing was used up; the server says why in the chat.
    Refused,
}

impl DragonSoulRefineAnswer {
    /// `None` for a number the client does not know.
    fn from_wire(sub_type: u8, place: ItemPlace) -> Option<Self> {
        match u32::from(sub_type) {
            DS_SUB_HEADER_OPEN => Some(Self::Opened),
            DS_SUB_HEADER_REFINE_SUCCEED => Some(Self::Succeeded(place)),
            DS_SUB_HEADER_REFINE_FAIL => Some(Self::Failed(place)),
            DS_SUB_HEADER_REFINE_FAIL_MAX_REFINE | DS_SUB_HEADER_REFINE_FAIL_INVALID_MATERIAL | DS_SUB_HEADER_REFINE_FAIL_NOT_ENOUGH_MONEY | DS_SUB_HEADER_REFINE_FAIL_NOT_ENOUGH_MATERIAL | DS_SUB_HEADER_REFINE_FAIL_TOO_MUCH_MATERIAL => Some(Self::Refused),
            _ => None,
        }
    }
}

/// One bonus of an item: which one (`APPLY_*`) and how much; kind 0 is an empty line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ItemAttribute {
    pub kind: u8,
    pub value: i16,
}

/// What can differ between two items of the same vnum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ItemProperties {
    /// How many there are in the stack.
    pub count: u16,
    pub sockets: [i32; ITEM_SOCKET_COUNT],
    pub attributes: [ItemAttribute; ITEM_ATTRIBUTE_COUNT],
    /// The random base bonuses (`APPLY_RANDOM`, `docs/plans/apply-random.md`), one per bonus row of the item
    /// table, in the rows' order: what the server rolled for a row whose table bonus is `APPLY_RANDOM`; kind 0 for
    /// a row that is not random (or not rolled). The roll's path (how good it is) only matters to the server.
    pub random_bonuses: [ItemAttribute; ITEM_APPLY_COUNT],
    /// The vnum of the item this one looks like (`look`, the change look system); 0 for its own look.
    pub look: u32,
}

impl ItemProperties {
    pub(crate) fn from_wire(count: i16, sockets: [i32; ITEM_SOCKET_COUNT], attributes: &[PlayerItemAttribute; ITEM_ATTRIBUTE_COUNT], random_bonuses: &[PlayerItemApplyRandom; ITEM_APPLY_COUNT], look: u32) -> Self {
        Self {
            look,
            count: u16::try_from(count).unwrap_or(0),
            sockets,
            attributes: std::array::from_fn(|index| ItemAttribute { kind: attributes[index].kind, value: attributes[index].value }),
            random_bonuses: std::array::from_fn(|index| ItemAttribute { kind: random_bonuses[index].kind, value: random_bonuses[index].value }),
        }
    }
}

/// What a slot of the quick slot bar holds (`TQuickSlot`). The bar only points at things: an item is named by the
/// inventory cell it lies in, a skill by its slot of the character's skill table (not by its vnum).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QuickSlotContent {
    /// The item in this carried cell of the inventory window.
    Item { cell: u8 },
    /// The skill in this slot of the character's skill table (`player.SetSkill`).
    Skill { skill_slot: u8 },
    /// The emotion with this number.
    Emotion { index: u8 },
}

impl QuickSlotContent {
    /// `None` for an empty slot and for a kind this client does not know.
    fn from_wire(slot: &Quickslot) -> Option<Self> {
        match u32::from(slot.kind) {
            QUICKSLOT_TYPE_ITEM => Some(Self::Item { cell: slot.pos }),
            QUICKSLOT_TYPE_SKILL => Some(Self::Skill { skill_slot: slot.pos }),
            QUICKSLOT_TYPE_COMMAND => Some(Self::Emotion { index: slot.pos }),
            _ => None,
        }
    }

    pub(crate) fn to_wire(self) -> Quickslot {
        let (kind, pos) = match self {
            Self::Item { cell } => (QUICKSLOT_TYPE_ITEM, cell),
            Self::Skill { skill_slot } => (QUICKSLOT_TYPE_SKILL, skill_slot),
            Self::Emotion { index } => (QUICKSLOT_TYPE_COMMAND, index),
        };
        Quickslot { kind: kind as u8, pos }
    }
}

/// One decoded server packet.
#[derive(Debug, Clone, PartialEq)]
pub enum ServerEvent {
    /// The connection moved to another phase (`PHASE_*` constants).
    PhaseChanged(u8),
    /// Login at the auth core succeeded; the key is presented to a channel core.
    AuthAccepted {
        login_key: u32,
    },
    /// Login was refused; `status` is the original status text (`NOID`, `WRONGPWD`, `BLOCK`, `ALREADY`, ...).
    LoginRefused {
        status: String,
    },
    Empire(u8),
    /// The character list of the select phase.
    CharacterList(Box<LoginSuccess>),
    /// The character the client is about to play.
    MainCharacter(Box<MainCharacter>),
    CharacterAdded(CharacterAdd),
    /// Name, equipment parts, level and empire of a character that was added just before.
    CharacterDescribed(Box<CharacterAdditionalInfo>),
    /// A character's equipment parts, speeds or state changed.
    CharacterUpdated(Box<CharacterUpdate>),
    CharacterRemoved {
        vid: u32,
    },
    /// All points (level, health, experience, ...) of the played character, indexed by point type.
    PlayerPoints(Box<Points>),
    /// One point of a character changed to `value`.
    PointChanged {
        vid: u32,
        kind: u8,
        value: i64,
    },
    /// How far the played character has trained every skill; the position in the list is the skill's vnum.
    SkillRanks(Vec<SkillRank>),
    /// The played character took (or lost) its skill group: 0 is none, 1 and 2 are the job's two schools.
    SkillGroupChanged(u8),
    /// The server moves the played character to another place (possibly on another map): the client connects
    /// to the core at `address` (an IPv4 address in network byte order, as a little endian integer) and `port`
    /// and logs in there again with its login key.
    Warped {
        x: i32,
        y: i32,
        address: i32,
        port: u16,
    },
    CharacterMoved(Move),
    Chat(ChatMessage),
    /// A quest of the played character's quest list came, changed or went.
    QuestChanged(QuestNotice),
    /// A quest says something to the played character: a page of a talk, or commands without a window.
    QuestTalked(QuestScript),
    /// A whisper came, or one of the played character's own did not arrive.
    Whispered(WhisperNotice),
    /// What the server tells about the monster this client targets, when it is selected and after every hit.
    TargetUpdated {
        vid: u32,
        hit_points_percent: u8,
        /// How many hit points it has left and how many it has when unhurt (`iMinHP` / `iMaxHP`).
        hit_points: i32,
        maximum_hit_points: i32,
        /// How strong it is in every element, 0..=100 (zero: it does not have it): electricity, fire, ice, wind,
        /// earth, darkness.
        elements: [u8; 6],
    },
    /// A character or monster died.
    Died {
        vid: u32,
    },
    /// Somebody in sight was hit: the number that floats over the victim (`flag` is a set of `DAMAGE_FLAG_*`
    /// bits; a damage of zero is a miss).
    Damaged {
        vid: u32,
        flag: u8,
        damage: i32,
    },
    /// Somebody in sight shows an effect once (a potion, a critical or penetrating hit it took).
    SpecialEffectShown {
        vid: u32,
        kind: SpecialEffectKind,
    },
    /// Somebody in sight shows the effect in this file once: the puff a pet appears in (`GC_SPECIFIC_EFFECT`). The path
    /// is as the server writes it.
    EffectFileShown {
        vid: u32,
        effect_file: String,
    },
    /// From now on somebody in sight walks, or runs, when it moves (`GC_WALK_MODE`).
    WalkModeChanged {
        vid: u32,
        walks: bool,
    },
    /// An object flies from one actor to another without a motion that shoots it: the light of life or spirit drawn
    /// out of a victim, a firework (`GC_CREATE_FLY`; the kinds are the `FLY_*` numbers).
    FlightSent {
        kind: u8,
        start_vid: u32,
        end_vid: u32,
    },
    /// Somebody in sight takes aim: what its motion sends flying goes to `target_vid`, or to the place `x`, `y` (game
    /// world) when nobody has that number. `is_further` adds a target to the ones named before instead of
    /// replacing them (`GC_FLY_TARGETING`, `GC_ADD_FLY_TARGETING`).
    FlightAimed {
        shooter_vid: u32,
        target_vid: u32,
        x: i32,
        y: i32,
        is_further: bool,
    },
    /// The played character has this item at this place now (whatever was there before is replaced).
    ItemPlaced {
        place: ItemPlace,
        vnum: u32,
        properties: ItemProperties,
        /// The item is new to the character (picked up, bought, given): the inventory makes it stand out.
        is_new: bool,
    },
    /// The place is empty now.
    ItemRemoved {
        place: ItemPlace,
    },
    /// The item at this place has another count, other sockets or other bonuses now.
    ItemChanged {
        place: ItemPlace,
        properties: ItemProperties,
    },
    /// An effect began to work on the played character: which one (`AFFECT_*`), the point it changes (`POINT_*`, one
    /// effect may come once for each), by how much, and for how many seconds.
    AffectAdded {
        kind: u32,
        apply_on: u8,
        apply_value: i32,
        duration_seconds: i32,
    },
    /// The effect `kind` on the point `apply_on` of the played character is over.
    AffectRemoved {
        kind: u32,
        apply_on: u8,
    },
    /// The server says something about refining dragon stones.
    DragonSoulRefined(DragonSoulRefineAnswer),
    /// The shop the played character looks at opened, closed or answered.
    ShopNoticed(ShopNotice),
    /// The trade with another player opened, changed, ended or did not come about.
    TradeNoticed(TradeNotice),
    /// A storage of the account (the safebox, the mall) opened or changed, or its password was wrong.
    StorageNoticed(StorageNotice),
    /// What is in the chests of a kind, as the player asked.
    ChestContentsShown(ChestContents),
    /// The party of the played character changed, or somebody asks the character into one.
    PartyNoticed(PartyNotice),
    /// An item appeared on the ground at this game world position.
    GroundItemAdded {
        vid: u32,
        vnum: u32,
        x: i32,
        y: i32,
    },
    /// The slot `position` of the quick slot bar (counted over all its pages) holds this now.
    QuickSlotSet {
        position: u8,
        content: QuickSlotContent,
    },
    /// The slot `position` of the quick slot bar is empty now.
    QuickSlotCleared {
        position: u8,
    },
    /// Two slots of the quick slot bar changed places.
    QuickSlotsSwapped {
        first: u8,
        second: u8,
    },
    /// A ground item was picked up or vanished.
    GroundItemRemoved {
        vid: u32,
    },
    /// Who may pick a ground item up for now; an empty name means anybody.
    GroundItemOwned {
        vid: u32,
        owner_name: String,
    },
    /// A packet the client does not interpret yet.
    Other {
        header: u8,
        bytes: Bytes,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    pub kind: u8,
    pub speaker_vid: u32,
    pub text: String,
}

/// How far a skill is trained, as the server keeps it (`TPlayerSkill`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SkillRank {
    /// `SKILL_NORMAL` 0, `SKILL_MASTER` 1, `SKILL_GRAND_MASTER` 2, `SKILL_PERFECT_MASTER` 3.
    pub master_type: u8,
    /// The level over all master types: 0 is untrained, 20 the first master level, 30 the first grand master
    /// level, 40 perfect.
    pub level: u8,
}

/// Decodes one complete packet produced by the framer.
pub fn decode_server_packet(bytes: Bytes) -> ClientResult<ServerEvent> {
    let mut input = &bytes[..];
    Ok(match bytes[0] {
        header::PHASE => ServerEvent::PhaseChanged(Phase::decode(&mut input)?.phase),
        header::AUTH_SUCCESS => ServerEvent::AuthAccepted { login_key: AuthSuccess::decode(&mut input)?.login_key },
        header::LOGIN_FAILURE => ServerEvent::LoginRefused { status: LoginFailure::decode(&mut input)?.status.to_text_lossy() },
        header::EMPIRE => ServerEvent::Empire(Empire::decode(&mut input)?.empire),
        header::LOGIN_SUCCESS_NEWSLOT => ServerEvent::CharacterList(Box::new(LoginSuccess::decode(&mut input)?)),
        header::MAIN_CHARACTER => ServerEvent::MainCharacter(Box::new(MainCharacter::decode(&mut input)?)),
        header::CHARACTER_ADD => ServerEvent::CharacterAdded(CharacterAdd::decode(&mut input)?),
        header::CHAR_ADDITIONAL_INFO => ServerEvent::CharacterDescribed(Box::new(CharacterAdditionalInfo::decode(&mut input)?)),
        header::CHARACTER_UPDATE => ServerEvent::CharacterUpdated(Box::new(CharacterUpdate::decode(&mut input)?)),
        header::CHARACTER_POINTS => ServerEvent::PlayerPoints(Box::new(Points::decode(&mut input)?)),
        header::CHARACTER_POINT_CHANGE => {
            let change = PointChange::decode(&mut input)?;
            ServerEvent::PointChanged { vid: change.vid, kind: change.kind, value: change.value }
        }
        header::WARP => {
            let warp = Warp::decode(&mut input)?;
            ServerEvent::Warped { x: warp.x, y: warp.y, address: warp.addr, port: warp.port }
        }
        header::SKILL_LEVEL => ServerEvent::SkillRanks(SkillLevel::decode(&mut input)?.skills.iter().map(|skill| SkillRank { master_type: skill.master_type, level: skill.level }).collect()),
        header::SKILL_GROUP => ServerEvent::SkillGroupChanged(ChangeSkillGroup::decode(&mut input)?.skill_group),
        header::CHARACTER_DEL => ServerEvent::CharacterRemoved { vid: CharacterDelete::decode(&mut input)?.id },
        header::MOVE => ServerEvent::CharacterMoved(Move::decode(&mut input)?),
        header::TARGET => {
            let target = Target::decode(&mut input)?;
            ServerEvent::TargetUpdated { vid: target.vid, hit_points_percent: target.hp_percent, hit_points: target.min_hp, maximum_hit_points: target.max_hp, elements: target.elements }
        }
        header::DEAD => ServerEvent::Died { vid: Dead::decode(&mut input)?.vid },
        header::DAMAGE_INFO => {
            let info = DamageInfo::decode(&mut input)?;
            ServerEvent::Damaged { vid: info.vid, flag: info.flag, damage: info.damage }
        }
        header::CREATE_FLY => {
            let flight = CreateFly::decode(&mut input)?;
            ServerEvent::FlightSent { kind: flight.kind, start_vid: flight.start_vid, end_vid: flight.end_vid }
        }
        header::FLY_TARGETING | header::ADD_FLY_TARGETING => {
            let aim = FlyTargeting::decode(&mut input)?;
            ServerEvent::FlightAimed { shooter_vid: aim.shooter_vid, target_vid: aim.target_vid, x: aim.x, y: aim.y, is_further: aim.header == header::ADD_FLY_TARGETING }
        }
        // The misspelling is the protocol's own.
        header::SEPCIAL_EFFECT => {
            let effect = SpecialEffect::decode(&mut input)?;
            match SpecialEffectKind::from_number(effect.kind) {
                Some(kind) => ServerEvent::SpecialEffectShown { vid: effect.vid, kind },
                None => ServerEvent::Other { header: header::SEPCIAL_EFFECT, bytes },
            }
        }
        header::SPECIFIC_EFFECT => {
            let effect = SpecificEffect::decode(&mut input)?;
            // A path, not a text: it is looked up in the packs, which keep one letter for every byte of a path.
            ServerEvent::EffectFileShown { vid: effect.vid, effect_file: effect.effect_file.as_bytes().iter().map(|byte| char::from(*byte)).collect() }
        }
        header::WALK_MODE => {
            let changed = WalkMode::decode(&mut input)?;
            // Whatever is not running is walking (`RecvWalkModePacket`).
            ServerEvent::WalkModeChanged { vid: changed.vid, walks: u32::from(changed.mode) != WALKMODE_RUN }
        }
        header::ITEM_SET => {
            let set = ItemSet::decode(&mut input)?;
            ServerEvent::ItemPlaced { place: ItemPlace::from_wire(&set.cell), vnum: set.vnum, properties: ItemProperties::from_wire(set.count, set.sockets, &set.attr, &set.apply_random, set.look), is_new: set.highlight }
        }
        // The packet looks like an item with nothing in it; only its place matters.
        header::ITEM_DEL => ServerEvent::ItemRemoved { place: ItemPlace::from_wire(&ItemDelDeprecated::decode(&mut input)?.cell) },
        header::ITEM_UPDATE => {
            let update = ItemUpdate::decode(&mut input)?;
            ServerEvent::ItemChanged { place: ItemPlace::from_wire(&update.cell), properties: ItemProperties::from_wire(update.count, update.sockets, &update.attr, &update.apply_random, update.look) }
        }
        header::ITEM_GROUND_ADD => {
            let added = ItemGroundAdd::decode(&mut input)?;
            ServerEvent::GroundItemAdded { vid: added.vid, vnum: added.vnum, x: added.x, y: added.y }
        }
        header::ITEM_GROUND_DEL => ServerEvent::GroundItemRemoved { vid: ItemGroundDel::decode(&mut input)?.vid },
        header::ITEM_OWNERSHIP => {
            let ownership = ItemOwnership::decode(&mut input)?;
            ServerEvent::GroundItemOwned { vid: ownership.vid, owner_name: ownership.name.to_text_lossy() }
        }
        header::AFFECT_ADD => {
            let affect = AffectAdd::decode(&mut input)?.elem;
            ServerEvent::AffectAdded { kind: affect.kind, apply_on: affect.apply_on, apply_value: affect.apply_value, duration_seconds: affect.duration }
        }
        header::AFFECT_REMOVE => {
            let removed = AffectRemove::decode(&mut input)?;
            ServerEvent::AffectRemoved { kind: removed.kind, apply_on: removed.apply_on }
        }
        header::DRAGON_SOUL_REFINE => {
            let answer = DragonSoulRefine::decode(&mut input)?;
            match DragonSoulRefineAnswer::from_wire(answer.sub_type, ItemPlace::from_wire(&answer.pos)) {
                Some(answer) => ServerEvent::DragonSoulRefined(answer),
                None => ServerEvent::Other { header: header::DRAGON_SOUL_REFINE, bytes },
            }
        }
        header::SHOP => match ShopNotice::decode(&bytes)? {
            Some(notice) => ServerEvent::ShopNoticed(notice),
            None => ServerEvent::Other { header: header::SHOP, bytes },
        },
        header::EXCHANGE => match TradeNotice::decode(&bytes)? {
            Some(notice) => ServerEvent::TradeNoticed(notice),
            None => ServerEvent::Other { header: header::EXCHANGE, bytes },
        },
        storage_header @ (header::SAFEBOX_SIZE | header::SAFEBOX_SET | header::SAFEBOX_DEL | header::SAFEBOX_WRONG_PASSWORD | header::MALL_OPEN | header::MALL_SET | header::MALL_DEL) => match StorageNotice::decode(storage_header, &bytes)? {
            Some(notice) => ServerEvent::StorageNoticed(notice),
            None => ServerEvent::Other { header: storage_header, bytes },
        },
        header::CHEST_DROP_INFO => ServerEvent::ChestContentsShown(ChestContents::decode(&bytes)?),
        party_header @ (header::PARTY_INVITE | header::PARTY_ADD | header::PARTY_UPDATE | header::PARTY_REMOVE | header::PARTY_PARAMETER | header::PARTY_LINK | header::PARTY_UNLINK) => match PartyNotice::decode(party_header, &bytes)? {
            Some(notice) => ServerEvent::PartyNoticed(notice),
            None => ServerEvent::Other { header: party_header, bytes },
        },
        header::QUICKSLOT_ADD => {
            let added = QuickslotAdd::decode(&mut input)?;
            match QuickSlotContent::from_wire(&added.slot) {
                Some(content) => ServerEvent::QuickSlotSet { position: added.pos, content },
                None => ServerEvent::QuickSlotCleared { position: added.pos },
            }
        }
        header::QUICKSLOT_DEL => ServerEvent::QuickSlotCleared { position: QuickslotDel::decode(&mut input)?.pos },
        header::QUICKSLOT_SWAP => {
            let swapped = QuickslotSwap::decode(&mut input)?;
            ServerEvent::QuickSlotsSwapped { first: swapped.pos, second: swapped.pos_to }
        }
        header::CHAT => {
            let head = Chat::decode(&mut input)?;
            // The text follows the fixed part up to the announced length and ends with a NUL byte.
            let text_bytes = &bytes[Chat::WIRE_SIZE.min(bytes.len())..];
            let text_bytes = text_bytes.strip_suffix(&[0]).unwrap_or(text_bytes);
            ServerEvent::Chat(ChatMessage { kind: head.kind, speaker_vid: head.id, text: String::from_utf8_lossy(text_bytes).into_owned() })
        }
        header::WHISPER => ServerEvent::Whispered(WhisperNotice::decode(&bytes)?),
        header::QUEST_INFO => ServerEvent::QuestChanged(QuestNotice::decode(&bytes)?),
        header::SCRIPT => ServerEvent::QuestTalked(QuestScript::decode(&bytes)?),
        other => ServerEvent::Other { header: other, bytes },
    })
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/core/events.rs"]
mod tests;
