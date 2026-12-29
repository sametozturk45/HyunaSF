//! The client's picture of the game world, built from what the server sends: who is around, where they are and
//! where they are walking, what lies on the ground, the played character's points, and the chat. Pure state: no network, no drawing, time is
//! handed in, so it can be tested and reused by bots.

use std::collections::{HashMap, VecDeque};

use glam::Vec2;
use hyunasf_client::events::{ItemPlace, ItemProperties, ServerEvent, SkillRank};
use hyunasf_client::session::PlayedCharacter;
use hyunasf_protocol::generated::constants::{ADD_CHARACTER_STATE_PARTY, CHAR_TYPE_MONSTER, CHAR_TYPE_NPC, CHAR_TYPE_PC, CHAR_TYPE_STONE, CHAR_TYPE_WARP, CHAT_TYPE_COMMAND, CHAT_TYPE_INFO, CHAT_TYPE_NOTICE, FUNC_ATTACK, FUNC_COMBO, FUNC_MOB_SKILL, FUNC_MOVE, FUNC_SKILL};
use hyunasf_assets::formats::motion::motion_names::{MotionName, motion_name};
use hyunasf_assets::formats::motion::player_motion_table::PlayerRace;

use super::dragon_soul::deck_of_affect;
use super::party::Party;
use super::emotions::{MEETING_DELAY_SECONDS, MEETING_DISTANCE, MeetingForEmotion, ShownEmotion, meeting_place, motions_for_two, shown_emotion};
use super::monster_elements::ElementStrengths;
use super::player_movement::run_speed;
use super::quest_log::QuestLog;
use super::quick_slots::QuickSlotTable;

/// Degrees per unit of the rotation byte of move packets.
pub const DEGREES_PER_ROTATION_UNIT: f32 = 5.0;
/// Pace assumed for a walk whose packet carries no duration, in centimetres per second.
const FALLBACK_MOVE_SPEED: f32 = 450.0;
/// Chat lines kept for display.
const MAXIMUM_CHAT_LINES: usize = 100;
/// How long the number of a hit floats over the one that was hit, in seconds.
pub const DAMAGE_NUMBER_SECONDS: f64 = 1.2;
/// The attack speed point at which an attack plays at its own pace.
pub const NORMAL_ATTACK_SPEED: u8 = 100;

/// Point types of the played character the client shows (`POINT_*`; indices into the points packet).
pub mod point_type {
    pub const LEVEL: u8 = 1;
    pub const EXPERIENCE: u8 = 3;
    pub const NEXT_EXPERIENCE: u8 = 4;
    pub const HIT_POINTS: u8 = 5;
    pub const MAXIMUM_HIT_POINTS: u8 = 6;
    pub const SPELL_POINTS: u8 = 7;
    pub const MAXIMUM_SPELL_POINTS: u8 = 8;
    pub const GOLD: u8 = 11;
    /// The four stats a character raises with stat points (`POINT_ST`, `POINT_HT`, `POINT_DX`, `POINT_IQ`).
    pub const STRENGTH: u8 = 12;
    pub const VITALITY: u8 = 13;
    pub const DEXTERITY: u8 = 14;
    pub const INTELLIGENCE: u8 = 15;
    pub const ATTACK_SPEED: u8 = 17;
    pub const MOVING_SPEED: u8 = 19;
    pub const DEFENCE_GRADE: u8 = 20;
    pub const CASTING_SPEED: u8 = 21;
    pub const MAGIC_ATTACK_GRADE: u8 = 22;
    pub const MAGIC_DEFENCE_GRADE: u8 = 23;
    /// What the worn items add to the reach of a bow (`POINT_BOW_DISTANCE`).
    pub const BOW_DISTANCE: u8 = 34;
    /// Stat points not spent yet (`POINT_STAT`).
    pub const STAT_POINTS: u8 = 26;
    /// Skill points not spent yet: for support skills (`POINT_SUB_SKILL`), for the job's skills (`POINT_SKILL`)
    /// and for the horse skills (`POINT_HORSE_SKILL`).
    pub const SUPPORT_SKILL_POINTS: u8 = 27;
    pub const SKILL_POINTS: u8 = 28;
    pub const HORSE_SKILL_POINTS: u8 = 113;
    /// What the party adds to the attack (`POINT_PARTY_ATT_GRADE`).
    pub const PARTY_ATTACK_GRADE: u8 = 91;
    /// What items and effects add to the attack (`POINT_ATT_GRADE_BONUS`).
    pub const ATTACK_GRADE_BONUS: u8 = 95;
    /// Won, the second currency (`POINT_CHEQUE`); one won is worth `YANG_PER_CHEQUE` yang.
    pub const CHEQUE: u8 = 145;
    /// Gaya (`POINT_GEM`), which only a trade shows so far.
    pub const GEM: u8 = 182;
}

/// How many 32 bit words the visible conditions of an actor take in the packets (`CAffectFlagContainer`).
pub const AFFECT_FLAG_WORD_COUNT: usize = 2;

/// Bit numbers of the visible conditions of an actor (`CInstanceBase::EAffectBits`).
pub mod affect_bit {
    /// The mark of a game master (`AFFECT_YMIR`), shown above the head.
    pub const GAME_MASTER: u32 = 0;
    /// A game master who made itself invisible (`AFFECT_INVISIBILITY`).
    pub const INVISIBLE: u32 = 1;
    /// The camouflage of a ninja (`AFFECT_EUNHYEONG`, skill 34).
    pub const CAMOUFLAGE: u32 = 18;
    /// The moments after standing up again, when nobody may attack (`AFFECT_REVIVE_INVISIBILITY`).
    pub const REVIVE_PROTECTION: u32 = 27;
}

/// The direction a character facing `degrees` looks along, in game world axes: 0 is +y, 90 is +x.
pub fn direction_of_facing(degrees: f32) -> Vec2 {
    let (sine, cosine) = degrees.to_radians().sin_cos();
    Vec2::new(sine, cosine)
}

/// The facing (0..360 degrees) of a character looking along `direction`; the inverse of [`direction_of_facing`].
pub fn facing_of_direction(direction: Vec2) -> f32 {
    direction.x.atan2(direction.y).to_degrees().rem_euclid(360.0)
}

/// What kind of thing an actor is (`CHAR_TYPE_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorKind {
    Monster,
    NonPlayer,
    Stone,
    Warp,
    Player,
    Other(u8),
}

impl ActorKind {
    /// Whether the client names it from its own table: the server describes players and NPCs only
    /// (`CPythonNetworkStream::RecvCharacterAdditionalInfo` and the append packets).
    pub fn is_named_by_client(self) -> bool {
        !matches!(self, Self::Player | Self::NonPlayer)
    }

    /// Whether the played character can fight it (players are left out until duels and wars exist).
    pub fn is_attackable(self) -> bool {
        matches!(self, Self::Monster | Self::Stone)
    }

    pub fn from_wire(kind: u8) -> Self {
        match u32::from(kind) {
            CHAR_TYPE_MONSTER => Self::Monster,
            CHAR_TYPE_NPC => Self::NonPlayer,
            CHAR_TYPE_STONE => Self::Stone,
            CHAR_TYPE_WARP => Self::Warp,
            CHAR_TYPE_PC => Self::Player,
            _ => Self::Other(kind),
        }
    }
}

/// A walk in progress: a straight line covered in a given time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActorMovement {
    pub from: Vec2,
    pub to: Vec2,
    pub started_at: f64,
    pub duration_seconds: f64,
}

impl ActorMovement {
    /// Where the walk is at `now`, and whether it has arrived.
    pub fn position_at(&self, now: f64) -> (Vec2, bool) {
        let progress = if self.duration_seconds <= 0.0 { 1.0 } else { ((now - self.started_at) / self.duration_seconds).clamp(0.0, 1.0) };
        (self.from.lerp(self.to, progress as f32), progress >= 1.0)
    }
}

/// Which attack an actor swings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttackMotion {
    /// Any of the actor's normal attacks (monsters; `FUNC_ATTACK`).
    Normal,
    /// The combo step with this motion number (players; the argument of `FUNC_COMBO`).
    Combo(u16),
    /// The skill motion with this motion number (players; the low bits of a `FUNC_SKILL` function).
    Skill(u16),
}

/// The bits of a skill motion's argument that say how often its repeated part is gone through, and the bit of a skill
/// during which the character walks on (`CActorInstance::__OnUseSkill`).
pub const SKILL_PASS_COUNT_MASK: u8 = 0x0f;
pub const SKILL_MOVING_FLAG: u8 = 1 << 4;

/// The latest attack an actor started. `sequence` grows with every attack, so whoever animates the actor can
/// tell a new swing from the one it already plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttackCue {
    pub motion: AttackMotion,
    pub sequence: u32,
    /// How often the actor goes through the repeated part of the motion; 0 leaves it to the motion.
    pub pass_count: u8,
}

/// The latest emotion an actor started to show. `sequence` grows with every emotion, so whoever animates
/// the actor can tell a new one from the one it already plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmotionCue {
    pub motion_name: MotionName,
    pub sequence: u32,
}

/// Anything the server shows in the world: players, monsters, NPCs, stones.
#[derive(Debug, Clone, PartialEq)]
pub struct Actor {
    pub vid: u32,
    pub kind: ActorKind,
    /// 0..8 for players (job and gender), the monster / NPC vnum otherwise.
    pub race: u32,
    /// Empty until the server describes the actor (monsters are named by the client's own tables).
    pub name: String,
    pub level: u32,
    /// Equipment looks: body, weapon, head, hair, sash.
    pub parts: [u32; 5],
    /// Mob number of the animal the actor rides; 0 on foot.
    pub mount_vnum: u32,
    /// Game world position in centimetres.
    pub position: Vec2,
    pub facing_degrees: f32,
    pub movement: Option<ActorMovement>,
    /// It walks when it moves; everybody runs until the server says otherwise (`m_isWalking`).
    pub walks: bool,
    /// 100 is the normal pace.
    pub moving_speed: u8,
    /// 100 is the normal pace.
    pub attack_speed: u8,
    pub is_dead: bool,
    pub attack_cue: Option<AttackCue>,
    pub emotion_cue: Option<EmotionCue>,
    /// How many hits that hurt the actor has taken while in sight (each one makes it flinch).
    pub hit_sequence: u32,
    /// The lasting conditions everybody can see on the actor, one bit each (`dwAffectFlag`; bit numbers in
    /// [`affect_bit`]).
    pub affect_flags: [u32; AFFECT_FLAG_WORD_COUNT],
    /// It is in a party, whichever (`ADD_CHARACTER_STATE_PARTY`).
    pub is_in_party: bool,
    /// Whom the actor aims at, in the order its shots go to them.
    pub flight_targets: VecDeque<FlightTarget>,
}

/// What an actor's motion sends its flying objects to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlightTarget {
    /// 0 for a shot at a place.
    pub vid: u32,
    /// Where the target was when it was named (game world, centimetres).
    pub position: Vec2,
}

/// The most targets kept for one actor; a flying skill names a handful.
const FLIGHT_TARGET_LIMIT: usize = 16;

impl Actor {
    /// The target of the next object the actor sends flying. The last one stays for the shots after it, as in the
    /// old client (`m_kFlyTarget`, `m_kQue_kFlyTarget`).
    fn take_flight_target(&mut self) -> Option<FlightTarget> {
        if self.flight_targets.len() > 1 { self.flight_targets.pop_front() } else { self.flight_targets.front().copied() }
    }

    /// Whom or what the actor aims at now.
    pub fn flight_target(&self) -> Option<FlightTarget> {
        self.flight_targets.front().copied()
    }

    /// Notes that the actor starts swinging `motion`; `pass_count` as in [`AttackCue`].
    fn begin_attack(&mut self, motion: AttackMotion, pass_count: u8) {
        let sequence = self.attack_cue.map_or(1, |cue| cue.sequence.wrapping_add(1));
        self.attack_cue = Some(AttackCue { motion, sequence, pass_count });
    }

    /// Notes that the actor starts showing the emotion with the motion `motion_name`.
    fn begin_emotion(&mut self, motion_name: MotionName) {
        let sequence = self.emotion_cue.map_or(1, |cue| cue.sequence.wrapping_add(1));
        self.emotion_cue = Some(EmotionCue { motion_name, sequence });
    }

    pub fn is_moving(&self) -> bool {
        self.movement.is_some()
    }

    /// Walks on to where the actor is at `now`.
    pub fn advance_walk(&mut self, now: f64) {
        if let Some(movement) = self.movement {
            let (position, arrived) = movement.position_at(now);
            self.position = position;
            if arrived {
                self.movement = None;
            }
        }
    }

    pub fn is_riding(&self) -> bool {
        self.mount_vnum != 0
    }

    /// Whether the condition with this bit number ([`affect_bit`]) is on the actor.
    pub fn has_affect(&self, bit: u32) -> bool {
        let (word, bit_in_word) = ((bit / u32::BITS) as usize, bit % u32::BITS);
        self.affect_flags.get(word).is_some_and(|flags| flags & (1 << bit_in_word) != 0)
    }
}

/// The played character's numbers shown on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlayerStatus {
    pub level: i64,
    pub experience: i64,
    pub next_experience: i64,
    pub hit_points: i64,
    pub maximum_hit_points: i64,
    pub spell_points: i64,
    pub maximum_spell_points: i64,
    pub gold: i64,
    /// Won (`POINT_CHEQUE`).
    pub cheque: i64,
    /// Gaya (`POINT_GEM`).
    pub gem: i64,
    pub moving_speed: i64,
    pub attack_speed: i64,
    pub strength: i64,
    pub vitality: i64,
    pub dexterity: i64,
    pub intelligence: i64,
    /// Stat points not spent yet.
    pub stat_points: i64,
    pub defence_grade: i64,
    pub casting_speed: i64,
    pub magic_attack_grade: i64,
    pub magic_defence_grade: i64,
    pub party_attack_grade: i64,
    pub attack_grade_bonus: i64,
    /// What the worn items add to the reach of a bow.
    pub bow_distance: i64,
    /// Skill points not spent yet, by what they can be spent on.
    pub skill_points: i64,
    pub support_skill_points: i64,
    pub horse_skill_points: i64,
}

impl PlayerStatus {
    fn set(&mut self, kind: u8, value: i64) {
        let field = match kind {
            point_type::LEVEL => &mut self.level,
            point_type::EXPERIENCE => &mut self.experience,
            point_type::NEXT_EXPERIENCE => &mut self.next_experience,
            point_type::HIT_POINTS => &mut self.hit_points,
            point_type::MAXIMUM_HIT_POINTS => &mut self.maximum_hit_points,
            point_type::SPELL_POINTS => &mut self.spell_points,
            point_type::MAXIMUM_SPELL_POINTS => &mut self.maximum_spell_points,
            point_type::GOLD => &mut self.gold,
            point_type::CHEQUE => &mut self.cheque,
            point_type::GEM => &mut self.gem,
            point_type::MOVING_SPEED => &mut self.moving_speed,
            point_type::ATTACK_SPEED => &mut self.attack_speed,
            point_type::STRENGTH => &mut self.strength,
            point_type::VITALITY => &mut self.vitality,
            point_type::DEXTERITY => &mut self.dexterity,
            point_type::INTELLIGENCE => &mut self.intelligence,
            point_type::STAT_POINTS => &mut self.stat_points,
            point_type::DEFENCE_GRADE => &mut self.defence_grade,
            point_type::CASTING_SPEED => &mut self.casting_speed,
            point_type::MAGIC_ATTACK_GRADE => &mut self.magic_attack_grade,
            point_type::MAGIC_DEFENCE_GRADE => &mut self.magic_defence_grade,
            point_type::PARTY_ATTACK_GRADE => &mut self.party_attack_grade,
            point_type::ATTACK_GRADE_BONUS => &mut self.attack_grade_bonus,
            point_type::BOW_DISTANCE => &mut self.bow_distance,
            point_type::SKILL_POINTS => &mut self.skill_points,
            point_type::SUPPORT_SKILL_POINTS => &mut self.support_skill_points,
            point_type::HORSE_SKILL_POINTS => &mut self.horse_skill_points,
            _ => return,
        };
        *field = value;
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChatLine {
    /// `CHAT_TYPE_*`.
    pub kind: u8,
    pub text: String,
    pub received_at: f64,
}

/// What the server writes into an NPC's name where the name of the client's own table belongs (`@NPCNAME@`).
pub const NPC_NAME_PLACEHOLDER: &str = "@NPCNAME@";
/// The race whose NPCs keep the name the server gives them (`dwRace != 65000`).
pub const SERVER_NAMED_NPC_RACE: u32 = 65000;

/// The name an NPC is shown with: the server names NPCs in its own language, so the client puts the name of its
/// own table (`table_name`, in the client's language) in its place, as the old client built for several languages
/// does (`RecvCharacterAdditionalInfo`, `__BL_MULTI_LANGUAGE__`). Where the server's name holds
/// [`NPC_NAME_PLACEHOLDER`], only that part is replaced. An NPC the table does not name keeps the server's name.
pub fn translated_npc_name(server_name: &str, race: u32, table_name: Option<&str>) -> String {
    match table_name {
        Some(table_name) if server_name.contains(NPC_NAME_PLACEHOLDER) => server_name.replacen(NPC_NAME_PLACEHOLDER, table_name, 1),
        Some(table_name) if race != SERVER_NAMED_NPC_RACE => table_name.to_owned(),
        _ => server_name.to_owned(),
    }
}

/// What the server told about the health of the selected one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetHealth {
    /// 0..=100.
    pub percent: u8,
    /// How many hit points it has left and how many it has when unhurt.
    pub hit_points: i32,
    pub maximum_hit_points: i32,
}

/// Whom the played character has selected, and what the server told about its health.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetStatus {
    pub vid: u32,
    /// `None` until the server answers (it answers for monsters and stones only).
    pub health: Option<TargetHealth>,
    /// How strong it is in every element; all zero until the server answers.
    pub elements: ElementStrengths,
}

impl TargetStatus {
    /// How much of its health the selected one has left, 0..=100, once the server has told.
    pub fn hit_points_percent(&self) -> Option<u8> {
        self.health.map(|health| health.percent)
    }
}

/// The number of one hit, floating where the victim stood.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DamageNumber {
    pub victim_vid: u32,
    /// Zero is a miss.
    pub amount: i32,
    /// `DAMAGE_FLAG_*` bits.
    pub flag: u8,
    pub position: Vec2,
    pub shown_at: f64,
}

/// An item lying on the ground.
#[derive(Debug, Clone, PartialEq)]
pub struct GroundItem {
    pub vid: u32,
    /// The item's vnum; [`MONEY_VNUM`] for a heap of gold.
    pub vnum: u32,
    /// Game world position in centimetres.
    pub position: Vec2,
    /// Who alone may pick it up for now; empty when anybody may.
    pub owner_name: String,
    /// When the item came into sight (seconds on the world's clock); it falls to the ground from then.
    pub appeared_at: f64,
}

/// The vnum the server uses for gold lying on the ground (`VNUM_MONEY`).
pub const MONEY_VNUM: u32 = 1;

/// An item the played character carries or wears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnedItem {
    pub place: ItemPlace,
    pub vnum: u32,
    pub properties: ItemProperties,
}

#[derive(Debug, Default)]
pub struct WorldState {
    actors: HashMap<u32, Actor>,
    player: Option<PlayedCharacter>,
    /// How far every skill is trained, by vnum (see [`Self::skill_rank`]).
    skill_ranks: Vec<SkillRank>,
    pub status: PlayerStatus,
    chat_lines: VecDeque<ChatLine>,
    /// Goes up with every new line, and never back (not even for another character).
    chat_revision: u64,
    target: Option<TargetStatus>,
    damage_numbers: VecDeque<DamageNumber>,
    ground_items: HashMap<u32, GroundItem>,
    owned_items: HashMap<ItemPlace, OwnedItem>,
    /// Goes up with every change of the owned items, and never back (not even for another character).
    owned_items_revision: u64,
    /// The places of the items that arrived as new ones and that nobody has asked for yet
    /// ([`Self::take_new_item_places`]).
    new_item_places: Vec<ItemPlace>,
    /// What the slots of the quick slot bar point at.
    quick_slots: QuickSlotTable,
    /// The quests of the played character's quest list.
    quests: QuestLog,
    /// The deck of dragon stones that is at work, counted from 0 (see [`Self::active_stone_deck`]).
    active_stone_deck: Option<usize>,
    /// The emotions for two that were announced and are not shown yet (see [`Self::advance_meetings`]).
    meetings_for_emotion: Vec<MeetingForEmotion>,
    /// The party of the played character.
    party: Party,
}

/// Whether an actor with these `ADD_CHARACTER_STATE_*` bits is in a party.
fn shows_party(state_flag: u8) -> bool {
    u32::from(state_flag) & ADD_CHARACTER_STATE_PARTY != 0
}

impl WorldState {
    /// Starts the world of a freshly selected character: nothing is around yet.
    pub fn begin(&mut self, player: PlayedCharacter) {
        // The server tells the new character's items anew; whoever shows items has to notice that the old ones are gone.
        *self = Self { player: Some(player), owned_items_revision: self.owned_items_revision + 1, chat_revision: self.chat_revision + 1, ..Self::default() };
    }

    /// The skill group the played character has taken: 0 is none, 1 and 2 are the job's two schools.
    pub fn skill_group(&self) -> u8 {
        self.player.as_ref().map_or(0, |player| player.skill_group)
    }

    /// How far the played character has trained the skill `vnum`; untrained when the server said nothing of it.
    pub fn skill_rank(&self, vnum: u32) -> SkillRank {
        self.skill_ranks.get(vnum as usize).copied().unwrap_or_default()
    }

    /// The party of the played character; without members while it is in none.
    pub fn party(&self) -> &Party {
        &self.party
    }

    pub fn player(&self) -> Option<&PlayedCharacter> {
        self.player.as_ref()
    }

    pub fn player_vid(&self) -> Option<u32> {
        self.player.as_ref().map(|player| player.vid)
    }

    pub fn actors(&self) -> impl Iterator<Item = &Actor> {
        self.actors.values()
    }

    pub fn actor(&self, vid: u32) -> Option<&Actor> {
        self.actors.get(&vid)
    }

    pub fn actor_count(&self) -> usize {
        self.actors.len()
    }

    pub fn chat_lines(&self) -> impl DoubleEndedIterator<Item = &ChatLine> + Clone {
        self.chat_lines.iter()
    }

    /// A number that is another one whenever [`Self::chat_lines`] gives other lines than before.
    pub fn chat_revision(&self) -> u64 {
        self.chat_revision
    }

    pub fn target(&self) -> Option<TargetStatus> {
        self.target
    }

    pub fn ground_items(&self) -> impl Iterator<Item = &GroundItem> {
        self.ground_items.values()
    }

    pub fn ground_item(&self, vid: u32) -> Option<&GroundItem> {
        self.ground_items.get(&vid)
    }

    /// The items the played character carries and wears, in no particular order.
    pub fn owned_items(&self) -> impl Iterator<Item = &OwnedItem> {
        self.owned_items.values()
    }

    /// The deck of dragon stones that is at work: the server says so with an effect on the character.
    pub fn active_stone_deck(&self) -> Option<usize> {
        self.active_stone_deck
    }

    /// The quests of the played character's quest list.
    pub fn quests(&self) -> &QuestLog {
        &self.quests
    }

    /// What the slots of the played character's quick slot bar point at.
    pub fn quick_slots(&self) -> &QuickSlotTable {
        &self.quick_slots
    }

    /// Where items arrived that are new to the character, since the last call.
    pub fn take_new_item_places(&mut self) -> Vec<ItemPlace> {
        std::mem::take(&mut self.new_item_places)
    }

    pub fn owned_item(&self, place: ItemPlace) -> Option<&OwnedItem> {
        self.owned_items.get(&place)
    }

    /// A number that differs whenever the owned items differ from what they were: screens showing them compare it
    /// instead of the items.
    pub fn owned_items_revision(&self) -> u64 {
        self.owned_items_revision
    }

    /// Whether the played character may pick `item` up: nobody owns it, or the character does
    /// (`CPythonPlayer::SendClickItemPacket`; sharing inside a party comes with parties).
    pub fn can_pick_up(&self, item: &GroundItem) -> bool {
        item.owner_name.is_empty() || self.player.as_ref().is_some_and(|player| player.name == item.owner_name)
    }

    /// The ground item nearest to `position` within `maximum_distance` centimetres, whoever owns it
    /// (`CPythonItem::GetCloseItem`).
    pub fn nearest_ground_item(&self, position: Vec2, maximum_distance: f32) -> Option<&GroundItem> {
        let within_reach = self.ground_items.values().filter(|item| item.position.distance(position) <= maximum_distance);
        within_reach.min_by(|first, second| first.position.distance(position).total_cmp(&second.position.distance(position)))
    }

    /// Gives the actor `vid` the name the client's own table has for it.
    pub fn name_actor(&mut self, vid: u32, name: &str) {
        if let Some(actor) = self.actors.get_mut(&vid) {
            actor.name = name.to_string();
        }
    }

    /// Adds a line of the client's own to the chat (what the old client shows as an information line).
    pub fn add_notice(&mut self, text: String, now: f64) {
        self.push_chat_line(ChatLine { kind: CHAT_TYPE_INFO as u8, text, received_at: now });
    }

    /// Adds a line that draws attention to something (`CHAT_TYPE_NOTICE`): a whisper came.
    pub fn add_announcement(&mut self, text: String, now: f64) {
        self.push_chat_line(ChatLine { kind: CHAT_TYPE_NOTICE as u8, text, received_at: now });
    }

    fn push_chat_line(&mut self, line: ChatLine) {
        if self.chat_lines.len() == MAXIMUM_CHAT_LINES {
            self.chat_lines.pop_front();
        }
        self.chat_lines.push_back(line);
        self.chat_revision += 1;
    }

    /// The played character's own actor.
    pub fn player_actor(&self) -> Option<&Actor> {
        self.actors.get(&self.player_vid()?)
    }

    /// Selects `vid` (`None`: nobody). Selecting the same one again keeps what is known about its health.
    pub fn select_target(&mut self, vid: Option<u32>) {
        if self.target.map(|target| target.vid) != vid {
            self.target = vid.map(|vid| TargetStatus { vid, health: None, elements: ElementStrengths::default() });
        }
    }

    /// The numbers of the recent hits, oldest first.
    pub fn damage_numbers(&self) -> impl Iterator<Item = &DamageNumber> {
        self.damage_numbers.iter()
    }

    /// The played character starts swinging `motion` (its attacks are decided by the client, like its steps);
    /// `pass_count` as in [`AttackCue`].
    pub fn begin_player_attack(&mut self, motion: AttackMotion, pass_count: u8) {
        if let Some(actor) = self.player.as_ref().and_then(|player| self.actors.get_mut(&player.vid)) {
            actor.begin_attack(motion, pass_count);
        }
    }

    /// Puts the played character's own actor where the client's movement has it (the client decides its own
    /// position; the server only relays it).
    pub fn place_player_actor(&mut self, position: Vec2, facing_degrees: f32, is_moving: bool) {
        let Some(actor) = self.player.as_ref().and_then(|player| self.actors.get_mut(&player.vid)) else {
            return;
        };
        actor.position = position;
        actor.facing_degrees = facing_degrees;
        // A zero length walk marks the actor as moving for whoever animates it.
        actor.movement = is_moving.then_some(ActorMovement { from: position, to: position, started_at: 0.0, duration_seconds: f64::INFINITY });
    }

    /// The actor `shooter_vid` aims at `target`, or at it too (`is_further`) after the ones it aims at already.
    pub fn aim_flight(&mut self, shooter_vid: u32, target: FlightTarget, is_further: bool) {
        let Some(shooter) = self.actors.get_mut(&shooter_vid) else { return };
        if !is_further {
            shooter.flight_targets.clear();
        }
        if shooter.flight_targets.len() < FLIGHT_TARGET_LIMIT {
            shooter.flight_targets.push_back(target);
        }
    }

    /// Whom the object goes to that the actor `shooter_vid` sends flying now; `None` when it aims at nobody.
    pub fn take_flight_target(&mut self, shooter_vid: u32) -> Option<FlightTarget> {
        self.actors.get_mut(&shooter_vid)?.take_flight_target()
    }

    /// Takes one server event in at time `now` (seconds on any steady clock).
    pub fn apply(&mut self, event: ServerEvent, now: f64) {
        match event {
            ServerEvent::CharacterAdded(added) => {
                // A player who is in sight already appears anew when it mounts, dismounts or changes its mount: it
                // goes on with what it is doing, and how it looks stays until its description follows. Only one who
                // stands is put where the server has it: one who walks is still on its way there.
                if let Some(actor) = self.actors.get_mut(&added.vid).filter(|actor| actor.kind == ActorKind::Player && actor.race == added.race_num) {
                    if !actor.is_moving() {
                        actor.position = Vec2::new(added.x as f32, added.y as f32);
                    }
                    actor.moving_speed = added.moving_speed;
                    actor.attack_speed = added.attack_speed;
                    actor.affect_flags = added.affect_flag;
                    actor.is_in_party = shows_party(added.state_flag);
                    return;
                }
                let actor = Actor {
                    vid: added.vid,
                    kind: ActorKind::from_wire(added.kind),
                    race: added.race_num,
                    name: String::new(),
                    level: 0,
                    parts: [0; 5],
                    mount_vnum: 0,
                    position: Vec2::new(added.x as f32, added.y as f32),
                    facing_degrees: added.angle.rem_euclid(360.0),
                    movement: None,
                    walks: false,
                    moving_speed: added.moving_speed,
                    attack_speed: added.attack_speed,
                    is_dead: false,
                    attack_cue: None,
                    emotion_cue: None,
                    hit_sequence: 0,
                    affect_flags: added.affect_flag,
                    is_in_party: shows_party(added.state_flag),
                    flight_targets: VecDeque::new(),
                };
                self.actors.insert(added.vid, actor);
            }
            ServerEvent::CharacterDescribed(description) => {
                if let Some(actor) = self.actors.get_mut(&description.vid) {
                    actor.name = description.name.to_text_lossy();
                    actor.level = description.level;
                    actor.parts = description.part;
                    actor.mount_vnum = description.mount_vnum;
                }
            }
            ServerEvent::CharacterUpdated(update) => {
                if let Some(actor) = self.actors.get_mut(&update.vid) {
                    actor.parts = update.part;
                    actor.mount_vnum = update.mount_vnum;
                    actor.moving_speed = update.moving_speed;
                    actor.attack_speed = update.attack_speed;
                    actor.affect_flags = update.affect_flag;
                    actor.is_in_party = shows_party(update.state_flag);
                }
            }
            ServerEvent::PartyNoticed(notice) => self.party.apply(&notice, self.player_vid()),
            ServerEvent::WalkModeChanged { vid, walks } => {
                if let Some(actor) = self.actors.get_mut(&vid) {
                    actor.walks = walks;
                }
            }
            ServerEvent::CharacterRemoved { vid } => {
                self.actors.remove(&vid);
                self.meetings_for_emotion.retain(|meeting| !meeting.involves(vid));
                if self.target.is_some_and(|target| target.vid == vid) {
                    self.target = None;
                }
            }
            ServerEvent::CharacterMoved(movement) => {
                // The played character moves by the client's own hand. Whoever is meeting somebody for an emotion
                // listens to nothing else until the emotion is shown (`CInstanceBase::__IsEnableTCPProcess`).
                if Some(movement.vid) == self.player_vid() || self.is_meeting_for_emotion(movement.vid) {
                    return;
                }
                if let Some(actor) = self.actors.get_mut(&movement.vid) {
                    let destination = Vec2::new(movement.x as f32, movement.y as f32);
                    actor.facing_degrees = f32::from(movement.rot) * DEGREES_PER_ROTATION_UNIT;
                    let function = u32::from(movement.func);
                    if function == FUNC_MOVE {
                        let duration_seconds = if movement.duration > 0 { f64::from(movement.duration) / 1000.0 } else { f64::from(actor.position.distance(destination) / FALLBACK_MOVE_SPEED) };
                        actor.movement = Some(ActorMovement { from: actor.position, to: destination, started_at: now, duration_seconds });
                    } else {
                        actor.position = destination;
                        actor.movement = None;
                        // An attack is a move packet too: the actor stands at the place and swings.
                        match function {
                            FUNC_COMBO => actor.begin_attack(AttackMotion::Combo(u16::from(movement.arg)), 0),
                            FUNC_ATTACK | FUNC_MOB_SKILL => actor.begin_attack(AttackMotion::Normal, 0),
                            // A player's skill: the function carries the skill's motion in its low bits, the argument how often
                            // its repeated part is gone through.
                            function if function & FUNC_SKILL != 0 => actor.begin_attack(AttackMotion::Skill(motion_name::SKILL + (function & !FUNC_SKILL) as u16), movement.arg & SKILL_PASS_COUNT_MASK),
                            _ => {}
                        }
                    }
                }
            }
            ServerEvent::Died { vid } => {
                if let Some(actor) = self.actors.get_mut(&vid) {
                    actor.is_dead = true;
                    actor.movement = None;
                }
                // Nothing is left of a dead one's health; how much it had stays as it was told.
                if let Some(target) = self.target.as_mut().filter(|target| target.vid == vid) {
                    let maximum_hit_points = target.health.map_or(0, |health| health.maximum_hit_points);
                    target.health = Some(TargetHealth { percent: 0, hit_points: 0, maximum_hit_points });
                }
            }
            ServerEvent::Damaged { vid, flag, damage } => {
                if let Some(actor) = self.actors.get_mut(&vid) {
                    if damage > 0 {
                        actor.hit_sequence = actor.hit_sequence.wrapping_add(1);
                    }
                    self.damage_numbers.push_back(DamageNumber { victim_vid: vid, amount: damage, flag, position: actor.position, shown_at: now });
                }
            }
            ServerEvent::FlightAimed { shooter_vid, target_vid, x, y, is_further } => self.aim_flight(shooter_vid, FlightTarget { vid: target_vid, position: Vec2::new(x as f32, y as f32) }, is_further),
            ServerEvent::TargetUpdated { vid, hit_points_percent, hit_points, maximum_hit_points, elements } => {
                if let Some(target) = self.target.as_mut().filter(|target| target.vid == vid) {
                    target.health = Some(TargetHealth { percent: hit_points_percent, hit_points, maximum_hit_points });
                    target.elements = elements;
                }
            }
            // Commands are not talk. The ones this client acts on: a character shows an emotion alone
            // (`CInstanceBase::ActEmotion`) or with another one (`ActDualEmotion`); the others are for the old
            // client's interface (closing its windows and the like).
            ServerEvent::Chat(message) if u32::from(message.kind) == CHAT_TYPE_COMMAND => match shown_emotion(&message.text) {
                Some(ShownEmotion::Alone { vid, motion_name }) => {
                    if let Some(actor) = self.actors.get_mut(&vid) {
                        actor.begin_emotion(motion_name);
                    }
                }
                Some(ShownEmotion::ForTwo { index, vid, partner_vid }) => self.begin_meeting_for_emotion(index, vid, partner_vid, now),
                None => {}
            },
            ServerEvent::Chat(message) => self.push_chat_line(ChatLine { kind: message.kind, text: message.text, received_at: now }),
            ServerEvent::GroundItemAdded { vid, vnum, x, y } => {
                self.ground_items.insert(vid, GroundItem { vid, vnum, position: Vec2::new(x as f32, y as f32), owner_name: String::new(), appeared_at: now });
            }
            ServerEvent::GroundItemRemoved { vid } => {
                self.ground_items.remove(&vid);
            }
            ServerEvent::ItemPlaced { place, vnum, properties, is_new } => {
                self.owned_items.insert(place, OwnedItem { place, vnum, properties });
                if is_new {
                    self.new_item_places.push(place);
                }
                self.owned_items_revision += 1;
            }
            ServerEvent::ItemRemoved { place } => {
                if self.owned_items.remove(&place).is_some() {
                    self.owned_items_revision += 1;
                }
            }
            ServerEvent::ItemChanged { place, properties } => {
                // A change of an item the client was never told about has nothing to change.
                if let Some(item) = self.owned_items.get_mut(&place).filter(|item| item.properties != properties) {
                    item.properties = properties;
                    self.owned_items_revision += 1;
                }
            }
            ServerEvent::GroundItemOwned { vid, owner_name } => {
                if let Some(item) = self.ground_items.get_mut(&vid) {
                    item.owner_name = owner_name;
                }
            }
            ServerEvent::AffectAdded { kind, .. } => self.active_stone_deck = deck_of_affect(kind).or(self.active_stone_deck),
            ServerEvent::AffectRemoved { kind, .. } => {
                // The deck that begins to work may be told before the one that stops.
                if deck_of_affect(kind).is_some_and(|deck| self.active_stone_deck == Some(deck)) {
                    self.active_stone_deck = None;
                }
            }
            ServerEvent::QuestChanged(notice) => self.quests.apply(notice, now),
            ServerEvent::SkillRanks(skill_ranks) => self.skill_ranks = skill_ranks,
            ServerEvent::QuickSlotSet { position, content } => {
                self.quick_slots.set(position, Some(content));
            }
            ServerEvent::QuickSlotCleared { position } => {
                self.quick_slots.set(position, None);
            }
            ServerEvent::QuickSlotsSwapped { first, second } => {
                self.quick_slots.swap(first, second);
            }
            ServerEvent::SkillGroupChanged(skill_group) => {
                if let Some(player) = &mut self.player {
                    player.skill_group = skill_group;
                }
            }
            ServerEvent::PlayerPoints(points) => {
                for (kind, value) in points.points.iter().enumerate() {
                    self.status.set(kind as u8, *value);
                }
            }
            ServerEvent::PointChanged { vid, kind, value } if Some(vid) == self.player_vid() => self.status.set(kind, value),
            _ => {}
        }
    }

    /// Whether `vid` is on its way to show an emotion for two, or waited for by the one who is: until the emotion
    /// is shown neither walks by itself (`CInstanceBase::__DisableChangingTCPState`).
    pub fn is_meeting_for_emotion(&self, vid: u32) -> bool {
        self.meetings_for_emotion.iter().any(|meeting| meeting.involves(vid))
    }

    /// The server announced that `asker_vid` shows the emotion for two with the number `index` with
    /// `partner_vid` (`CInstanceBase::ActDualEmotion`): both stop, and a moment later the asker walks up to its
    /// partner ([`Self::advance_meetings`]). Nothing happens when one of them is not in sight, is no player or is
    /// meeting somebody already.
    fn begin_meeting_for_emotion(&mut self, index: u8, asker_vid: u32, partner_vid: u32, now: f64) {
        let Some(motions) = motions_for_two(index) else { return };
        let is_free = |vid: u32| !self.is_meeting_for_emotion(vid) && self.actors.get(&vid).is_some_and(|actor| !actor.is_dead && PlayerRace::from_vnum(actor.race).is_some());
        if asker_vid == partner_vid || !is_free(asker_vid) || !is_free(partner_vid) {
            return;
        }
        let place = meeting_place(self.actors[&asker_vid].position, self.actors[&partner_vid].position);
        for vid in [asker_vid, partner_vid] {
            if let Some(actor) = self.actors.get_mut(&vid) {
                actor.movement = None;
            }
        }
        self.meetings_for_emotion.push(MeetingForEmotion { motions, asker_vid, partner_vid, place, starts_at: now + MEETING_DELAY_SECONDS, is_walking: false });
    }

    /// Leads those who asked for an emotion for two to their partners, and shows the emotion of those who have
    /// arrived (`FUNC_EMOTION` of `CInstanceBase::StateProcess`): an asker further than [`MEETING_DISTANCE`] from
    /// its place runs there first. A meeting ends without the emotion when one of the two is gone or dead.
    fn advance_meetings(&mut self, now: f64) {
        let mut meetings = std::mem::take(&mut self.meetings_for_emotion);
        meetings.retain_mut(|meeting| {
            let is_there = |vid: u32| self.actors.get(&vid).is_some_and(|actor| !actor.is_dead);
            if !is_there(meeting.asker_vid) || !is_there(meeting.partner_vid) {
                return false;
            }
            if now < meeting.starts_at {
                return true;
            }
            let Some(asker) = self.actors.get_mut(&meeting.asker_vid) else { return false };
            if let Some(walk) = asker.movement.filter(|_| meeting.is_walking) {
                let (position, arrived) = walk.position_at(now);
                asker.position = position;
                if !arrived {
                    return true;
                }
            } else if !meeting.is_walking && asker.position.distance(meeting.place) > MEETING_DISTANCE {
                let duration_seconds = f64::from(asker.position.distance(meeting.place) / run_speed(f32::from(asker.moving_speed)));
                asker.facing_degrees = facing_of_direction(meeting.place - asker.position);
                asker.movement = Some(ActorMovement { from: asker.position, to: meeting.place, started_at: now, duration_seconds });
                meeting.is_walking = true;
                return true;
            }
            self.show_emotion_for_two(meeting);
            false
        });
        self.meetings_for_emotion = meetings;
    }

    /// The asker of `meeting` stands at its place: the two turn to each other and each plays its part, the motion
    /// made for the other one's job (`CInstanceBase::__ProcessFunctionEmotion`).
    fn show_emotion_for_two(&mut self, meeting: &MeetingForEmotion) {
        let race_and_position = |vid: u32| self.actors.get(&vid).and_then(|actor| Some((PlayerRace::from_vnum(actor.race)?, actor.position)));
        let (Some((asker_race, _)), Some((partner_race, partner_position))) = (race_and_position(meeting.asker_vid), race_and_position(meeting.partner_vid)) else {
            return;
        };
        let parts = [
            (meeting.asker_vid, meeting.place, partner_position, meeting.motions.of_asker(partner_race)),
            (meeting.partner_vid, partner_position, meeting.place, meeting.motions.of_partner(asker_race)),
        ];
        for (vid, position, other_position, motion_name) in parts {
            if let Some(actor) = self.actors.get_mut(&vid) {
                actor.position = position;
                actor.movement = None;
                // Two on the same spot keep looking where they looked.
                if other_position != position {
                    actor.facing_degrees = facing_of_direction(other_position - position);
                }
                actor.begin_emotion(motion_name);
            }
        }
    }

    /// Moves every walking actor to where it is at `now` and forgets the hit numbers that have floated away.
    pub fn advance(&mut self, now: f64) {
        self.advance_meetings(now);
        while self.damage_numbers.front().is_some_and(|number| now - number.shown_at > DAMAGE_NUMBER_SECONDS) {
            self.damage_numbers.pop_front();
        }
        let player_vid = self.player_vid();
        self.actors.values_mut().filter(|actor| Some(actor.vid) != player_vid).for_each(|actor| actor.advance_walk(now));
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/world_state.rs"]
mod tests;
