//! The flying objects on the screen: loads their scripts (`.msf`) and effects, keeps the ones in the air and draws
//! them with their trails and the bursts they leave. How they fly is [`flying_object`](super::flying_object)'s; who
//! sends one to whom is the scene's. Source: `CFlyingManager` (`GameLib/FlyingObjectManager.cpp`), `CFlyTrace::Render`.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use anyhow::{Context, Result};
use glam::{Mat4, Vec3};
use hyunasf_assets::formats::effect::client_effect_table::CLIENT_FLY_EFFECTS;
use hyunasf_assets::formats::effect::fly_data::FlyData;
use hyunasf_render::{AlphaMode, CameraAxes, CameraPose, DrawList, EffectCorner, EffectTriangles, GpuHandle, GpuTexture, MeshMaterial, ParticleBlend, ParticleColorOperation, ParticleDraw, ParticleFacing, WorldResourceFactory};

use super::flying_object::{FlightAim, FlightProgress, FlyingObject, trail_triangles};
use super::particle_effect::{EffectInstance, EffectRandom};
use crate::effect_loading::LoadedEffect;
use crate::model_loading::normalized_pack_path;
use crate::resource_manager::ResourceManager;

/// `Type` of an attachment that is an effect (`FLY_ATTACH_EFFECT`); the client knows no other that works.
const ATTACHED_EFFECT: i32 = 1;
/// What a quiver shoots in place of the plain arrow of the motion.
const QUIVER_FLY_NAME: &str = "FLY_QUIVER_ATTACK_NORMAL";

/// The fly script of a plain shot from a quiver.
pub fn quiver_fly_file() -> Option<&'static str> {
    CLIENT_FLY_EFFECTS.iter().find(|fly| fly.index_name == QUIVER_FLY_NAME).map(|fly| fly.fly_file)
}

/// A fly script with the effects it shows.
struct LoadedFlight {
    data: Arc<FlyData>,
    /// One per attachment of the script; `None` for one without an effect that can be shown.
    attachments: Vec<Option<LoadedEffect>>,
    burst: Option<LoadedEffect>,
}

impl LoadedFlight {
    /// Reads the script at `fly_file`. Effects that can not be shown are left out and noted in `problems`.
    fn load(resources: &ResourceManager, gpu: &GpuHandle, factory: &WorldResourceFactory, fly_file: &str, problems: &mut Vec<String>) -> Result<Self> {
        let bytes = resources.packs().read(fly_file).with_context(|| format!("uçan nesne bulunamadı: {fly_file}"))?;
        let data = FlyData::parse(&bytes, fly_file).with_context(|| format!("uçan nesne okunamadı: {fly_file}"))?;
        let mut load_effect = |effect_file: &str| match LoadedEffect::load(resources, gpu, factory, effect_file) {
            Ok(effect) => {
                problems.extend(effect.warnings.iter().cloned());
                Some(effect)
            }
            Err(error) => {
                problems.push(format!("{error:#}"));
                None
            }
        };
        let attachments = data.attachments.iter().map(|attachment| if attachment.attach_type == ATTACHED_EFFECT && !attachment.attach_file.is_empty() { load_effect(&attachment.attach_file) } else { None }).collect();
        let burst = data.bomb_effect.as_deref().and_then(load_effect);
        Ok(Self { data: Arc::new(data), attachments, burst })
    }
}

/// Something that is to fly.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LaunchOrder<'script> {
    /// The `.msf` script of the object.
    pub fly_file: &'script str,
    pub start: Vec3,
    /// Whom it flies to; 0 for a place.
    pub target_vid: u32,
    /// Where that is now.
    pub aim: FlightAim,
}

/// An object in the air.
struct Flight {
    /// Key of its [`LoadedFlight`].
    fly_file: String,
    object: FlyingObject,
    /// Whom it flies to; 0 for a place.
    target_vid: u32,
    /// Where the target was last; the flight goes on to there when the target is gone.
    last_aim: Vec3,
    /// The effects of its attachments, in the script's order.
    attachments: Vec<Option<EffectInstance>>,
}

/// The burst an object left where it hit.
struct Burst {
    fly_file: String,
    instance: EffectInstance,
    place: Mat4,
}

pub struct FlyingObjects {
    /// By pack path; `None` for a script that could not be loaded.
    loaded: HashMap<String, Option<LoadedFlight>>,
    flights: Vec<Flight>,
    bursts: Vec<Burst>,
    /// Trails have a color but no picture.
    plain_material: MeshMaterial,
    random: EffectRandom,
    /// How many of each script were launched and how many hit, since the character entered the world.
    launched: BTreeMap<String, u32>,
    hit_count: u32,
}

impl FlyingObjects {
    pub fn new(gpu: &GpuHandle, factory: &WorldResourceFactory) -> Self {
        let white = GpuTexture::solid_color(&gpu.device, &gpu.queue, "flying object trail", [255; 4]);
        Self { loaded: HashMap::new(), flights: Vec::new(), bursts: Vec::new(), plain_material: factory.create_material(gpu, &white, AlphaMode::Opaque), random: EffectRandom::new(1), launched: BTreeMap::new(), hit_count: 0 }
    }

    /// Three random numbers from 0 to 1, for an object whose target is picked by chance.
    pub fn chances(&mut self) -> [f32; 3] {
        std::array::from_fn(|_| self.random.between(0.0, 1.0))
    }

    /// Forgets what is in the air (the character went somewhere else). What was loaded stays.
    pub fn clear(&mut self) {
        self.flights.clear();
        self.bursts.clear();
        self.launched.clear();
        self.hit_count = 0;
    }

    /// Lets an object fly. Returns what could not be loaded, the first time it is needed.
    pub fn launch(&mut self, resources: &ResourceManager, gpu: &GpuHandle, factory: &WorldResourceFactory, order: LaunchOrder<'_>) -> Vec<String> {
        let LaunchOrder { fly_file, start, target_vid, aim } = order;
        let mut problems = Vec::new();
        let fly_file = normalized_pack_path(fly_file);
        let loaded = self.loaded.entry(fly_file.clone()).or_insert_with(|| {
            let loaded = LoadedFlight::load(resources, gpu, factory, &fly_file, &mut problems);
            loaded.map_err(|error| problems.push(format!("{error:#}"))).ok()
        });
        if let Some(loaded) = loaded {
            let spread = std::array::from_fn(|_| self.random.between(-1.0, 1.0));
            let object = FlyingObject::launch(Arc::clone(&loaded.data), start, aim, spread);
            let attachments = loaded.attachments.iter().map(|effect| effect.as_ref().map(|effect| effect.start(self.random.next_number()))).collect();
            *self.launched.entry(fly_file.clone()).or_default() += 1;
            self.flights.push(Flight { fly_file, object, target_vid, last_aim: aim.position(), attachments });
        }
        problems
    }

    /// Flies everything `elapsed_seconds` further. `body_center` tells where the middle of an actor is while it is
    /// there, `ground_height` how high the ground is under a place.
    pub fn advance(&mut self, elapsed_seconds: f32, body_center: impl Fn(u32) -> Option<Vec3>, ground_height: impl Fn(Vec3) -> Option<f32>) {
        self.bursts.retain_mut(|burst| {
            burst.instance.advance(elapsed_seconds, burst.place);
            !burst.instance.is_over()
        });
        let (loaded, bursts, random, hit_count) = (&self.loaded, &mut self.bursts, &mut self.random, &mut self.hit_count);
        self.flights.retain_mut(|flight| {
            let aim = body_center(flight.target_vid).map_or(FlightAim::Place(flight.last_aim), FlightAim::Body);
            flight.last_aim = aim.position();
            let progress = flight.object.advance(elapsed_seconds, aim, &ground_height);
            for (index, attachment) in flight.attachments.iter_mut().enumerate() {
                if let Some(instance) = attachment {
                    instance.advance(elapsed_seconds, flight.object.attachment_matrix(index));
                }
            }
            if matches!(progress, FlightProgress::Pierced | FlightProgress::Burst) {
                *hit_count += 1;
                if let Some(Some(LoadedFlight { burst: Some(effect), .. })) = loaded.get(&flight.fly_file) {
                    let place = Mat4::from_translation(flight.object.position());
                    bursts.push(Burst { fly_file: flight.fly_file.clone(), instance: effect.start(random.next_number()), place });
                }
            }
            matches!(progress, FlightProgress::Flying | FlightProgress::Pierced)
        });
    }

    pub fn draw<'objects>(&'objects self, camera: &CameraPose, draw_list: &mut DrawList<'objects>) {
        let axes = CameraAxes::of(camera);
        for flight in &self.flights {
            let Some(Some(loaded)) = self.loaded.get(&flight.fly_file) else { continue };
            for (effect, instance) in loaded.attachments.iter().zip(&flight.attachments) {
                if let (Some(effect), Some(instance)) = (effect, instance) {
                    effect.draw(instance, &axes, draw_list);
                }
            }
            self.draw_trails(&flight.object, camera, draw_list);
        }
        for burst in &self.bursts {
            if let Some(Some(LoadedFlight { burst: Some(effect), .. })) = self.loaded.get(&burst.fly_file) {
                effect.draw(&burst.instance, &axes, draw_list);
            }
        }
    }

    fn draw_trails<'objects>(&'objects self, object: &FlyingObject, camera: &CameraPose, draw_list: &mut DrawList<'objects>) {
        let view = (camera.target - camera.eye).normalize_or_zero();
        for (tail, stretches) in object.trails() {
            let corners = stretches.iter().flat_map(|stretch| trail_triangles(stretch, camera.eye, view)).map(|position| EffectCorner { position, texture_coordinates: [0.0; 2] }).collect();
            let [alpha, red, green, blue] = tail.color.to_be_bytes().map(|channel| f32::from(channel) / 255.0);
            draw_list.draw_particles(ParticleDraw {
                material: &self.plain_material,
                blend: ParticleBlend::ADDITIVE_ALPHA,
                color_operation: ParticleColorOperation::SelectParticleColor,
                facing: ParticleFacing::default(),
                stretched: false,
                quads: Vec::new(),
                triangles: EffectTriangles { corners, color: [red, green, blue, alpha] },
            });
        }
    }

    /// What was launched, how much of it hit and how much is in the air (for automated checks).
    pub fn summary(&self) -> String {
        let launched: Vec<String> = self.launched.iter().map(|(file, count)| format!("{} x{count}", file.rsplit('/').next().unwrap_or(file))).collect();
        let launched = if launched.is_empty() { "yok".to_string() } else { launched.join(", ") };
        format!("{launched} · {} isabet · şu an havada {}", self.hit_count, self.flights.len())
    }
}
