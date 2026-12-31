//! What a player character looks like: from the five part numbers the server sends to the model files to draw.
//! Port of the data decisions of `CInstanceBase::SetArmor` / `SetHair` / `SetWeapon` / `SetAcce` / `RefreshState`
//! (`UserInterface/InstanceBase.cpp`), `CActorInstance::SetShape` / `SetHair` (`GameLib/ActorInstanceData.cpp`) and
//! `CActorInstance::AttachWeapon` / `AttachAcce` (`GameLib/ActorInstanceAttach.cpp`). Nothing here loads a model:
//! the functions are pure and answer with pack paths, bone names and a motion mode.
//!
//! The server's part array (`awPart`, `CHR_EQUIPPART_*` in `UserInterface/Packet.h`) is [`CharacterParts`]:
//!
//! | index | part   | value                                   | resolved by                                         |
//! |-------|--------|-----------------------------------------|-----------------------------------------------------|
//! | 0     | armor  | item vnum, or a bare shape number       | [`resolve_body`]: item value 3 -> `ShapeIndex` of the race |
//! | 1     | weapon | item vnum                               | [`resolve_weapon`]: `item_list.txt` model + hand bone |
//! | 2     | head   | never drawn by the client               | -                                                   |
//! | 3     | hair   | `HairIndex` of the race, as is          | [`resolve_hair`]                                    |
//! | 4     | sash   | item vnum (+500 = with the "back" effect) | [`resolve_sash`]                                  |
//!
//! Rules that are easy to get wrong (all checked against the source):
//!
//! * **Armor**: the client runs with `constInfo.ARMOR_SPECULAR_ENABLE = 1`, so the armor part is an item vnum and the
//!   shape is the item's value 3 (`__ArmorVnumToShape`). The values 0 and 1, and any value that is not an item, are
//!   used as the shape number directly. A shape the race does not have falls back to the race's base model.
//! * **Hair**: the part value is the `HairIndex` itself (`CRaceData::FindHair`); the hair model shares the body's
//!   skeleton (`SetModelInstance(PART_HAIR, PART_HAIR, 0, PART_MAIN)`).
//! * **Weapon**: the hand comes from the weapon type (`__IsRightHandWeapon` / `__IsLeftHandWeapon`): daggers and
//!   claws in both hands, a bow in the left hand only, a fan in both hands while mounted, everything else in the
//!   right hand. Both hands draw the same model. A race without a left hand bone (warrior, sura) draws nothing
//!   there. The weapon type of a weapon costume is its value 3.
//! * **Motion mode**: decided by the weapon item even when its model is missing (`RefreshState`).
//! * **Outfits**: shape 201 (wedding dress) hides every weapon but the bouquets and plays the wedding motions;
//!   shapes 100..=103 (animal costumes) hide weapon and sash.
//!
//! Nothing is an error: a part that cannot be resolved is left out and an [`UnresolvedPart`] says which part and
//! why. Model paths are returned normalised ([`normalize_pack_path`]: lowercase, `/`), ready to be a cache key.
//!
//! Not covered (needs the instance's state, not data): polymorph (`IsPoly`: base model, general motions), LOD models
//! (`<model>_lod_01.gr2` ..), refine / shining effects, the quiver (`SetArrow`).

use std::fmt;

use super::item_catalog::{ItemCatalog, ItemEntry, costume_sub_type, item_type};
use crate::client_pack::PackCollection;
use crate::formats::eter_pack_index::normalize_pack_path;
use crate::formats::motion::motion_names::MotionMode;
use crate::formats::motion::player_motion_table::{PlayerJob, PlayerRace};
use crate::formats::motion::race_data::{RaceData, SkinReplacement};

/// Number of parts in the server's packets (`CHR_EQUIPPART_NUM`).
pub const PART_COUNT: usize = 5;
/// The shape of the wedding dress / tuxedo (`CInstanceBase::IsWearingDress`).
pub const WEDDING_DRESS_SHAPE: u32 = 201;
/// The shapes of the animal costumes (`CInstanceBase::__IsShapeAnimalWear`).
pub const ANIMAL_WEAR_SHAPES: std::ops::RangeInclusive<u32> = 100..=103;
/// The weapons a wedding dress does not hide (`CInstanceBase::__IsChangableWeapon`).
pub const BOUQUET_VNUMS: std::ops::RangeInclusive<u32> = 50_201..=50_204;
/// Pickaxes are held with the general motions (`CInstanceBase::IsHoldingPickAxe`).
pub const PICKAXE_VNUMS: std::ops::RangeInclusive<u32> = 29_101..=29_110;
/// Armor part values the client never looks up as an item (`__ArmorVnumToShape`).
const BARE_SHAPE_LIMIT: u32 = 1;
/// A sash vnum whose last three digits reach this carries the "back" effect and stands for `vnum - 500`
/// (`CInstanceBase::SetAcce`).
const SASH_BACK_EFFECT_OFFSET: u32 = 500;
const SASH_BACK_EFFECT_MODULUS: u32 = 1000;
/// The wolfman holds rods and pickaxes on another bone than his claws (`AUTODETECT_LYCAN_RODNPICK_BONE`).
const WOLFMAN_TOOL_BONE: &str = "equip_right";

/// The part numbers of one character, in the order of the server's packets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct CharacterParts {
    pub armor: u32,
    pub weapon: u32,
    /// Sent by the server, never drawn.
    pub head: u32,
    pub hair: u32,
    pub sash: u32,
}

impl From<[u32; PART_COUNT]> for CharacterParts {
    fn from(parts: [u32; PART_COUNT]) -> Self {
        Self { armor: parts[0], weapon: parts[1], head: parts[2], hair: parts[3], sash: parts[4] }
    }
}

/// `CItemData::EWeaponSubTypes` (with `ENABLE_WOLFMAN_CHARACTER` and `ENABLE_QUIVER_SYSTEM`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum WeaponType {
    Sword = 0,
    Dagger = 1,
    Bow = 2,
    TwoHanded = 3,
    Bell = 4,
    Fan = 5,
    Arrow = 6,
    MountSpear = 7,
    Claw = 8,
    Quiver = 9,
}

impl WeaponType {
    pub const ALL: [WeaponType; 10] = [Self::Sword, Self::Dagger, Self::Bow, Self::TwoHanded, Self::Bell, Self::Fan, Self::Arrow, Self::MountSpear, Self::Claw, Self::Quiver];

    pub fn from_number(number: i64) -> Option<Self> {
        Self::ALL.into_iter().find(|weapon_type| i64::from(*weapon_type as u8) == number)
    }

    /// `CItemData::GetWeaponType`: the sub type, whatever the item type is; value 3 for a weapon costume.
    pub fn of(item: &ItemEntry) -> Option<Self> {
        Self::from_number(if item.is_costume(costume_sub_type::WEAPON) { i64::from(item.look_value()) } else { i64::from(item.details.sub_type) })
    }

    /// `CActorInstance::__IsRightHandWeapon`.
    pub fn in_right_hand(self) -> bool {
        self != Self::Bow
    }

    /// `CActorInstance::__IsLeftHandWeapon`.
    pub fn in_left_hand(self, mounted: bool) -> bool {
        matches!(self, Self::Dagger | Self::Bow | Self::Claw) || (self == Self::Fan && mounted)
    }

    /// The motion mode a character holding this weapon uses (`CInstanceBase::RefreshState`).
    pub fn motion_mode(self, mounted: bool) -> MotionMode {
        match (self, mounted) {
            (Self::Sword, false) => MotionMode::OneHandSword,
            (Self::Sword, true) => MotionMode::HorseOneHandSword,
            (Self::TwoHanded, false) => MotionMode::TwoHandSword,
            (Self::TwoHanded, true) => MotionMode::HorseTwoHandSword,
            (Self::Dagger, false) => MotionMode::DualHandSword,
            (Self::Dagger, true) => MotionMode::HorseDualHandSword,
            (Self::Bow, false) => MotionMode::Bow,
            (Self::Bow, true) => MotionMode::HorseBow,
            (Self::Fan, false) => MotionMode::Fan,
            (Self::Fan, true) => MotionMode::HorseFan,
            (Self::Bell, false) => MotionMode::Bell,
            (Self::Bell, true) => MotionMode::HorseBell,
            (Self::Claw, false) => MotionMode::Claw,
            (Self::Claw, true) => MotionMode::HorseClaw,
            (Self::Arrow | Self::MountSpear | Self::Quiver, mounted) => unarmed_motion_mode(mounted),
        }
    }
}

/// The mode without a weapon motion set.
fn unarmed_motion_mode(mounted: bool) -> MotionMode {
    if mounted { MotionMode::Horse } else { MotionMode::General }
}

/// Answers whether a pack path exists, so the resolution stays free of I/O. Implemented by [`PackCollection`], by
/// any `Fn(&str) -> bool` and by [`EveryAssetPresent`].
pub trait AssetPresence {
    fn contains_asset(&self, path: &str) -> bool;
}

impl AssetPresence for PackCollection {
    fn contains_asset(&self, path: &str) -> bool {
        self.contains(path)
    }
}

impl<Predicate: Fn(&str) -> bool> AssetPresence for Predicate {
    fn contains_asset(&self, path: &str) -> bool {
        self(path)
    }
}

/// Skips the existence checks (every path counts as present).
#[derive(Debug, Clone, Copy, Default)]
pub struct EveryAssetPresent;

impl AssetPresence for EveryAssetPresent {
    fn contains_asset(&self, _path: &str) -> bool {
        true
    }
}

/// The data a resolution reads. Cheap to build per call: it only borrows.
#[derive(Clone, Copy)]
pub struct AppearanceSource<'data> {
    pub race: PlayerRace,
    /// The race's `.msm` ([`PlayerRace::description_file`]).
    pub race_data: &'data RaceData,
    pub items: &'data ItemCatalog,
    pub assets: &'data dyn AssetPresence,
}

/// Which drawn part a report is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppearancePart {
    Body,
    Hair,
    /// The weapon in the right hand.
    Weapon,
    /// The same weapon drawn in the left hand.
    LeftWeapon,
    Sash,
}

impl AppearancePart {
    /// Turkish label for reports.
    pub fn label(self) -> &'static str {
        match self {
            Self::Body => "gövde",
            Self::Hair => "saç",
            Self::Weapon => "silah",
            Self::LeftWeapon => "sol el silahı",
            Self::Sash => "kuşak",
        }
    }
}

/// Why a part (or a piece of it) is not drawn as asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnresolvedReason {
    /// The vnum is in neither `item_list.txt` nor the item table.
    UnknownItem { vnum: u32 },
    /// The item exists but `item_list.txt` names no model for it.
    ItemHasNoModel { vnum: u32 },
    /// The race's `.msm` has no `ShapeIndex` with this number; the base model is drawn instead.
    UnknownShape { shape: u32 },
    /// The race's `.msm` has no `HairIndex` with this number.
    UnknownHair { hair_index: u32 },
    /// The hair entry names no model (only a texture change).
    HairHasNoModel { hair_index: u32 },
    /// The model file is in no pack.
    ModelNotInPacks { path: String },
    /// A replacement texture is in no pack; that replacement is skipped.
    TextureNotInPacks { path: String },
    /// The race has no bone for this hand (`CRaceData::GetAttachingBoneName` fails for warrior and sura).
    RaceHasNoBone,
    /// The worn outfit hides this part (wedding dress, animal costume).
    HiddenByOutfit { shape: u32 },
    /// The race description names no base model, and no shape model could be used.
    RaceHasNoModel,
}

impl fmt::Display for UnresolvedReason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownItem { vnum } => {
                write!(formatter, "{vnum} numaralı eşya istemci tablolarında yok")
            }
            Self::ItemHasNoModel { vnum } => write!(formatter, "{vnum} numaralı eşyanın item_list.txt'de modeli yok"),
            Self::UnknownShape { shape } => write!(formatter, "ırkın {shape} numaralı şekli yok (temel model çizilir)"),
            Self::UnknownHair { hair_index } => {
                write!(formatter, "ırkın {hair_index} numaralı saçı yok")
            }
            Self::HairHasNoModel { hair_index } => {
                write!(formatter, "{hair_index} numaralı saçın modeli yok")
            }
            Self::ModelNotInPacks { path } => write!(formatter, "model paketlerde yok: {path}"),
            Self::TextureNotInPacks { path } => write!(formatter, "doku paketlerde yok: {path}"),
            Self::RaceHasNoBone => write!(formatter, "ırkın bu el için kemiği yok"),
            Self::HiddenByOutfit { shape } => {
                write!(formatter, "{shape} numaralı kıyafet bu parçayı gizler")
            }
            Self::RaceHasNoModel => write!(formatter, "ırk tanımında temel model yok"),
        }
    }
}

/// One thing that could not be resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnresolvedPart {
    pub part: AppearancePart,
    pub reason: UnresolvedReason,
}

impl fmt::Display for UnresolvedPart {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.part.label(), self.reason)
    }
}

/// The answer for one part: what to draw (if anything) and what went wrong on the way. `value` may be present
/// together with problems (e.g. a body drawn with the base model because the shape is unknown).
#[derive(Debug, Clone, PartialEq)]
pub struct PartResolution<Value> {
    pub value: Option<Value>,
    pub unresolved: Vec<UnresolvedPart>,
}

impl<Value> PartResolution<Value> {
    /// Nothing to draw and nothing wrong (the part number is 0).
    fn nothing() -> Self {
        Self { value: None, unresolved: Vec::new() }
    }

    fn failed(part: AppearancePart, reason: UnresolvedReason) -> Self {
        Self { value: None, unresolved: vec![UnresolvedPart { part, reason }] }
    }
}

/// The body model (`CActorInstance::SetShape`).
#[derive(Debug, Clone, PartialEq)]
pub struct BodyAppearance {
    /// The shape number the part resolved to (`CInstanceBase::GetShape`); decides outfits ([`Outfit`]).
    pub shape: u32,
    /// Normalised pack path of the `.gr2`.
    pub model_path: String,
    /// Texture replacements whose target exists, in the client's order.
    pub skins: Vec<SkinReplacement>,
    /// True when the race's base model is drawn instead of the asked shape.
    pub uses_base_model: bool,
    /// Shininess of the armor item (`CItemData::GetSpecularPowerf`); 0.0 without an item.
    pub specular_power: f32,
}

/// The hair model; it is skinned on the body's skeleton (`AnimatedModel::add_linked_part` in the Rust client).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HairAppearance {
    pub hair_index: u32,
    pub model_path: String,
    /// The colour texture replacement; `None` when its target is in no pack.
    pub skin: Option<SkinReplacement>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WeaponHand {
    Right,
    Left,
}

/// One weapon model hung on a bone (`AnimatedModel::attach_part` in the Rust client).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachedWeaponModel {
    pub hand: WeaponHand,
    pub model_path: String,
    pub bone_name: &'static str,
}

/// The held weapon (`CActorInstance::AttachWeapon`).
#[derive(Debug, Clone, PartialEq)]
pub struct WeaponAppearance {
    pub item_vnum: u32,
    /// `None` when the item's sub type is not a weapon type (it is then drawn in the right hand, like the client).
    pub weapon_type: Option<WeaponType>,
    /// The bones of the hands that hold it, right hand first: both for daggers, the left one for a bow. A glow of the
    /// weapon hangs on them (`CInstanceBase::AttachShiningEffect`: `PART_WEAPON`, `PART_WEAPON_LEFT`), also on those of
    /// a weapon that is nothing but its glow and has no model.
    pub hand_bones: Vec<&'static str>,
    /// Right hand first; two entries for daggers, claws and a fan on horseback. Empty when no model could be used.
    pub models: Vec<AttachedWeaponModel>,
    pub specular_power: f32,
}

/// The shoulder sash (`CInstanceBase::SetAcce`, `CActorInstance::AttachAcce`).
#[derive(Debug, Clone, PartialEq)]
pub struct SashAppearance {
    /// The item's vnum, without the back effect offset.
    pub item_vnum: u32,
    pub model_path: String,
    pub bone_name: &'static str,
    /// Scale per axis from `item_scale.txt` for the race's job and sex; `None` when the file has no line (the
    /// original then draws with a zero scale, i.e. nothing).
    pub scale: Option<[f32; 3]>,
    /// The part number carried the +500 mark: the client also attaches `EFFECT_ACCE_BACK`.
    pub back_effect: bool,
    pub specular_power: f32,
}

/// What the body shape does to the other parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outfit {
    Normal,
    /// Hides weapons except bouquets and the sash; wedding motions.
    WeddingDress,
    /// Hides weapon and sash.
    AnimalWear,
}

impl Outfit {
    pub fn of_shape(shape: u32) -> Self {
        if shape == WEDDING_DRESS_SHAPE {
            Self::WeddingDress
        } else if ANIMAL_WEAR_SHAPES.contains(&shape) {
            Self::AnimalWear
        } else {
            Self::Normal
        }
    }
}

/// Everything to draw for one character.
#[derive(Debug, Clone, PartialEq)]
pub struct CharacterAppearance {
    /// `None` only when the race description has no usable model at all.
    pub body: Option<BodyAppearance>,
    pub hair: Option<HairAppearance>,
    pub weapon: Option<WeaponAppearance>,
    pub sash: Option<SashAppearance>,
    /// The item of the worn sash when the outfit does not hide it, also without a model: some wings are an effect only.
    pub sash_item_vnum: Option<u32>,
    /// The motion set to play (`CInstanceBase::RefreshState`).
    pub motion_mode: MotionMode,
    /// Every part that could not be resolved as asked, in part order.
    pub unresolved: Vec<UnresolvedPart>,
}

/// The shape number an armor part stands for and the armor item behind it (`__ArmorVnumToShape` with armor
/// specular enabled): the item's value 3, or the part value itself when it is 0, 1 or not an item.
pub fn armor_shape(items: &ItemCatalog, armor_part: u32) -> (u32, Option<&ItemEntry>) {
    if armor_part <= BARE_SHAPE_LIMIT {
        return (armor_part, None);
    }
    match items.get(armor_part) {
        Some(item) => (item.look_value() as u32, Some(item)),
        None => (armor_part, None),
    }
}

/// The normalised path when the file exists.
fn present_model(assets: &dyn AssetPresence, path: &str) -> Option<String> {
    let normalized = normalize_pack_path(path);
    (!normalized.is_empty() && assets.contains_asset(&normalized)).then_some(normalized)
}

/// The body model for an armor part (`CInstanceBase::SetArmor` -> `CActorInstance::SetShape`).
pub fn resolve_body(source: &AppearanceSource<'_>, armor_part: u32) -> PartResolution<BodyAppearance> {
    let mut unresolved = Vec::new();
    let mut report = |reason| unresolved.push(UnresolvedPart { part: AppearancePart::Body, reason });
    let (shape_number, armor_item) = armor_shape(source.items, armor_part);
    let specular_power = armor_item.map_or(0.0, ItemEntry::specular_power);
    let base_model = || source.race_data.base_model_file.as_deref().and_then(|path| present_model(source.assets, path));

    let shape = source.race_data.shape(shape_number);
    // A shape with an empty model name draws the base model with the shape's skins.
    let shape_model = shape.filter(|shape| !shape.model_file.is_empty()).map(|shape| (present_model(source.assets, &shape.model_file), &shape.model_file));
    let (model_path, uses_base_model) = match (shape, shape_model) {
        (Some(_), Some((Some(path), _))) => (Some(path), false),
        (Some(_), Some((None, missing_path))) => {
            report(UnresolvedReason::ModelNotInPacks { path: normalize_pack_path(missing_path) });
            (base_model(), true)
        }
        (Some(_), None) => (base_model(), true),
        (None, _) => {
            // Shape 0 without an entry is the plain base model, not a mistake.
            if shape_number != 0 {
                report(UnresolvedReason::UnknownShape { shape: shape_number });
            }
            (base_model(), true)
        }
    };
    let Some(model_path) = model_path else {
        report(UnresolvedReason::RaceHasNoModel);
        return PartResolution { value: None, unresolved };
    };
    let mut skins = Vec::new();
    for skin in shape.map(|shape| shape.skins.as_slice()).unwrap_or_default() {
        if source.assets.contains_asset(&normalize_pack_path(&skin.target)) {
            skins.push(skin.clone());
        } else {
            report(UnresolvedReason::TextureNotInPacks { path: normalize_pack_path(&skin.target) });
        }
    }
    PartResolution { value: Some(BodyAppearance { shape: shape_number, model_path, skins, uses_base_model, specular_power }), unresolved }
}

/// The hair model for a hair part (`CInstanceBase::SetHair` -> `CActorInstance::SetHair`). Hair 0 without an entry
/// is "no hair model" and not reported, like the client's own log.
pub fn resolve_hair(source: &AppearanceSource<'_>, hair_part: u32) -> PartResolution<HairAppearance> {
    let Some(hair) = source.race_data.hair(hair_part) else {
        return if hair_part == 0 { PartResolution::nothing() } else { PartResolution::failed(AppearancePart::Hair, UnresolvedReason::UnknownHair { hair_index: hair_part }) };
    };
    if hair.model_file.is_empty() {
        return PartResolution::failed(AppearancePart::Hair, UnresolvedReason::HairHasNoModel { hair_index: hair_part });
    }
    let Some(model_path) = present_model(source.assets, &hair.model_file) else {
        return PartResolution::failed(AppearancePart::Hair, UnresolvedReason::ModelNotInPacks { path: normalize_pack_path(&hair.model_file) });
    };
    let mut unresolved = Vec::new();
    let skin = if source.assets.contains_asset(&normalize_pack_path(&hair.skin.target)) {
        Some(hair.skin.clone())
    } else {
        unresolved.push(UnresolvedPart { part: AppearancePart::Hair, reason: UnresolvedReason::TextureNotInPacks { path: normalize_pack_path(&hair.skin.target) } });
        None
    };
    PartResolution { value: Some(HairAppearance { hair_index: hair_part, model_path, skin }), unresolved }
}

/// The weapon part the client really uses under an outfit (`CInstanceBase::SetWeapon`): `Err` with the reason when
/// the outfit hides it, `Ok(0)` for no weapon.
fn effective_weapon_part(weapon_part: u32, body_shape: u32) -> Result<u32, UnresolvedReason> {
    match Outfit::of_shape(body_shape) {
        _ if weapon_part == 0 => Ok(0),
        Outfit::Normal => Ok(weapon_part),
        Outfit::WeddingDress if BOUQUET_VNUMS.contains(&weapon_part) => Ok(weapon_part),
        Outfit::WeddingDress | Outfit::AnimalWear => Err(UnresolvedReason::HiddenByOutfit { shape: body_shape }),
    }
}

/// The bone a hand's weapon hangs on (`CActorInstance::AttachWeapon`).
fn weapon_bone(race: PlayerRace, hand: WeaponHand, item: &ItemEntry) -> Option<&'static str> {
    if race.job() == PlayerJob::Wolfman && matches!(item.details.item_type, item_type::ROD | item_type::PICK) {
        return Some(WOLFMAN_TOOL_BONE);
    }
    let bones = race.job().equipment_bones();
    match hand {
        WeaponHand::Right => Some(bones.weapon),
        WeaponHand::Left => bones.left_weapon,
    }
}

/// The held weapon for a weapon part (`CInstanceBase::SetWeapon` -> `CActorInstance::AttachWeapon`). `body_shape`
/// is [`BodyAppearance::shape`] (or [`armor_shape`]); `mounted` moves the fan into both hands.
pub fn resolve_weapon(source: &AppearanceSource<'_>, weapon_part: u32, body_shape: u32, mounted: bool) -> PartResolution<WeaponAppearance> {
    let weapon_part = match effective_weapon_part(weapon_part, body_shape) {
        Ok(0) => return PartResolution::nothing(),
        Ok(weapon_part) => weapon_part,
        Err(reason) => return PartResolution::failed(AppearancePart::Weapon, reason),
    };
    let Some(item) = source.items.get(weapon_part) else {
        return PartResolution::failed(AppearancePart::Weapon, UnresolvedReason::UnknownItem { vnum: weapon_part });
    };
    let weapon_type = WeaponType::of(item);
    let mut appearance = WeaponAppearance { item_vnum: weapon_part, weapon_type, hand_bones: Vec::new(), models: Vec::new(), specular_power: item.specular_power() };
    let mut unresolved = Vec::new();
    // An item whose sub type is no weapon type goes through the `else` branches of the hand tests: right hand only.
    let hands = [(WeaponHand::Right, AppearancePart::Weapon, weapon_type.is_none_or(WeaponType::in_right_hand)), (WeaponHand::Left, AppearancePart::LeftWeapon, weapon_type.is_some_and(|weapon_type| weapon_type.in_left_hand(mounted)))];
    let model_path = match item.model_path.as_deref() {
        None => Err(UnresolvedReason::ItemHasNoModel { vnum: weapon_part }),
        Some(path) => present_model(source.assets, path).ok_or_else(|| UnresolvedReason::ModelNotInPacks { path: normalize_pack_path(path) }),
    };
    for (hand, part, _) in hands.into_iter().filter(|(_, _, held)| *held) {
        let Some(bone_name) = weapon_bone(source.race, hand, item) else {
            unresolved.push(UnresolvedPart { part, reason: UnresolvedReason::RaceHasNoBone });
            continue;
        };
        appearance.hand_bones.push(bone_name);
        match &model_path {
            Ok(model_path) => appearance.models.push(AttachedWeaponModel { hand, model_path: model_path.clone(), bone_name }),
            Err(reason) => unresolved.push(UnresolvedPart { part, reason: reason.clone() }),
        }
    }
    PartResolution { value: Some(appearance), unresolved }
}

/// The motion mode of a character with this weapon part (`CInstanceBase::RefreshState`, without polymorph). The
/// weapon item decides even when it has no model; an unknown item gives the general motions.
pub fn weapon_motion_mode(items: &ItemCatalog, weapon_part: u32, body_shape: u32, mounted: bool) -> MotionMode {
    let outfit = Outfit::of_shape(body_shape);
    if outfit == Outfit::WeddingDress {
        return MotionMode::WeddingDress;
    }
    // Under an animal costume `SetWeapon` refuses, so no weapon item is ever registered.
    let item = effective_weapon_part(weapon_part, body_shape).ok().and_then(|weapon_part| items.get(weapon_part));
    match item {
        _ if PICKAXE_VNUMS.contains(&weapon_part) && outfit == Outfit::Normal => unarmed_motion_mode(mounted),
        Some(item) if item.details.item_type == item_type::ROD => {
            if mounted {
                MotionMode::Horse
            } else {
                MotionMode::Fishing
            }
        }
        Some(item) => WeaponType::of(item).map_or_else(|| unarmed_motion_mode(mounted), |weapon_type| weapon_type.motion_mode(mounted)),
        None => unarmed_motion_mode(mounted),
    }
}

/// The item behind a sash part and whether it asks for the back effect, too: `Ok(None)` for no sash, `Err` with the
/// reason when the outfit hides it or nobody knows the item.
fn worn_sash(items: &ItemCatalog, sash_part: u32, body_shape: u32) -> Result<Option<(u32, &ItemEntry, bool)>, UnresolvedReason> {
    if sash_part == 0 {
        return Ok(None);
    }
    if Outfit::of_shape(body_shape) != Outfit::Normal {
        return Err(UnresolvedReason::HiddenByOutfit { shape: body_shape });
    }
    let back_effect = sash_part % SASH_BACK_EFFECT_MODULUS >= SASH_BACK_EFFECT_OFFSET;
    let item_vnum = if back_effect { sash_part - SASH_BACK_EFFECT_OFFSET } else { sash_part };
    match items.get(item_vnum) {
        Some(item) => Ok(Some((item_vnum, item, back_effect))),
        None if item_vnum == 0 => Ok(None),
        None => Err(UnresolvedReason::UnknownItem { vnum: item_vnum }),
    }
}

/// The sash for a sash part (`CInstanceBase::SetAcce` -> `CActorInstance::AttachAcce`).
pub fn resolve_sash(source: &AppearanceSource<'_>, sash_part: u32, body_shape: u32) -> PartResolution<SashAppearance> {
    let (item_vnum, item, back_effect) = match worn_sash(source.items, sash_part, body_shape) {
        Ok(Some(worn)) => worn,
        Ok(None) => return PartResolution::nothing(),
        Err(reason) => return PartResolution::failed(AppearancePart::Sash, reason),
    };
    let Some(listed_path) = item.model_path.as_deref() else {
        return PartResolution::failed(AppearancePart::Sash, UnresolvedReason::ItemHasNoModel { vnum: item_vnum });
    };
    let Some(model_path) = present_model(source.assets, listed_path) else {
        return PartResolution::failed(AppearancePart::Sash, UnresolvedReason::ModelNotInPacks { path: normalize_pack_path(listed_path) });
    };
    let scale = source.items.scale(item_vnum, source.race).map(|item_scale| item_scale.scale);
    let sash = SashAppearance { item_vnum, model_path, bone_name: source.race.job().equipment_bones().sash, scale, back_effect, specular_power: item.specular_power() };
    PartResolution { value: Some(sash), unresolved: Vec::new() }
}

/// Resolves all parts of one character, in the client's order (`CInstanceBase::Create`: armor, hair, weapon, sash).
pub fn resolve_appearance(source: &AppearanceSource<'_>, parts: CharacterParts, mounted: bool) -> CharacterAppearance {
    let body = resolve_body(source, parts.armor);
    // The outfit rules follow the shape number even when its model is missing (`m_eShape`).
    let body_shape = armor_shape(source.items, parts.armor).0;
    let hair = resolve_hair(source, parts.hair);
    let weapon = resolve_weapon(source, parts.weapon, body_shape, mounted);
    let sash = resolve_sash(source, parts.sash, body_shape);
    let sash_item_vnum = worn_sash(source.items, parts.sash, body_shape).ok().flatten().map(|(item_vnum, ..)| item_vnum);
    let motion_mode = weapon_motion_mode(source.items, parts.weapon, body_shape, mounted);
    let unresolved = [body.unresolved, hair.unresolved, weapon.unresolved, sash.unresolved].concat();
    CharacterAppearance { body: body.value, hair: hair.value, weapon: weapon.value, sash: sash.value, sash_item_vnum, motion_mode, unresolved }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/character/appearance.rs"]
mod tests;
