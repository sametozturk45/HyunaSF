//! The chosen character of the character selection, standing on its own: what it wears, how the camera sees it, the
//! picture it is drawn into and the motions it plays there (`introselect.py`: `MakeCharacter`, `SelectSlot`,
//! `StartGame`). The interface shows the picture inside the theme ([`super::game_scene::GameScene::stage_pieces`]).

use std::sync::Arc;

use glam::Vec3;
use hyunasf_assets::formats::character::item_catalog::ItemEntry;
use hyunasf_client::session::{CharacterClothes, CharacterSummary};
use hyunasf_render::{Camera, OrbitCameraController, PerspectiveProjection, PictureTarget, SurfaceSize};

use super::game_scene::ActorVisual;
use crate::animated_model::{AnimationClip, AnimationPlayback, PlaybackMode};
use crate::interface_pictures::LoadedInterfacePicture;

/// The camera of the old client's selection stands this far away and looks down on the character by this angle
/// (`introselect.py`: `app.SetCamera(1550.0, 15.0, 180.0, 130.0)`).
const CAMERA_DISTANCE: f32 = 1550.0;
const CAMERA_PITCH_DEGREES: f32 = 15.0;
/// The part of the theme shows this much of the world from its top to its bottom, in centimetres, with the middle at
/// this height: a tall character with hair and wings and a little ground below the feet. The old client draws onto
/// the whole screen instead and leaves it to the layout where the character ends up.
const SHOWN_HEIGHT: f32 = 250.0;
const MIDDLE_HEIGHT: f32 = 105.0;

/// Whom the stage shows.
#[derive(Debug, Clone, PartialEq)]
pub struct StagedCharacter {
    pub race: u32,
    pub clothes: CharacterClothes,
    /// It steps forward: the character sets out for the game.
    pub is_setting_out: bool,
}

impl StagedCharacter {
    pub fn of(character: &CharacterSummary, is_setting_out: bool) -> Self {
        Self { race: character.race, clothes: character.clothes, is_setting_out }
    }

    pub fn looks_like(&self, other: &Self) -> bool {
        (self.race, self.clothes) == (other.race, other.clothes)
    }
}

/// The parts (body, weapon, head, hair, sash) a character wearing `clothes` is built from; a costume comes before what
/// it hides. A hair costume is an item here and the number of a hair in the world: `item` looks the number up.
pub fn staged_parts<'items>(clothes: &CharacterClothes, item: impl Fn(u32) -> Option<&'items ItemEntry>) -> [u32; 5] {
    let or_plain = |costume: u32, plain: u32| if costume != 0 { costume } else { plain };
    let costume_hair = item(clothes.costume_hair).filter(|_| clothes.costume_hair != 0).and_then(|costume| u32::try_from(costume.look_value()).ok());
    [or_plain(clothes.costume_body, clothes.body), clothes.costume_weapon, 0, costume_hair.unwrap_or(clothes.hair), clothes.sash]
}

/// The camera that sees the whole character in a picture `aspect_ratio` times as wide as high.
pub fn stage_camera(aspect_ratio: f32) -> Camera {
    let mut orbit = OrbitCameraController::new(Vec3::Z * MIDDLE_HEIGHT, CAMERA_DISTANCE);
    orbit.pitch_radians = CAMERA_PITCH_DEGREES.to_radians();
    let projection = PerspectiveProjection { vertical_field_of_view_radians: 2.0 * (SHOWN_HEIGHT * 0.5 / CAMERA_DISTANCE).atan(), ..PerspectiveProjection::game_default(aspect_ratio) };
    Camera { pose: orbit.pose(), projection }
}

/// The motions of a character on the stage.
pub(super) struct StageMotions {
    pub waiting: Option<Arc<AnimationClip>>,
    pub setting_out: Option<Arc<AnimationClip>>,
}

/// A character on the stage.
pub(super) struct StageActor {
    pub character: StagedCharacter,
    pub visual: ActorVisual,
    motions: StageMotions,
    playback: Option<AnimationPlayback>,
}

impl StageActor {
    pub fn new(character: StagedCharacter, visual: ActorVisual, motions: StageMotions) -> Self {
        let mut actor = Self { playback: None, character, visual, motions };
        actor.play();
        actor
    }

    /// Starts the motion that fits what the character is about. A character without a motion for setting out waits on.
    fn play(&mut self) {
        let setting_out = self.motions.setting_out.as_ref().filter(|_| self.character.is_setting_out);
        self.playback = match (setting_out, &self.motions.waiting) {
            (Some(clip), _) => Some(AnimationPlayback::new(clip.clone(), PlaybackMode::Once)),
            (None, Some(clip)) => Some(AnimationPlayback::new(clip.clone(), PlaybackMode::Looping)),
            (None, None) => None,
        };
    }

    pub fn set_setting_out(&mut self, is_setting_out: bool) {
        if self.character.is_setting_out != is_setting_out {
            self.character.is_setting_out = is_setting_out;
            self.play();
        }
    }

    /// Plays on for `elapsed_seconds` and takes the pose of that moment.
    pub fn advance(&mut self, elapsed_seconds: f32) {
        if let Some(playback) = &mut self.playback {
            playback.advance(elapsed_seconds);
            self.visual.take_pose_of(playback, elapsed_seconds);
        }
    }
}

/// The picture of the stage, as large as the part that shows it.
pub(super) struct StagePicture {
    pub target: PictureTarget,
    pub shown: Arc<LoadedInterfacePicture>,
}

/// What the character selection shows of its character.
#[derive(Default)]
pub(super) struct CharacterStage {
    /// `None` while nobody is chosen, and when the character could not be loaded.
    pub actor: Option<StageActor>,
    /// Whom the stage was last asked to show: one that can not be loaded is not tried anew every frame.
    pub asked_for: Option<StagedCharacter>,
    pub picture: Option<StagePicture>,
}

impl CharacterStage {
    /// The size in pixels of the picture for a part of `part_size` drawn at `scale`.
    pub fn picture_size(part_size: [f32; 2], scale: f32) -> SurfaceSize {
        let pixels = |length: f32| (length * scale).round().max(1.0) as u32;
        SurfaceSize::new(pixels(part_size[0]), pixels(part_size[1]))
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/character_stage.rs"]
mod tests;
