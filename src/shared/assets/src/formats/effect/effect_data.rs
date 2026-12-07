//! `.mse` effect scripts: a bounding sphere and any number of mesh, particle and light elements, each starting at
//! its own time and following its own path. Port of `CEffectData::LoadScript` (`EffectLib/EffectData.cpp`),
//! `CEffectElementBase::LoadScript`, `CEffectMeshScript::OnLoadScript` (`EffectMesh.cpp`),
//! `CParticleSystemData::OnLoadScript` (`ParticleSystemData.cpp`) and `CLightData::OnLoadScript`
//! (`SimpleLightData.cpp`).
//!
//! ```text
//! BoundingSphereRadius   0.0
//! BoundingSpherePosition 0 0 70
//! Group Particle                          (any number, in file order)
//! {
//!     StartTime 0.016                     List TimeEventPosition { time "MOVING_TYPE_DIRECT" x y z ... }
//!     Group EmitterProperty  { MaxEmissionCount  CycleLength  EmitterShape ...  List TimeEventLifeTime {...} }
//!     Group ParticleProperty { SrcBlendType  BillboardType  ...  List TextureFiles { "a.dds" ... } }
//! }
//! Group Mesh  { MeshFileName "x.mde"  MeshAnimationLoopEnable 1  MeshAnimationFrameDelay 0.03
//!               MeshElementCount 1  Group MeshElement00 { BillboardType  BlendingEnable ... } }
//! Group Light { Duration  AmbientColor r g b a  DiffuseColor ...  MaxRange  Attenuation0..2 }    (none in the packs)
//! ```
//!
//! File names without a drive (`:`) are relative to the script's folder (`IsGlobalFileName`); they are resolved
//! when the script's path is given. Blend and colour operation numbers are Direct3D 9 values (`D3DBLEND_*`,
//! `D3DTOP_*`). The sounds of an effect are in `sound/<path>.mss` ([`EffectData::sound_script_path`]).

use super::time_event::{PositionKey, TimeEventTable, read_position_keys};
use crate::formats::format_error::{FormatError, required};
use crate::formats::token_text::TokenGroup;

const FILE_KIND: &str = "mse";
const D3D_BLEND_SOURCE_ALPHA: u8 = 5;
const D3D_BLEND_ONE: u8 = 2;
const D3D_TEXTURE_OPERATION_MODULATE: u8 = 4;

/// What every element has (`CEffectElementBase`).
#[derive(Debug, Clone, PartialEq)]
pub struct ElementTiming {
    /// Seconds after the effect starts.
    pub start_time: f32,
    /// The element's path relative to the effect origin; empty = stays at the origin.
    pub path: Vec<PositionKey>,
}

impl ElementTiming {
    fn read(group: &TokenGroup) -> Result<Self, FormatError> {
        Ok(Self { start_time: group.real("starttime").unwrap_or(0.0), path: read_position_keys(group).ok_or_else(|| FormatError::new(format!("{FILE_KIND}: TimeEventPosition bozuk")))? })
    }
}

/// How a mesh element is drawn (`TMeshData`).
#[derive(Debug, Clone, PartialEq)]
pub struct MeshElementStyle {
    pub billboard_type: u8,
    pub blending_enabled: bool,
    pub blending_source: u8,
    pub blending_destination: u8,
    pub texture_animation_loop: bool,
    pub texture_animation_frame_delay: f32,
    pub texture_animation_start_frame: u32,
    pub color_operation: u8,
    /// RGBA.
    pub color_factor: [f32; 4],
    /// Opacity over the element's time; empty = opaque.
    pub alpha: TimeEventTable,
}

/// A mesh element: an animated `.mde` mesh file (`CEffectMeshScript`).
#[derive(Debug, Clone, PartialEq)]
pub struct EffectMesh {
    pub timing: ElementTiming,
    pub mesh_file: String,
    pub animation_loop: bool,
    pub animation_loop_count: i32,
    pub animation_frame_delay: f32,
    /// One style per sub mesh of the `.mde`.
    pub elements: Vec<MeshElementStyle>,
}

impl EffectMesh {
    fn read(group: &TokenGroup, folder: &str) -> Result<Self, FormatError> {
        let timing = ElementTiming::read(group)?;
        let mesh_file = resolve(required(group.text("meshfilename"), FILE_KIND, "MeshFileName")?, folder);
        let animation_loop = required(group.integer("meshanimationloopenable"), FILE_KIND, "MeshAnimationLoopEnable")? != 0;
        let animation_loop_count = group.integer("meshanimationloopcount").unwrap_or(0);
        let animation_frame_delay = required(group.real("meshanimationframedelay"), FILE_KIND, "MeshAnimationFrameDelay")?;
        let count = required(group.unsigned("meshelementcount"), FILE_KIND, "MeshElementCount")?;
        let elements = (0..count as usize)
            .map(|index| {
                // The client walks the children by index, whatever their names.
                let element = required(group.children.get(index), FILE_KIND, &format!("MeshElement{index:02}"))?;
                Ok(MeshElementStyle {
                    billboard_type: required(element.byte("billboardtype"), FILE_KIND, "BillboardType")?,
                    blending_enabled: required(element.boolean("blendingenable"), FILE_KIND, "BlendingEnable")?,
                    blending_source: required(element.byte("blendingsrctype"), FILE_KIND, "BlendingSrcType")?,
                    blending_destination: required(element.byte("blendingdesttype"), FILE_KIND, "BlendingDestType")?,
                    texture_animation_loop: required(element.boolean("textureanimationloopenable"), FILE_KIND, "TextureAnimationLoopEnable")?,
                    texture_animation_frame_delay: required(element.real("textureanimationframedelay"), FILE_KIND, "TextureAnimationFrameDelay")?,
                    texture_animation_start_frame: element.unsigned("textureanimationstartframe").unwrap_or(0),
                    color_operation: element.byte("coloroperationtype").unwrap_or(D3D_TEXTURE_OPERATION_MODULATE),
                    color_factor: element.reals::<4>("colorfactor").unwrap_or([1.0; 4]),
                    alpha: TimeEventTable::read(element, "timeeventalpha").unwrap_or_default(),
                })
            })
            .collect::<Result<_, FormatError>>()?;
        Ok(Self { timing, mesh_file, animation_loop, animation_loop_count, animation_frame_delay, elements })
    }
}

/// Where and how many particles are born (`CEmitterProperty`).
#[derive(Debug, Clone, PartialEq)]
pub struct EmitterProperty {
    pub maximum_emission_count: u32,
    pub cycle_length: f32,
    pub cycle_loop: bool,
    pub loop_count: i32,
    /// `EMITTER_SHAPE_*`: 0 point, 1 ellipse, 2 square, 3 sphere.
    pub shape: u8,
    /// `EMITTER_ADVANCED_TYPE_*`: 0 free, 1 outer, 2 inner.
    pub advanced_type: u8,
    pub emitting_size: [f32; 3],
    pub emitting_radius: f32,
    pub emit_from_edge: bool,
    pub emitting_direction: [f32; 3],
    pub emitting_size_over_time: TimeEventTable,
    pub emitting_angular_velocity: TimeEventTable,
    pub emitting_direction_x: TimeEventTable,
    pub emitting_direction_y: TimeEventTable,
    pub emitting_direction_z: TimeEventTable,
    pub emitting_velocity: TimeEventTable,
    pub emission_count_per_second: TimeEventTable,
    pub life_time: TimeEventTable,
    pub size_x: TimeEventTable,
    pub size_y: TimeEventTable,
}

impl EmitterProperty {
    fn read(group: &TokenGroup) -> Result<Self, FormatError> {
        let defaulted = |key: &str| TimeEventTable::read(group, key).unwrap_or_else(|| TimeEventTable::constant(0.0));
        let table = |key: &str, name: &str| required(TimeEventTable::read(group, key), FILE_KIND, name);
        let shape = required(group.byte("emittershape"), FILE_KIND, "EmitterShape")?;
        Ok(Self {
            maximum_emission_count: required(group.unsigned("maxemissioncount"), FILE_KIND, "MaxEmissionCount")?,
            cycle_length: group.real("cyclelength").unwrap_or(0.05),
            cycle_loop: group.boolean("cycleloopenable").unwrap_or(false),
            loop_count: group.integer("loopcount").unwrap_or(0),
            shape,
            advanced_type: group.byte("emitteradvancedtype").unwrap_or(0),
            emitting_size: group.reals::<3>("emittingsize").unwrap_or_default(),
            emitting_radius: group.real("emittingradius").unwrap_or(0.0),
            emit_from_edge: group.boolean("emitteremitfromedgeflag").unwrap_or(false),
            emitting_direction: group.reals::<3>("emittingdirection").unwrap_or_default(),
            emitting_size_over_time: defaulted("timeeventemittingsize"),
            emitting_angular_velocity: defaulted("timeeventemittingangularvelocity"),
            emitting_direction_x: defaulted("timeeventemittingdirectionx"),
            emitting_direction_y: defaulted("timeeventemittingdirectiony"),
            emitting_direction_z: defaulted("timeeventemittingdirectionz"),
            emitting_velocity: defaulted("timeeventemittingvelocity"),
            emission_count_per_second: table("timeeventemissioncountpersecond", "TimeEventEmissionCountPerSecond")?,
            life_time: table("timeeventlifetime", "TimeEventLifeTime")?,
            size_x: table("timeeventsizex", "TimeEventSizeX")?,
            size_y: table("timeeventsizey", "TimeEventSizeY")?,
        })
    }
}

/// How each particle looks and moves over its life (`CParticleProperty`). Table times are fractions of the life.
#[derive(Debug, Clone, PartialEq)]
pub struct ParticleProperty {
    pub blending_source: u8,
    pub blending_destination: u8,
    pub color_operation: u8,
    /// `BILLBOARD_TYPE_*` (`EffectLib/Type.h`): 0 none, 1 all axes, 2 around Y, 3 lying, 4 two faces, 5 three faces.
    pub billboard_type: u8,
    /// `ROTATION_TYPE_*`: 0 none, 1 from the rotation table, 2 clockwise, 3 counter clockwise, 4 random direction.
    pub rotation_type: u8,
    pub rotation_speed: f32,
    /// Degrees; the start rotation is random in this range.
    pub rotation_random_start: (u16, u16),
    /// Particles move with the emitter.
    pub attached: bool,
    pub stretched: bool,
    /// `TEXTURE_ANIMATION_TYPE_*`: 0 none, 1 forward, 2 backward, 3 random frame, 4 random direction.
    pub texture_animation_type: u8,
    pub texture_animation_delay: f32,
    pub texture_animation_random_start: bool,
    pub gravity: TimeEventTable,
    pub air_resistance: TimeEventTable,
    pub scale_x: TimeEventTable,
    pub scale_y: TimeEventTable,
    pub red: TimeEventTable,
    pub green: TimeEventTable,
    pub blue: TimeEventTable,
    pub alpha: TimeEventTable,
    pub rotation: TimeEventTable,
    /// Animation frames, resolved against the script folder.
    pub texture_files: Vec<String>,
}

impl ParticleProperty {
    fn read(group: &TokenGroup, folder: &str) -> Result<Self, FormatError> {
        let table = |key: &str, name: &str| required(TimeEventTable::read(group, key), FILE_KIND, name);
        // A single `Gravity` / `AirResistance` value replaces the table.
        let constant_or_table = |constant: &str, key: &str| group.real(constant).map(TimeEventTable::constant).or_else(|| TimeEventTable::read(group, key)).unwrap_or_default();
        let word = |key: &str, name: &str| required(group.integer(key).map(|value| value as u16), FILE_KIND, name);
        Ok(Self {
            blending_source: group.byte("srcblendtype").unwrap_or(D3D_BLEND_SOURCE_ALPHA),
            blending_destination: group.byte("destblendtype").unwrap_or(D3D_BLEND_ONE),
            color_operation: group.byte("coloroperationtype").unwrap_or(D3D_TEXTURE_OPERATION_MODULATE),
            billboard_type: required(group.byte("billboardtype"), FILE_KIND, "BillboardType")?,
            rotation_type: required(group.byte("rotationtype"), FILE_KIND, "RotationType")?,
            rotation_speed: required(group.real("rotationspeed"), FILE_KIND, "RotationSpeed")?,
            rotation_random_start: (word("rotationrandomstartingbegin", "RotationRandomStartingBegin")?, word("rotationrandomstartingend", "RotationRandomStartingEnd")?),
            attached: group.boolean("attachenable").unwrap_or(false),
            stretched: required(group.boolean("stretchenable"), FILE_KIND, "StretchEnable")?,
            texture_animation_type: required(group.byte("texanitype"), FILE_KIND, "TexAniType")?,
            texture_animation_delay: required(group.real("texanidelay"), FILE_KIND, "TexAniDelay")?,
            texture_animation_random_start: required(group.boolean("texanirandomstartframeenable"), FILE_KIND, "TexAniRandomStartFrameEnable")?,
            gravity: constant_or_table("gravity", "timeeventgravity"),
            air_resistance: constant_or_table("airresistance", "timeeventairresistance"),
            scale_x: table("timeeventscalex", "TimeEventScaleX")?,
            scale_y: table("timeeventscaley", "TimeEventScaleY")?,
            red: table("timeeventcolorred", "TimeEventColorRed")?,
            green: table("timeeventcolorgreen", "TimeEventColorGreen")?,
            blue: table("timeeventcolorblue", "TimeEventColorBlue")?,
            alpha: table("timeeventalpha", "TimeEventAlpha")?,
            rotation: table("timeeventrotation", "TimeEventRotation")?,
            texture_files: required(group.tokens("texturefiles"), FILE_KIND, "TextureFiles")?.iter().map(|file| resolve(file, folder)).collect(),
        })
    }

    /// Colour at a life fraction: the four channel tables sampled together (the client merges them into one colour
    /// table at the union of their key times; between keys both interpolate linearly).
    pub fn color_at(&self, life_fraction: f32) -> [f32; 4] {
        [&self.red, &self.green, &self.blue, &self.alpha].map(|table| table.sample(life_fraction).unwrap_or(1.0))
    }
}

/// A particle element (`CParticleSystemData`).
#[derive(Debug, Clone, PartialEq)]
pub struct ParticleSystem {
    pub timing: ElementTiming,
    pub emitter: EmitterProperty,
    pub particle: ParticleProperty,
}

/// A point light element (`CLightData`); no effect in the packs has one.
#[derive(Debug, Clone, PartialEq)]
pub struct EffectLight {
    pub timing: ElementTiming,
    pub duration: f32,
    pub loop_enabled: bool,
    pub loop_count: i32,
    pub ambient: [f32; 4],
    pub diffuse: [f32; 4],
    pub maximum_range: f32,
    pub attenuation: [f32; 3],
    pub range_over_time: TimeEventTable,
}

impl EffectLight {
    fn read(group: &TokenGroup) -> Result<Self, FormatError> {
        let real = |key: &str, name: &str| required(group.real(key), FILE_KIND, name);
        Ok(Self {
            timing: ElementTiming::read(group)?,
            duration: group.real("duration").unwrap_or(1.0),
            loop_enabled: group.boolean("loopflag").unwrap_or(false),
            loop_count: group.integer("loopcount").unwrap_or(0),
            ambient: required(group.reals::<4>("ambientcolor"), FILE_KIND, "AmbientColor")?,
            diffuse: required(group.reals::<4>("diffusecolor"), FILE_KIND, "DiffuseColor")?,
            maximum_range: real("maxrange", "MaxRange")?,
            attenuation: [real("attenuation0", "Attenuation0")?, real("attenuation1", "Attenuation1")?, real("attenuation2", "Attenuation2")?],
            range_over_time: TimeEventTable::read(group, "timeeventrange").unwrap_or_default(),
        })
    }
}

/// A whole `.mse` file (`CEffectData`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EffectData {
    pub bounding_sphere_radius: f32,
    pub bounding_sphere_position: [f32; 3],
    pub meshes: Vec<EffectMesh>,
    pub particles: Vec<ParticleSystem>,
    pub lights: Vec<EffectLight>,
    /// Elements whose group misses a key the client needs, with the reason; the client keeps them half loaded
    /// (it ignores the element's load result), here they are left out.
    pub unreadable_elements: Vec<String>,
}

impl EffectData {
    /// Reads an effect. `script_path` (the pack path of the `.mse`) resolves relative texture and mesh names; pass
    /// `""` to keep them as written.
    pub fn parse(data: &[u8], script_path: &str) -> Result<Self, FormatError> {
        let top = TokenGroup::parse(data)?;
        let folder = folder_of(script_path);
        let mut effect = Self { bounding_sphere_radius: top.real("boundingsphereradius").unwrap_or(0.0), bounding_sphere_position: top.reals::<3>("boundingsphereposition").unwrap_or_default(), ..Self::default() };
        for child in &top.children {
            let result = match child.name.as_str() {
                "mesh" => EffectMesh::read(child, &folder).map(|mesh| effect.meshes.push(mesh)),
                "particle" => (|| {
                    let timing = ElementTiming::read(child)?;
                    let emitter = EmitterProperty::read(required(child.child("emitterproperty"), FILE_KIND, "EmitterProperty")?)?;
                    let particle = ParticleProperty::read(required(child.child("particleproperty"), FILE_KIND, "ParticleProperty")?, &folder)?;
                    effect.particles.push(ParticleSystem { timing, emitter, particle });
                    Ok(())
                })(),
                "light" => EffectLight::read(child).map(|light| effect.lights.push(light)),
                _ => Ok(()),
            };
            if let Err(error) = result {
                effect.unreadable_elements.push(error.to_string());
            }
        }
        Ok(effect)
    }

    /// Seconds until the last element starts (a lower bound of the effect's length; particles and meshes then run
    /// for their own life / animation).
    pub fn last_start_time(&self) -> f32 {
        let meshes = self.meshes.iter().map(|mesh| mesh.timing.start_time);
        let particles = self.particles.iter().map(|particle| particle.timing.start_time);
        meshes.chain(particles).fold(0.0, f32::max)
    }

    /// The sound script of an effect: for paths under `d:/ymir work/`, `sound/<rest without extension>.mss`.
    pub fn sound_script_path(script_path: &str) -> Option<String> {
        const HEADER: &str = "d:/ymir work/";
        let path = script_path.replace('\\', "/").to_ascii_lowercase();
        let without_extension = path.rfind('.').filter(|&dot| !path[dot..].contains('/')).map_or(path.as_str(), |dot| &path[..dot]);
        let position = without_extension.find(HEADER)?;
        let rest = &without_extension[position + HEADER.len()..];
        (!rest.is_empty()).then(|| format!("sound/{rest}.mss"))
    }
}

/// The folder of a script path with its trailing `/` (`GetOnlyPathName`), normalised; empty for a bare name.
pub fn folder_of(script_path: &str) -> String {
    let path = script_path.replace('\\', "/").to_ascii_lowercase();
    path.rfind('/').map_or_else(String::new, |slash| path[..=slash].to_owned())
}

/// A file name of a script: kept when it has a drive (`:`), else put in `folder`. Normalised to the pack form.
pub fn resolve(file: &str, folder: &str) -> String {
    let file = file.replace('\\', "/").to_ascii_lowercase();
    if file.contains(':') { file } else { format!("{folder}{file}") }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/effect/effect_data.rs"]
mod tests;
