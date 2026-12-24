//! Skeletal animation stored in Granny files: `granny_animation` -> track groups -> transform tracks, one per bone,
//! each with a position, an orientation and a scale / shear curve. The client plays them through `granny2.dll`
//! (`EterGrnLib/Motion.cpp`, `ModelInstanceMotion.cpp`); in the game's packs more than 8 000 `.gr2` files are
//! animations (the motions a `.msa` file names, e.g. `monster/wolf/wait.gr2`, `npc/.../00.gr2`).
//!
//! Two curve generations occur and both are read through the type descriptions stored in the file:
//!
//! * Granny 2.4 (revision 6, the original game files): `granny_curve` = `Degree`, `Knots[]`, `Controls[]` (floats).
//! * Granny 2.6+ (revision 7): `granny_curve2` = a variant `CurveData` whose type is named by its first member,
//!   `CurveDataHeader_<format>`. The formats and their decoding (quantized knots and controls, scale / offset pairs,
//!   the 15 / 7 bit quaternion packing with its scale and offset tables) follow `granny2.11.8.0.h` and the MIT
//!   licensed LSLib (`LSLib/Granny/Model/CurveData/*.cs`, Copyright (c) 2015 Norbyte).
//!
//! Every format is turned into one [`Curve`]: knot times plus `dimension` floats per knot (3 for a position, 4 for
//! a quaternion, 9 for a scale / shear matrix). Sampling is pure: [`TransformTrack::sample`] gives a bone's local
//! [`BoneTransform`] at a time, [`Animation::sample_skeleton`] one per skeleton bone.
//!
//! Interpolation (see `docs/client/formats.md`): degree 0 holds the value, degree 1 goes straight from control to
//! control, degree 2 and 3 are B-splines over the stored knots, as in `GrannyEvaluateCurveAtT`. The curve passes near a
//! control of a B-spline, not through it: reading the controls as the values at their knots made mounts jump when their
//! wait began. The quaternions of a B-spline are blended component by component with the signs the file has, then
//! normalized; the exporter keeps neighbours on one side, and where it did not the original turns the long way too.
//! In a motion that loops, the last knot stands for the first one of the next round and both ends shape each other, so the
//! body goes over the seam without a kink ([`Animation::sample_looping_skeleton`]); one played once ends at its own knots.
//! Both were compared with the original `granny2.dll` and are the same within float precision.
//!
//! A curve without knots is a value, not a gap: the exporter drops a curve that stays at identity, so the bone sits
//! at position zero, unrotated and unscaled, wherever the model's own rest pose has it. The rest pose stands in only
//! for what is not there: a bone without a track, a curve that could not be read ([`CurveFormat::Unreadable`]) and
//! values that are not finite.

use super::GrannyError;
use super::container::GrannyFile;
use super::model::{BoneTransform, Skeleton};
use super::object_tree::{FieldView, MemberKind, ObjectView, read_number, type_members, type_size};

/// Number of floats per knot for each kind of value.
const POSITION_DIMENSION: usize = 3;
const ORIENTATION_DIMENSION: usize = 4;
const SCALE_SHEAR_DIMENSION: usize = 9;
/// Highest B-spline degree evaluated; Granny stores no higher one.
const MAXIMUM_DEGREE: usize = 3;
/// Controls that take part in one value of a curve of the highest degree.
const MAXIMUM_BLENDED_CONTROLS: usize = MAXIMUM_DEGREE + 1;
/// Granny's quaternion packing tables (`D4nK16uC15u`, `D4nK8uC7u`): for each of the 16 selector values a scale and
/// an offset that maps the stored integer of one component to its range.
const QUATERNION_SCALE_TABLE: [f32; 16] = {
    use std::f32::consts::{FRAC_1_SQRT_2, SQRT_2};
    let (half, quarter) = (FRAC_1_SQRT_2 / 2.0, FRAC_1_SQRT_2 / 4.0);
    [SQRT_2, FRAC_1_SQRT_2, half, half, half, quarter, quarter, quarter, -SQRT_2, -FRAC_1_SQRT_2, -half, -half, -half, -quarter, -quarter, -quarter]
};
const QUATERNION_OFFSET_TABLE: [f32; 16] = {
    use std::f32::consts::FRAC_1_SQRT_2;
    let (half, quarter, eighth, three_quarters) = (FRAC_1_SQRT_2 / 2.0, FRAC_1_SQRT_2 / 4.0, FRAC_1_SQRT_2 / 8.0, FRAC_1_SQRT_2 * 0.75);
    [-FRAC_1_SQRT_2, -half, -three_quarters, -quarter, quarter, -quarter, -eighth, 0.0, FRAC_1_SQRT_2, half, three_quarters, quarter, -quarter, quarter, eighth, -0.0]
};
/// The quantization steps of the 15 and 7 bit quaternion components.
const FIFTEEN_BIT_STEP: f32 = 1.0 / 32767.0;
const SEVEN_BIT_STEP: f32 = 1.0 / 127.0;

/// The stored curve formats (`granny_curve_data_*` in `granny2.11.8.0.h`), plus the Granny 2.4 curve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CurveFormat {
    /// Granny 2.4 `granny_curve`: float knots and controls.
    Legacy,
    /// Not a stored format: stands for a curve whose format or size could not be used, so its value is unknown
    /// (unlike [`CurveFormat::DaIdentity`], whose value is known to be identity).
    Unreadable,
    DaKeyframes32f,
    DaK32fC32f,
    DaIdentity,
    DaConstant32f,
    D3Constant32f,
    D4Constant32f,
    DaK16uC16u,
    DaK8uC8u,
    D4nK16uC15u,
    D4nK8uC7u,
    D3K16uC16u,
    D3K8uC8u,
    D9I1K16uC16u,
    D9I3K16uC16u,
    D9I1K8uC8u,
    D9I3K8uC8u,
    D3I1K32fC32f,
    D3I1K16uC16u,
    D3I1K8uC8u,
}

impl CurveFormat {
    /// The format named by a `CurveDataHeader_<format>` member.
    pub fn from_header_member_name(member_name: &str) -> Option<Self> {
        let name = member_name.strip_prefix("CurveDataHeader_")?;
        Some(match name {
            "DaKeyframes32f" => Self::DaKeyframes32f,
            "DaK32fC32f" => Self::DaK32fC32f,
            "DaIdentity" => Self::DaIdentity,
            "DaConstant32f" => Self::DaConstant32f,
            "D3Constant32f" => Self::D3Constant32f,
            "D4Constant32f" => Self::D4Constant32f,
            "DaK16uC16u" => Self::DaK16uC16u,
            "DaK8uC8u" => Self::DaK8uC8u,
            "D4nK16uC15u" => Self::D4nK16uC15u,
            "D4nK8uC7u" => Self::D4nK8uC7u,
            "D3K16uC16u" => Self::D3K16uC16u,
            "D3K8uC8u" => Self::D3K8uC8u,
            "D9I1K16uC16u" => Self::D9I1K16uC16u,
            "D9I3K16uC16u" => Self::D9I3K16uC16u,
            "D9I1K8uC8u" => Self::D9I1K8uC8u,
            "D9I3K8uC8u" => Self::D9I3K8uC8u,
            "D3I1K32fC32f" => Self::D3I1K32fC32f,
            "D3I1K16uC16u" => Self::D3I1K16uC16u,
            "D3I1K8uC8u" => Self::D3I1K8uC8u,
            _ => return None,
        })
    }
}

/// What a curve finds beyond its first and last knot.
#[derive(Debug, Clone, Copy, PartialEq)]
enum CurveEnds {
    /// The knot and the control at that end, again and again: a motion played once.
    Held,
    /// The next round: the last knot is the first one again, `duration` seconds later.
    Looping { duration: f32 },
}

/// One animation curve in decoded form.
#[derive(Debug, Clone, PartialEq)]
pub struct Curve {
    pub format: CurveFormat,
    /// B-spline degree from the file (0 = steps, 1 = linear, 2 / 3 = B-spline); see the module notes.
    pub degree: u8,
    /// Floats per knot.
    pub dimension: usize,
    /// Knot times in seconds, ascending. Empty for an identity curve and for an unreadable one.
    pub knots: Vec<f32>,
    /// `knots.len() * dimension` floats.
    pub controls: Vec<f32>,
}

impl Curve {
    /// A curve whose value is identity at all times (position zero, no rotation, scale one).
    pub fn identity(format: CurveFormat, dimension: usize) -> Self {
        Self { format, degree: 0, dimension, knots: Vec::new(), controls: Vec::new() }
    }

    /// The stand-in for a curve that could not be read; the bone keeps its rest value.
    pub fn unreadable(dimension: usize) -> Self {
        Self { format: CurveFormat::Unreadable, degree: 0, dimension, knots: Vec::new(), controls: Vec::new() }
    }

    /// A curve with one value for all times.
    pub fn constant(format: CurveFormat, values: Vec<f32>) -> Self {
        Self { format, degree: 0, dimension: values.len(), knots: vec![0.0], controls: values }
    }

    pub fn is_identity(&self) -> bool {
        self.knots.is_empty() && self.format != CurveFormat::Unreadable
    }

    /// True when the value changes over time.
    pub fn is_animated(&self) -> bool {
        self.knots.len() > 1
    }

    fn control(&self, index: usize) -> &[f32] {
        &self.controls[index * self.dimension..(index + 1) * self.dimension]
    }

    /// Which round of a looping curve `index` lies in, and the knot it is there. The last knot is not counted: it is the
    /// first one of the next round.
    fn round_and_knot(&self, index: isize) -> (isize, usize) {
        let knots_per_round = self.knots.len() as isize - 1;
        (index.div_euclid(knots_per_round), index.rem_euclid(knots_per_round) as usize)
    }

    /// The time of knot `index`, which may lie beyond either end.
    fn knot_beyond(&self, index: isize, ends: CurveEnds) -> f32 {
        match ends {
            CurveEnds::Held => self.knots[index.clamp(0, self.knots.len() as isize - 1) as usize],
            CurveEnds::Looping { duration } => {
                let (round, knot) = self.round_and_knot(index);
                self.knots[knot] + duration * round as f32
            }
        }
    }

    /// The control of knot `index`, which may lie beyond either end, and the sign to take it with: a quaternion curve can
    /// end on the negative of the quaternion it starts with, and every round then changes the sign.
    fn control_beyond(&self, index: isize, ends: CurveEnds, is_quaternion: bool) -> (&[f32], f32) {
        match ends {
            CurveEnds::Held => (self.control(index.clamp(0, self.knots.len() as isize - 1) as usize), 1.0),
            CurveEnds::Looping { .. } => {
                let (round, knot) = self.round_and_knot(index);
                let changes_sign = is_quaternion && round % 2 != 0 && self.control(0).iter().zip(self.control(self.knots.len() - 1)).map(|(first, last)| first * last).sum::<f32>() < 0.0;
                (self.control(knot), if changes_sign { -1.0 } else { 1.0 })
            }
        }
    }

    /// The value at `time`, `None` for a curve without knots (identity or unreadable, see [`Curve::is_identity`]).
    /// Before the first knot the curve holds its first control, after the last one its end. `normalize` blends as
    /// quaternions (unit length).
    pub fn sample(&self, time: f32, normalize: bool) -> Option<Vec<f32>> {
        let mut value = vec![0.0; self.dimension];
        self.sample_into(time, CurveEnds::Held, normalize, &mut value).then_some(value)
    }

    /// [`Curve::sample`] for a motion of `duration` seconds that starts over at its end; `time` lies in `0..duration`.
    pub fn sample_looping(&self, time: f32, duration: f32, normalize: bool) -> Option<Vec<f32>> {
        let mut value = vec![0.0; self.dimension];
        self.sample_into(time, CurveEnds::Looping { duration }, normalize, &mut value).then_some(value)
    }

    /// [`Curve::sample`] for a curve known to have `DIMENSION` floats per knot, without an allocation (every bone needs
    /// three of these per frame). `None` also for a curve of another dimension.
    fn sample_array<const DIMENSION: usize>(&self, time: f32, ends: CurveEnds, normalize: bool) -> Option<[f32; DIMENSION]> {
        let mut value = [0.0; DIMENSION];
        (self.dimension == DIMENSION && self.sample_into(time, ends, normalize, &mut value)).then_some(value)
    }

    /// Writes the value at `time` into `value` (`dimension` floats); false for a curve without knots.
    fn sample_into(&self, time: f32, ends: CurveEnds, normalize: bool, value: &mut [f32]) -> bool {
        let count = self.knots.len();
        if count == 0 {
            return false;
        }
        if count == 1 || !time.is_finite() || ends == CurveEnds::Held && time <= self.knots[0] {
            value.copy_from_slice(self.control(0));
            return true;
        }
        let is_quaternion = normalize && self.dimension == ORIENTATION_DIMENSION;
        // The first knot after `time`; the span it closes holds `time`. Past the last knot the last span goes on.
        let end = self.knots[..count - 1].partition_point(|knot| *knot <= time) as isize;
        let degree = usize::from(self.degree).min(MAXIMUM_DEGREE);
        if degree <= 1 {
            // Steps, and a line played once, stay at the last control once they have reached it.
            if time >= self.knots[count - 1] && (degree == 0 || ends == CurveEnds::Held) {
                value.copy_from_slice(self.control(count - 1));
                return true;
            }
            // The shorter arc makes the sign of a control irrelevant.
            let ((from, _), (to, _)) = (self.control_beyond(end - 1, ends, false), self.control_beyond(end, ends, false));
            if degree == 0 {
                value.copy_from_slice(from);
                return true;
            }
            let (start, stop) = (self.knot_beyond(end - 1, ends), self.knot_beyond(end, ends));
            let fraction = if stop > start { ((time - start) / (stop - start)).clamp(0.0, 1.0) } else { 0.0 };
            if is_quaternion {
                value.copy_from_slice(&blend_quaternions(from, to, fraction));
            } else {
                value.iter_mut().zip(from.iter().zip(to)).for_each(|(value, (from, to))| *value = from + (to - from) * fraction);
            }
            return true;
        }
        let weights = self.spline_weights(end, degree, time, ends);
        value.fill(0.0);
        for (position, weight) in weights[..=degree].iter().enumerate() {
            let (control, sign) = self.control_beyond(end + position as isize - degree as isize, ends, is_quaternion);
            value.iter_mut().zip(control).for_each(|(value, control)| *value += control * weight * sign);
        }
        if is_quaternion {
            let normalized = normalized_quaternion([value[0], value[1], value[2], value[3]]);
            value.copy_from_slice(&normalized);
        }
        true
    }

    /// The shares of the controls `end - degree ..= end` in the value at `time`, which lies in the span that knot `end`
    /// closes (de Boor's algorithm, run on the weights so that it costs the same for every dimension).
    fn spline_weights(&self, end: isize, degree: usize, time: f32, ends: CurveEnds) -> [f32; MAXIMUM_BLENDED_CONTROLS] {
        // Every knot the spans below touch: `end - degree ..= end + degree - 1`.
        let knots: [f32; 2 * MAXIMUM_DEGREE] = std::array::from_fn(|position| if position < 2 * degree { self.knot_beyond(end + position as isize - degree as isize, ends) } else { 0.0 });
        let mut weights = [0.0; MAXIMUM_BLENDED_CONTROLS];
        weights[0] = 1.0;
        for order in 1..=degree {
            let mut carried = 0.0;
            for (step, weight) in weights[..order].iter_mut().enumerate() {
                let (from, to) = (knots[degree + step - order], knots[degree + step]);
                let fraction = if to > from { (time - from) / (to - from) } else { 0.0 };
                let shared = *weight;
                *weight = carried + shared * (1.0 - fraction);
                carried = shared * fraction;
            }
            weights[order] = carried;
        }
        weights
    }
}

/// Normalized linear blend of two quaternions along the shorter arc.
pub fn blend_quaternions(start: &[f32], end: &[f32], fraction: f32) -> [f32; 4] {
    let dot: f32 = (0..4).map(|axis| start[axis] * end[axis]).sum();
    let sign = if dot < 0.0 { -1.0 } else { 1.0 };
    let blended: [f32; 4] = std::array::from_fn(|axis| start[axis] * (1.0 - fraction) + end[axis] * sign * fraction);
    normalized_quaternion(blended)
}

fn normalized_quaternion(quaternion: [f32; 4]) -> [f32; 4] {
    let length = quaternion.iter().map(|value| value * value).sum::<f32>().sqrt();
    if length > 1e-12 && length.is_finite() { quaternion.map(|value| value / length) } else { [0.0, 0.0, 0.0, 1.0] }
}

/// The animation of one bone (`granny_transform_track`).
#[derive(Debug, Clone, PartialEq)]
pub struct TransformTrack {
    /// Name of the animated bone.
    pub name: String,
    pub position: Curve,
    pub orientation: Curve,
    pub scale_shear: Curve,
}

impl TransformTrack {
    /// The bone's local transform at `time`. An identity curve gives identity even where the bone's rest pose is
    /// something else: `pc/assassin/horse/wait.gr2` seats the rider by an identity position of `Bip01`, which costume
    /// bodies keep 93 cm up in their rest pose. Curves that could not be read, and curves that yield non finite values
    /// (a few exported files store NaN controls), fall back to `rest` (pass the bone's rest pose, or
    /// [`BoneTransform::IDENTITY`]).
    pub fn sample(&self, time: f32, rest: &BoneTransform) -> BoneTransform {
        self.sample_with(time, CurveEnds::Held, rest)
    }

    /// [`TransformTrack::sample`] in a motion of `duration` seconds that starts over at its end; `time` lies in
    /// `0..duration`.
    pub fn sample_looping(&self, time: f32, duration: f32, rest: &BoneTransform) -> BoneTransform {
        self.sample_with(time, CurveEnds::Looping { duration }, rest)
    }

    fn sample_with(&self, time: f32, ends: CurveEnds, rest: &BoneTransform) -> BoneTransform {
        fn usable<const DIMENSION: usize>(curve: &Curve, time: f32, ends: CurveEnds, normalize: bool) -> Option<[f32; DIMENSION]> {
            curve.sample_array(time, ends, normalize).filter(|values| values.iter().all(|value| value.is_finite()))
        }
        // What a curve without usable values stands for.
        let default_of = |curve: &Curve| if curve.is_identity() { BoneTransform::IDENTITY } else { *rest };
        let position = usable::<POSITION_DIMENSION>(&self.position, time, ends, false).unwrap_or_else(|| default_of(&self.position).position);
        let orientation = usable::<ORIENTATION_DIMENSION>(&self.orientation, time, ends, true).map_or_else(|| default_of(&self.orientation).orientation, normalized_quaternion);
        let scale_shear = usable::<SCALE_SHEAR_DIMENSION>(&self.scale_shear, time, ends, false).map_or_else(|| default_of(&self.scale_shear).scale_shear, |values| std::array::from_fn(|row| std::array::from_fn(|column| values[row * 3 + column])));
        BoneTransform { position, orientation, scale_shear }
    }
}

/// A set of tracks played together (`granny_track_group`); one per animated model, usually one per file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TrackGroup {
    pub name: String,
    pub transform_tracks: Vec<TransformTrack>,
    /// Where one play of the animation carries the model (`LoopTranslation`): the bones run on the spot, and whoever
    /// plays the animation moves the model by this much per play (`GrannyUpdateModelMatrix`). Zero for animations
    /// that stay in place.
    pub loop_translation: [f32; 3],
}

impl TrackGroup {
    /// The track of bone `name` (ASCII case insensitive).
    pub fn track(&self, name: &str) -> Option<&TransformTrack> {
        self.transform_tracks.iter().find(|track| track.name.eq_ignore_ascii_case(name))
    }
}

/// One animation (`granny_animation`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Animation {
    pub name: String,
    /// Length in seconds.
    pub duration: f32,
    /// Sampling interval the exporter used, in seconds.
    pub time_step: f32,
    pub track_groups: Vec<TrackGroup>,
    /// Curves whose format or size could not be used (they leave the bone at its rest value).
    pub unreadable_curve_count: usize,
}

impl Animation {
    /// Every animation of the file (empty for a file without animation).
    pub fn all_from_file(file: &GrannyFile) -> Result<Vec<Self>, GrannyError> {
        let root = ObjectView::root(file)?;
        Ok(root.objects("Animations").iter().map(read_animation).collect())
    }

    /// Parses the bytes of a `.gr2` file and returns its animations.
    pub fn all_from_bytes(bytes: &[u8]) -> Result<Vec<Self>, GrannyError> {
        Self::all_from_file(&GrannyFile::parse(bytes)?)
    }

    /// The track of bone `name` in the first track group that has one.
    pub fn track(&self, name: &str) -> Option<&TransformTrack> {
        self.track_groups.iter().find_map(|group| group.track(name))
    }

    /// How fast the animation carries its model when it plays at its own pace, in model units per second
    /// (`CActorInstance::__AccumulationMovement`); zero for an animation that stays in place. A file can have groups
    /// for helper objects of the exported scene besides the model's own; those carry nothing.
    pub fn carrying_speed(&self) -> f32 {
        let distances = self.track_groups.iter().map(|group| group.loop_translation.iter().map(|part| part * part).sum::<f32>().sqrt());
        let distance = distances.fold(0.0, f32::max);
        if self.duration > 0.0 && distance.is_finite() { distance / self.duration } else { 0.0 }
    }

    /// `time` wrapped into `0..duration`, for looping playback.
    pub fn looped_time(&self, time: f32) -> f32 {
        if self.duration > 0.0 && time.is_finite() { time.rem_euclid(self.duration) } else { 0.0 }
    }

    /// The local transform of every bone of `skeleton` at `time` (seconds, clamped to the animation): bones
    /// without a track keep their rest pose. Feed the result to [`Skeleton::world_transforms`].
    pub fn sample_skeleton(&self, skeleton: &Skeleton, time: f32) -> Vec<BoneTransform> {
        skeleton.bones.iter().map(|bone| self.track(&bone.name).map_or(bone.rest_transform, |track| track.sample(time, &bone.rest_transform))).collect()
    }

    /// [`Animation::sample_skeleton`] for a motion that starts over at its end (a loop count of 0 in the original:
    /// waiting, walking, running): `time` is wrapped, and the end runs into the start without a kink.
    pub fn sample_looping_skeleton(&self, skeleton: &Skeleton, time: f32) -> Vec<BoneTransform> {
        if self.duration.is_nan() || self.duration <= 0.0 {
            return self.sample_skeleton(skeleton, time);
        }
        let time = self.looped_time(time);
        skeleton.bones.iter().map(|bone| self.track(&bone.name).map_or(bone.rest_transform, |track| track.sample_looping(time, self.duration, &bone.rest_transform))).collect()
    }
}

fn read_animation(animation: &ObjectView<'_>) -> Animation {
    let real = |name: &str| animation.field(name).and_then(|field| field.numbers().first().copied()).unwrap_or(0.0);
    let (duration, time_step) = (real("Duration"), real("TimeStep"));
    let mut unreadable_curve_count = 0;
    let track_groups = animation
        .objects("TrackGroups")
        .iter()
        .map(|group| TrackGroup {
            name: group.text("Name").unwrap_or_default(),
            loop_translation: group.field("LoopTranslation").and_then(|field| <[f32; 3]>::try_from(field.numbers()).ok()).unwrap_or_default(),
            transform_tracks: group
                .objects("TransformTracks")
                .iter()
                .map(|track| {
                    let mut curve = |name: &str, dimension: usize| match track.object(name).and_then(|curve| read_curve(&curve, dimension, duration)) {
                        Some(curve) if curve.dimension == dimension => curve,
                        _ => {
                            unreadable_curve_count += 1;
                            Curve::unreadable(dimension)
                        }
                    };
                    TransformTrack {
                        name: track.text("Name").unwrap_or_default(),
                        position: curve("PositionCurve", POSITION_DIMENSION),
                        orientation: curve("OrientationCurve", ORIENTATION_DIMENSION),
                        scale_shear: curve("ScaleShearCurve", SCALE_SHEAR_DIMENSION),
                    }
                })
                .collect(),
        })
        .collect();
    Animation { name: animation.text("Name").unwrap_or_default(), duration, time_step, track_groups, unreadable_curve_count }
}

/// The elements of an array member whose element type has one numeric member (`Knots`, `Controls`,
/// `KnotsControls`, ...), as floats; integer kinds keep their raw value.
fn array_values(field: &FieldView<'_>) -> Option<Vec<f32>> {
    let (element_type, count, first) = field.contiguous_array()?;
    if count == 0 {
        return Some(Vec::new());
    }
    let file = field.file();
    let members = type_members(file, element_type).ok()?;
    let member = members.first()?;
    let size = type_size(file, element_type).ok()?;
    file.bytes(first, count.checked_mul(size)?)?;
    let raw_kind = match member.kind {
        MemberKind::Real32 | MemberKind::UInt16 | MemberKind::UInt8 | MemberKind::Int16 | MemberKind::Int8 | MemberKind::Int32 | MemberKind::UInt32 => member.kind,
        MemberKind::NormalUInt16 => MemberKind::UInt16,
        MemberKind::NormalUInt8 => MemberKind::UInt8,
        _ => return None,
    };
    (0..count).map(|index| read_number(file, raw_kind, first + index * size + member.offset)).collect()
}

/// Decodes the curve member `curve` (an inline `granny_curve` or `granny_curve2`). `expected_dimension` decides
/// how formats without an explicit dimension are expanded; `duration` spaces the knots of keyframe curves.
fn read_curve(curve: &ObjectView<'_>, expected_dimension: usize, duration: f32) -> Option<Curve> {
    match curve.field("CurveData") {
        Some(data) if data.member.kind == MemberKind::VariantReference => read_curve_data(&data.object()?, expected_dimension, duration),
        _ => read_legacy_curve(curve, expected_dimension),
    }
}

/// Granny 2.4 `granny_curve`: `Degree`, `Knots[]`, `Controls[]`.
fn read_legacy_curve(curve: &ObjectView<'_>, expected_dimension: usize) -> Option<Curve> {
    let degree = curve.integer("Degree").unwrap_or(0).clamp(0, 255) as u8;
    let knots = array_values(&curve.field("Knots")?)?;
    let controls = array_values(&curve.field("Controls")?)?;
    if knots.is_empty() {
        return Some(Curve::identity(CurveFormat::Legacy, expected_dimension));
    }
    if controls.is_empty() || !controls.len().is_multiple_of(knots.len()) {
        return None;
    }
    Some(Curve { format: CurveFormat::Legacy, degree, dimension: controls.len() / knots.len(), knots, controls })
}

/// `OneOverKnotScaleTrunc`: the top 16 bits of a float.
fn truncated_float(bits: i64) -> f32 {
    f32::from_bits(((bits as u32) & 0xFFFF) << 16)
}

/// Splits a combined `KnotsControls` array of `components_per_knot + 1` values per knot into knot times (divided
/// by `one_over_knot_scale`) and the raw control values.
fn split_knots_controls(values: &[f32], components_per_knot: usize, one_over_knot_scale: f32) -> Option<(Vec<f32>, Vec<f32>)> {
    let knot_count = values.len() / (components_per_knot + 1);
    if knot_count * (components_per_knot + 1) != values.len() || one_over_knot_scale == 0.0 || !one_over_knot_scale.is_finite() {
        return None;
    }
    let knots = values[..knot_count].iter().map(|knot| knot / one_over_knot_scale).collect();
    Some((knots, values[knot_count..].to_vec()))
}

/// Expands the stored components of one knot to the curve's full dimension.
#[derive(Clone, Copy)]
enum ComponentLayout {
    /// Every component stored.
    Full,
    /// One stored value for the three diagonal entries of a 3 x 3 matrix (uniform scale).
    UniformDiagonal,
    /// Three stored values for the diagonal of a 3 x 3 matrix.
    Diagonal,
    /// One stored value for all three components of a vector (a movement along one line).
    SameForAllThree,
}

/// Knot values of the quantized formats: `stored * scale[component] + offset[component]`, expanded by `layout`.
fn scaled_controls(raw: &[f32], scales: &[f32], offsets: &[f32], layout: ComponentLayout) -> Option<(usize, Vec<f32>)> {
    let stored_per_knot = match layout {
        ComponentLayout::Full | ComponentLayout::Diagonal => scales.len(),
        ComponentLayout::UniformDiagonal | ComponentLayout::SameForAllThree => 1,
    };
    if stored_per_knot == 0 || offsets.len() < scales.len() || !raw.len().is_multiple_of(stored_per_knot) {
        return None;
    }
    let mut controls = Vec::new();
    let mut dimension = 0;
    for knot in raw.chunks_exact(stored_per_knot) {
        let values: Vec<f32> = match layout {
            ComponentLayout::Full => knot.iter().enumerate().map(|(component, value)| value * scales[component] + offsets[component]).collect(),
            ComponentLayout::UniformDiagonal => {
                let scale = knot[0] * scales[0] + offsets[0];
                vec![scale, 0.0, 0.0, 0.0, scale, 0.0, 0.0, 0.0, scale]
            }
            ComponentLayout::Diagonal => {
                let diagonal: Vec<f32> = (0..3).map(|component| knot[component] * scales[component] + offsets[component]).collect();
                vec![diagonal[0], 0.0, 0.0, 0.0, diagonal[1], 0.0, 0.0, 0.0, diagonal[2]]
            }
            ComponentLayout::SameForAllThree => (0..3).map(|component| knot[0] * scales[component] + offsets[component]).collect(),
        };
        dimension = values.len();
        controls.extend(values);
    }
    Some((dimension, controls))
}

/// Unpacks one quaternion of the `D4n` formats: three stored components (`component_bits` wide, top bit used
/// as a flag), the fourth rebuilt from unit length. The top bits of the second and third word select which
/// component is rebuilt, the top bit of the first word its sign.
pub fn unpack_quaternion(words: [u16; 3], component_bits: u32, scales: &[f32; 4], offsets: &[f32; 4]) -> [f32; 4] {
    let flag = 1u16 << component_bits;
    let mask = flag - 1;
    let rebuilt = (usize::from(words[1] & flag != 0) << 1) | usize::from(words[2] & flag != 0);
    let mut quaternion = [0.0f32; 4];
    let mut sum_of_squares = 0.0;
    for (step, word) in words.iter().enumerate() {
        let component = (rebuilt + 1 + step) & 3;
        let value = f32::from(word & mask) * scales[component] + offsets[component];
        quaternion[component] = value;
        sum_of_squares += value * value;
    }
    let last = (1.0 - sum_of_squares).max(0.0).sqrt();
    quaternion[rebuilt] = if words[0] & flag != 0 { -last } else { last };
    quaternion
}

/// The four scale / offset pairs a `ScaleOffsetTableEntries` selector picks (4 bits per component).
fn quaternion_tables(selector: u16, step: f32) -> ([f32; 4], [f32; 4]) {
    let entry = |component: usize| usize::from((selector >> (component * 4)) & 0x0F);
    (std::array::from_fn(|component| QUATERNION_SCALE_TABLE[entry(component)] * step), std::array::from_fn(|component| QUATERNION_OFFSET_TABLE[entry(component)]))
}

fn read_curve_data(data: &ObjectView<'_>, expected_dimension: usize, duration: f32) -> Option<Curve> {
    let header_member = data.members().first()?;
    let format = CurveFormat::from_header_member_name(&header_member.name)?;
    let degree = data.object(&header_member.name).and_then(|header| header.integer("Degree")).unwrap_or(0).clamp(0, 255) as u8;
    let numbers = |name: &str| data.field(name).map(|field| field.numbers()).unwrap_or_default();
    let array = |name: &str| data.field(name).and_then(|field| array_values(&field));
    let truncated_scale = || truncated_float(data.integer("OneOverKnotScaleTrunc").unwrap_or(0));
    let curve = |dimension: usize, knots: Vec<f32>, controls: Vec<f32>| (knots.len() * dimension == controls.len() && dimension > 0).then_some(Curve { format, degree, dimension, knots, controls });

    match format {
        CurveFormat::Legacy | CurveFormat::Unreadable => None,
        CurveFormat::DaIdentity => Some(Curve::identity(format, expected_dimension)),
        CurveFormat::DaConstant32f => {
            let values = array("Controls")?;
            (!values.is_empty()).then(|| Curve::constant(format, values))
        }
        CurveFormat::D3Constant32f | CurveFormat::D4Constant32f => {
            let values = numbers("Controls");
            (!values.is_empty()).then(|| Curve::constant(format, values))
        }
        CurveFormat::DaKeyframes32f => {
            // One value per frame, evenly spaced over the animation.
            let dimension = usize::try_from(data.integer("Dimension")?).ok().filter(|dimension| *dimension > 0)?;
            let controls = array("Controls")?;
            let count = controls.len() / dimension;
            let spacing = if count > 1 { duration / (count - 1) as f32 } else { 0.0 };
            curve(dimension, (0..count).map(|index| index as f32 * spacing).collect(), controls)
        }
        CurveFormat::DaK32fC32f => {
            let knots = array("Knots")?;
            let controls = array("Controls")?;
            if knots.is_empty() {
                return Some(Curve::identity(format, expected_dimension));
            }
            curve(controls.len() / knots.len(), knots, controls)
        }
        CurveFormat::DaK16uC16u | CurveFormat::DaK8uC8u => {
            let scale_offsets = array("ControlScaleOffsets")?;
            let components = scale_offsets.len() / 2;
            let (knots, raw) = split_knots_controls(&array("KnotsControls")?, components, truncated_scale())?;
            let (dimension, controls) = scaled_controls(&raw, &scale_offsets[..components], &scale_offsets[components..], ComponentLayout::Full)?;
            curve(if knots.is_empty() { components } else { dimension }, knots, controls)
        }
        CurveFormat::D4nK16uC15u | CurveFormat::D4nK8uC7u => {
            let (component_bits, step) = if format == CurveFormat::D4nK16uC15u { (15, FIFTEEN_BIT_STEP) } else { (7, SEVEN_BIT_STEP) };
            let (scales, offsets) = quaternion_tables(data.integer("ScaleOffsetTableEntries").unwrap_or(0) as u16, step);
            let one_over_knot_scale = numbers("OneOverKnotScale").first().copied().unwrap_or(0.0);
            let (knots, raw) = split_knots_controls(&array("KnotsControls")?, 3, one_over_knot_scale)?;
            let controls = raw.as_chunks::<3>().0.iter().flat_map(|words| unpack_quaternion([words[0] as u16, words[1] as u16, words[2] as u16], component_bits, &scales, &offsets)).collect();
            curve(ORIENTATION_DIMENSION, knots, controls)
        }
        CurveFormat::D3K16uC16u | CurveFormat::D3K8uC8u | CurveFormat::D9I3K16uC16u | CurveFormat::D9I3K8uC8u | CurveFormat::D3I1K16uC16u | CurveFormat::D3I1K8uC8u | CurveFormat::D3I1K32fC32f | CurveFormat::D9I1K16uC16u | CurveFormat::D9I1K8uC8u => {
            let (layout, stored_per_knot) = match format {
                CurveFormat::D3K16uC16u | CurveFormat::D3K8uC8u => (ComponentLayout::Full, 3),
                CurveFormat::D9I3K16uC16u | CurveFormat::D9I3K8uC8u => (ComponentLayout::Diagonal, 3),
                CurveFormat::D9I1K16uC16u | CurveFormat::D9I1K8uC8u => (ComponentLayout::UniformDiagonal, 1),
                _ => (ComponentLayout::SameForAllThree, 1),
            };
            let (scales, offsets) = if matches!(layout, ComponentLayout::UniformDiagonal) { (numbers("ControlScale"), numbers("ControlOffset")) } else { (numbers("ControlScales"), numbers("ControlOffsets")) };
            // The float variant stores its knots unscaled.
            let one_over_knot_scale = if format == CurveFormat::D3I1K32fC32f { 1.0 } else { truncated_scale() };
            let (knots, raw) = split_knots_controls(&array("KnotsControls")?, stored_per_knot, one_over_knot_scale)?;
            let (dimension, controls) = scaled_controls(&raw, &scales, &offsets, layout)?;
            let full_dimension = if matches!(layout, ComponentLayout::Diagonal | ComponentLayout::UniformDiagonal) { SCALE_SHEAR_DIMENSION } else { POSITION_DIMENSION };
            curve(if knots.is_empty() { full_dimension } else { dimension }, knots, controls)
        }
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/granny/animation.rs"]
mod tests;
