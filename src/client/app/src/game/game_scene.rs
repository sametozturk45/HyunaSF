//! What the game shows while playing: the map around the played character, everybody the server put on it, and a
//! camera that circles the character. It owns the client's world state and the character's movement, and draws
//! into any [`GpuContext`] (a window, or an offscreen target for automated checks).

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result, anyhow};
use glam::{Mat4, Vec2, Vec3};
use hyunasf_assets::client_pack::PackCollection;
use hyunasf_assets::formats::character::appearance::{Outfit, WeaponType};
use hyunasf_assets::formats::character::item_catalog::{DEFAULT_DROP_MODEL_PATH, ItemEntry, item_type};
use hyunasf_assets::formats::effect::client_effect_table::ClientEffect;
use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_assets::formats::map_points::{map_points_path, parse_map_points};
use hyunasf_assets::formats::monster_names::MonsterNameTable;
use hyunasf_assets::formats::terrain::map::block_file_path;
use hyunasf_assets::formats::server_texts::ServerTexts;
use hyunasf_assets::formats::motion::motion_names::{MotionMode, motion_name};
use hyunasf_assets::formats::skill_catalog::{SkillAttributes, SkillCatalog};
use hyunasf_assets::formats::motion::player_motion_table::{PlayerJob, PlayerRace};
use hyunasf_assets::formats::code_page::{CodePage, TextEncoding};
use hyunasf_client::events::{ChatMessage, ItemPlace, ItemProperties, QuickSlotContent, ServerEvent};
use hyunasf_client::quest_notice::QuestNotice;
use hyunasf_client::quest_script::{QuestScript, ScriptSyntaxError, parse_script};
use hyunasf_client::shop::ShopOffer;
use hyunasf_client::session::PlayedCharacter;
use hyunasf_client::whisper::WhisperNotice;
use hyunasf_render::{Camera, CameraAxes, DirectionalLight, DrawList, FrameOutcome, FrameView, GpuContext, OrbitCameraController, PerspectiveProjection, PixelRectangle, Renderer, TextDraw};
use hyunasf_ui::{InterfaceSurface, TooltipLine};

use hyunasf_protocol::generated::constants::{DRAGON_SOUL_INVENTORY, INVENTORY, INVENTORY_MAX_NUM, ITEM_ANTIFLAG_GIVE, ITEM_GIFTBOX, WEAR_ARROW, WEAR_WEAPON};
use super::actor_animation::{ActorAnimator, ActorSignals, MotionRequest, RequestedMotion};
use super::area_map::{AreaMapView, AreaMark, PLAYER_MARK_PICTURE_PATH as AREA_MAP_PLAYER_MARK_PICTURE_PATH, area_mark, area_picture_paths, is_player_mark_shown};
use super::quest_dialogue::{DialogueNames, DialoguePage, write_out_names};
use super::actor_catalog::{EquipmentShine, ActorAssets, ActorCatalog, ActorMotions, CLIENT_LANGUAGE, MotionClip, MotionEffect, MotionEffectPlace, MotionLaunch, PlayerLook, SADDLE_BONE_NAME};
use super::actor_fade::ActorFade;
use super::concealment::{Concealment, ConcealmentBlend, Onlooker};
use super::actor_sight::ActorSight;
use super::atlas::{ATLAS_FILE, AtlasEntry, MapAtlas};
use super::condition_effects::effects_of_conditions;
use super::dragon_soul::{AlchemyRole, alchemy_role};
use super::character_stage::{CharacterStage, StageActor, StageMotions, StagePicture, StagedCharacter, stage_camera, staged_parts};
use super::character_status::{BattleValues, WeaponPower, skill_formula_values};
use super::emotions::{ALLOW_EMOTION_COMMAND, CHOOSE_PARTNER_TEXT_KEY, EMOTIONS, Emotion, emotion_of};
use super::archery::{ArcherSituation, RefusalTeller, ShotRefusal};
use super::flying_object::FlightAim;
use super::flying_objects::{FlyingObjects, LaunchOrder, quiver_fly_file};
use super::ground_item_pose::{GroundItemPose, REST_HEIGHT_ABOVE_GROUND};
use super::item_on_item::effect_on_items;
use super::item_tooltip::{TooltipCatalog, TooltipViewer, is_switched_on, item_tooltip_lines, line_class};
use super::mini_map::{MarkKind, MiniMapView, party_mark_color, player_mark_rotation_radians, position_text};
use super::monster_elements::elements_strongest_first;
use super::network::NetworkCommand;
use super::player_combat::{CombatSituation, ComboStep, MELEE_HIT_REACH, Opponent, PlayerCombat, SwingTurn, swing_connects, swing_reach};
use super::player_movement::{MovementIntent, MovementReport, PlayerMovement, riding_speed, run_speed};
use super::particle_effect::EffectInstance;
use super::passing_effects::{EffectPlace, EffectRequest};
use super::player_skill::{PlayerSkill, ReservedSkill, ReservedTarget, SkillCast, SkillSituation};
use super::sent_flight::SentFlight;
use super::skill_use::{SelectedActor, SkillAim, SkillCooldowns, SkillFormulaValues, SkillRefusal, SkillUser, RIDING_SKILL_VNUM, check_riding, check_usable, choose_aim, motion_pass_count};
use super::screens::alchemy_items::{AlchemyItem, AlchemyItems};
use super::screens::character_emotion_page::ListedEmotion;
use super::screens::character_quest_page::QuestSheet;
use super::screens::character_screen::CharacterSheet;
use super::screens::character_skill_page::{ShownSkill, ShownSkillGroup, SkillSheet};
use super::quick_slots::position_of;
use super::skill_book::{SKILL_GROUP_COUNT, SUPPORT_SKILL_CELLS, ShownSkillRank, can_spend_point_on, is_skill_switched_on, job_skill_vnums, skill_group_name_key, skill_slot_of, skill_vnum_in_slot};
use super::shop::{offer_price_lines, sale_price};
use super::storage::StoredItem;
use super::trade::LaidItem;
use super::wardrobe::CostumeTraits;
use super::skill_tooltip::skill_tooltip_lines;
use super::screens::inventory_screen::InventoryItem;
use super::screens::wardrobe_screen::WardrobeWearer;
use super::screens::target_screen::{ShownTarget, monster_title, player_title};
use super::screens::task_bar_screen::{QuickSlotSheet, ShownQuickSlot};
use super::chest::{ChestLook, cell_over_all_pages};
use super::screens::chest_screen::ShownChest;
use super::world_state::{Actor, ActorKind, AttackMotion, affect_bit, DAMAGE_NUMBER_SECONDS, FlightTarget, GroundItem, NORMAL_ATTACK_SPEED, OwnedItem, WorldState, direction_of_facing, facing_of_direction, translated_npc_name};
use crate::animated_model::{AnimationPlayback, AnimatedModel, AttachmentScale, ScaleCenter};
use crate::effect_loading::EffectLibrary;
use crate::font_discovery::{DiscoveredFont, discover_interface_font};
use crate::interface_host::InterfaceHost;
use crate::interface_pictures::LoadedInterfacePicture;
use crate::interface_view::EmbeddedPiece;
use crate::map_coordinates::{BLOCK_SIDE_LENGTH, MapPosition};
use crate::map_world::MapWorld;
use crate::model_loading::LoadedModel;
use crate::motion_loop::MotionLoop;
use crate::pack_location::pack_directory;
use crate::resource_manager::{ResourceBudgets, ResourceManager};

/// Background of the screens that show no map (login, character selection).
/// The sphere maps polished equipment mirrors: armor, weapons.
const ARMOR_SPHERE_MAP_FILE: &str = "d:/ymir work/special/spheremap.jpg";
const WEAPON_SPHERE_MAP_FILE: &str = "d:/ymir work/special/spheremap01.jpg";
/// In how many steps the cover of a resting skill's icon shrinks: the look of the bar and of the skill page is written anew at every step,
/// not at every frame.
const QUICK_SLOT_REST_STEPS: f64 = 64.0;
const MENU_CLEAR_COLOR: [f32; 4] = [0.05, 0.06, 0.09, 1.0];
/// The camera looks at this height above the character's feet (about the chest), in centimetres.
const CAMERA_TARGET_HEIGHT: f32 = 120.0;
const CAMERA_START_DISTANCE: f32 = 1500.0;
const CAMERA_MINIMUM_DISTANCE: f32 = 300.0;
const CAMERA_MAXIMUM_DISTANCE: f32 = 5000.0;
const CAMERA_START_PITCH_DEGREES: f32 = 25.0;
/// The camera never looks from below the horizon or from straight above.
const CAMERA_MINIMUM_PITCH_DEGREES: f32 = 3.0;
const CAMERA_MAXIMUM_PITCH_DEGREES: f32 = 80.0;
/// The camera's eye stays at least this far above the ground under it.
const CAMERA_GROUND_CLEARANCE: f32 = 40.0;
/// Names float this far above an actor's head (centimetres) and are drawn with this text size (logical pixels).
const NAME_HEIGHT_ABOVE_HEAD: f32 = 20.0;
const NAME_FONT_SIZE: f32 = 12.0;
const PLAYER_NAME_COLOR: [f32; 4] = [1.0, 0.85, 0.45, 1.0];
const OTHER_NAME_COLOR: [f32; 4] = [0.8, 0.95, 0.8, 1.0];
/// How much higher a rider's name floats and its body is clicked than on foot, in centimetres, at the least
/// (`CInstanceBase::GetBaseHeight`: the height of the animal's race where the client knows one, which it does for no
/// mount, else this).
const MINIMUM_RIDER_RAISE: f32 = 100.0;
/// How much lower a rider's head is above the saddle than a standing player's above the ground, in centimetres (the
/// player races' waiting motions on a horse: 92 to 120).
const SITTING_HEAD_DROP: f32 = 100.0;
/// Height assumed for actors whose model could not be loaded, for placing their name.
const FALLBACK_ACTOR_HEIGHT: f32 = 180.0;
/// How a ground pick walks along the view ray: step length and reach, in centimetres.
const PICK_STEP_LENGTH: f32 = 25.0;
const PICK_MAXIMUM_DISTANCE: f32 = 30_000.0;

/// Actors farther than this from the played character are neither animated nor drawn (centimetres); the fog of
/// the game's maps hides the ground well before.
const ACTOR_DRAW_DISTANCE: f32 = 12_000.0;
/// The moving speed point at which a walk or run plays at its own pace.
const NORMAL_ACTOR_MOVING_SPEED: f32 = 100.0;
/// The body of an actor counts as this wide for fighting when its model says nothing usable: half the smaller
/// side of its footprint, kept between these (centimetres).
const MINIMUM_BODY_RADIUS: f32 = 30.0;
const MAXIMUM_BODY_RADIUS: f32 = 250.0;
/// A click hits an actor when it hits the box around its body, grown by this much on every side (centimetres).
const ACTOR_PICK_MARGIN: f32 = 15.0;
/// Hit numbers: text size (logical pixels), how far they rise while they float (centimetres) and their colors
/// (hits the played character deals, hits it takes, misses).
const DAMAGE_NUMBER_FONT_SIZE: f32 = 15.0;
const DAMAGE_NUMBER_RISE: f32 = 90.0;
const DAMAGE_DEALT_COLOR: [f32; 3] = [1.0, 0.9, 0.35];
const DAMAGE_TAKEN_COLOR: [f32; 3] = [1.0, 0.35, 0.3];
const DAMAGE_MISS_COLOR: [f32; 3] = [0.8, 0.8, 0.8];
const DAMAGE_MISS_TEXT: &str = "Iska";
/// Ground items: their name floats this far above them (centimetres), in these colors (the name, and the line
/// that says whose the item is: `CPythonTextTail::SetItemTextTailOwner`).
const GROUND_ITEM_NAME_HEIGHT: f32 = 30.0;
const GROUND_ITEM_NAME_COLOR: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
/// The picture of a map block seen from above, in the block's folder (256 x 256).
const MINI_MAP_BLOCK_PICTURE_NAME: &str = "minimap.dds";
/// The round mark the mini map shows actors and the played character with (`CPythonMiniMap::Create`; this client
/// is built with `ENABLE_MINIMAP_WHITEMARK_CIRCLE`). Actors' marks are tinted, the character's stays white.
const MINI_MAP_MARK_PICTURE_PATH: &str = "d:/ymir work/ui/minimap/whitemark_circle.tga";
const MINI_MAP_UNTINTED: [f32; 4] = [1.0; 4];
const GROUND_ITEM_OWNER_COLOR: [f32; 4] = [1.0, 1.0, 0.0, 1.0];
/// A click hits a ground item when it hits the box around it, grown by this much on every side (centimetres),
/// or its name.
const GROUND_ITEM_PICK_MARGIN: f32 = 10.0;
/// A clicked item is picked up once the character stands this close to it (`c_fClickDistance`), centimetres.
const GROUND_ITEM_CLICK_DISTANCE: f32 = 300.0;
/// How near the played character has to be to somebody it wants to talk to before the server is told of the click
/// (`CInstanceBase::NEW_IsClickableDistanceDestInstance` for an NPC).
const NPC_CLICK_DISTANCE: f32 = 500.0;
/// The pick up key reaches items this far away (`CPythonPlayer::__GetPickableDistance`; the server allows the
/// same), centimetres.
const GROUND_ITEM_PICKUP_DISTANCE: f32 = 900.0;
/// The slope under a ground item is measured between points this far to either side of it (centimetres).
const GROUND_SLOPE_SAMPLE_DISTANCE: f32 = 50.0;
const ITEM_OF_ANOTHER_NOTICE: &str = "Bu eşya başkasına ait, şimdilik alamazsın.";

/// Why an effect plays on an actor for as long as its reason lasts.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum LastingEffectReason {
    /// The actor is in a condition that shows this effect ([`effects_of_conditions`]).
    Condition { effect_file: &'static str, bone_name: &'static str },
    /// It wears equipment that glows with this effect on this bone.
    EquipmentShine { effect_file: Arc<str>, bone_name: Arc<str> },
}

impl LastingEffectReason {
    /// The bone the effect hangs on; empty for the actor's feet.
    fn bone_name(&self) -> &str {
        match self {
            Self::Condition { bone_name, .. } => bone_name,
            Self::EquipmentShine { bone_name, .. } => bone_name,
        }
    }
}

/// An effect that lasts as long as its reason, while it plays on an actor.
struct PlayingLastingEffect {
    /// The file of the effect in the [`EffectLibrary`].
    effect_file: Arc<str>,
    instance: EffectInstance,
}

/// Where a passing effect is, from frame to frame.
enum PassingEffectAnchor {
    /// Beside this bone of this actor (an offset in the actor's space).
    Bone { actor_vid: u32, bone_name: Arc<str>, offset: Vec3 },
    /// Here (effect space to drawn space), whatever becomes of the actor.
    Fixed(Mat4),
}

/// An effect that plays once ([`EffectRequest`]) while it plays.
struct PlayingPassingEffect {
    /// The file of the effect in the [`EffectLibrary`].
    effect_file: Arc<str>,
    anchor: PassingEffectAnchor,
    instance: EffectInstance,
}

/// An effect a motion of this frame shows, ready to begin.
struct MotionEffectStart {
    /// Whom it is shown on or beside.
    actor_vid: u32,
    effect_file: Arc<str>,
    anchor: PassingEffectAnchor,
}

/// Somebody the server took away, while it fades (`m_kDeadInstList`). It is no part of the world any more: nobody can
/// select, click or hit it, it has no name, and another one with its vid may be there already. It goes on with the
/// motion and the walk it was in, and its effects stay as they are until it is gone.
struct LeavingActor {
    actor: Actor,
    visual: ActorVisual,
    effects: Vec<LeavingEffect>,
}

/// An effect on somebody who fades away.
struct LeavingEffect {
    /// The file of the effect in the [`EffectLibrary`].
    effect_file: Arc<str>,
    bone_name: Arc<str>,
    offset: Vec3,
    instance: EffectInstance,
}

/// What the player asks of the played character this frame.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlayerIntent {
    pub movement: MovementIntent,
    /// The attack key is held: swing where the character stands.
    pub attack_held: bool,
    /// The mouse button is held on this actor, or it is attacked until it falls: keep walking up to it and attacking it.
    pub held_opponent: Option<u32>,
    /// The pointer is on this actor. The attack key of an archer who has nobody selected selects it.
    pub pointed_actor: Option<u32>,
}

/// What happened in the fights of the played character since it entered the world (for automated checks).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CombatStatistics {
    pub swings_started: u32,
    pub hits_reported: u32,
    /// Plain arrows that left the string, and shots that could not be, as often as the player was told.
    pub arrows_shot: u32,
    /// From how far the farthest of them was shot, in centimetres.
    pub farthest_shot: u32,
    pub shots_refused: u32,
    /// Hit numbers seen over others and over the played character.
    pub damage_numbers_dealt: u32,
    pub damage_numbers_taken: u32,
    pub deaths_seen: u32,
}

/// What happened to the skills of the played character since it entered the world (for automated checks).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SkillStatistics {
    pub uses_started: u32,
    /// Uses that wait for the character to come near enough to the target.
    pub uses_reserved: u32,
    pub uses_refused: u32,
    /// Uses that switched off a skill that was on.
    pub uses_switched_off: u32,
    /// Victims reported to the server, and shots fired.
    pub hits_reported: u32,
    pub shots_fired: u32,
}

/// What happened to the emotions of the played character since it entered the world (for automated checks).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EmotionStatistics {
    /// Emotions the server was asked for.
    pub emotions_asked: u32,
    /// Emotions for two that had nobody to be shown with.
    pub emotions_without_partner: u32,
    /// Players that were allowed to show emotions for two with the played character.
    pub allowances_given: u32,
}

/// How a skill that is playing reaches those it hurts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SkillReach {
    /// A skill that hurts nobody (a blessing, a stance): the server does everything when the skill starts.
    Nobody,
    /// The weapon swings at what is in front of the character.
    Swing,
    /// Everybody around the character.
    Around,
    /// Something flies at the target.
    Shot,
}

/// The skill whose motion is playing.
#[derive(Debug, Clone, Copy, PartialEq)]
struct RunningSkill {
    vnum: u32,
    target_vid: Option<u32>,
    /// Where the character looked when the skill started.
    facing_degrees: f32,
    reach: SkillReach,
}

/// A shot at a place goes this high above the ground (`RecvFlyTargetingPacket`, "TEMPORARY HEIGHT").
const AIMED_PLACE_HEIGHT: f32 = 60.0;
/// A skill without hit windows in its motion takes effect after this part of the motion.
const SKILL_FALLBACK_EFFECT_FRACTION: f32 = 0.4;

/// What happened to the items on the ground since the character entered the world (for automated checks).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GroundItemStatistics {
    pub items_seen: u32,
    pub pickups_requested: u32,
    /// Items that left the ground (picked up by anybody, or vanished).
    pub items_removed: u32,
}

/// One item on the ground as it is shown.
struct GroundItemVisual {
    model: Arc<LoadedModel>,
    pose: GroundItemPose,
}

/// The point a sash is scaled around (`CGraphicThingInstance::RecalcAccePositionMatrixFromBoneMatrix`): its bone, but
/// for the male warrior (race number 0, which the client takes for "none") a fixed spot behind its back.
fn sash_scale_center(race: PlayerRace) -> ScaleCenter {
    if race == PlayerRace::WarriorMale { ScaleCenter::BesideBone { x_from_bone: -18.0, y: -40.0 } } else { ScaleCenter::Bone }
}

/// How one actor is shown.
enum ActorBody {
    /// A model with a skeleton, posed every frame.
    Animated(Box<AnimatedModel>),
    /// A model that can not be posed (no skeleton); drawn as it is.
    Still(Arc<LoadedModel>),
}

/// How much higher than on foot the name of a rider floats whose saddle is `seat_height` above the ground. The old
/// client raises every name by [`MINIMUM_RIDER_RAISE`], which puts it into the body of whoever sits on a tall animal
/// (the rhinoceros' saddle is 339 cm high); here it stays above the head (user decision, 2026-12-22).
fn rider_raise(seat_height: f32) -> f32 {
    (seat_height - SITTING_HEAD_DROP).max(MINIMUM_RIDER_RAISE)
}

/// The animal under a rider. It plays the motion its rider plays, as far as it has one of that kind
/// (`CActorInstance::__SetMotion`), and the rider sits on its saddle bone.
struct MountVisual {
    model: Box<AnimatedModel>,
    motions: ActorMotions,
    animator: ActorAnimator,
    /// Centimetres per second its run carries it; `None` when it has no run that goes anywhere.
    run_speed: Option<f32>,
    /// How high its saddle is while it stands, in centimetres. Taken once, so that the name above the rider does not
    /// bob with every step.
    seat_height: f32,
}

impl MountVisual {
    fn load(resources: &ResourceManager, context: &GpuContext, renderer: &Renderer, assets: &ActorAssets, signals: &ActorSignals) -> Result<Self> {
        let mut model = AnimatedModel::load_with_skins(resources, context, renderer, &assets.model_path, &assets.skins)?;
        model.bone_world_matrix(SADDLE_BONE_NAME).with_context(|| format!("'{}' iskeletinde '{SADDLE_BONE_NAME}' kemiği yok; üstüne binilemez", assets.model_path))?;
        // A run that can not be read is reported when it is played.
        let run_speed = assets.motions.moving().first().and_then(|run| resources.animation_clip(&run.animation_path).ok()).map(|clip| clip.animation.carrying_speed()).filter(|speed| *speed > 0.0);
        // The pose the model was made in has the saddle elsewhere on some animals (by up to two metres); a waiting
        // motion that can not be read leaves that one, and is reported when it is played.
        if let Some(wait) = assets.motions.wait.first().and_then(|wait| resources.animation_clip(&wait.animation_path).ok()) {
            model.apply_animation(&wait.animation, 0.0);
        }
        let seat_height = model.bone_world_matrix(SADDLE_BONE_NAME).unwrap_or_default().w_axis.z;
        Ok(Self { model: Box::new(model), motions: assets.motions.clone(), animator: ActorAnimator::new(signals), run_speed, seat_height })
    }

    /// Where the rider's model stands, in the mount's model space.
    fn seat_matrix(&self) -> Mat4 {
        self.model.bone_world_matrix(SADDLE_BONE_NAME).unwrap_or_default()
    }
}

/// One actor on screen: its body and the motion it is playing.
pub(super) struct ActorVisual {
    body: ActorBody,
    /// The motions the actor has; their clips are loaded when they are first played.
    motions: ActorMotions,
    animator: ActorAnimator,
    /// The equipment parts and the mount (0: on foot) the body was built for; when the actor's change the body is
    /// built again.
    parts: [u32; 5],
    mount_vnum: u32,
    /// The glow of the weapon in its hands.
    equipment_shines: Vec<EquipmentShine>,
    /// It fights with the motions of a two-handed weapon (`CActorInstance::IsTwoHandMode`).
    holds_two_handed: bool,
    /// What the actor sits on; `None` on foot, and when the mount could not be loaded.
    mount: Option<MountVisual>,
    /// A dead rider lies on the ground beside the saddle (`CInstanceBase::Die` takes it off).
    is_on_saddle: bool,
    /// Whether this frame can show the actor or its shadow ([`ActorSight`]); it is neither posed nor drawn otherwise.
    is_in_sight: bool,
    /// How far the actor has appeared or gone, its mount included.
    fade: ActorFade,
    /// How much of the actor is seen while it hides, its mount included.
    concealment: ConcealmentBlend,
    /// A wedding dress does not become see-through (`CInstanceBase::IsWearingDress`).
    wears_wedding_dress: bool,
}

impl ActorVisual {
    /// Loads the body and the motions of a race as it is (monsters, NPCs, and players whose look is unknown).
    fn load(resources: &ResourceManager, context: &GpuContext, renderer: &Renderer, assets: &ActorAssets, parts: [u32; 5], signals: &ActorSignals) -> Result<Self> {
        let body = match AnimatedModel::load_with_skins(resources, context, renderer, &assets.model_path, &assets.skins) {
            Ok(model) => ActorBody::Animated(Box::new(model)),
            Err(_) => ActorBody::Still(resources.loaded_model(context, renderer, &assets.model_path)?),
        };
        Ok(Self { body, motions: assets.motions.clone(), animator: ActorAnimator::new(signals), parts, mount_vnum: 0, equipment_shines: Vec::new(), holds_two_handed: false, mount: None, is_on_saddle: false, is_in_sight: false, fade: ActorFade::appearing(), concealment: ConcealmentBlend::settled(1.0), wears_wedding_dress: false })
    }

    /// Loads a player as it looks with what it wears: the armour's body, the hair, the weapon in its hands
    /// and the sash on its back (`CInstanceBase::SetArmor`, `SetHair`, `SetWeapon`, `SetAcce`). A part that can not be loaded is reported and left
    /// off; only a missing body fails.
    fn load_player(resources: &ResourceManager, context: &GpuContext, renderer: &Renderer, look: &PlayerLook, parts: [u32; 5], signals: &ActorSignals, problems: &mut Vec<String>) -> Result<Self> {
        let appearance = &look.appearance;
        let body = appearance.body.as_ref().context("gövde modeli çözülemedi")?;
        let mut model = AnimatedModel::load_with_skins(resources, context, renderer, &body.model_path, &body.skins)?;
        model.catch_sun_glint();
        model.polish_armor(body.specular_power);
        if let Some(hair) = &appearance.hair {
            let skins = hair.skin.as_slice();
            if let Err(error) = model.add_linked_part_with_skins(resources, context, renderer, &hair.model_path, skins) {
                problems.push(format!("{error:#}"));
            }
        }
        if let Some(weapon) = &appearance.weapon {
            for weapon_model in &weapon.models {
                match model.attach_part(resources, context, renderer, &weapon_model.model_path, weapon_model.bone_name) {
                    Ok(handle) => model.polish_weapon(handle, weapon.specular_power),
                    Err(error) => problems.push(format!("{error:#}")),
                }
            }
        }
        // Without a line in the scale table the original client draws the sash at size zero: it is not there.
        if let Some(sash) = &appearance.sash
            && let Some(factors) = sash.scale
        {
            match model.attach_part(resources, context, renderer, &sash.model_path, sash.bone_name) {
                Ok(handle) => {
                    model.scale_part(handle, AttachmentScale { factors, center: sash_scale_center(look.race) });
                    model.polish_weapon(handle, sash.specular_power);
                    // Wings carry a motion in their model file; most sashes have none and hang still.
                    if let Ok(clip) = resources.animation_clip(&sash.model_path) {
                        model.play_own_motion(handle, clip);
                    }
                }
                Err(error) => problems.push(format!("{error:#}")),
            }
        }
        // Whoever wears a wedding dress is there at once.
        let wears_wedding_dress = Outfit::of_shape(body.shape) == Outfit::WeddingDress;
        let fade = if wears_wedding_dress { ActorFade::Solid } else { ActorFade::appearing() };
        Ok(Self { body: ActorBody::Animated(Box::new(model)), motions: look.motions.clone(), animator: ActorAnimator::new(signals), parts, mount_vnum: 0, equipment_shines: look.equipment_shines.clone(), holds_two_handed: appearance.motion_mode == MotionMode::TwoHandSword, mount: None, is_on_saddle: false, is_in_sight: false, fade, concealment: ConcealmentBlend::settled(1.0), wears_wedding_dress })
    }

    /// Smallest box around the actor's own body in its bind pose, in the body's space.
    fn body_bounds(&self) -> (Vec3, Vec3) {
        match &self.body {
            ActorBody::Animated(model) => model.bind_bounds(),
            ActorBody::Still(model) => model.geometry.bounds,
        }
    }

    /// Smallest box around what is shown of the actor, a rider's mount included, in model space.
    fn bounds(&self) -> (Vec3, Vec3) {
        let (minimum, maximum) = self.body_bounds();
        let Some(mount) = &self.mount else { return (minimum, maximum) };
        let (mount_minimum, mount_maximum) = mount.model.bind_bounds();
        (minimum.min(mount_minimum), (maximum + Vec3::Z * rider_raise(mount.seat_height)).max(mount_maximum))
    }

    /// Height of the model in its bind pose, for placing the name above it.
    fn height(&self) -> f32 {
        self.body_bounds().1.z + self.mount.as_ref().map_or(0.0, |mount| rider_raise(mount.seat_height))
    }

    /// How wide the body counts for fighting: half the smaller side of its footprint.
    fn body_radius(&self) -> f32 {
        let (minimum, maximum) = self.body_bounds();
        let footprint = maximum - minimum;
        (footprint.x.min(footprint.y) * 0.5).clamp(MINIMUM_BODY_RADIUS, MAXIMUM_BODY_RADIUS)
    }

    /// Where the bone called `bone_name` is in the current pose, in model space; the model's origin for an empty
    /// name, `None` when the body has no such bone (or no bones at all).
    fn bone_matrix(&self, bone_name: &str) -> Option<Mat4> {
        if bone_name.is_empty() {
            return Some(Mat4::IDENTITY);
        }
        match &self.body {
            ActorBody::Animated(model) => model.bone_world_matrix(bone_name).map(|bone_matrix| self.seat_matrix() * bone_matrix),
            ActorBody::Still(_) => None,
        }
    }

    /// Where the actor's own body stands, in model space: on the saddle of its mount, or on the ground.
    fn seat_matrix(&self) -> Mat4 {
        self.mount.as_ref().filter(|_| self.is_on_saddle).map_or(Mat4::IDENTITY, MountVisual::seat_matrix)
    }

    /// The motion file the animator's request stands for, if the actor has one; `variant_roll` (`0..100`) picks one of
    /// several.
    fn motion_for(motions: &ActorMotions, request: MotionRequest, variant_roll: u8) -> Option<&MotionClip> {
        match request {
            MotionRequest::Wait => motions.wait.pick(variant_roll),
            // Races without a moving motion slide in their standing one.
            MotionRequest::Moving => motions.moving().pick(variant_roll).or(motions.wait.pick(variant_roll)),
            MotionRequest::Walking => motions.walking().pick(variant_roll).or(motions.wait.pick(variant_roll)),
            MotionRequest::Attack { motion, variant, .. } => motions.attack(motion, variant).map(|attack| &attack.clip),
            MotionRequest::Damage => motions.damage.pick(variant_roll),
            MotionRequest::Dead => motions.dead.pick(variant_roll),
            MotionRequest::Emotion { motion_name } => motions.emotion(motion_name),
        }
    }

    /// Plays the motion that fits `signals` `elapsed_seconds` further and, while the actor is in sight, poses the
    /// body. The motion of an unseen actor goes on, so that it is where it should be when it comes into view, and so
    /// does its fading. Motions that can not be loaded are reported and treated as missing.
    fn animate(&mut self, resources: &ResourceManager, signals: &ActorSignals, elapsed_seconds: f32, problems: &mut Vec<String>) {
        self.fade.advance(elapsed_seconds);
        self.is_on_saddle = !signals.is_dead;
        if let ActorBody::Animated(model) = &mut self.body {
            self.animator.update(signals, elapsed_seconds, |request, variant_roll| Self::requested_motion(&self.motions, resources, request, variant_roll, problems));
            model.advance_own_motions(elapsed_seconds);
            if self.is_in_sight {
                Self::pose(model, &mut self.animator);
            }
        }
        // After the rider: the animal goes by what its rider is doing now.
        if let Some(mount) = &mut self.mount {
            mount.animator.update_under_rider(&self.animator, signals, elapsed_seconds, |request, variant_roll| Self::requested_motion(&mount.motions, resources, request, variant_roll, problems));
            if self.is_in_sight {
                Self::pose(&mut mount.model, &mut mount.animator);
            }
        }
    }

    /// Where something beside the bone called `bone_name` is, in the actor's space (`CActorInstance::
    /// UpdateAttachingInstances`). A body without that bone carries it at its feet (`AttachEffectByID`).
    fn place_beside_bone(&self, bone_name: &str, offset: Vec3) -> Mat4 {
        Mat4::from_translation(offset) * self.bone_matrix(bone_name).unwrap_or(Mat4::IDENTITY)
    }

    /// The effects the actor's own attack or skill began to show in the last [`Self::animate`].
    fn motion_effects(&self) -> impl Iterator<Item = &MotionEffect> {
        let progress = self.animator.attack_progress();
        let motion = progress.and_then(|progress| Self::motion_for(&self.motions, progress.request, 0));
        let effects = motion.map_or(&[][..], |motion| &motion.effects);
        effects.iter().flat_map(move |effect| std::iter::repeat_n(effect, progress.map_or(0, |progress| progress.times_passed(effect.time_seconds))))
    }

    /// What the actor's own motion sent flying in the last [`Self::animate`], and where it left (model space).
    fn launches(&self) -> Vec<(MotionLaunch, Vec3)> {
        let Some(progress) = self.animator.attack_progress() else { return Vec::new() };
        let launches = Self::motion_for(&self.motions, progress.request, 0).map_or(&[][..], |motion| &motion.launches);
        launches
            .iter()
            .flat_map(|launch| std::iter::repeat_n(launch, progress.times_passed(launch.time_seconds)))
            .map(|launch| {
                // The old client adds the bone's place without turning it the way the actor faces; here the arrow
                // leaves the hand that holds it.
                let bone_position = self.bone_matrix(&launch.bone_name).map_or(Vec3::ZERO, |bone_matrix| bone_matrix.w_axis.truncate());
                (launch.clone(), bone_position + Vec3::from(launch.offset))
            })
            .collect()
    }

    /// The middle of the body, in model space (`CActorInstance::OnGetFlyTargetPosition`).
    fn center(&self) -> Vec3 {
        let (minimum, maximum) = self.body_bounds();
        self.seat_matrix().transform_point3((minimum + maximum) * 0.5)
    }

    /// The one of `motions` an animator asks for, loaded. One that can not be loaded is reported and treated as missing.
    fn requested_motion(motions: &ActorMotions, resources: &ResourceManager, request: MotionRequest, variant_roll: u8, problems: &mut Vec<String>) -> Option<RequestedMotion> {
        let motion = Self::motion_for(motions, request, variant_roll)?;
        let pass_count = if let MotionRequest::Attack { pass_count, .. } = request { pass_count } else { 0 };
        let clip = resources.animation_clip(&motion.animation_path).map_err(|error| problems.push(format!("{error:#}"))).ok()?;
        Some(RequestedMotion { clip, motion_loop: motion.motion_loop(pass_count) })
    }

    /// Gives a model the pose its animator has come to.
    fn pose(model: &mut AnimatedModel, animator: &mut ActorAnimator) {
        if let Some(local_transforms) = animator.local_transforms(model.skeleton()) {
            model.apply_local_transforms(local_transforms);
        }
    }

    /// Takes the pose of a motion the actor does not choose itself (the character selection), `elapsed_seconds` after
    /// the last one. Such an actor is there at once.
    pub(super) fn take_pose_of(&mut self, playback: &AnimationPlayback, elapsed_seconds: f32) {
        self.fade = ActorFade::Solid;
        if let ActorBody::Animated(model) = &mut self.body {
            model.advance_own_motions(elapsed_seconds);
            model.apply_playback(playback);
        }
    }

    fn draw<'visual>(&'visual self, draw_list: &mut DrawList<'visual>, model_matrix: Mat4) {
        draw_list.draw_fading(self.fade.opacity() * self.concealment.opacity(), model_matrix.w_axis.truncate(), |draw_list| {
            if let Some(mount) = &self.mount {
                mount.model.draw(draw_list, model_matrix);
            }
            let body_matrix = model_matrix * self.seat_matrix();
            match &self.body {
                ActorBody::Animated(model) => model.draw(draw_list, body_matrix),
                ActorBody::Still(model) => model.draw(draw_list, body_matrix),
            }
        });
    }
}

/// The map being played on and where it lies in the game world.
struct PlayedMap {
    world: MapWorld,
    entry: AtlasEntry,
    /// The picture of the whole map for the area map (a pack path); `None` when the packs have none.
    area_picture_path: Option<String>,
    /// The people and gates the area map marks.
    area_marks: Vec<AreaMark>,
}

/// A map being loaded for a character that is about to enter it.
struct WorldEntrance {
    character: PlayedCharacter,
    position: Vec2,
    entry: AtlasEntry,
    world: MapWorld,
}

pub struct GameScene {
    renderer: Renderer,
    resources: Arc<ResourceManager>,
    atlas: MapAtlas,
    actor_catalog: ActorCatalog,
    /// The map blocks that turned out to have no picture for the mini map (pack paths).
    missing_mini_map_pictures: HashSet<String>,
    /// The names of monsters and stones, which the server leaves to the client.
    monster_names: MonsterNameTable,
    /// What the client knows about skills: names, icons, how far they go.
    skill_catalog: SkillCatalog,
    /// What the numbered texts of the server's chat lines (`[LS;429]`) say in the client's language.
    server_texts: ServerTexts,
    map: Option<PlayedMap>,
    /// The map being loaded behind the loading screen.
    entrance: Option<WorldEntrance>,
    /// The character shown in the character selection.
    stage: CharacterStage,
    projection: PerspectiveProjection,
    camera: OrbitCameraController,
    pub state: WorldState,
    movement: Option<PlayerMovement>,
    combat: PlayerCombat,
    /// Keeps a held button from telling the player every frame why no arrow flies.
    shot_refusals: RefusalTeller,
    /// The skill the character is using or walking up to its target for.
    skill: PlayerSkill,
    /// The skill whose motion is playing, as the scene needs it to report its hits.
    running_skill: Option<RunningSkill>,
    skill_cooldowns: SkillCooldowns,
    pub skill_statistics: SkillStatistics,
    pub emotion_statistics: EmotionStatistics,
    /// Why the last skill the player asked for was not used (for automated checks).
    pub last_skill_refusal: Option<SkillRefusal>,
    /// The character was walking up to an opponent last frame.
    was_approaching_opponent: bool,
    /// The body is still turning into the swing that just started.
    swing_turn: Option<SwingTurn>,
    pub combat_statistics: CombatStatistics,
    /// What the server still has to be told about the played character's fight, in order.
    outgoing_commands: Vec<NetworkCommand>,
    /// Actor (by vid) -> how it is shown; `None` for actors whose model could not be loaded (a name only).
    actor_visuals: HashMap<u32, Option<ActorVisual>>,
    /// Those the server took away, until they have faded.
    leaving_actors: Vec<LeavingActor>,
    /// How many faded away since the character entered the world (for automated checks).
    faded_actor_count: u32,
    /// The effects that play on actors, the lasting and the passing ones, loaded when first seen.
    effect_library: EffectLibrary,
    /// (actor vid, reason) -> the effect playing on that actor for that reason.
    playing_lasting_effects: HashMap<(u32, LastingEffectReason), PlayingLastingEffect>,
    /// Passing effects the server's packets asked for since the last frame.
    requested_effects: Vec<EffectRequest>,
    playing_passing_effects: Vec<PlayingPassingEffect>,
    /// Arrows and bolts in the air.
    flying_objects: FlyingObjects,
    /// What the server sent flying since the last frame.
    requested_flights: Vec<LaunchOrder<'static>>,
    /// How often each passing effect began since the character entered the world, by its name
    /// ([`EffectRequest::name`]; for automated checks).
    passing_effects_started: BTreeMap<Arc<str>, u32>,
    /// Ground item (by vid) -> how it is shown; `None` for items whose model could not be loaded (a name only).
    ground_item_visuals: HashMap<u32, Option<GroundItemVisual>>,
    /// Where the names of the ground items were drawn in the last frame: (vid, left, top, right, bottom) in
    /// pixels. A click on a name picks the item.
    ground_item_name_boxes: Vec<(u32, [f32; 4])>,
    /// The ground item the character is walking up to in order to pick it up.
    reserved_ground_item: Option<u32>,
    /// The NPC the played character was sent to talk to: it walks up to it, then the server is told of the click.
    reserved_actor_click: Option<u32>,
    /// How many clicks on NPCs the server was told of (for automated checks).
    pub actor_clicks_sent: u32,
    /// Ground items the server was already asked for by [`Self::pick_up_reachable_items`].
    requested_ground_items: HashSet<u32>,
    pub ground_item_statistics: GroundItemStatistics,
    /// What could not be loaded, one sentence each, newest last.
    pub problems: Vec<String>,
    /// The races seen that the client's race list (`npclist.txt`) does not have, each said once in the terminal.
    unlisted_races: HashSet<u32>,
    clock: Instant,
}

/// The client's item and monster tables, as an item tooltip looks things up in them.
struct ClientTables<'tables> {
    actor_catalog: &'tables ActorCatalog,
    monster_names: &'tables MonsterNameTable,
}

impl TooltipCatalog for ClientTables<'_> {
    fn item(&self, vnum: u32) -> Option<&ItemEntry> {
        self.actor_catalog.item(vnum)
    }

    fn monster_name(&self, vnum: u32) -> Option<&str> {
        self.monster_names.get(vnum)
    }
}

impl DialogueNames for ClientTables<'_> {
    fn item_name(&self, vnum: u32) -> Option<String> {
        self.actor_catalog.item(vnum).map(|entry| entry.name.clone()).filter(|name| !name.is_empty())
    }

    fn monster_name(&self, vnum: u32) -> Option<String> {
        self.monster_names.get(vnum).map(str::to_owned)
    }
}

impl GameScene {
    /// Opens the packs and the font. No map is loaded until [`Self::enter_world`].
    pub fn open(context: &GpuContext) -> Result<Self> {
        let pack_directory = pack_directory()?;
        let packs = PackCollection::open(&pack_directory).with_context(|| format!("paket klasörü açılamadı: {}", pack_directory.display()))?;
        let atlas = MapAtlas::parse(&packs.read(ATLAS_FILE).with_context(|| format!("harita listesi okunamadı: {ATLAS_FILE}"))?);
        let actor_catalog = ActorCatalog::load(&packs);
        let mut catalog_problems = actor_catalog.problems.clone();
        let monster_names = MonsterNameTable::from_packs(&packs, CLIENT_LANGUAGE).map_err(|error| catalog_problems.push(format!("{error:#}"))).unwrap_or_default();
        let skill_catalog = SkillCatalog::from_packs(&packs, CLIENT_LANGUAGE).map_err(|error| catalog_problems.push(format!("{error:#}"))).unwrap_or_default();
        let server_texts = ServerTexts::from_packs(&packs, CLIENT_LANGUAGE).map_err(|error| catalog_problems.push(format!("{error:#}"))).unwrap_or_default();
        let resources = Arc::new(ResourceManager::new(packs, ResourceBudgets::default()));
        let DiscoveredFont { face, .. } = discover_interface_font()?;
        let mut renderer = Renderer::with_font(context, face);
        // What polished armor and polished weapons mirror (`CPythonApplication::Create` → `CreateSphereMap`).
        // Without the pictures equipment is simply not shiny.
        match (resources.texture(context, ARMOR_SPHERE_MAP_FILE), resources.texture(context, WEAPON_SPHERE_MAP_FILE)) {
            (Ok(armor_sphere_map), Ok(weapon_sphere_map)) => renderer.set_sphere_maps(context, &armor_sphere_map, &weapon_sphere_map),
            (armor_sphere_map, weapon_sphere_map) => catalog_problems.extend([armor_sphere_map.err(), weapon_sphere_map.err()].into_iter().flatten().map(|error| format!("{error:#}"))),
        }
        let mut projection = PerspectiveProjection::game_default(1.0);
        projection.set_viewport_size(context.size().width, context.size().height);
        let mut camera = OrbitCameraController::new(Vec3::ZERO, CAMERA_START_DISTANCE);
        camera.minimum_distance = CAMERA_MINIMUM_DISTANCE;
        camera.maximum_distance = CAMERA_MAXIMUM_DISTANCE;
        camera.pitch_radians = CAMERA_START_PITCH_DEGREES.to_radians();
        let flying_objects = FlyingObjects::new(context, &renderer);
        Ok(Self {
            renderer,
            resources,
            atlas,
            actor_catalog,
            missing_mini_map_pictures: HashSet::new(),
            monster_names,
            skill_catalog,
            server_texts,
            map: None,
            entrance: None,
            stage: CharacterStage::default(),
            projection,
            camera,
            state: WorldState::default(),
            movement: None,
            combat: PlayerCombat::default(),
            shot_refusals: RefusalTeller::default(),
            skill: PlayerSkill::default(),
            running_skill: None,
            skill_cooldowns: SkillCooldowns::default(),
            skill_statistics: SkillStatistics::default(),
            emotion_statistics: EmotionStatistics::default(),
            last_skill_refusal: None,
            was_approaching_opponent: false,
            swing_turn: None,
            combat_statistics: CombatStatistics::default(),
            outgoing_commands: Vec::new(),
            actor_visuals: HashMap::new(),
            leaving_actors: Vec::new(),
            faded_actor_count: 0,
            effect_library: EffectLibrary::default(),
            playing_lasting_effects: HashMap::new(),
            requested_effects: Vec::new(),
            playing_passing_effects: Vec::new(),
            flying_objects,
            requested_flights: Vec::new(),
            passing_effects_started: BTreeMap::new(),
            ground_item_visuals: HashMap::new(),
            ground_item_name_boxes: Vec::new(),
            reserved_ground_item: None,
            reserved_actor_click: None,
            actor_clicks_sent: 0,
            requested_ground_items: HashSet::new(),
            ground_item_statistics: GroundItemStatistics::default(),
            problems: catalog_problems,
            unlisted_races: HashSet::new(),
            clock: Instant::now(),
        })
    }

    /// Remembers something that could not be loaded; the same sentence is kept once.
    pub fn note_problem(&mut self, problem: String) {
        if !self.problems.contains(&problem) {
            self.problems.push(problem);
        }
    }

    /// The translated texts of the interface in the client's language, read from the packs.
    pub fn interface_texts(&self) -> Result<InterfaceTexts> {
        InterfaceTexts::from_packs(self.resources.packs(), CLIENT_LANGUAGE)
    }

    /// Seconds on the scene's clock; the time base of the world state.
    pub fn now(&self) -> f64 {
        self.clock.elapsed().as_secs_f64()
    }

    /// Call after the context's target changed size.
    pub fn viewport_resized(&mut self, context: &GpuContext) {
        self.projection.set_viewport_size(context.size().width, context.size().height);
    }

    pub fn measure_text(&mut self, text: &str, size_pixels: f32) -> [f32; 2] {
        self.renderer.measure_text(text, size_pixels)
    }

    /// Name of the map being played on.
    pub fn map_name(&self) -> Option<&str> {
        self.map.as_ref().map(|map| map.entry.name.as_str())
    }

    /// The played character's game world position.
    pub fn player_position(&self) -> Option<Vec2> {
        self.movement.as_ref().map(|movement| movement.position)
    }

    pub fn is_player_moving(&self) -> bool {
        self.movement.as_ref().is_some_and(PlayerMovement::is_moving)
    }

    /// Starts loading the map `character` stands on; the frames go on meanwhile. [`Self::entrance_progress`] says how
    /// far that is and [`Self::enter_world`] goes in. Returns the map's name.
    pub fn prepare_world(&mut self, context: &GpuContext, character: PlayedCharacter) -> Result<String> {
        self.leave_world();
        let position = Vec2::new(character.x as f32, character.y as f32);
        let entry = self.atlas.locate(position).cloned().ok_or_else(|| anyhow!("({}, {}) konumu hiçbir haritada değil", character.x, character.y))?;
        let mut world = MapWorld::open(context, &self.renderer, &self.resources, &entry.name, None)?;
        world.prepare_focus(context, &self.renderer, &self.resources, entry.to_map_position(position));
        let map_name = entry.name.clone();
        self.entrance = Some(WorldEntrance { character, position, entry, world });
        Ok(map_name)
    }

    /// Whether a character is about to enter a map that is still loading.
    pub fn is_entering(&self) -> bool {
        self.entrance.is_some()
    }

    /// How much (0 to 1) of the ground around the character that is about to enter is there; `None` when nobody is.
    pub fn entrance_progress(&mut self) -> Option<f32> {
        self.entrance.as_mut().map(|entrance| entrance.world.prepared_share())
    }

    /// The played character is somewhere else, or nobody is played any more: its map is not shown on.
    pub fn leave_world(&mut self) {
        self.map = None;
        self.entrance = None;
    }

    /// Starts playing the character [`Self::prepare_world`] was asked for: what is still missing around it is loaded at
    /// once, and the camera goes behind it. Does nothing when nobody is about to enter.
    pub fn enter_world(&mut self, context: &GpuContext) {
        let Some(WorldEntrance { character, position, entry, mut world }) = self.entrance.take() else { return };
        world.focus_on(context, &self.renderer, &self.resources, entry.to_map_position(position));
        for problem in world.problems() {
            self.note_problem(problem.clone());
        }
        let area_picture_path = area_picture_paths(&entry.name).into_iter().find(|path| self.resources.packs().contains(path));
        let area_marks = self.area_marks_of(&entry.name);
        self.map = Some(PlayedMap { world, entry, area_picture_path, area_marks });
        self.movement = Some(PlayerMovement::new(position, 0.0));
        self.combat = PlayerCombat::default();
        self.skill = PlayerSkill::default();
        self.running_skill = None;
        self.skill_cooldowns = SkillCooldowns::default();
        self.was_approaching_opponent = false;
        self.swing_turn = None;
        self.outgoing_commands.clear();
        self.state.begin(character);
        self.actor_visuals.clear();
        self.leaving_actors.clear();
        self.faded_actor_count = 0;
        self.playing_lasting_effects.clear();
        self.requested_effects.clear();
        self.playing_passing_effects.clear();
        self.flying_objects.clear();
        self.requested_flights.clear();
        self.passing_effects_started.clear();
        self.ground_item_visuals.clear();
        self.ground_item_name_boxes.clear();
        self.reserved_ground_item = None;
        self.requested_ground_items.clear();
        // Behind a character facing 0 degrees (game world +y, drawn toward -Y) is the +Y side.
        self.camera.yaw_radians = std::f32::consts::PI;
        self.follow_player();
    }

    /// Whom the stage of the character selection shows from now on; `None` empties it, and lets go of its picture.
    pub fn set_staged_character(&mut self, context: &GpuContext, character: Option<StagedCharacter>) {
        if self.stage.asked_for == character {
            return;
        }
        let is_same_look = matches!((&self.stage.asked_for, &character), (Some(asked_for), Some(character)) if asked_for.looks_like(character));
        self.stage.asked_for = character.clone();
        match character {
            None => self.stage = CharacterStage::default(),
            Some(character) if is_same_look => {
                if let Some(actor) = &mut self.stage.actor {
                    actor.set_setting_out(character.is_setting_out);
                }
            }
            Some(character) => {
                let parts = staged_parts(&character.clothes, |vnum| self.actor_catalog.item(vnum));
                // Only the look is taken from it: the stage says itself what is played.
                let visual = self.load_actor_visual(context, character.race, parts, 0, &ActorSignals::default());
                self.stage.actor = visual.map(|visual| {
                    let motions = visual.motions.clone();
                    let mut clip_of = |motion: Option<&MotionClip>| motion.and_then(|motion| self.resources.animation_clip(&motion.animation_path).map_err(|error| self.note_problem(format!("{error:#}"))).ok());
                    // Whoever holds a weapon stands with it as in the world (`MakeCharacter`).
                    let own_wait = motions.selection_wait.as_ref().filter(|_| character.clothes.costume_weapon == 0);
                    let motions = StageMotions { waiting: clip_of(own_wait.or(motions.wait.first())), setting_out: clip_of(motions.selection_start.as_ref()) };
                    StageActor::new(character, visual, motions)
                });
            }
        }
    }

    /// Plays the character on the stage `elapsed_seconds` further.
    pub fn advance_stage(&mut self, elapsed_seconds: f32) {
        if let Some(actor) = &mut self.stage.actor {
            actor.advance(elapsed_seconds);
        }
    }

    /// Draws the character on the stage and hands the picture out for a part of `part_size` (its own units) at `scale`.
    /// Empty while nobody is on it.
    pub fn stage_pieces(&mut self, context: &GpuContext, part_size: [f32; 2], scale: f32) -> Vec<EmbeddedPiece> {
        let Some(actor) = &self.stage.actor else { return Vec::new() };
        let size = CharacterStage::picture_size(part_size, scale);
        if self.stage.picture.as_ref().is_none_or(|picture| picture.target.size() != size) {
            let target = self.renderer.create_picture_target(context, size);
            self.stage.picture = Some(StagePicture { shown: Arc::new(LoadedInterfacePicture::new(target.image().clone(), None)), target });
        }
        let Some(picture) = &self.stage.picture else { return Vec::new() };
        let mut draw_list = DrawList::new();
        actor.visual.draw(&mut draw_list, Mat4::IDENTITY);
        // What is not the character stays see-through: the theme's picture lies behind it.
        let view = FrameView::new(stage_camera(size.width as f32 / size.height as f32), DirectionalLight::default(), [0.0; 4]);
        self.renderer.render_picture(context, &picture.target, &view, &draw_list);
        vec![EmbeddedPiece { picture: Some(picture.shown.clone()), rectangle: PixelRectangle { left: 0.0, top: 0.0, right: part_size[0], bottom: part_size[1] }, color: [1.0; 4], rotation_radians: 0.0 }]
    }

    /// Takes one packet of the loading or game phase into the world state.
    pub fn handle_server_event(&mut self, event: ServerEvent) {
        // The server names many of its lines by number; the player reads them in the client's language.
        let event = match event {
            ServerEvent::Chat(message) => ServerEvent::Chat(ChatMessage { text: self.server_texts.translate(&message.text), ..message }),
            // The texts of a quest of the quest list are numbered, too (`RecvQuestInfoPacket`).
            ServerEvent::QuestChanged(notice) => {
                let translate = |text: Option<String>| text.map(|text| self.server_texts.translate(&text));
                ServerEvent::QuestChanged(QuestNotice { title: translate(notice.title), clock_name: translate(notice.clock_name), counter_name: translate(notice.counter_name), ..notice })
            }
            other => other,
        };
        // The server's own idea of where the played character first stands and looks. A character that is in the world
        // already only appears anew (it mounts or dismounts) and keeps looking where it looks.
        if let ServerEvent::CharacterAdded(added) = &event
            && Some(added.vid) == self.state.player_vid()
            && self.state.player_actor().is_none()
            && let Some(movement) = &mut self.movement
            && !movement.is_moving()
        {
            movement.facing_degrees = added.angle.rem_euclid(360.0);
        }
        match &event {
            ServerEvent::Damaged { vid, .. } if Some(*vid) == self.state.player_vid() => self.combat_statistics.damage_numbers_taken += 1,
            ServerEvent::Damaged { .. } => self.combat_statistics.damage_numbers_dealt += 1,
            ServerEvent::Died { .. } => self.combat_statistics.deaths_seen += 1,
            ServerEvent::GroundItemAdded { .. } => self.ground_item_statistics.items_seen += 1,
            ServerEvent::GroundItemRemoved { .. } => self.ground_item_statistics.items_removed += 1,
            _ => {}
        }
        self.requested_effects.extend(match &event {
            ServerEvent::Damaged { vid, flag, .. } => EffectRequest::of_damage(*vid, *flag),
            ServerEvent::SpecialEffectShown { vid, kind } => EffectRequest::of_special_effect(*vid, *kind),
            ServerEvent::EffectFileShown { vid, effect_file } => EffectRequest::of_effect_file(*vid, effect_file),
            _ => None,
        });
        if let ServerEvent::FlightSent { kind, start_vid, end_vid } = event {
            self.request_sent_flight(kind, start_vid, end_vid);
        }
        if let ServerEvent::CharacterRemoved { vid } = &event {
            self.let_fade_away(*vid);
        }
        let newly_added = if let ServerEvent::CharacterAdded(added) = &event { Some((added.vid, added.race_num)) } else { None };
        let newly_described = if let ServerEvent::CharacterDescribed(description) = &event { Some(description.vid) } else { None };
        let now = self.now();
        self.state.apply(event, now);
        // The server names players and NPCs; everybody else gets the name of the client's own table
        // (`CPythonNonPlayer::GetName`).
        if let Some((vid, race)) = newly_added
            && self.state.actor(vid).is_some_and(|actor| actor.kind.is_named_by_client())
            && let Some(name) = self.monster_names.get(race)
        {
            self.state.name_actor(vid, name);
        }
        // An NPC is named by the server in the server's language: the client's table has it in the client's.
        if let Some(actor) = newly_described.and_then(|vid| self.state.actor(vid)).filter(|actor| actor.kind == ActorKind::NonPlayer) {
            let (vid, name) = (actor.vid, translated_npc_name(&actor.name, actor.race, self.monster_names.get(actor.race)));
            self.state.name_actor(vid, &name);
        }
    }

    /// Takes the body of the actor `vid`, whom the server is about to take away, out of the world and lets it fade
    /// where it is. The played character is gone at once (`__RemoveCharacterManagerActor`).
    fn let_fade_away(&mut self, vid: u32) {
        let Some(mut visual) = self.actor_visuals.remove(&vid).flatten() else { return };
        let Some(actor) = self.state.actor(vid).filter(|_| Some(vid) != self.state.player_vid()).cloned() else { return };
        // Whoever hides does not show itself by leaving.
        if self.concealment_of(&actor, visual.wears_wedding_dress).is_unseen() {
            return;
        }
        visual.fade = ActorFade::leaving();
        let lasting_effects = self.playing_lasting_effects.extract_if(|(actor_vid, _), _| *actor_vid == vid);
        let mut effects: Vec<LeavingEffect> = lasting_effects.map(|((_, reason), playing)| LeavingEffect { effect_file: playing.effect_file, bone_name: reason.bone_name().into(), offset: Vec3::ZERO, instance: playing.instance }).collect();
        for playing in std::mem::take(&mut self.playing_passing_effects) {
            match playing.anchor {
                PassingEffectAnchor::Bone { actor_vid, bone_name, offset } if actor_vid == vid => effects.push(LeavingEffect { effect_file: playing.effect_file, bone_name, offset, instance: playing.instance }),
                anchor => self.playing_passing_effects.push(PlayingPassingEffect { anchor, ..playing }),
            }
        }
        self.leaving_actors.push(LeavingActor { actor, visual, effects });
    }

    /// How much the played character sees of `actor`.
    fn concealment_of(&self, actor: &Actor, wears_wedding_dress: bool) -> Concealment {
        let player = self.state.player_vid().and_then(|vid| self.state.actor(vid));
        let is_game_master = player.is_some_and(|player| player.has_affect(affect_bit::GAME_MASTER));
        Concealment::of(actor, wears_wedding_dress, Onlooker { is_oneself: Some(actor.vid) == self.state.player_vid(), is_game_master })
    }

    /// How much the played character sees of the actor `vid`; one without a body here hides nothing.
    fn concealment_of_shown(&self, vid: u32) -> Concealment {
        match (self.state.actor(vid), self.actor_visuals.get(&vid)) {
            (Some(actor), Some(Some(visual))) => self.concealment_of(actor, visual.wears_wedding_dress),
            _ => Concealment::NONE,
        }
    }

    /// The name shown for the item `vnum`: the item table's, or its number when the table does not know it.
    fn item_display_name(catalog: &ActorCatalog, vnum: u32) -> String {
        catalog.item(vnum).map(|entry| entry.name.as_str()).filter(|name| !name.is_empty()).map_or_else(|| format!("eşya {vnum}"), str::to_string)
    }

    /// Who looks at an item's tooltip: what the played character is too low for, or of the wrong race for, is
    /// marked there. `now_seconds` is the time remaining times are counted from, in seconds since 1970.
    fn tooltip_viewer(&self, now_seconds: i64) -> TooltipViewer {
        let player = self.state.player_actor();
        TooltipViewer {
            level: self.state.status.level,
            race: player.and_then(|actor| PlayerRace::from_vnum(actor.race)),
            now_seconds,
            game_master: player.is_some_and(|actor| actor.has_affect(affect_bit::GAME_MASTER)),
        }
    }

    /// An item of the played character as the interface shows it; `None` for an item the client's tables have no
    /// picture for.
    fn shown_owned_item(&self, owned: &OwnedItem, viewer: TooltipViewer, texts: &InterfaceTexts) -> Option<InventoryItem> {
        let row = self.actor_catalog.item(owned.vnum)?;
        let entry = &entry_of_item(row, owned.vnum);
        let catalog = ClientTables { actor_catalog: &self.actor_catalog, monster_names: &self.monster_names };
        Some(InventoryItem {
            cell: owned.place.cell,
            vnum: owned.vnum,
            icon_path: entry.icon_path.clone()?,
            height_cells: u32::from(entry.details.size.max(1)),
            count: owned.properties.count,
            tooltip: item_tooltip_lines(entry, &owned.properties, viewer, &catalog, texts),
            effect_on_items: effect_on_items(entry),
            is_switched_on: is_switched_on(entry.vnum, &owned.properties),
        })
    }

    /// The items of the played character's inventory window (carried and worn) as the inventory screen shows
    /// them. An item the client's tables have no picture for cannot be shown; it is left out and said once.
    ///
    /// `now_seconds` is the time remaining times are counted from, in seconds since 1970.
    pub fn inventory_items(&mut self, texts: &InterfaceTexts, now_seconds: i64) -> Vec<InventoryItem> {
        let viewer = self.tooltip_viewer(now_seconds);
        let (mut items, mut vnums_without_picture) = (Vec::new(), Vec::new());
        for owned in self.state.owned_items().filter(|owned| u32::from(owned.place.window) == INVENTORY) {
            match self.shown_owned_item(owned, viewer, texts) {
                Some(item) => items.push(item),
                None => vnums_without_picture.push(owned.vnum),
            }
        }
        for vnum in vnums_without_picture {
            let problem = format!("eşya {vnum} envanterde gösterilemiyor: item_list.txt içinde ikonu yok");
            if !self.problems.contains(&problem) {
                self.problems.push(problem);
            }
        }
        items.sort_by_key(|item| item.cell);
        items
    }

    /// What a shop sells as its window shows it, each item in the shop's cell it lies in and with its price under the
    /// tooltip. One the client's tables have no picture for is left out, as in [`Self::inventory_items`].
    pub fn shop_items(&self, offers: &[ShopOffer], texts: &InterfaceTexts, now_seconds: i64) -> Vec<InventoryItem> {
        let viewer = self.tooltip_viewer(now_seconds);
        let shown = offers.iter().filter_map(|offer| {
            let item = OwnedItem { place: ItemPlace { window: 0, cell: u16::from(offer.cell) }, vnum: offer.vnum, properties: offer.properties };
            let mut item = self.shown_owned_item(&item, viewer, texts)?;
            item.tooltip.extend(offer_price_lines(offer, texts));
            Some(item)
        });
        shown.collect()
    }

    /// What lies on one side of a trade's table as the trade window shows it, each item in the table's cell it lies in. One
    /// the client's tables have no picture for is left out, as in [`Self::inventory_items`].
    pub fn laid_items(&self, items: &[LaidItem], texts: &InterfaceTexts, now_seconds: i64) -> Vec<InventoryItem> {
        let viewer = self.tooltip_viewer(now_seconds);
        let owned = items.iter().map(|item| OwnedItem { place: ItemPlace { window: 0, cell: u16::from(item.cell) }, vnum: item.vnum, properties: item.properties });
        owned.filter_map(|item| self.shown_owned_item(&item, viewer, texts)).collect()
    }

    /// What lies in a storage of the account as its window shows it, each item in the storage's cell it lies in. One the
    /// client's tables have no picture for is left out, as in [`Self::inventory_items`].
    pub fn stored_items(&self, items: &[StoredItem], texts: &InterfaceTexts, now_seconds: i64) -> Vec<InventoryItem> {
        let viewer = self.tooltip_viewer(now_seconds);
        let owned = items.iter().map(|item| OwnedItem { place: ItemPlace { window: 0, cell: u16::from(item.cell) }, vnum: item.vnum, properties: item.properties });
        owned.filter_map(|item| self.shown_owned_item(&item, viewer, texts)).collect()
    }

    /// A chest of the bag and what it can give, as the chest window shows them. One the client's tables have no picture for is
    /// left out, as in [`Self::inventory_items`].
    pub fn chest_items(&self, look: &ChestLook, texts: &InterfaceTexts, now_seconds: i64) -> ShownChest {
        let viewer = self.tooltip_viewer(now_seconds);
        let chest = self.state.owned_item(ItemPlace { window: INVENTORY as u8, cell: look.cell }).and_then(|owned| self.shown_owned_item(owned, viewer, texts));
        let contents = look.items().iter().filter_map(|item| {
            let properties = ItemProperties { count: u16::from(item.count), ..ItemProperties::default() };
            self.shown_owned_item(&OwnedItem { place: ItemPlace { window: 0, cell: cell_over_all_pages(item) }, vnum: item.vnum, properties }, viewer, texts)
        });
        ShownChest { chest, contents: contents.collect() }
    }

    /// What the client's tables say about a costume the wardrobe keeps; `None` for an item that is none, or that they have
    /// no picture for.
    pub fn costume_traits(&self, vnum: u32) -> Option<CostumeTraits> {
        self.actor_catalog.item(vnum).and_then(|row| CostumeTraits::of_item(&entry_of_item(row, vnum)))
    }

    /// What the wardrobe has to know about the played character.
    pub fn wardrobe_wearer(&self) -> WardrobeWearer {
        WardrobeWearer { race: self.player_race(), held_weapon: self.worn_weapon_sub_type(WEAR_WEAPON).map(u32::from) }
    }

    /// Whether the client's tables call the item a chest (`ITEM_GIFTBOX`), which is what the server goes by too.
    pub fn is_chest(&self, vnum: u32) -> bool {
        self.actor_catalog.item(vnum).is_some_and(|entry| u32::from(entry.details.item_type) == ITEM_GIFTBOX)
    }

    /// How many cells an item is high; one for an item the client's tables do not know.
    pub fn item_height(&self, vnum: u32) -> u8 {
        self.actor_catalog.item(vnum).map_or(1, |entry| entry.details.size.max(1))
    }

    /// Whether the item may be given to another player (`ITEM_ANTIFLAG_GIVE`). The server says no to one the client's
    /// tables do not know, if it has to.
    pub fn may_be_given(&self, vnum: u32) -> bool {
        self.actor_catalog.item(vnum).is_none_or(|entry| entry.details.anti_flags & ITEM_ANTIFLAG_GIVE == 0)
    }

    /// The other player `vid`, as far as the character sees it.
    pub fn visible_player(&self, vid: u32) -> Option<&Actor> {
        self.state.actor(vid).filter(|actor| actor.kind == ActorKind::Player && Some(actor.vid) != self.state.player_vid())
    }

    /// What a shopkeeper gives for `count` of the item `vnum`; `None` when nobody takes it.
    pub fn sale_price(&self, vnum: u32, count: u16) -> Option<i64> {
        sale_price(&self.actor_catalog.item(vnum)?.details, count)
    }

    /// The items of the played character that are something to the alchemy: dragon stones, carried and worn, and what is
    /// used on them. One the client's tables have no picture for is left out, as in [`Self::inventory_items`].
    pub fn alchemy_items(&self, texts: &InterfaceTexts, now_seconds: i64) -> AlchemyItems {
        let viewer = self.tooltip_viewer(now_seconds);
        let items = self.state.owned_items().filter(|owned| matches!(u32::from(owned.place.window), INVENTORY | DRAGON_SOUL_INVENTORY)).filter_map(|owned| {
            let role = alchemy_role(owned.vnum, self.actor_catalog.item(owned.vnum)?, &owned.properties);
            (role != AlchemyRole::Other).then(|| Some(AlchemyItem { place: owned.place, role, shown: self.shown_owned_item(owned, viewer, texts)? })).flatten()
        });
        AlchemyItems::new(items.collect())
    }

    /// The job of the played character; `None` before the character is in the world.
    fn player_job(&self) -> Option<PlayerJob> {
        self.state.player_actor().and_then(|actor| PlayerRace::from_vnum(actor.race)).map(PlayerRace::job)
    }

    /// The skill in the slot `skill_slot` of the played character's skill table (what the quick slot bar names a
    /// skill by).
    pub fn skill_in_slot(&self, skill_slot: u8) -> Option<u32> {
        skill_vnum_in_slot(self.player_job()?, self.state.skill_group(), skill_slot)
    }

    /// The slot of the played character's skill table the skill `vnum` lies in.
    pub fn slot_of_skill(&self, vnum: u32) -> Option<u8> {
        skill_slot_of(self.player_job()?, self.state.skill_group(), vnum)
    }

    /// What the slot at `position` of the quick slot bar shows (`RefreshQuickSlot`): the item in the cell it
    /// points at, or the skill in the skill slot it points at with how far it is trained and how much of its
    /// rest is left. `None` for an empty slot, and for one that points at nothing right now (the item is gone).
    fn shown_quick_slot(&self, position: u8, viewer: TooltipViewer, texts: &InterfaceTexts) -> Option<ShownQuickSlot> {
        match self.state.quick_slots().content(position)? {
            QuickSlotContent::Item { cell } => {
                let item = self.shown_owned_item(self.state.owned_item(ItemPlace { window: INVENTORY as u8, cell: u16::from(cell) })?, viewer, texts)?;
                // A single item shows no number, like the old client.
                Some(ShownQuickSlot { icon_path: item.icon_path, count_text: (item.count > 1).then(|| item.count.to_string()), tooltip: item.tooltip, is_marked: item.is_switched_on, rest_share: 0.0 })
            }
            QuickSlotContent::Skill { skill_slot } => {
                let vnum = self.skill_in_slot(skill_slot)?;
                let skill = self.skill_catalog.get(vnum)?;
                let rank = ShownSkillRank::of(self.state.skill_rank(vnum));
                Some(ShownQuickSlot { icon_path: skill.grade_icon_paths.as_ref()?[rank.grade_column()].clone(), count_text: rank.level_text(), tooltip: skill_tooltip_lines(skill, rank, &self.skill_formula_values(), texts), is_marked: self.is_skill_switched_on(vnum), rest_share: self.skill_rest_share(vnum) })
            }
            QuickSlotContent::Emotion { index } => {
                let emotion = Self::listed_emotion(emotion_of(index)?, texts);
                Some(ShownQuickSlot { icon_path: emotion.icon_path, count_text: None, tooltip: emotion.tooltip, is_marked: false, rest_share: 0.0 })
            }
        }
    }

    /// Lays the screens of `interface` out on `surface` with the renderer's font and the packs' pictures, so that
    /// the places of their parts can be asked for before the frame is drawn.
    pub fn lay_out_interface(&mut self, context: &GpuContext, interface: &mut InterfaceHost, surface: InterfaceSurface) {
        interface.layout(surface, context, &mut self.renderer, &self.resources);
    }

    /// The names of the other members of the party who are on the map being played on, and where they are on it
    /// (centimetres from the map's first corner).
    fn party_places(&self) -> Vec<(&str, Vec2)> {
        let Some(map) = &self.map else { return Vec::new() };
        let (width, height) = map.world.map().block_count();
        let map_size = Vec2::new(f32::from(width), f32::from(height)) * BLOCK_SIDE_LENGTH;
        let places = self.state.party().places_of_others(|vid| self.state.actor(vid).map(|actor| actor.position)).map(|(name, position)| (name, map.entry.to_map_position(position)));
        // The server does not say which map a member is on; one on another map is beyond the edges of this one.
        places.map(|(name, position)| (name, Vec2::new(position.x, position.y))).filter(|(_, place)| place.cmpge(Vec2::ZERO).all() && place.cmple(map_size).all()).collect()
    }

    /// What the mini map shows right now, for a map window of `window_size` (its own units) at `scale`: the
    /// pictures of the map's blocks around the played character, the marks of the actors in sight and, in the
    /// middle, the mark of the character itself. Back to front, in the units and from the corner of the window
    /// ([`crate::game::mini_map`]). Empty while no character is played.
    pub fn mini_map_pieces(&mut self, context: &GpuContext, scale: f32, window_size: [f32; 2]) -> Vec<EmbeddedPiece> {
        let (Some(map), Some(player_position)) = (&self.map, self.player_position()) else { return Vec::new() };
        let center = map.entry.to_map_position(player_position);
        let view = MiniMapView { center: Vec2::new(center.x, center.y), scale, window_size };
        let mut pieces = Vec::new();
        for block in view.visible_blocks(map.world.map().block_count()) {
            let picture_path = block_file_path(&map.world.map().data_directory, block.x, block.y, MINI_MAP_BLOCK_PICTURE_NAME);
            // A block without a picture is asked for once, not every frame.
            if self.missing_mini_map_pictures.contains(&picture_path) {
                continue;
            }
            match self.resources.interface_picture(context, &self.renderer, &picture_path) {
                Ok(picture) => pieces.push(EmbeddedPiece { picture: Some(picture), rectangle: view.block_rectangle(block), color: MINI_MAP_UNTINTED, rotation_radians: 0.0 }),
                Err(_) => {
                    self.missing_mini_map_pictures.insert(picture_path);
                }
            }
        }
        let Ok(mark) = self.resources.interface_picture(context, &self.renderer, MINI_MAP_MARK_PICTURE_PATH) else { return pieces };
        let mark_size = mark.size();
        let player_vid = self.state.player_vid();
        // Marks of one sort lie under the marks of the sorts after it, as the old client draws them.
        for mark_kind in [MarkKind::Monster, MarkKind::OtherPlayer, MarkKind::PartyMember, MarkKind::NonPlayer, MarkKind::Stone, MarkKind::Warp].into_iter().filter(|kind| kind.is_shown_at(scale)) {
            if mark_kind == MarkKind::PartyMember {
                let color = party_mark_color(self.now());
                pieces.extend(self.party_places().into_iter().map(|(_, place)| EmbeddedPiece { picture: Some(mark.clone()), rectangle: view.party_mark_rectangle(place, mark_size), color, rotation_radians: 0.0 }));
                continue;
            }
            let marked = self.state.actors().filter(|actor| Some(actor.vid) != player_vid && MarkKind::of_actor(actor.kind) == Some(mark_kind) && !self.state.party().has_actor(actor.vid) && self.concealment_of_shown(actor.vid).is_drawn);
            for actor in marked {
                let position = map.entry.to_map_position(actor.position);
                if let Some(rectangle) = view.mark_rectangle(Vec2::new(position.x, position.y), mark_size) {
                    pieces.push(EmbeddedPiece { picture: Some(mark.clone()), rectangle, color: mark_kind.color(), rotation_radians: 0.0 });
                }
            }
        }
        let facing_degrees = self.movement.as_ref().map_or(0.0, |movement| movement.facing_degrees);
        pieces.push(EmbeddedPiece { picture: Some(mark), rectangle: view.centered_rectangle(Vec2::ZERO, mark_size), color: MINI_MAP_UNTINTED, rotation_radians: player_mark_rotation_radians(facing_degrees) });
        pieces
    }

    /// The people and gates the area map of the map `map_name` marks: the places of the map's point file, named
    /// and sorted by the monster table. A map without such a file has no marks.
    fn area_marks_of(&self, map_name: &str) -> Vec<AreaMark> {
        let Ok(data) = self.resources.packs().read(&map_points_path(CLIENT_LANGUAGE, map_name)) else { return Vec::new() };
        parse_map_points(&data).into_iter().filter_map(|point| area_mark(point, self.monster_names.get(point.vnum), self.monster_names.actor_type(point.vnum))).collect()
    }

    /// The map being played on and its picture for the area map, as the arithmetic wants them; `None` on a map
    /// without such a picture (or with one that cannot be read).
    fn area_map_view(&self, context: &GpuContext) -> Option<AreaMapView> {
        let map = self.map.as_ref()?;
        let picture = self.resources.interface_picture(context, &self.renderer, map.area_picture_path.as_deref()?).ok()?;
        let block_count = map.world.map().block_count();
        Some(AreaMapView { map_size: Vec2::new(f32::from(block_count.0), f32::from(block_count.1)) * BLOCK_SIDE_LENGTH, picture_size: picture.size() })
    }

    /// Width and height of the area map's picture of the map being played on, in the picture's pixels; `None`
    /// on a map that has none.
    pub fn area_map_picture_size(&self, context: &GpuContext) -> Option<[f32; 2]> {
        self.area_map_view(context).map(|view| view.picture_size)
    }

    /// What the area map shows right now: the picture of the whole map, the marks of its people, then of its
    /// gates, the members of the party and, blinking, the mark of the played character turned the way it faces. Back to front, in the
    /// picture's pixels from its top left corner ([`crate::game::area_map`]). Empty on a map without a picture.
    pub fn area_map_pieces(&mut self, context: &GpuContext) -> Vec<EmbeddedPiece> {
        let (Some(view), Some(map)) = (self.area_map_view(context), &self.map) else { return Vec::new() };
        let Some(picture) = map.area_picture_path.as_deref().and_then(|path| self.resources.interface_picture(context, &self.renderer, path).ok()) else { return Vec::new() };
        let mut pieces = vec![EmbeddedPiece { picture: Some(picture), rectangle: PixelRectangle { left: 0.0, top: 0.0, right: view.picture_size[0], bottom: view.picture_size[1] }, color: MINI_MAP_UNTINTED, rotation_radians: 0.0 }];
        if let Ok(mark) = self.resources.interface_picture(context, &self.renderer, MINI_MAP_MARK_PICTURE_PATH) {
            for mark_kind in [MarkKind::NonPlayer, MarkKind::Warp] {
                pieces.extend(map.area_marks.iter().filter(|area_mark| area_mark.kind == mark_kind).map(|area_mark| EmbeddedPiece { picture: Some(mark.clone()), rectangle: view.mark_rectangle(area_mark.position, mark.size()), color: mark_kind.color(), rotation_radians: 0.0 }));
            }
            let color = party_mark_color(self.now());
            pieces.extend(self.party_places().into_iter().map(|(_, place)| EmbeddedPiece { picture: Some(mark.clone()), rectangle: view.mark_rectangle(place, mark.size()), color, rotation_radians: 0.0 }));
        }
        let player_position = self.player_position().map(|position| map.entry.to_map_position(position));
        if let (Some(position), true, Ok(player_mark)) = (player_position, is_player_mark_shown((self.now() * 1000.0) as u128), self.resources.interface_picture(context, &self.renderer, AREA_MAP_PLAYER_MARK_PICTURE_PATH)) {
            let facing_degrees = self.movement.as_ref().map_or(0.0, |movement| movement.facing_degrees);
            let rectangle = view.mark_rectangle(Vec2::new(position.x, position.y), player_mark.size());
            pieces.push(EmbeddedPiece { picture: Some(player_mark), rectangle, color: MINI_MAP_UNTINTED, rotation_radians: player_mark_rotation_radians(facing_degrees) });
        }
        pieces
    }

    /// The line the area map shows at a pointer resting on `pointer` of its picture (the picture's pixels): the
    /// name and the place of the played character or of the mark there. Empty when the pointer is on neither.
    pub fn area_map_pointed_text(&self, context: &GpuContext, pointer: [f32; 2]) -> String {
        let (Some(view), Some(map)) = (self.area_map_view(context), &self.map) else { return String::new() };
        let player_name = self.state.player_actor().map_or("", |actor| actor.name.as_str());
        let player = self.player_position().map(|position| map.entry.to_map_position(position)).map(|position| (player_name, Vec2::new(position.x, position.y)));
        view.pointed_place(pointer, player, &map.area_marks, &self.party_places()).map_or_else(String::new, |place| place.text())
    }

    /// How many people and gates the area map of the map being played on marks.
    pub fn area_mark_count(&self) -> usize {
        self.map.as_ref().map_or(0, |map| map.area_marks.len())
    }

    /// Where the played character stands on its map, as the mini map writes it (`channel_name` in front when
    /// there is one). Empty while no character is played.
    pub fn mini_map_position_text(&self, channel_name: &str) -> String {
        let (Some(map), Some(player_position)) = (&self.map, self.player_position()) else { return String::new() };
        let position = map.entry.to_map_position(player_position);
        position_text(channel_name, Vec2::new(position.x, position.y))
    }

    /// What the target board shows: the selected one's name line and its health, as far as the server has told
    /// it. Nobody while nobody is selected, and nobody for the played character itself (the old client's board
    /// has nothing to say about it either).
    pub fn shown_target(&self, texts: &InterfaceTexts) -> Option<ShownTarget> {
        let target = self.state.target()?;
        let actor = self.state.actor(target.vid).filter(|actor| self.state.player_actor().is_none_or(|player| player.vid != actor.vid))?;
        // A monster the client's table does not name is shown by its number.
        let name = if actor.name.is_empty() { format!("ırk {}", actor.race) } else { actor.name.clone() };
        let player_name = (actor.kind == ActorKind::Player).then(|| actor.name.clone());
        let title = match actor.kind {
            ActorKind::Player => player_title(&name, actor.level),
            ActorKind::NonPlayer => name,
            _ => monster_title(&name, self.monster_names.standing(actor.race), texts),
        };
        let party_choice = (actor.kind == ActorKind::Player).then(|| self.state.party().choice_for(actor.vid, actor.is_in_party)).flatten();
        Some(ShownTarget { party_choice, title, health: target.health, elements: elements_strongest_first(target.elements), can_allow_emotion: actor.kind == ActorKind::Player, player_name })
    }

    /// What the slots of the quick slot bar's `page` show, first slot first.
    pub fn quick_slot_sheet(&self, page: usize, texts: &InterfaceTexts, now_seconds: i64) -> QuickSlotSheet {
        let viewer = self.tooltip_viewer(now_seconds);
        std::array::from_fn(|slot_of_page| position_of(page, slot_of_page).and_then(|position| self.shown_quick_slot(position, viewer, texts)))
    }

    /// The race of the played character, once the client knows its look.
    fn player_race(&self) -> Option<PlayerRace> {
        self.state.player_actor().and_then(|actor| PlayerRace::from_vnum(actor.race))
    }

    /// What the weapon in the played character's hand adds to its attack; nothing with empty hands.
    fn held_weapon_power(&self) -> WeaponPower {
        let weapon_place = ItemPlace { window: INVENTORY as u8, cell: (INVENTORY_MAX_NUM + WEAR_WEAPON) as u16 };
        self.state.owned_item(weapon_place).and_then(|owned| self.actor_catalog.item(owned.vnum)).map(|entry| WeaponPower::of_item(&entry.details)).unwrap_or_default()
    }

    /// The points of the played character the formulas of the skill tables work with (a skill's tooltip).
    fn skill_formula_values(&self) -> SkillFormulaValues {
        skill_formula_values(&self.state.status, self.player_race(), self.held_weapon_power())
    }

    /// How much of its rest the skill `vnum` still has, for the cover over its icon: 1 right after its use, 0
    /// when it can be used again, in [`QUICK_SLOT_REST_STEPS`] steps.
    fn skill_rest_share(&self, vnum: u32) -> f32 {
        ((self.skill_cooldowns.remaining_share(vnum, self.now()) * QUICK_SLOT_REST_STEPS).ceil() / QUICK_SLOT_REST_STEPS) as f32
    }

    /// Whether the played character has the skill `vnum` switched on: the server shows it with one of the
    /// character's visible conditions ([`is_skill_switched_on`]).
    pub fn is_skill_switched_on(&self, vnum: u32) -> bool {
        let (Some(skill), Some(player)) = (self.skill_catalog.get(vnum), self.state.player_actor()) else { return false };
        is_skill_switched_on(skill, |affect_bit| player.has_affect(affect_bit))
    }

    /// An emotion as the emotion page and the quick slot bar show it: its picture, and its name for the pointer.
    fn listed_emotion(emotion: &Emotion, texts: &InterfaceTexts) -> ListedEmotion {
        let tooltip = texts.get(emotion.name_text_key).map(|name| TooltipLine::classed(name, line_class::TITLE)).into_iter().collect();
        ListedEmotion { index: emotion.index, icon_path: emotion.icon_path.to_owned(), tooltip }
    }

    /// The player asks for the emotion with the number `index` (a click on it): the chat line that asks the
    /// server for it (`__ClickEmotionSlot`). An emotion for two is shown with the selected player; with nobody
    /// like that selected the player is told to choose one and nothing is asked.
    pub fn ask_for_emotion(&mut self, index: u8, texts: &InterfaceTexts) -> Option<String> {
        let emotion = emotion_of(index)?;
        let selected_player = self.state.target().and_then(|target| self.state.actor(target.vid)).filter(|actor| actor.kind == ActorKind::Player && Some(actor.vid) != self.state.player_vid());
        let chat_line = emotion.chat_line(selected_player.map(|partner| partner.name.as_str()));
        match &chat_line {
            Some(_) => self.emotion_statistics.emotions_asked += 1,
            None => {
                self.emotion_statistics.emotions_without_partner += 1;
                if let Some(sentence) = texts.get(CHOOSE_PARTNER_TEXT_KEY) {
                    let now = self.now();
                    self.state.add_notice(sentence.to_owned(), now);
                }
            }
        }
        chat_line
    }

    /// The chat line that allows the selected player to show emotions for two with the played character (the
    /// button on the target board); `None` when no other player is selected.
    pub fn emotion_allowance_line(&mut self) -> Option<String> {
        let player_vid = self.state.player_vid();
        let selected_player = self.state.target().and_then(|target| self.state.actor(target.vid)).filter(|actor| actor.kind == ActorKind::Player && Some(actor.vid) != player_vid)?;
        let chat_line = format!("{ALLOW_EMOTION_COMMAND} {}", selected_player.vid);
        self.emotion_statistics.allowances_given += 1;
        Some(chat_line)
    }

    /// How many emotions the played character has shown since it came into sight (scripted runs print it).
    pub fn player_emotions_shown(&self) -> u32 {
        self.state.player_actor().and_then(|player| player.emotion_cue).map_or(0, |cue| cue.sequence)
    }

    /// What the character window shows about the played character. The fighting numbers come from its points and
    /// the weapon in its hand ([`BattleValues`]). The guild's name is not known to the client yet.
    pub fn character_sheet(&self, texts: &InterfaceTexts) -> CharacterSheet {
        let (race, weapon, status) = (self.player_race(), self.held_weapon_power(), self.state.status);
        CharacterSheet { name: self.state.player().map(|player| player.name.clone()).unwrap_or_default(), guild_name: String::new(), race, status, battle: BattleValues::of(&status, race, weapon), skills: self.skill_sheet(race, texts), emotions: EMOTIONS.iter().map(|emotion| Self::listed_emotion(emotion, texts)).collect(), quests: QuestSheet::of(self.state.quests(), self.now(), texts) }
    }

    /// What the skill page shows: the skills of the character's skill group (of every group of its job while it
    /// has taken none) and the support skills, each as far as the server says it is trained.
    fn skill_sheet(&self, race: Option<PlayerRace>, texts: &InterfaceTexts) -> SkillSheet {
        let (chosen_group, skill_points) = (self.state.skill_group(), self.state.status.skill_points);
        let formula_values = self.skill_formula_values();
        let shown_skill = |vnum: u32, can_be_raised_with: i64| {
            let skill = self.skill_catalog.get(vnum)?;
            let rank = ShownSkillRank::of(self.state.skill_rank(vnum));
            Some(ShownSkill { vnum, grade_icon_paths: skill.grade_icon_paths.clone()?, rank, tooltip: skill_tooltip_lines(skill, rank, &formula_values, texts), can_be_raised: can_be_raised_with > 0 && can_spend_point_on(skill, rank), rest_share: self.skill_rest_share(vnum), is_switched_on: self.is_skill_switched_on(vnum) })
        };
        let job = race.map(PlayerRace::job);
        let shown_group_numbers = if chosen_group == 0 { 1..=SKILL_GROUP_COUNT } else { chosen_group..=chosen_group };
        // Skill points count only once a group is taken.
        let points_for_job_skills = if chosen_group == 0 { 0 } else { skill_points };
        let groups = shown_group_numbers
            .filter_map(|group| {
                let vnums = job_skill_vnums(job?, group)?;
                let name = skill_group_name_key(job?, group).and_then(|key| texts.get(key)).unwrap_or_default().to_owned();
                Some(ShownSkillGroup { name, skills: vnums.into_iter().map(|vnum| shown_skill(vnum, points_for_job_skills)).collect() })
            })
            .collect();
        // The old client shows no buttons for support skills: they grow from books, not from skill points.
        let support_skills = SUPPORT_SKILL_CELLS.into_iter().filter_map(|(cell, vnum)| Some((cell, shown_skill(vnum, 0)?))).collect();
        SkillSheet { chosen_group, groups, skill_points, support_skills }
    }

    /// The character window's numbers in one line (scripted runs print it).
    pub fn character_summary(&self) -> String {
        let CharacterSheet { name, status, battle, skills, .. } = self.character_sheet(&InterfaceTexts::default());
        let trained_skills: Vec<String> = skills.groups.iter().flat_map(|group| group.skills.iter().flatten()).chain(skills.support_skills.iter().map(|(_, skill)| skill)).filter(|skill| skill.rank.overall_level > 0).map(|skill| format!("{} = {}", skill.vnum, skill.rank.overall_level)).collect();
        format!("{name} · seviye {} · güç {} · canlılık {} · çeviklik {} · zeka {} · boş puan {} · saldırı {} · savunma {} · büyü saldırısı {} · kaçınma {} · beceri grubu {} · beceri puanı {} · beceriler [{}]", status.level, status.strength, status.vitality, status.dexterity, status.intelligence, status.stat_points, battle.attack.text(), battle.defence, battle.magic_attack.text(), battle.evade_rate, skills.chosen_group, skills.skill_points, trained_skills.join(", "))
    }

    /// Reads the page of a quest's talk the server sent (`GC_SCRIPT`): its text is in the code page of the
    /// client's language unless it is UTF-8, and the names it writes by number come from the client's tables.
    pub fn read_quest_talk(&self, script: &QuestScript) -> Result<DialoguePage, ScriptSyntaxError> {
        let text = TextEncoding::detect([script.text.as_slice()], CodePage::for_language_code(CLIENT_LANGUAGE)).decode(&script.text);
        let names = ClientTables { actor_catalog: &self.actor_catalog, monster_names: &self.monster_names };
        // What the server wrote by number is written out before the page is taken apart: the texts carry the
        // page's markup themselves (`RecvScriptPacket`).
        let text = self.server_texts.translate(&write_out_names(&text, &names));
        Ok(DialoguePage::read(script.skin, &parse_script(&text)?, &names))
    }

    /// The text of a whisper as the player reads it: decoded, and with what the server wrote by number written out.
    /// Unlike a chat line it is known to be in the server's code page, for whoever sends a whisper encodes it so.
    pub fn read_whisper(&self, notice: &WhisperNotice) -> String {
        let text = CodePage::for_language_code(CLIENT_LANGUAGE).decode(&notice.text);
        // Marks the server did not write are letters a player typed.
        if !notice.has_marks {
            return text;
        }
        self.server_texts.translate(&write_out_names(&text, &ClientTables { actor_catalog: &self.actor_catalog, monster_names: &self.monster_names }))
    }

    /// The name shown for the item `vnum` (see [`Self::item_display_name`]).
    pub fn item_name(&self, vnum: u32) -> String {
        Self::item_display_name(&self.actor_catalog, vnum)
    }

    /// The name shown for a ground item.
    pub fn ground_item_name(&self, item: &GroundItem) -> String {
        Self::item_display_name(&self.actor_catalog, item.vnum)
    }

    /// The player picked the ground item `vid` (a click on it): the character walks up to it and picks it up
    /// (`CPythonPlayer::__OnPressItem`).
    pub fn choose_ground_item(&mut self, vid: u32) {
        if self.state.ground_item(vid).is_some() && !self.is_player_dead() {
            self.combat.stop_pursuing();
            self.reserved_actor_click = None;
            self.reserved_ground_item = Some(vid);
        }
    }

    /// Asks the server for the ground item `vid` when the played character may have it; otherwise the player is
    /// told why not (`CPythonPlayer::SendClickItemPacket`). Returns whether the server was asked.
    fn request_pickup(&mut self, vid: u32) -> bool {
        let Some(item) = self.state.ground_item(vid) else {
            return false;
        };
        if !self.state.can_pick_up(item) {
            let now = self.now();
            self.state.add_notice(ITEM_OF_ANOTHER_NOTICE.to_string(), now);
            return false;
        }
        self.ground_item_statistics.pickups_requested += 1;
        self.outgoing_commands.push(NetworkCommand::PickUpItem { item_vid: vid });
        true
    }

    /// The pick up key: asks for the nearest item within reach (`CPythonPlayer::PickCloseItem`).
    pub fn pick_up_nearest_item(&mut self) {
        if self.is_player_dead() {
            return;
        }
        let nearest = self.player_position().and_then(|position| self.state.nearest_ground_item(position, GROUND_ITEM_PICKUP_DISTANCE)).map(|item| item.vid);
        if let Some(vid) = nearest {
            self.request_pickup(vid);
        }
    }

    /// Asks once for every item within reach that the character may have (scripted runs; what the old client's
    /// "pick up everything" setting does).
    pub fn pick_up_reachable_items(&mut self) {
        let Some(position) = self.player_position().filter(|_| !self.is_player_dead()) else {
            return;
        };
        let state = &self.state;
        self.requested_ground_items.retain(|vid| state.ground_item(*vid).is_some());
        let reachable: Vec<u32> = state.ground_items().filter(|item| item.position.distance(position) <= GROUND_ITEM_PICKUP_DISTANCE && state.can_pick_up(item) && !self.requested_ground_items.contains(&item.vid)).map(|item| item.vid).collect();
        for vid in reachable {
            if self.request_pickup(vid) {
                self.requested_ground_items.insert(vid);
            }
        }
    }

    /// Walks the played character up to the ground item it was sent to and picks it up there; says how the
    /// character may move meanwhile. Any other order (`intent`, or a fight) calls the errand off.
    fn advance_item_pickup(&mut self, intent: &PlayerIntent, movement_intent: MovementIntent) -> MovementIntent {
        let Some(vid) = self.reserved_ground_item else {
            return movement_intent;
        };
        let has_other_order = intent.movement.direction != Vec2::ZERO || intent.movement.new_destination.is_some() || intent.attack_held || intent.held_opponent.is_some() || self.combat.pursued_vid().is_some();
        if has_other_order || self.is_player_dead() {
            self.reserved_ground_item = None;
            return movement_intent;
        }
        let (Some(item_position), Some(position)) = (self.state.ground_item(vid).map(|item| item.position), self.player_position()) else {
            // Somebody else was faster, or the item vanished: the character does not keep walking there.
            self.reserved_ground_item = None;
            if let Some(movement) = &mut self.movement {
                movement.clear_destination();
            }
            return MovementIntent::default();
        };
        if position.distance(item_position) > GROUND_ITEM_CLICK_DISTANCE {
            return MovementIntent { direction: Vec2::ZERO, new_destination: Some(item_position) };
        }
        self.reserved_ground_item = None;
        if let Some(movement) = &mut self.movement {
            movement.clear_destination();
        }
        self.request_pickup(vid);
        MovementIntent::default()
    }

    /// Whether the played character lies dead.
    pub fn is_player_dead(&self) -> bool {
        self.state.player_actor().is_some_and(|actor| actor.is_dead)
    }

    /// The actor `vid` becomes the target; the character goes on with what it does.
    pub fn select_actor(&mut self, vid: u32) {
        if self.state.actor(vid).is_some() && self.state.target().map(|target| target.vid) != Some(vid) {
            self.state.select_target(Some(vid));
            self.outgoing_commands.push(NetworkCommand::SelectTarget { vid });
        }
    }

    /// Whether the character walks up to somebody to use a skill on them.
    pub fn is_skill_reserved(&self) -> bool {
        self.skill.reserved().is_some()
    }

    /// The player picked the actor `vid` (a click on it): it becomes the target, and the character goes to
    /// attack it when it can be fought.
    pub fn choose_actor(&mut self, vid: u32) {
        let Some(actor) = self.state.actor(vid) else {
            return;
        };
        let is_opponent = actor.kind.is_attackable() && !actor.is_dead;
        let is_talked_to = actor.kind == ActorKind::NonPlayer;
        self.select_actor(vid);
        // A click on an NPC is a wish to talk to it (`CPythonPlayer::__OnPressActor`).
        self.reserved_actor_click = (is_talked_to && !self.is_player_dead()).then_some(vid);
        if is_opponent {
            self.combat.pursue(vid);
            self.skill.cancel_reserved();
            self.reserved_ground_item = None;
        } else if self.reserved_actor_click.is_some() {
            self.combat.stop_pursuing();
            self.skill.cancel_reserved();
            self.reserved_ground_item = None;
        }
    }

    /// Sends the played character to talk to the nearest NPC of the race `race` in sight (scripted runs: there
    /// is no pointer to click it with). Returns whether there is one.
    pub fn talk_to_nearest(&mut self, race: u32) -> bool {
        let Some(position) = self.player_position() else { return false };
        let nearest = self.state.actors().filter(|actor| actor.kind == ActorKind::NonPlayer && actor.race == race).min_by(|first, second| first.position.distance(position).total_cmp(&second.position.distance(position))).map(|actor| actor.vid);
        if let Some(vid) = nearest {
            self.choose_actor(vid);
        }
        nearest.is_some()
    }

    /// Walks the played character up to the NPC it was sent to talk to and tells the server of the click there
    /// (`CPythonPlayer::__ReserveProcess_ClickActor`); says how the character may move meanwhile. Any other
    /// order (`intent`, a fight, an item to pick up) calls the errand off.
    fn advance_actor_click(&mut self, intent: &PlayerIntent, movement_intent: MovementIntent) -> MovementIntent {
        let Some(vid) = self.reserved_actor_click else {
            return movement_intent;
        };
        let has_other_order = intent.movement.direction != Vec2::ZERO || intent.movement.new_destination.is_some() || intent.attack_held || intent.held_opponent.is_some() || self.combat.pursued_vid().is_some() || self.reserved_ground_item.is_some();
        if has_other_order || self.is_player_dead() {
            self.reserved_actor_click = None;
            return movement_intent;
        }
        let (Some(actor_position), Some(position)) = (self.state.actor(vid).map(|actor| actor.position), self.player_position()) else {
            // The NPC went out of sight: the character does not keep walking there.
            self.reserved_actor_click = None;
            if let Some(movement) = &mut self.movement {
                movement.clear_destination();
            }
            return MovementIntent::default();
        };
        if position.distance(actor_position) > NPC_CLICK_DISTANCE {
            return MovementIntent { direction: Vec2::ZERO, new_destination: Some(actor_position) };
        }
        self.reserved_actor_click = None;
        if let Some(movement) = &mut self.movement {
            movement.clear_destination();
        }
        self.actor_clicks_sent += 1;
        self.outgoing_commands.push(NetworkCommand::ClickActor { vid });
        MovementIntent::default()
    }

    /// Selects the nearest opponent without sending the character at it (scripted runs).
    pub fn select_nearest_opponent(&mut self) {
        if let Some(vid) = self.nearest_opponent() {
            self.state.select_target(Some(vid));
            self.outgoing_commands.push(NetworkCommand::SelectTarget { vid });
        }
    }

    /// Nobody is selected any more.
    pub fn clear_target(&mut self) {
        self.state.select_target(None);
        self.combat.stop_pursuing();
    }

    /// The nearest living actor the played character can fight, if one is in sight.
    pub fn nearest_opponent(&self) -> Option<u32> {
        let position = self.player_position()?;
        let opponents = self.state.actors().filter(|actor| actor.kind.is_attackable() && !actor.is_dead);
        opponents.min_by(|first, second| first.position.distance(position).total_cmp(&second.position.distance(position))).map(|actor| actor.vid)
    }

    /// Whether the actor `vid` is in sight, alive and of a kind that can be fought.
    pub fn is_opponent(&self, vid: u32) -> bool {
        self.state.actor(vid).is_some_and(|actor| actor.kind.is_attackable() && !actor.is_dead)
    }

    /// How wide the body of the actor `vid` counts for fighting.
    fn body_radius(&self, vid: u32) -> f32 {
        self.actor_visuals.get(&vid).and_then(Option::as_ref).map_or(MINIMUM_BODY_RADIUS, ActorVisual::body_radius)
    }

    /// The actor `vid` as the fight sees it.
    fn opponent(&self, vid: u32) -> Option<Opponent> {
        let actor = self.state.actor(vid)?;
        Some(Opponent { vid, position: actor.position, body_radius: self.body_radius(vid), is_attackable: actor.kind.is_attackable() && !actor.is_dead, is_in_safe_zone: self.is_safe_zone(actor.position) })
    }

    /// Whether nobody may fight at this game world position.
    fn is_safe_zone(&self, position: Vec2) -> bool {
        self.map.as_ref().is_some_and(|map| map.world.is_safe_zone(map.entry.to_map_position(position)))
    }

    /// What shooting depends on now; `None` when the played character holds no bow (`CActorInstance::IsBowMode`).
    fn archer(&self, position: Vec2) -> Option<ArcherSituation> {
        if self.held_weapon_type() != Some(WeaponType::Bow) {
            return None;
        }
        let selected = self.state.target().map(|target| target.vid).filter(|vid| self.is_alive(*vid)).and_then(|vid| self.opponent(vid));
        let has_arrows = matches!(self.worn_weapon_type(WEAR_ARROW), Some(WeaponType::Arrow | WeaponType::Quiver));
        Some(ArcherSituation { reach_bonus: self.state.status.bow_distance, has_arrows, is_in_safe_zone: self.is_safe_zone(position), selected })
    }

    fn is_alive(&self, vid: u32) -> bool {
        self.state.actor(vid).is_some_and(|actor| !actor.is_dead)
    }

    /// Whether the attack key has nobody to shoot at: the character holds a bow and has nobody alive selected. The one
    /// under the pointer is taken then ([`PlayerIntent::pointed_actor`], `__ChangeTargetToPickedInstance`).
    pub fn is_archer_without_target(&self) -> bool {
        self.held_weapon_type() == Some(WeaponType::Bow) && !self.state.target().is_some_and(|target| self.is_alive(target.vid))
    }

    /// The steps of the combo the played character swings with what it holds.
    fn player_combo(&self) -> Vec<ComboStep> {
        let holds_bow = self.held_weapon_type() == Some(WeaponType::Bow);
        let visual = self.state.player_vid().and_then(|vid| self.actor_visuals.get(&vid)).and_then(Option::as_ref);
        let attacks = visual.map_or(&[][..], |visual| visual.motions.attacks.as_slice());
        attacks
            .iter()
            .map(|attack| ComboStep {
                motion_name: attack.motion_name,
                duration_seconds: attack.clip.duration_seconds,
                // The hit window of a shot's motion reaches nobody; what counts is when the arrow leaves.
                hit_time_seconds: if holds_bow { attack.clip.shot_times_seconds.first().copied() } else { attack.clip.first_hit_time_seconds() },
                next_step_time_seconds: attack.clip.next_combo_time_seconds,
                carry_distance: attack.clip.distance_per_cycle,
            })
            .collect()
    }

    /// The most victims the running swing hurts (`None`: no limit), from the script of the combo step.
    fn hit_limit_of(&self, motion: Option<AttackMotion>) -> Option<u32> {
        let visual = self.state.player_vid().and_then(|vid| self.actor_visuals.get(&vid)).and_then(Option::as_ref)?;
        visual.motions.attack(motion?, 0)?.clip.hit_limit
    }

    /// Whether the played character sits on a mount, as the server has it.
    fn is_player_riding(&self) -> bool {
        self.state.player_actor().is_some_and(Actor::is_riding)
    }

    /// How far a swing of the played character connects with the weapon it holds.
    fn player_swing_reach(&self) -> f32 {
        swing_reach(self.held_weapon_type(), self.is_player_riding())
    }

    /// Centimetres per second the played character runs, on its own feet or its mount's.
    fn player_run_speed(&self) -> f32 {
        let moving_speed_point = if self.state.status.moving_speed > 0 { self.state.status.moving_speed as f32 } else { super::player_movement::NORMAL_MOVING_SPEED };
        let visual = self.state.player_vid().and_then(|vid| self.actor_visuals.get(&vid)).and_then(Option::as_ref);
        match visual.and_then(|visual| visual.mount.as_ref()?.run_speed) {
            Some(mount_run_speed) => riding_speed(mount_run_speed, moving_speed_point),
            None => run_speed(moving_speed_point),
        }
    }

    /// A swing of the played character connects: everybody it reaches is reported to the server, nearest first,
    /// and the nearest becomes the target when the character had none of them selected
    /// (`CPythonPlayerEventHandler::OnHit`).
    fn report_hits(&mut self, position: Vec2, facing_degrees: f32) {
        let reach = self.player_swing_reach();
        let mut victims: Vec<(f32, u32)> = self.state.actors().filter(|actor| actor.kind.is_attackable() && !actor.is_dead && swing_connects(position, facing_degrees, reach, actor.position, self.body_radius(actor.vid))).map(|actor| (actor.position.distance(position), actor.vid)).collect();
        victims.sort_by(|first, second| first.0.total_cmp(&second.0));
        let swing = self.state.player_actor().and_then(|actor| actor.attack_cue).map(|cue| cue.motion);
        if let Some(limit) = self.hit_limit_of(swing) {
            victims.truncate(limit as usize);
        }
        let selected = self.state.target().map(|target| target.vid);
        if let Some((_, nearest)) = victims.first()
            && !victims.iter().any(|(_, vid)| Some(*vid) == selected)
        {
            // The server answers a hit with the victim's health, so the selection needs no packet of its own.
            self.state.select_target(Some(*nearest));
        }
        for (_, victim_vid) in victims {
            self.combat_statistics.hits_reported += 1;
            self.outgoing_commands.push(NetworkCommand::Hit { victim_vid });
        }
    }

    /// The arrow of the played character's shot leaves the string: the server is told, as long as the one it was aimed
    /// at is still there to be hit (`OnShoot`).
    fn shoot_arrow(&mut self, target_vid: u32) {
        let target = self.state.actor(target_vid).filter(|actor| !actor.is_dead);
        if let Some((target, position)) = target.zip(self.player_position()) {
            self.combat_statistics.arrows_shot += 1;
            self.combat_statistics.farthest_shot = self.combat_statistics.farthest_shot.max(target.position.distance(position) as u32);
            self.outgoing_commands.push(NetworkCommand::ShootArrow);
        }
    }

    /// The next thing the played character sends flying goes to `target_vid`; the server tells everybody around.
    fn aim_flight(&mut self, target_vid: u32) {
        let (Some(player_vid), Some(target)) = (self.state.player_vid(), self.state.actor(target_vid)) else { return };
        let position = target.position;
        self.outgoing_commands.push(NetworkCommand::AimArrow { target_vid, x: position.x.round() as i32, y: position.y.round() as i32 });
        self.state.aim_flight(player_vid, FlightTarget { vid: target_vid, position }, false);
    }

    /// The player asked for a shot that cannot be and is told why (`OnCannotShotError`, `OnCannotUseSkill`).
    fn tell_shot_refusal(&mut self, refusal: ShotRefusal, texts: &InterfaceTexts) {
        let now = self.now();
        if !self.shot_refusals.is_worth_telling(refusal, now) {
            return;
        }
        self.combat_statistics.shots_refused += 1;
        if let Some(sentence) = texts.get(refusal.text_key()) {
            self.state.add_notice(sentence.to_owned(), now);
        }
    }

    /// Advances the played character's fight and says how it may move meanwhile.
    fn advance_combat(&mut self, elapsed_seconds: f32, intent: &PlayerIntent, texts: &InterfaceTexts) -> MovementIntent {
        let Some((position, facing_degrees)) = self.movement.as_ref().map(|movement| (movement.position, movement.facing_degrees)) else {
            return intent.movement;
        };
        // An order to walk somewhere ends the pursuit; a held mouse button keeps it up.
        if intent.movement.direction != Vec2::ZERO || intent.movement.new_destination.is_some() {
            self.combat.stop_pursuing();
        } else if let Some(vid) = intent.held_opponent.filter(|vid| self.is_opponent(*vid)) {
            self.combat.pursue(vid);
        }
        if let Some(vid) = intent.pointed_actor.filter(|_| intent.attack_held && self.is_archer_without_target()) {
            self.select_actor(vid);
        }
        let combo = self.player_combo();
        let attack_speed = if self.state.status.attack_speed > 0 { self.state.status.attack_speed as f32 } else { f32::from(NORMAL_ATTACK_SPEED) };
        let situation = CombatSituation {
            position,
            facing_degrees,
            attack_pace: attack_speed / f32::from(NORMAL_ATTACK_SPEED),
            combo: &combo,
            pursued: self.combat.pursued_vid().and_then(|vid| self.opponent(vid)),
            attack_held: intent.attack_held,
            steered_facing_degrees: (intent.movement.direction != Vec2::ZERO).then(|| facing_of_direction(intent.movement.direction)),
            can_fight: !self.is_player_dead(),
            is_riding: self.is_player_riding(),
            archer: self.archer(position),
        };
        let step = self.combat.advance(elapsed_seconds, &situation);

        // The hit of the running swing is reported with the facing the swing started with, before a following
        // step turns the character.
        if step.connects {
            self.report_hits(position, facing_degrees);
        }
        if let Some(target_vid) = step.shoots_at {
            self.shoot_arrow(target_vid);
        }
        if let Some(refusal) = step.refusal {
            self.tell_shot_refusal(refusal, texts);
        }
        if step.carry_distance > 0.0 {
            self.carry_player_forward(step.carry_distance);
        }
        if let (Some(started), Some(movement)) = (step.started, &mut self.movement) {
            movement.halt();
            // The body turns into the swing from where it is drawn now, which is in the middle of the last turn
            // when the steps follow each other that quickly.
            let drawn_facing_degrees = self.swing_turn.map_or(movement.facing_degrees, |turn| turn.facing_degrees());
            self.swing_turn = Some(SwingTurn::new(drawn_facing_degrees, started.facing_degrees));
            movement.facing_degrees = started.facing_degrees;
            let (x, y, rotation) = movement.packet_position();
            self.state.begin_player_attack(AttackMotion::Combo(started.motion_name), 0);
            self.combat_statistics.swings_started += 1;
            // Everybody has to know whom the arrow is for before they see it leave the string.
            if let Some(target_vid) = step.aims_at {
                self.aim_flight(target_vid);
            }
            // Motion numbers of combo steps are small; one that does not fit the packet's byte is not announced.
            if let Ok(motion_name) = u8::try_from(started.motion_name) {
                self.outgoing_commands.push(NetworkCommand::SwingCombo { motion_name, x, y, rotation });
            }
        }
        let was_approaching_opponent = std::mem::replace(&mut self.was_approaching_opponent, step.walk_to.is_some());
        let is_dead = self.is_player_dead();
        if let Some(movement) = &mut self.movement
            && (is_dead || was_approaching_opponent && step.walk_to.is_none())
        {
            // The opponent is gone or the character fell: it does not keep walking to where the opponent was.
            movement.clear_destination();
        }
        if step.is_swinging || is_dead {
            MovementIntent::default()
        } else if let Some(destination) = step.walk_to {
            MovementIntent { direction: Vec2::ZERO, new_destination: Some(destination) }
        } else {
            intent.movement
        }
    }

    /// Carries the played character `distance` centimetres the way its swing goes. Blocked ground stops it, and
    /// so does the body of anybody it would walk into (`CInstanceBase::CheckAdvancing`): a swing brings the
    /// character up to its opponent, not through it.
    fn carry_player_forward(&mut self, distance: f32) {
        let Some(player_vid) = self.state.player_vid() else { return };
        let own_radius = self.body_radius(player_vid);
        let bodies: Vec<(Vec2, f32)> = self.state.actors().filter(|actor| actor.vid != player_vid && !actor.is_dead).map(|actor| (actor.position, own_radius + self.body_radius(actor.vid))).collect();
        let (Some(map), Some(movement)) = (&self.map, &mut self.movement) else { return };
        let from = movement.position;
        let step = direction_of_facing(movement.facing_degrees) * distance;
        movement.carry(step, |position| {
            // A body the character already stands in does not hold it: it may still step away from it.
            let walks_into_a_body = bodies.iter().any(|(body_position, reach)| position.distance(*body_position) < *reach && position.distance(*body_position) < from.distance(*body_position));
            !walks_into_a_body && map.world.is_walkable(map.entry.to_map_position(position))
        });
    }

    /// Sub type of the weapon in the played character's hand; `None` for the empty hand.
    fn held_weapon_sub_type(&self) -> Option<u8> {
        self.worn_weapon_sub_type(WEAR_WEAPON)
    }

    fn held_weapon_type(&self) -> Option<WeaponType> {
        self.worn_weapon_type(WEAR_WEAPON)
    }

    /// Sub type of the weapon (or the arrows) worn at `wear_cell` (`WEAR_*`); `None` when there is none.
    fn worn_weapon_sub_type(&self, wear_cell: u32) -> Option<u8> {
        let place = ItemPlace { window: INVENTORY as u8, cell: (INVENTORY_MAX_NUM + wear_cell) as u16 };
        let details = &self.actor_catalog.item(self.state.owned_item(place)?.vnum)?.details;
        (details.item_type == item_type::WEAPON).then_some(details.sub_type)
    }

    fn worn_weapon_type(&self, wear_cell: u32) -> Option<WeaponType> {
        self.worn_weapon_sub_type(wear_cell).and_then(|sub_type| WeaponType::from_number(i64::from(sub_type)))
    }

    /// The one the played character has selected, as aiming a skill sees it from `position`.
    fn selected_actor(&self, position: Vec2) -> Option<SelectedActor> {
        let actor = self.state.actor(self.state.target()?.vid)?;
        Some(SelectedActor { vid: actor.vid, is_oneself: Some(actor.vid) == self.state.player_vid(), is_dead: actor.is_dead, is_attackable: actor.kind.is_attackable(), is_player: actor.kind == ActorKind::Player, distance: actor.position.distance(position) })
    }

    /// The player asks for the skill `vnum` (a click on it): it starts, or the character walks up to its target
    /// first, or the player is told why not (`CPythonPlayer::ClickSkillSlot`, `OnCannotUseSkill`).
    pub fn use_skill(&mut self, vnum: u32, texts: &InterfaceTexts) {
        if let Err(refusal) = self.try_use_skill(vnum) {
            self.skill_statistics.uses_refused += 1;
            self.last_skill_refusal = Some(refusal);
            if let Some(sentence) = refusal.text_key().and_then(|key| texts.get(key)) {
                let now = self.now();
                self.state.add_notice(sentence.to_owned(), now);
            }
        }
    }

    /// Seconds the skill `vnum` still rests after its last use.
    pub fn skill_cooldown_seconds(&self, vnum: u32) -> f64 {
        self.skill_cooldowns.remaining_seconds(vnum, self.now())
    }

    /// Starts the skill `vnum` when the character can use it now (`CPythonPlayer::__UseSkill`): the character
    /// turns to its target and plays the skill's motion, the server is told, the cool down begins. A target that
    /// is too far is walked up to first.
    fn try_use_skill(&mut self, vnum: u32) -> Result<(), SkillRefusal> {
        let now = self.now();
        let position = self.movement.as_ref().map(|movement| movement.position).ok_or(SkillRefusal::NotUsable)?;
        // The dead use nothing, and one skill plays at a time (`IsUsingSkill`).
        if self.is_player_dead() || self.skill.is_casting() {
            return Err(SkillRefusal::NotUsable);
        }
        let skill = self.skill_catalog.get(vnum).ok_or(SkillRefusal::NotUsable)?.clone();
        check_riding(&skill, self.is_player_riding(), self.state.skill_rank(RIDING_SKILL_VNUM).level)?;
        // Using a skill that is switched on switches it off: the server is told and nothing else happens, no
        // price, no rest, no motion (`__UseSkill`: `IsToggleSkill` + `IsSkillActive`).
        if self.is_skill_switched_on(vnum) {
            self.outgoing_commands.push(NetworkCommand::UseSkill { skill_vnum: vnum, target_vid: 0 });
            self.skill_statistics.uses_switched_off += 1;
            return Ok(());
        }
        let rank = self.state.skill_rank(vnum);
        let status = self.state.status;
        let user = SkillUser { skill_level: rank.level, hit_points: status.hit_points, spell_points: status.spell_points, weapon_sub_type: self.held_weapon_sub_type(), casting_speed: status.casting_speed, is_cooling_down: self.skill_cooldowns.is_running(vnum, now) };
        let price = check_usable(&skill, &user)?;
        let target_vid = match choose_aim(&skill, self.selected_actor(position))? {
            SkillAim::ActorOutOfRange { vid, range } => {
                self.skill.reserve(ReservedSkill { vnum, target_vid: vid, range });
                self.combat.stop_pursuing();
                self.reserved_ground_item = None;
                self.skill_statistics.uses_reserved += 1;
                return Ok(());
            }
            SkillAim::Nobody => None,
            SkillAim::Oneself => self.state.player_vid(),
            SkillAim::Actor { vid } => Some(vid),
        };
        let target_position = target_vid.filter(|vid| Some(*vid) != self.state.player_vid()).and_then(|vid| self.state.actor(vid)).map(|actor| actor.position);

        // The motion of the grade the character has reached; a motion the body lacks is not played.
        let motion_name = skill.motion_index_at(rank.master_type).map(|index| motion_name::SKILL + index);
        let player_visual = self.state.player_vid().and_then(|vid| self.actor_visuals.get(&vid)).and_then(Option::as_ref);
        let clip = motion_name.and_then(|name| player_visual?.motions.attack(AttackMotion::Skill(name), 0)).map(|attack| &attack.clip);
        // The motion to show: none for a skill without one, and none the body has no file for.
        let shown_motion_name = motion_name.filter(|_| clip.is_some());
        let pass_count = motion_pass_count(&skill, rank.level);
        let motion_loop = clip.map_or(MotionLoop::NONE, |clip| clip.motion_loop(pass_count));
        let duration_seconds = clip.map_or(0.0, |clip| clip.duration_seconds + motion_loop.added_seconds());
        // A moment in the repeated part of the motion comes once per pass.
        let moments_of = |places: &[f32]| places.iter().flat_map(|place| motion_loop.moments_of(*place)).collect::<Vec<f32>>();
        let (hit_times_seconds, shot_times_seconds) = clip.map(|clip| (moments_of(&clip.hit_times_seconds), moments_of(&clip.shot_times_seconds))).unwrap_or_default();
        let is_attack = skill.attributes.contains(SkillAttributes::ATTACK_SKILL);
        // A motion that sends something flying and swings nothing reaches its target with the shot.
        let is_shot = hit_times_seconds.is_empty() && !shot_times_seconds.is_empty();
        let reach = match (is_attack, target_position.is_some()) {
            (false, _) => SkillReach::Nobody,
            (true, true) if is_shot => SkillReach::Shot,
            (true, true) => SkillReach::Swing,
            (true, false) => SkillReach::Around,
        };
        let effect_times_seconds = match reach {
            SkillReach::Nobody => Vec::new(),
            SkillReach::Shot => shot_times_seconds,
            _ if hit_times_seconds.is_empty() => vec![duration_seconds * SKILL_FALLBACK_EFFECT_FRACTION],
            _ => hit_times_seconds,
        };

        let Some(movement) = &mut self.movement else { return Err(SkillRefusal::NotUsable) };
        let allows_moving = skill.attributes.contains(SkillAttributes::MOVING_SKILL);
        if !allows_moving {
            movement.halt();
        }
        if let Some(direction) = target_position.map(|target| target - position).filter(|direction| direction.length_squared() > f32::EPSILON) {
            movement.facing_degrees = facing_of_direction(direction);
        }
        let facing_degrees = movement.facing_degrees;
        let (x, y, rotation) = movement.packet_position();
        // A skill breaks off the swing in progress.
        self.combat = PlayerCombat::default();
        self.reserved_ground_item = None;
        if let Some(target_vid) = target_vid.filter(|_| reach == SkillReach::Shot) {
            self.aim_flight(target_vid);
        }
        if let Some(name) = shown_motion_name {
            self.state.begin_player_attack(AttackMotion::Skill(name), pass_count);
            // Skill motions are numbered below the flag bit of the move function; one that is not is not announced.
            if let Some(motion_index) = u8::try_from(name - motion_name::SKILL).ok().filter(|index| *index < 0x80) {
                self.outgoing_commands.push(NetworkCommand::ShowSkillMotion { motion_index, pass_count, allows_moving, x, y, rotation });
            }
        }
        self.outgoing_commands.push(NetworkCommand::UseSkill { skill_vnum: vnum, target_vid: target_vid.unwrap_or(0) });
        self.skill_cooldowns.start(vnum, now, price.cooldown_seconds);
        self.skill.begin(SkillCast { vnum, duration_seconds, effect_times_seconds, allows_moving });
        self.running_skill = Some(RunningSkill { vnum, target_vid, facing_degrees, reach });
        self.skill_statistics.uses_started += 1;
        Ok(())
    }

    /// The running skill takes effect now: the server is told whom it reaches (`CPythonPlayerEventHandler::OnHit`
    /// with the skill's number, or the shot of a flying skill).
    fn report_skill_effect(&mut self, position: Vec2) {
        let Some(running) = self.running_skill else { return };
        // Attacks and shots carry the skill's number in one byte.
        let Ok(skill_vnum) = u8::try_from(running.vnum) else { return };
        match running.reach {
            SkillReach::Nobody => {}
            SkillReach::Shot => {
                if let Some(target) = running.target_vid.and_then(|vid| self.state.actor(vid)).filter(|actor| !actor.is_dead) {
                    self.skill_statistics.shots_fired += 1;
                    self.outgoing_commands.push(NetworkCommand::ShootSkill { skill_vnum, target_vid: target.vid, x: target.position.x.round() as i32, y: target.position.y.round() as i32 });
                }
            }
            SkillReach::Swing | SkillReach::Around => {
                let swing_reach = self.player_swing_reach();
                let reaches = |actor: &Actor| match running.reach {
                    SkillReach::Swing => swing_connects(position, running.facing_degrees, swing_reach, actor.position, self.body_radius(actor.vid)),
                    _ => actor.position.distance(position) <= MELEE_HIT_REACH + self.body_radius(actor.vid),
                };
                let mut victims: Vec<(f32, u32)> = self.state.actors().filter(|actor| actor.kind.is_attackable() && !actor.is_dead && reaches(actor)).map(|actor| (actor.position.distance(position), actor.vid)).collect();
                // The one the skill was aimed at first, then the nearest.
                victims.sort_by(|first, second| (Some(first.1) != running.target_vid).cmp(&(Some(second.1) != running.target_vid)).then(first.0.total_cmp(&second.0)));
                for (_, victim_vid) in victims {
                    self.skill_statistics.hits_reported += 1;
                    self.outgoing_commands.push(NetworkCommand::HitWithSkill { skill_vnum, victim_vid });
                }
            }
        }
    }

    /// Advances the skill the played character is using or walking up to a target for, and says how the character
    /// may move meanwhile.
    fn advance_skill(&mut self, elapsed_seconds: f32, intent: &PlayerIntent, movement_intent: MovementIntent) -> MovementIntent {
        let Some(position) = self.movement.as_ref().map(|movement| movement.position) else { return movement_intent };
        let has_other_order = intent.movement.direction != Vec2::ZERO || intent.movement.new_destination.is_some() || intent.attack_held || intent.held_opponent.is_some();
        let reserved_target = self.skill.reserved().and_then(|reserved| {
            let actor = self.state.actor(reserved.target_vid)?;
            let needs_corpse = self.skill_catalog.get(reserved.vnum).is_some_and(|skill| skill.attributes.contains(SkillAttributes::NEEDS_CORPSE));
            Some(ReservedTarget { position: actor.position, is_valid: actor.is_dead == needs_corpse })
        });
        let had_reservation = self.skill.reserved().is_some();
        let step = self.skill.advance(elapsed_seconds, &SkillSituation { position, reserved_target, has_other_order, can_act: !self.is_player_dead() });
        for _ in 0..step.effect_count {
            self.report_skill_effect(position);
        }
        if !step.is_casting {
            self.running_skill = None;
        }
        if let Some(vnum) = step.ready_to_use
            && self.try_use_skill(vnum).is_err()
        {
            // What was true when the skill was asked for is not any more (the spell points went elsewhere).
            self.skill.cancel_reserved();
        }
        let gave_up_walking = had_reservation && self.skill.reserved().is_none() && !self.skill.is_casting() && !has_other_order;
        if let Some(movement) = self.movement.as_mut().filter(|_| gave_up_walking) {
            // The target is gone: the character does not keep walking to where it was.
            movement.clear_destination();
        }
        if self.skill.holds_character() {
            MovementIntent::default()
        } else if let Some(destination) = step.walk_to {
            MovementIntent { direction: Vec2::ZERO, new_destination: Some(destination) }
        } else {
            movement_intent
        }
    }

    /// The drawn (world) position of a game world position on the played map, on the ground.
    fn drawn_position(map: &PlayedMap, position: Vec2) -> Vec3 {
        let map_position = map.entry.to_map_position(position);
        map_position.to_world(map.world.ground_height(map_position).unwrap_or(0.0))
    }

    /// Keeps the camera's target on the played character.
    fn follow_player(&mut self) {
        if let (Some(map), Some(movement)) = (&self.map, &self.movement) {
            self.camera.target = Self::drawn_position(map, movement.position) + Vec3::Z * CAMERA_TARGET_HEIGHT;
        }
    }

    /// The direction (game world axes, unit length or zero) the movement keys ask for: `forward` and `right` are
    /// -1..1 relative to where the camera looks.
    pub fn key_direction(&self, forward: f32, right: f32) -> Vec2 {
        let to_eye = self.camera.direction_to_eye();
        let forward_drawn = Vec2::new(-to_eye.x, -to_eye.y).normalize_or_zero();
        let right_drawn = Vec2::new(forward_drawn.y, -forward_drawn.x);
        let drawn = forward_drawn * forward + right_drawn * right;
        // Drawn space mirrors the game world's y axis.
        Vec2::new(drawn.x, -drawn.y).normalize_or_zero()
    }

    /// Advances the world by `elapsed_seconds`: the played character fights and walks as `intent` asks, everybody
    /// else moves along their walks, the map stays loaded around the character and the camera on it. Returns
    /// what the server has to be told, in order. `texts` are the sentences the player is told with.
    pub fn update(&mut self, context: &GpuContext, elapsed_seconds: f32, intent: PlayerIntent, texts: &InterfaceTexts) -> Vec<NetworkCommand> {
        let now = self.now();
        let intent = if self.is_player_meeting_for_emotion() { self.intent_while_meeting() } else { intent };
        // While a skill's motion plays the character swings at nobody.
        let movement_intent = if self.skill.is_casting() { intent.movement } else { self.advance_combat(elapsed_seconds, &intent, texts) };
        let movement_intent = self.advance_skill(elapsed_seconds, &intent, movement_intent);
        let movement_intent = self.advance_item_pickup(&intent, movement_intent);
        let movement_intent = self.advance_actor_click(&intent, movement_intent);
        let report = self.advance_movement(context, elapsed_seconds, movement_intent, now);
        let mut commands = std::mem::take(&mut self.outgoing_commands);
        commands.extend(report.map(NetworkCommand::ReportMovement));
        commands
    }

    /// Whether the played character is on its way to show an emotion for two, or waited for by the one who is.
    fn is_player_meeting_for_emotion(&self) -> bool {
        self.state.player_vid().is_some_and(|vid| self.state.is_meeting_for_emotion(vid))
    }

    /// What the played character does while it meets somebody for an emotion: nothing by the player's hand, and
    /// what it was about to do is called off (`CPythonPlayer::StartEmotionProcess`).
    fn intent_while_meeting(&mut self) -> PlayerIntent {
        self.combat.stop_pursuing();
        self.reserved_ground_item = None;
        PlayerIntent::default()
    }

    /// Walks the played character, moves everybody else and animates what is near.
    fn advance_movement(&mut self, context: &GpuContext, elapsed_seconds: f32, intent: MovementIntent, now: f64) -> Option<MovementReport> {
        let is_meeting = self.is_player_meeting_for_emotion();
        let speed = self.player_run_speed();
        let (Some(map), Some(movement)) = (&mut self.map, &mut self.movement) else {
            return None;
        };
        let report = if is_meeting {
            // The world leads the character to its partner; the player's hand rests. The server hears that the
            // character stopped, and where it stands once the emotion is shown.
            let report = movement.stop(now);
            self.swing_turn = None;
            self.state.advance(now);
            if let Some(actor) = self.state.player_actor() {
                movement.place(actor.position, actor.facing_degrees);
            }
            let is_shown = !self.state.player_vid().is_some_and(|vid| self.state.is_meeting_for_emotion(vid));
            if is_shown { Some(movement.standing_report(now)) } else { report }
        } else {
            let report = movement.advance(elapsed_seconds, intent, speed, now, |position| map.world.is_walkable(map.entry.to_map_position(position)));
            // A step turns the character at once; only a swing that stands still is turned into.
            if let Some(turn) = &mut self.swing_turn {
                turn.advance(elapsed_seconds);
            }
            self.swing_turn = self.swing_turn.filter(|turn| !turn.is_finished() && !movement.is_moving());
            let drawn_facing_degrees = self.swing_turn.map_or(movement.facing_degrees, |turn| turn.facing_degrees());
            self.state.place_player_actor(movement.position, drawn_facing_degrees, movement.is_moving());
            self.state.advance(now);
            report
        };
        map.world.follow(context, &self.renderer, &self.resources, map.entry.to_map_position(movement.position));
        let player_position = movement.position;
        self.follow_player();
        let camera = self.camera();
        if let Some(map) = &mut self.map {
            map.world.advance_effects(&camera, elapsed_seconds);
        }
        self.animate_actors(context, player_position, elapsed_seconds);
        self.animate_leaving_actors(elapsed_seconds, now);
        self.advance_lasting_effects(context, elapsed_seconds);
        self.advance_passing_effects(context, elapsed_seconds);
        self.launch_flying_objects(context);
        self.advance_flying_objects(elapsed_seconds);
        self.show_ground_items(context, player_position);
        report
    }

    /// Turns the camera around the character.
    pub fn rotate_camera(&mut self, yaw_delta_radians: f32, pitch_delta_radians: f32) {
        self.camera.rotate(yaw_delta_radians, pitch_delta_radians);
        self.camera.pitch_radians = self.camera.pitch_radians.clamp(CAMERA_MINIMUM_PITCH_DEGREES.to_radians(), CAMERA_MAXIMUM_PITCH_DEGREES.to_radians());
    }

    /// Positive steps move the camera closer to the character.
    pub fn zoom_camera(&mut self, steps: f32) {
        self.camera.zoom(steps);
    }

    /// The camera of this frame; its eye is lifted when the ground would hide the character.
    fn camera(&self) -> Camera {
        let mut pose = self.camera.pose();
        if let Some(map) = &self.map
            && let Some(ground_height) = map.world.ground_height(MapPosition::from_world(pose.eye))
        {
            pose.eye.z = pose.eye.z.max(ground_height + CAMERA_GROUND_CLEARANCE);
        }
        Camera { pose, projection: self.projection }
    }

    /// The ray from the camera's eye through a point of the screen (pixels from the top left corner), in drawn
    /// space: where it starts and its direction (unit length).
    fn view_ray(&self, context: &GpuContext, screen_position: Vec2) -> (Vec3, Vec3) {
        let viewport = Vec2::new(context.size().width as f32, context.size().height as f32);
        let normalized = Vec2::new(screen_position.x / viewport.x * 2.0 - 1.0, 1.0 - screen_position.y / viewport.y * 2.0);
        let camera = self.camera();
        let far_point = camera.view_projection_matrix().inverse().project_point3(Vec3::new(normalized.x, normalized.y, 1.0));
        (camera.pose.eye, (far_point - camera.pose.eye).normalize_or_zero())
    }

    /// The actor under a point of the screen: the nearest one whose body box the view ray goes through. The
    /// played character itself and the dead are not picked.
    pub fn pick_actor(&self, context: &GpuContext, screen_position: Vec2) -> Option<u32> {
        let map = self.map.as_ref()?;
        let (eye, direction) = self.view_ray(context, screen_position);
        let player_vid = self.state.player_vid();
        let mut nearest: Option<(f32, u32)> = None;
        for actor in self.state.actors().filter(|actor| Some(actor.vid) != player_vid && !actor.is_dead) {
            let Some(Some(visual)) = self.actor_visuals.get(&actor.vid) else {
                continue;
            };
            if self.concealment_of(actor, visual.wears_wedding_dress).hides_name {
                continue;
            }
            // The box is given in the model's own space, so the ray goes there.
            let to_model = Self::actor_matrix(map, actor).inverse();
            let (minimum, maximum) = visual.bounds();
            let margin = Vec3::splat(ACTOR_PICK_MARGIN);
            if let Some(distance) = ray_box_distance(to_model.transform_point3(eye), to_model.transform_vector3(direction), minimum - margin, maximum + margin)
                && nearest.is_none_or(|(nearest_distance, _)| distance < nearest_distance)
            {
                nearest = Some((distance, actor.vid));
            }
        }
        nearest.map(|(_, vid)| vid)
    }

    /// Where the middle of the actor `vid`'s body is on the screen (pixels from the top left corner), when it is
    /// in view. Automated checks click there.
    pub fn actor_screen_position(&self, context: &GpuContext, vid: u32) -> Option<Vec2> {
        let (map, actor) = (self.map.as_ref()?, self.state.actor(vid)?);
        let height = self.actor_visuals.get(&vid).and_then(Option::as_ref).map_or(FALLBACK_ACTOR_HEIGHT, ActorVisual::height);
        let viewport = Vec2::new(context.size().width as f32, context.size().height as f32);
        let screen = self.camera().project_to_screen(Self::drawn_position(map, actor.position) + Vec3::Z * height * 0.5, viewport)?;
        (screen.x >= 0.0 && screen.y >= 0.0 && screen.x < viewport.x && screen.y < viewport.y).then_some(Vec2::new(screen.x, screen.y))
    }

    /// Where the nearest living actor of the race `race` that is in view is on the screen (scripted runs click there);
    /// the played character is not meant.
    pub fn nearest_actor_in_view(&self, context: &GpuContext, race: u32) -> Option<Vec2> {
        let position = self.player_position()?;
        let visible = self.state.actors().filter(|actor| actor.race == race && !actor.is_dead && Some(actor.vid) != self.state.player_vid()).filter_map(|actor| Some((actor.position.distance(position), self.actor_screen_position(context, actor.vid)?)));
        visible.min_by(|first, second| first.0.total_cmp(&second.0)).map(|(_, screen_position)| screen_position)
    }

    /// The game world position of the ground under a point of the screen (pixels from the top left corner), found
    /// by walking along the view ray until it goes below the ground.
    pub fn pick_ground(&self, context: &GpuContext, screen_position: Vec2) -> Option<Vec2> {
        let map = self.map.as_ref()?;
        let (eye, direction) = self.view_ray(context, screen_position);
        let mut distance = 0.0;
        while distance <= PICK_MAXIMUM_DISTANCE {
            let point = eye + direction * distance;
            let map_position = MapPosition::from_world(point);
            if map.world.ground_height(map_position).is_some_and(|ground_height| point.z <= ground_height) {
                return Some(map.entry.to_world_position(map_position));
            }
            distance += PICK_STEP_LENGTH;
        }
        None
    }

    /// Loads the animal `mount_vnum`; `None` when there is none (0) or it can not be shown, which is noted. Its rider
    /// is then shown on foot, as in the old client (`SHORSE::Create`).
    fn load_mount_visual(&mut self, context: &GpuContext, mount_vnum: u32, signals: &ActorSignals) -> Option<MountVisual> {
        if mount_vnum == 0 {
            return None;
        }
        let loaded = match self.actor_catalog.mount(self.resources.packs(), mount_vnum).cloned() {
            Some(assets) => MountVisual::load(&self.resources, context, &self.renderer, &assets, signals),
            None => Err(anyhow!("ırk dosyaları paketlerde yok")),
        };
        loaded.map_err(|error| self.note_problem(format!("binek {mount_vnum} gösterilemiyor: {error:#}"))).ok()
    }

    /// Builds the body of an actor of `race` wearing `parts`: players as their equipment makes them look, with
    /// the race's plain model as the fallback; everybody else as their race's model; with the mount `mount_vnum`
    /// under it unless that is 0. Problems are noted; `None` when nothing could be loaded.
    fn load_actor_visual(&mut self, context: &GpuContext, race: u32, parts: [u32; 5], mount_vnum: u32, signals: &ActorSignals) -> Option<ActorVisual> {
        let mount = self.load_mount_visual(context, mount_vnum, signals);
        let mut problems = Vec::new();
        let dressed = self.actor_catalog.player_look(self.resources.packs(), race, parts, mount.is_some()).cloned().and_then(|look| {
            problems.extend(look.appearance.unresolved.iter().map(|unresolved| format!("{}: {}", unresolved.part.label(), unresolved.reason)));
            ActorVisual::load_player(&self.resources, context, &self.renderer, &look, parts, signals, &mut problems).map_err(|error| problems.push(format!("{error:#}"))).ok()
        });
        let visual = dressed.or_else(|| match self.actor_catalog.assets(self.resources.packs(), race).cloned() {
            Some(assets) => ActorVisual::load(&self.resources, context, &self.renderer, &assets, parts, signals).map_err(|error| problems.push(format!("{error:#}"))).ok(),
            None => {
                // A race the client's list does not have is not something that failed to load: servers place
                // helpers nobody is meant to see that way (20025, named "."), and the old client shows nothing
                // for them either. Worth a line for whoever adds a monster and forgets the list, not a warning.
                if self.unlisted_races.insert(race) {
                    eprintln!("bilgi: {race} numaralı ırk client'ın ırk listesinde (npclist.txt) yok; görünmez kalıyor");
                }
                None
            }
        });
        problems.into_iter().for_each(|problem| self.note_problem(problem));
        visual.map(|visual| ActorVisual { mount_vnum, mount, ..visual })
    }

    /// Gives every actor near `player_position` a body (loaded on first sight), plays its motion `elapsed_seconds`
    /// further, and forgets the bodies of actors that are gone.
    fn animate_actors(&mut self, context: &GpuContext, player_position: Vec2, elapsed_seconds: f32) {
        let player_vid = self.state.player_vid();
        let sight = self.map.as_ref().map(|map| ActorSight::new(&self.camera(), map.world.environment().light_travel));
        // The far ones are left out below; what was in sight before is not any more.
        self.actor_visuals.values_mut().flatten().for_each(|visual| visual.is_in_sight = false);
        // The played character's attack speed comes with its points; everybody else's with their description.
        let player_attack_speed = u8::try_from(self.state.status.attack_speed).ok().filter(|speed| *speed > 0);
        let nearby: Vec<(u32, u32, [u32; 5], u32, ActorSignals)> = self
            .state
            .actors()
            .filter(|actor| actor.position.distance(player_position) <= ACTOR_DRAW_DISTANCE)
            .map(|actor| {
                let is_player = Some(actor.vid) == player_vid;
                let attack_speed = player_attack_speed.filter(|_| is_player).unwrap_or(actor.attack_speed);
                (actor.vid, actor.race, actor.parts, actor.mount_vnum, Self::signals_of(actor, attack_speed, is_player))
            })
            .collect();
        let mut problems = Vec::new();
        for (vid, race, parts, mount_vnum, signals) in nearby {
            // A body is built on first sight, and again when the actor's equipment or mount changed (the server describes
            // an actor a moment after it adds it, and again whenever it changes clothes or weapon).
            let is_current = match self.actor_visuals.get(&vid) {
                Some(Some(visual)) => visual.parts == parts && visual.mount_vnum == mount_vnum,
                Some(None) => true,
                None => false,
            };
            if !is_current {
                // Whoever mounts or dismounts appears anew, together with its animal; whoever only changes its
                // equipment stays as solid as it was.
                let kept_fade = self.actor_visuals.get(&vid).and_then(Option::as_ref).filter(|visual| visual.mount_vnum == mount_vnum).map(|visual| visual.fade);
                let kept_concealment = self.actor_visuals.get(&vid).and_then(Option::as_ref).map(|visual| visual.concealment);
                let visual = self.load_actor_visual(context, race, parts, mount_vnum, &signals).map(|visual| ActorVisual { fade: kept_fade.unwrap_or(visual.fade), ..visual });
                self.actor_visuals.insert(vid, visual);
                let concealment = kept_concealment.unwrap_or_else(|| ConcealmentBlend::settled(self.concealment_of_shown(vid).opacity));
                if let Some(Some(visual)) = self.actor_visuals.get_mut(&vid) {
                    visual.concealment = concealment;
                }
            }
            let concealment = self.concealment_of_shown(vid);
            if let Some(Some(visual)) = self.actor_visuals.get_mut(&vid) {
                visual.is_in_sight = match (&self.map, &sight, self.state.actor(vid)) {
                    (Some(map), Some(sight), Some(actor)) => concealment.is_drawn && sight.reaches(visual.bounds(), &Self::actor_matrix(map, actor)),
                    _ => false,
                };
                visual.concealment.advance(concealment.opacity, elapsed_seconds);
                visual.animate(&self.resources, &signals, elapsed_seconds, &mut problems);
            }
        }
        problems.into_iter().for_each(|problem| self.note_problem(problem));
        let state = &self.state;
        self.actor_visuals.retain(|vid, _| state.actor(*vid).is_some());
    }

    /// What the animator of `actor` has to know, whose attacks go at `attack_speed`.
    fn signals_of(actor: &Actor, attack_speed: u8, is_player: bool) -> ActorSignals {
        ActorSignals {
            is_moving: actor.is_moving(),
            walks: actor.walks,
            moving_pace: f32::from(actor.moving_speed.max(1)) / NORMAL_ACTOR_MOVING_SPEED,
            is_dead: actor.is_dead,
            attack: actor.attack_cue,
            attack_pace: f32::from(attack_speed.max(1)) / f32::from(NORMAL_ATTACK_SPEED),
            hit_sequence: actor.hit_sequence,
            flinches_while_moving: is_player,
            variant_seed: actor.vid,
            emotion: actor.emotion_cue,
        }
    }

    /// Lets those who were taken away go on with what they were doing while they fade, and forgets the ones nothing is
    /// left of (`CInstanceBase::UpdateDeleting`).
    fn animate_leaving_actors(&mut self, elapsed_seconds: f32, now: f64) {
        let Some(map) = &self.map else { return };
        let sight = ActorSight::new(&self.camera(), map.world.environment().light_travel);
        let mut problems = Vec::new();
        for LeavingActor { actor, visual, effects } in &mut self.leaving_actors {
            actor.advance_walk(now);
            let actor_matrix = Self::actor_matrix(map, actor);
            visual.is_in_sight = sight.reaches(visual.bounds(), &actor_matrix);
            visual.animate(&self.resources, &Self::signals_of(actor, actor.attack_speed, false), elapsed_seconds, &mut problems);
            for effect in effects {
                effect.instance.advance(elapsed_seconds, actor_matrix * visual.place_beside_bone(&effect.bone_name, effect.offset));
            }
        }
        let leaving_count = self.leaving_actors.len();
        self.leaving_actors.retain(|leaving| !leaving.visual.fade.is_gone());
        self.faded_actor_count += (leaving_count - self.leaving_actors.len()) as u32;
        problems.into_iter().for_each(|problem| self.note_problem(problem));
    }

    /// Plays the effects of the visible conditions and of glowing equipment on the actors that are shown: an effect starts
    /// when its reason is first seen on an actor, follows the bone it hangs on
    /// (`CActorInstance::UpdateAttachingInstances`: the bone's matrix, then the actor's) and ends with the reason or
    /// the actor.
    fn advance_lasting_effects(&mut self, context: &GpuContext, elapsed_seconds: f32) {
        let Some(map) = &self.map else { return };
        let mut still_playing = HashSet::new();
        let mut problems = Vec::new();
        for actor in self.state.actors() {
            // Only actors with a body carry effects; the others are too far away or have nothing to hang them on.
            let Some(Some(visual)) = self.actor_visuals.get(&actor.vid) else { continue };
            let conditions = effects_of_conditions(|affect_bit| actor.has_affect(affect_bit), actor.is_moving(), visual.holds_two_handed)
                .map(|&ClientEffect { effect_file, attach_bone, .. }| (LastingEffectReason::Condition { effect_file, bone_name: attach_bone }, effect_file, attach_bone));
            let equipment_shines = visual.equipment_shines.iter().map(|shine| (LastingEffectReason::EquipmentShine { effect_file: Arc::clone(&shine.effect_file), bone_name: Arc::clone(&shine.bone_name) }, &*shine.effect_file, &*shine.bone_name));
            for (reason, effect_file, bone_name) in conditions.chain(equipment_shines) {
                let Some(loaded) = self.effect_library.load(&self.resources, context, &self.renderer, effect_file, &mut problems) else { continue };
                let key = (actor.vid, reason);
                let playing = self.playing_lasting_effects.entry(key.clone()).or_insert_with(|| PlayingLastingEffect { effect_file: effect_file.into(), instance: loaded.start(u64::from(actor.vid)) });
                playing.instance.advance(elapsed_seconds, Self::actor_matrix(map, actor) * visual.place_beside_bone(bone_name, Vec3::ZERO));
                still_playing.insert(key);
            }
        }
        self.playing_lasting_effects.retain(|key, _| still_playing.contains(key));
        problems.into_iter().for_each(|problem| self.note_problem(problem));
    }

    /// The effects the attacks and skills of this frame begin to show, on whom and where
    /// (`CActorInstance::ProcessMotionEventEffectEvent`, `ProcessMotionEventEffectToTargetEvent`). What is for the
    /// target needs somebody or some place the actor aims at.
    fn effects_of_motions(&self) -> Vec<MotionEffectStart> {
        let Some(map) = &self.map else { return Vec::new() };
        let mut starts = Vec::new();
        for (vid, visual) in &self.actor_visuals {
            let (Some(visual), Some(actor)) = (visual, self.state.actor(*vid)) else { continue };
            for effect in visual.motion_effects() {
                let on_actor = |actor_vid: u32, bone_name: &Arc<str>, offset: Vec3| Some((actor_vid, PassingEffectAnchor::Bone { actor_vid, bone_name: Arc::clone(bone_name), offset }));
                let fixed = |to_actor_space: Mat4| Some((*vid, PassingEffectAnchor::Fixed(Self::actor_matrix(map, actor) * to_actor_space)));
                let place = match &effect.place {
                    MotionEffectPlace::OnActor { bone_name, offset } => on_actor(*vid, bone_name, *offset),
                    MotionEffectPlace::WhereActorStands { offset } => fixed(Mat4::from_translation(*offset)),
                    MotionEffectPlace::WhereBoneIs { bone_name, offset } => visual.bone_matrix(bone_name).and_then(|bone_matrix| fixed(Mat4::from_translation(*offset) * bone_matrix)),
                    MotionEffectPlace::OnTarget { offset } => actor.flight_target().filter(|target| self.state.actor(target.vid).is_some()).and_then(|target| on_actor(target.vid, &"".into(), *offset)),
                    MotionEffectPlace::WhereTargetIs { offset } => actor.flight_target().map(|target| {
                        let position = self.body_center(target.vid).unwrap_or_else(|| Self::drawn_position(map, target.position));
                        (*vid, PassingEffectAnchor::Fixed(Mat4::from_translation(position + *offset)))
                    }),
                };
                starts.extend(place.map(|(actor_vid, anchor)| MotionEffectStart { actor_vid, effect_file: Arc::clone(&effect.effect_file), anchor }));
            }
        }
        starts
    }

    /// Begins the passing effect in `effect_file`; `name` is what the automated checks call it.
    fn begin_passing_effect(&mut self, context: &GpuContext, actor_vid: u32, name: Arc<str>, effect_file: Arc<str>, anchor: PassingEffectAnchor) {
        let mut problems = Vec::new();
        if let Some(loaded) = self.effect_library.load(&self.resources, context, &self.renderer, &effect_file, &mut problems) {
            let started = self.passing_effects_started.entry(name).or_default();
            *started += 1;
            // Every start plays a little differently, as in the old client.
            let seed = u64::from(actor_vid) << 32 | u64::from(*started);
            let instance = loaded.start(seed);
            self.playing_passing_effects.push(PlayingPassingEffect { effect_file, anchor, instance });
        }
        problems.into_iter().for_each(|problem| self.note_problem(problem));
    }

    /// Begins the passing effects that were asked for and those of the motions, and plays the ones that are on: each
    /// until its last particle is gone, one that hangs on an actor no longer than the actor is shown.
    fn advance_passing_effects(&mut self, context: &GpuContext, elapsed_seconds: f32) {
        for request in std::mem::take(&mut self.requested_effects) {
            let EffectRequest { actor_vid, place, name, effect_file } = request;
            // Nobody to show it on: too far away, or gone already.
            let (Some(map), Some(actor), Some(Some(visual))) = (&self.map, self.state.actor(actor_vid), self.actor_visuals.get(&actor_vid)) else { continue };
            let anchor = match place {
                EffectPlace::OnActor { bone_name } => PassingEffectAnchor::Bone { actor_vid, bone_name: bone_name.into(), offset: Vec3::ZERO },
                EffectPlace::AboveHead => {
                    let head_position = Self::drawn_position(map, actor.position) + Vec3::Z * visual.height();
                    PassingEffectAnchor::Fixed(Mat4::from_translation(head_position) * Mat4::from_rotation_z(self.camera.yaw_radians))
                }
            };
            self.begin_passing_effect(context, actor_vid, name, effect_file, anchor);
        }
        for MotionEffectStart { actor_vid, effect_file, anchor } in self.effects_of_motions() {
            self.begin_passing_effect(context, actor_vid, Arc::clone(&effect_file), effect_file, anchor);
        }
        let Some(map) = &self.map else { return };
        let (state, actor_visuals) = (&self.state, &self.actor_visuals);
        self.playing_passing_effects.retain_mut(|playing| {
            let origin = match &playing.anchor {
                PassingEffectAnchor::Fixed(origin) => *origin,
                PassingEffectAnchor::Bone { actor_vid, bone_name, offset } => {
                    let (Some(actor), Some(Some(visual))) = (state.actor(*actor_vid), actor_visuals.get(actor_vid)) else { return false };
                    Self::actor_matrix(map, actor) * visual.place_beside_bone(bone_name, *offset)
                }
            };
            playing.instance.advance(elapsed_seconds, origin);
            !playing.instance.is_over()
        });
    }

    /// Notes what the server sends flying from one actor to another; nothing flies unless both are in sight
    /// (`RecvCreateFlyPacket`). It is worked out at once: who it comes from may be gone by the next frame.
    fn request_sent_flight(&mut self, kind: u8, start_vid: u32, end_vid: u32) {
        let (Some(map), Some(sender), Some(target_center)) = (&self.map, self.state.actor(start_vid), self.body_center(end_vid)) else { return };
        let Some(flight) = SentFlight::of_kind(kind) else {
            self.note_problem(format!("bilinmeyen uçan nesne türü: {kind}"));
            return;
        };
        let feet = Self::drawn_position(map, sender.position);
        let facing = Self::actor_matrix(map, sender).transform_vector3(Vec3::NEG_Y).normalize_or_zero();
        let place_in_the_sky = flight.place_in_the_sky(feet, facing, self.flying_objects.chances());
        let (target_vid, aim) = place_in_the_sky.map_or((end_vid, FlightAim::Body(target_center)), |place| (0, FlightAim::Place(place)));
        self.requested_flights.push(LaunchOrder { fly_file: flight.fly_file, start: flight.start(feet), target_vid, aim });
    }

    /// Lets fly what the motions of this frame let go of, to the targets the actors aim at. Without a target nothing
    /// flies (`CActorInstance::ProcessMotionEventFly`). What the server sent flying starts too.
    fn launch_flying_objects(&mut self, context: &GpuContext) {
        for order in std::mem::take(&mut self.requested_flights) {
            let problems = self.flying_objects.launch(&self.resources, context, &self.renderer, order);
            problems.into_iter().for_each(|problem| self.note_problem(problem));
        }
        let launches: Vec<(u32, MotionRequest, MotionLaunch, Vec3)> = self.actor_visuals.iter().filter_map(|(vid, visual)| Some((*vid, visual.as_ref()?))).flat_map(|(vid, visual)| {
            let request = visual.animator.attack_progress().map(|progress| progress.request);
            visual.launches().into_iter().filter_map(move |(launch, start)| Some((vid, request?, launch, start)))
        }).collect();
        for (shooter_vid, request, launch, start) in launches {
            let Some(target) = self.state.take_flight_target(shooter_vid) else { continue };
            let (Some(map), Some(shooter)) = (&self.map, self.state.actor(shooter_vid)) else { continue };
            let start = Self::actor_matrix(map, shooter).transform_point3(start);
            let aim = self.body_center(target.vid).map_or_else(|| FlightAim::Place(Self::drawn_position(map, target.position) + Vec3::Z * AIMED_PLACE_HEIGHT), FlightAim::Body);
            // A quiver has an arrow of its own for plain shots, and for every shot from the saddle. What others wear
            // there is not told.
            let is_plain_shot = !matches!(request, MotionRequest::Attack { motion: AttackMotion::Skill(_), .. });
            let shoots_from_quiver = Some(shooter_vid) == self.state.player_vid() && self.worn_weapon_type(WEAR_ARROW) == Some(WeaponType::Quiver) && (is_plain_shot || shooter.is_riding());
            let fly_file = quiver_fly_file().filter(|_| shoots_from_quiver).unwrap_or(&launch.fly_file);
            let problems = self.flying_objects.launch(&self.resources, context, &self.renderer, LaunchOrder { fly_file, start, target_vid: target.vid, aim });
            problems.into_iter().for_each(|problem| self.note_problem(problem));
        }
    }

    fn advance_flying_objects(&mut self, elapsed_seconds: f32) {
        let Some(map) = &self.map else { return };
        let (state, actor_visuals) = (&self.state, &self.actor_visuals);
        self.flying_objects.advance(elapsed_seconds, |vid| Self::center_of_actor(map, state.actor(vid)?, actor_visuals.get(&vid)), |place| map.world.ground_height(MapPosition::from_world(place)));
    }

    /// Where the middle of the actor `vid`'s body is (drawn space); `None` when it is not there.
    fn body_center(&self, vid: u32) -> Option<Vec3> {
        Self::center_of_actor(self.map.as_ref()?, self.state.actor(vid)?, self.actor_visuals.get(&vid))
    }

    fn center_of_actor(map: &PlayedMap, actor: &Actor, visual: Option<&Option<ActorVisual>>) -> Option<Vec3> {
        let center = visual.and_then(Option::as_ref).map_or(Vec3::Z * FALLBACK_ACTOR_HEIGHT * 0.5, ActorVisual::center);
        Some(Self::actor_matrix(map, actor).transform_point3(center))
    }

    /// Which way the ground under a game world position faces (drawn space, unit length), from the heights a
    /// little to either side of it.
    fn ground_normal(map: &PlayedMap, position: Vec2) -> Vec3 {
        let middle = Self::drawn_position(map, position);
        let height_at = |offset: Vec3| map.world.ground_height(MapPosition::from_world(middle + offset)).unwrap_or(middle.z);
        let (step_x, step_y) = (Vec3::X * GROUND_SLOPE_SAMPLE_DISTANCE, Vec3::Y * GROUND_SLOPE_SAMPLE_DISTANCE);
        Vec3::new(height_at(-step_x) - height_at(step_x), height_at(-step_y) - height_at(step_y), 2.0 * GROUND_SLOPE_SAMPLE_DISTANCE).try_normalize().unwrap_or(Vec3::Z)
    }

    /// Gives every ground item near `player_position` its model (loaded on first sight: the item's own, or a bag
    /// for items without one) and forgets the models of items that are gone.
    fn show_ground_items(&mut self, context: &GpuContext, player_position: Vec2) {
        let Some(map) = &self.map else { return };
        let newly_seen: Vec<(u32, u32, Vec2)> = self.state.ground_items().filter(|item| !self.ground_item_visuals.contains_key(&item.vid) && item.position.distance(player_position) <= ACTOR_DRAW_DISTANCE).map(|item| (item.vid, item.vnum, item.position)).collect();
        let mut problems = Vec::new();
        for (vid, vnum, position) in newly_seen {
            let model_path = self.actor_catalog.item(vnum).map_or(DEFAULT_DROP_MODEL_PATH, ItemEntry::drop_model_path);
            let visual = match self.resources.loaded_model(context, &self.renderer, model_path) {
                Ok(model) => {
                    let pose = GroundItemPose::new(model.geometry.bounds, Self::ground_normal(map, position), vid);
                    Some(GroundItemVisual { model, pose })
                }
                Err(error) => {
                    problems.push(format!("{error:#}"));
                    None
                }
            };
            self.ground_item_visuals.insert(vid, visual);
        }
        problems.into_iter().for_each(|problem| self.note_problem(problem));
        let state = &self.state;
        self.ground_item_visuals.retain(|vid, _| state.ground_item(*vid).is_some());
    }

    /// Model space to drawn space for a ground item at time `now`: falling at first, then at rest.
    fn ground_item_matrix(map: &PlayedMap, item: &GroundItem, visual: &GroundItemVisual, now: f64) -> Mat4 {
        visual.pose.model_matrix(Self::drawn_position(map, item.position), (now - item.appeared_at) as f32)
    }

    /// The ground item under a point of the screen: the nearest one whose box the view ray goes through, else
    /// the one whose name is there (`CPythonItem::__Pick`).
    pub fn pick_ground_item(&self, context: &GpuContext, screen_position: Vec2) -> Option<u32> {
        let map = self.map.as_ref()?;
        let (eye, direction) = self.view_ray(context, screen_position);
        let now = self.now();
        let mut nearest: Option<(f32, u32)> = None;
        for item in self.state.ground_items() {
            let Some(Some(visual)) = self.ground_item_visuals.get(&item.vid) else {
                continue;
            };
            let to_model = Self::ground_item_matrix(map, item, visual, now).inverse();
            let (minimum, maximum) = visual.model.geometry.bounds;
            let margin = Vec3::splat(GROUND_ITEM_PICK_MARGIN);
            if let Some(distance) = ray_box_distance(to_model.transform_point3(eye), to_model.transform_vector3(direction), minimum - margin, maximum + margin)
                && nearest.is_none_or(|(nearest_distance, _)| distance < nearest_distance)
            {
                nearest = Some((distance, item.vid));
            }
        }
        let by_name = || self.ground_item_name_boxes.iter().find(|(_, [left, top, right, bottom])| (*left..=*right).contains(&screen_position.x) && (*top..=*bottom).contains(&screen_position.y)).map(|(vid, _)| *vid);
        nearest.map(|(_, vid)| vid).or_else(by_name)
    }

    /// Where the middle of the ground item `vid` is on the screen (pixels from the top left corner), when it is
    /// in view. Automated checks click there.
    pub fn ground_item_screen_position(&self, context: &GpuContext, vid: u32) -> Option<Vec2> {
        let (map, item) = (self.map.as_ref()?, self.state.ground_item(vid)?);
        let viewport = Vec2::new(context.size().width as f32, context.size().height as f32);
        let screen = self.camera().project_to_screen(Self::drawn_position(map, item.position) + Vec3::Z * REST_HEIGHT_ABOVE_GROUND, viewport)?;
        (screen.x >= 0.0 && screen.y >= 0.0 && screen.x < viewport.x && screen.y < viewport.y).then_some(Vec2::new(screen.x, screen.y))
    }

    /// Model space to drawn space for an actor: the model looks along drawn -Y unturned, which is where a
    /// character facing 0 degrees looks; turning it around the up axis by its facing follows
    /// [`direction_of_facing`] in the mirrored drawn space.
    fn actor_matrix(map: &PlayedMap, actor: &Actor) -> Mat4 {
        Mat4::from_translation(Self::drawn_position(map, actor.position)) * Mat4::from_rotation_z(actor.facing_degrees.to_radians())
    }

    /// Draws one frame: the world when a character is being played, then `interface_texts` on top, then the
    /// screens of `interface` laid out on `interface_surface`. `scale_factor` is the monitor's (1 for offscreen
    /// targets); it sizes the names above the actors.
    pub fn render(&mut self, context: &mut GpuContext, scale_factor: f32, interface_texts: Vec<TextDraw>, interface: Option<(&mut InterfaceHost, InterfaceSurface)>) -> Result<FrameOutcome> {
        let interface = interface.map(|(host, surface)| {
            host.prepare_frame(surface, context, &mut self.renderer, &self.resources);
            &*host
        });
        let camera = self.camera();
        let mut names = Vec::new();
        let mut ground_item_name_boxes = Vec::new();
        let hidden_names: HashSet<u32> = self.state.actors().map(|actor| actor.vid).filter(|vid| self.concealment_of_shown(*vid).hides_name).collect();
        if let Some(map) = &mut self.map {
            map.world.prepare_frame(context, &self.renderer, &self.resources)?;
            let viewport = Vec2::new(context.size().width as f32, context.size().height as f32);
            let font_size = (NAME_FONT_SIZE * scale_factor).round();
            let player_vid = self.state.player_vid();
            for actor in self.state.actors().filter(|actor| !actor.name.is_empty()) {
                // Actors without a body entry are too far away to be drawn.
                let Some(visual) = self.actor_visuals.get(&actor.vid) else {
                    continue;
                };
                if hidden_names.contains(&actor.vid) {
                    continue;
                }
                let height = visual.as_ref().map_or(FALLBACK_ACTOR_HEIGHT, ActorVisual::height);
                let head = Self::drawn_position(map, actor.position) + Vec3::Z * (height + NAME_HEIGHT_ABOVE_HEAD);
                if let Some(screen) = camera.project_to_screen(head, viewport) {
                    let [width, text_height] = self.renderer.measure_text(&actor.name, font_size);
                    let color = if Some(actor.vid) == player_vid || actor.kind != ActorKind::Player { PLAYER_NAME_COLOR } else { OTHER_NAME_COLOR };
                    names.push(TextDraw::new(actor.name.clone(), [(screen.x - width * 0.5).round(), (screen.y - text_height).round()], font_size).with_color(color));
                }
            }
            // Ground items always show their name, and above it whose they are while somebody owns them.
            for item in self.state.ground_items().filter(|item| self.ground_item_visuals.contains_key(&item.vid)) {
                let above = Self::drawn_position(map, item.position) + Vec3::Z * (REST_HEIGHT_ABOVE_GROUND + GROUND_ITEM_NAME_HEIGHT);
                let Some(screen) = camera.project_to_screen(above, viewport) else {
                    continue;
                };
                let name = Self::item_display_name(&self.actor_catalog, item.vnum);
                let [width, text_height] = self.renderer.measure_text(&name, font_size);
                let (left, top) = ((screen.x - width * 0.5).round(), (screen.y - text_height).round());
                names.push(TextDraw::new(name, [left, top], font_size).with_color(GROUND_ITEM_NAME_COLOR));
                ground_item_name_boxes.push((item.vid, [left, top, left + width, top + text_height]));
                if !item.owner_name.is_empty() {
                    let owner_line = format!("Sahibi: {}", item.owner_name);
                    let [owner_width, owner_height] = self.renderer.measure_text(&owner_line, font_size);
                    names.push(TextDraw::new(owner_line, [(screen.x - owner_width * 0.5).round(), top - owner_height], font_size).with_color(GROUND_ITEM_OWNER_COLOR));
                }
            }
            // A text centered on a point above the ground, when that point is on screen.
            let mut floating_text = |text: String, position: Vec2, height: f32, size: f32, color: [f32; 4]| {
                if let Some(screen) = camera.project_to_screen(Self::drawn_position(map, position) + Vec3::Z * height, viewport) {
                    let [width, text_height] = self.renderer.measure_text(&text, size);
                    names.push(TextDraw::new(text, [(screen.x - width * 0.5).round(), (screen.y - text_height).round()], size).with_color(color));
                }
            };
            let height_of = |vid: u32| self.actor_visuals.get(&vid).and_then(Option::as_ref).map_or(FALLBACK_ACTOR_HEIGHT, ActorVisual::height);
            // Hit numbers rise from the victim's head and fade.
            let now = self.clock.elapsed().as_secs_f64();
            let damage_font_size = (DAMAGE_NUMBER_FONT_SIZE * scale_factor).round();
            for number in self.state.damage_numbers() {
                let age = ((now - number.shown_at) / DAMAGE_NUMBER_SECONDS).clamp(0.0, 1.0) as f32;
                let [red, green, blue] = if number.amount <= 0 {
                    DAMAGE_MISS_COLOR
                } else if Some(number.victim_vid) == player_vid {
                    DAMAGE_TAKEN_COLOR
                } else {
                    DAMAGE_DEALT_COLOR
                };
                let text = if number.amount > 0 { number.amount.to_string() } else { DAMAGE_MISS_TEXT.to_string() };
                floating_text(text, number.position, height_of(number.victim_vid) + DAMAGE_NUMBER_RISE * age, damage_font_size, [red, green, blue, 1.0 - age * age]);
            }
        }

        self.ground_item_name_boxes = ground_item_name_boxes;
        let now = self.clock.elapsed().as_secs_f64();
        let mut draw_list = DrawList::new();
        let view = match &self.map {
            Some(map) => {
                map.world.draw(&mut draw_list, &camera.pose);
                for item in self.state.ground_items() {
                    if let Some(Some(visual)) = self.ground_item_visuals.get(&item.vid) {
                        visual.model.draw(&mut draw_list, Self::ground_item_matrix(map, item, visual, now));
                    }
                }
                for actor in self.state.actors() {
                    if let Some(Some(visual)) = self.actor_visuals.get(&actor.vid)
                        && visual.is_in_sight
                    {
                        visual.draw(&mut draw_list, Self::actor_matrix(map, actor));
                    }
                }
                for leaving in self.leaving_actors.iter().filter(|leaving| leaving.visual.is_in_sight) {
                    leaving.visual.draw(&mut draw_list, Self::actor_matrix(map, &leaving.actor));
                }
                let axes = CameraAxes::of(&camera.pose);
                // The glow of a weapon is no bigger than who holds it: nobody sees it where the holder is not seen.
                let is_shown = |vid: &u32, reason: &LastingEffectReason| !self.concealment_of_shown(*vid).hides_lasting_effects && (matches!(reason, LastingEffectReason::Condition { .. }) || self.actor_visuals.get(vid).and_then(Option::as_ref).is_some_and(|visual| visual.is_in_sight));
                let lasting_effects = self.playing_lasting_effects.iter().filter(|((vid, reason), _)| is_shown(vid, reason)).map(|(_, playing)| (&playing.effect_file, &playing.instance));
                let is_on_unseen = |anchor: &PassingEffectAnchor| matches!(anchor, PassingEffectAnchor::Bone { actor_vid, .. } if self.concealment_of_shown(*actor_vid).is_unseen());
                let passing_effects = self.playing_passing_effects.iter().filter(|playing| !is_on_unseen(&playing.anchor)).map(|playing| (&playing.effect_file, &playing.instance));
                let leaving_effects = self.leaving_actors.iter().filter(|leaving| leaving.visual.is_in_sight).flat_map(|leaving| &leaving.effects).map(|effect| (&effect.effect_file, &effect.instance));
                for (effect_file, instance) in lasting_effects.chain(passing_effects).chain(leaving_effects) {
                    if let Some(loaded) = self.effect_library.get(effect_file) {
                        loaded.draw(instance, &axes, &mut draw_list);
                    }
                }
                self.flying_objects.draw(&camera.pose, &mut draw_list);
                map.world.frame_view(camera)
            }
            None => FrameView::new(camera, DirectionalLight::default(), MENU_CLEAR_COLOR),
        };
        for text in names.into_iter().chain(interface_texts) {
            draw_list.draw_text(text);
        }
        if let Some(host) = interface {
            host.draw(&mut draw_list);
        }
        Ok(self.renderer.render(context, &view, &draw_list))
    }

    /// What the server still has to be told about the played character's fight (drained by [`Self::update`]).
    pub fn has_outgoing_commands(&self) -> bool {
        !self.outgoing_commands.is_empty()
    }

    /// How many effects of visible conditions and of glowing equipment are playing, and how many particles they show (for
    /// automated checks).
    pub fn affect_effect_summary(&self) -> String {
        let particle_count: usize = self.playing_lasting_effects.values().map(|playing| playing.instance.particle_count()).sum();
        let shine_count = self.playing_lasting_effects.keys().filter(|(_, reason)| matches!(reason, LastingEffectReason::EquipmentShine { .. })).count();
        format!("{} durum efekti · {shine_count} ekipman parıltısı · {particle_count} parçacık", self.playing_lasting_effects.len() - shine_count)
    }

    /// What flew since the character entered the world (for automated checks).
    pub fn flying_object_summary(&self) -> String {
        self.flying_objects.summary()
    }

    /// How often each passing effect began, and how many are playing now (for automated checks).
    pub fn passing_effect_summary(&self) -> String {
        let started: Vec<String> = self.passing_effects_started.iter().map(|(name, count)| format!("{name} x{count}")).collect();
        let started = if started.is_empty() { "yok".to_string() } else { started.join(", ") };
        format!("{started} · şu an {}", self.playing_passing_effects.len())
    }

    /// Who is appearing, who is hiding and who is fading away right now, by race and with how solid each is, and how many have faded
    /// away so far (for automated checks).
    pub fn fade_summary(&self) -> String {
        let listed = |actors: &mut dyn Iterator<Item = (u32, f32)>| {
            let names: Vec<String> = actors.map(|(race, opacity)| format!("{race} (%{:.0})", opacity * 100.0)).collect();
            if names.is_empty() { "yok".to_string() } else { names.join(", ") }
        };
        let appearing = listed(&mut self.actor_visuals.iter().filter_map(|(vid, visual)| Some((self.state.actor(*vid)?.race, visual.as_ref()?.fade.opacity()))).filter(|(_, opacity)| *opacity < 1.0));
        let leaving = listed(&mut self.leaving_actors.iter().map(|leaving| (leaving.actor.race, leaving.visual.fade.opacity())));
        let hiding = listed(&mut self.actor_visuals.iter().filter_map(|(vid, visual)| Some((self.state.actor(*vid)?.race, visual.as_ref()?.concealment.opacity()))).filter(|(_, opacity)| *opacity < 1.0));
        format!("beliren {appearing} · gizlenen {hiding} · kaybolan {leaving} · şimdiye dek kaybolan {}", self.faded_actor_count)
    }

    /// Where the played character looks and where the camera looks from, in degrees (for automated checks): the
    /// character's facing and the camera's turn around it.
    pub fn facing_summary(&self) -> Option<String> {
        let movement = self.movement.as_ref()?;
        Some(format!("karakter {:.0}° · kamera {:.0}°", movement.facing_degrees, self.camera.yaw_radians.to_degrees()))
    }

    /// One line about how the played character is shown: what it wears and how many model parts that became.
    pub fn player_look_summary(&self) -> Option<String> {
        let actor = self.state.actor(self.state.player_vid()?)?;
        let [body, weapon, head, hair, sash] = actor.parts;
        let shown = match self.actor_visuals.get(&actor.vid) {
            Some(Some(ActorVisual { body: ActorBody::Animated(model), .. })) => format!("{} parça çiziliyor", model.part_count()),
            Some(Some(_)) => "iskeletsiz model".to_string(),
            _ => "model yok".to_string(),
        };
        let mount = self.actor_visuals.get(&actor.vid).and_then(Option::as_ref).and_then(|visual| visual.mount.as_ref());
        let riding = match (actor.mount_vnum, mount) {
            (0, _) => "yaya".to_string(),
            (vnum, Some(mount)) => format!("binek {vnum}, eyer {:.0} cm yukarıda, koşusu {:.0} cm/sn", mount.seat_matrix().w_axis.z, mount.run_speed.unwrap_or_default()),
            (vnum, None) => format!("binek {vnum} çizilemiyor"),
        };
        Some(format!("ırk {} · zırh {body} · silah {weapon} · baş {head} · saç {hair} · kuşak {sash} · {shown} · {riding} · hız {:.0} cm/sn", actor.race, self.player_run_speed()))
    }

    /// The direction the played character looks along, in game world axes.
    pub fn player_direction(&self) -> Option<Vec2> {
        self.movement.as_ref().map(|movement| direction_of_facing(movement.facing_degrees))
    }
}

/// The table row of the item `vnum`. One row can stand for a range of vnums (the strengths of a dragon stone) and then
/// carries the first of them; what is told about the item is read from its own.
fn entry_of_item(row: &ItemEntry, vnum: u32) -> Cow<'_, ItemEntry> {
    if row.vnum == vnum { Cow::Borrowed(row) } else { Cow::Owned(ItemEntry { vnum, ..row.clone() }) }
}

/// How far along a ray (from `origin` along `direction`) it enters the axis aligned box between `minimum` and
/// `maximum`; zero when it starts inside, `None` when it misses or the box lies behind.
fn ray_box_distance(origin: Vec3, direction: Vec3, minimum: Vec3, maximum: Vec3) -> Option<f32> {
    let (mut enters_at, mut leaves_at) = (0.0_f32, f32::INFINITY);
    for axis in 0..3 {
        if direction[axis].abs() < f32::EPSILON {
            // Parallel to this pair of sides: it has to be between them.
            if origin[axis] < minimum[axis] || origin[axis] > maximum[axis] {
                return None;
            }
            continue;
        }
        let (first, second) = ((minimum[axis] - origin[axis]) / direction[axis], (maximum[axis] - origin[axis]) / direction[axis]);
        enters_at = enters_at.max(first.min(second));
        leaves_at = leaves_at.min(first.max(second));
    }
    (enters_at <= leaves_at).then_some(enters_at)
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/game_scene.rs"]
mod tests;
