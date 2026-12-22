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
//! Interpolation (decision, see `docs/client/formats.md`): Granny evaluates degree 1..3 curves as B-splines whose
//! knots are the stored knots. Here every control is treated as the value at its knot (as LSLib's exporters do):
//! degree 0 holds the value, higher degrees interpolate linearly between neighbouring knots, quaternions with a
//! normalized, shortest arc blend. For the densely sampled curves of the game the difference is small.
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

/// One animation curve in decoded form.
#[derive(Debug, Clone, PartialEq)]
pub struct Curve {
    pub format: CurveFormat,
    /// B-spline degree from the file (0 = steps, 1 = linear, 2 / 3 = smooth); see the module notes.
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

    /// The value at `time` (clamped to the first and last knot), `None` for a curve without knots (identity or
    /// unreadable, see [`Curve::is_identity`]). `normalize` blends as quaternions (shortest arc, unit length).
    pub fn sample(&self, time: f32, normalize: bool) -> Option<Vec<f32>> {
        let count = self.knots.len();
        if count == 0 {
            return None;
        }
        if count == 1 || time <= self.knots[0] || !time.is_finite() {
            return Some(self.control(0).to_vec());
        }
        if time >= self.knots[count - 1] {
            return Some(self.control(count - 1).to_vec());
        }
        // The last knot not after `time`.
        let index = self.knots.partition_point(|knot| *knot <= time).saturating_sub(1).min(count - 2);
        let (start, end) = (self.control(index), self.control(index + 1));
        if self.degree == 0 {
            return Some(start.to_vec());
        }
        let span = self.knots[index + 1] - self.knots[index];
        let fraction = if span > 0.0 { ((time - self.knots[index]) / span).clamp(0.0, 1.0) } else { 0.0 };
        if normalize && self.dimension == ORIENTATION_DIMENSION {
            return Some(blend_quaternions(start, end, fraction).to_vec());
        }
        Some(start.iter().zip(end).map(|(from, to)| from + (to - from) * fraction).collect())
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
        let usable = |curve: &Curve, normalize: bool, dimension: usize| curve.sample(time, normalize).filter(|values| values.len() == dimension && values.iter().all(|value| value.is_finite()));
        // What a curve without usable values stands for.
        let default_of = |curve: &Curve| if curve.is_identity() { BoneTransform::IDENTITY } else { *rest };
        let position = usable(&self.position, false, POSITION_DIMENSION).map_or_else(|| default_of(&self.position).position, |values| [values[0], values[1], values[2]]);
        let orientation = usable(&self.orientation, true, ORIENTATION_DIMENSION).map_or_else(|| default_of(&self.orientation).orientation, |values| normalized_quaternion([values[0], values[1], values[2], values[3]]));
        let scale_shear = usable(&self.scale_shear, false, SCALE_SHEAR_DIMENSION).map_or_else(|| default_of(&self.scale_shear).scale_shear, |values| std::array::from_fn(|row| std::array::from_fn(|column| values[row * 3 + column])));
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
