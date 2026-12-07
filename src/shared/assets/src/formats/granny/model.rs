//! A Granny file as a static, textured model: per mesh the vertex positions, normals and texture coordinates, the
//! triangles, and for every triangle group the file name of its diffuse texture; and the skeleton (bone hierarchy
//! with rest pose) that [`super::animation`] animates. Member names follow
//! `granny_file_info`, `granny_mesh`, `granny_vertex_data`, `granny_tri_topology`, `granny_material` and
//! `granny_skeleton` in `granny2.h`; the client reads the same data in `EterGrnLib/Mesh.cpp` and `Material.cpp`.
//!
//! Every mesh is stored in model space in its bind pose, skinned (vertices with `BoneWeights`) and rigid ones alike,
//! and is used as it is. The client moves both kinds with the same "composite" matrices (a bone's current world
//! matrix times its inverse bind world matrix, `GrannyGetWorldPoseComposite4x4Array`): a skinned mesh blends up to
//! four of them per vertex (`CGrannyMesh::DeformPNTVertices`), a rigid mesh uses the one of the single bone it is
//! bound to (`CGrannyModelInstance::UpdateWorldMatrices`). A rigid mesh is therefore read as a mesh whose every
//! vertex follows its first bone binding with full weight; see [`super::skinning`] for the matrices.
//!
//! The bind pose is not the skeleton's rest pose: the exporter moves the model to the origin by clearing (parts of)
//! the root bone's transform and keeps what it removed in the model's `InitialPlacement`
//! ([`Skeleton::initial_placement`]); the inverse bind matrices still describe the original scene.

use std::collections::HashMap;

use super::GrannyError;
use super::container::GrannyFile;
use super::object_tree::{MemberKind, ObjectView, read_number, type_members, type_size};

/// Triangles of one mesh that share a material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriangleGroup {
    /// The diffuse texture's file name as the exporter wrote it (usually a full `D:\YMIR WORK\...` path).
    pub texture_file_name: Option<String>,
    /// The material has an opacity texture, so the client draws these triangles through the texture's alpha
    /// channel (`CGrannyMaterial::TYPE_BLEND_PNT`); without one the alpha channel is ignored.
    pub uses_opacity: bool,
    /// Position of the group's first index in [`ModelMesh::indices`].
    pub first_index: usize,
    pub index_count: usize,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ModelMesh {
    pub name: String,
    pub positions: Vec<[f32; 3]>,
    /// One per position (computed from the triangles when the file has none).
    pub normals: Vec<[f32; 3]>,
    /// One per position (zero when the file has none).
    pub texture_coordinates: Vec<[f32; 2]>,
    /// Three per triangle.
    pub indices: Vec<u32>,
    pub groups: Vec<TriangleGroup>,
    /// The mesh is deformed by a skeleton in the game (its vertices carry `BoneWeights`); a mesh that is not, is
    /// rigid: it moves as a whole with the one bone it is bound to.
    pub skinned: bool,
    /// The bones this mesh is bound to (`granny_bone_binding`), by name. A vertex names its bones by position in
    /// this list, not by position in the skeleton.
    pub bone_bindings: Vec<BoneBinding>,
    /// One per position: up to [`MAXIMUM_BONE_INFLUENCES`] positions in [`bone_bindings`](Self::bone_bindings).
    /// Rigid meshes follow their first binding.
    pub bone_indices: Vec<[u8; MAXIMUM_BONE_INFLUENCES]>,
    /// One per position: how much each of the vertex's bones moves it; the four add up to one.
    pub bone_weights: Vec<[f32; MAXIMUM_BONE_INFLUENCES]>,
    /// Position in [`StaticModel::skeletons`] of the skeleton of the `granny_model` this mesh belongs to.
    pub skeleton_index: Option<usize>,
}

/// Bones that can move one vertex (`BoneWeights` / `BoneIndices` are four wide in every vertex format of the game).
pub const MAXIMUM_BONE_INFLUENCES: usize = 4;

/// One bone a mesh is bound to (`granny_bone_binding`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BoneBinding {
    /// Name of the bone in the skeleton (the client resolves it with `GrannyNewMeshBinding`, also against the
    /// skeleton of another model: hair follows the body's skeleton).
    pub bone_name: String,
    /// Box around the vertices the bone moves, in the bone's own space (zero when the exporter wrote none).
    pub obb_minimum: [f32; 3],
    pub obb_maximum: [f32; 3],
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct StaticModel {
    pub meshes: Vec<ModelMesh>,
    /// Every skeleton of the file (see [`ModelMesh::skeleton_index`]).
    pub skeletons: Vec<Skeleton>,
}

/// A rotation / scale plus a translation (`granny_transform` applied to a point).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AffineTransform {
    /// Row major 3 x 3 matrix applied to column vectors.
    pub linear: [[f32; 3]; 3],
    pub translation: [f32; 3],
}

impl AffineTransform {
    pub const IDENTITY: Self = Self { linear: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], translation: [0.0; 3] };

    /// From the stored form: position, orientation quaternion (x, y, z, w), scale / shear matrix (row major).
    pub fn from_parts(position: [f32; 3], orientation: [f32; 4], scale_shear: [[f32; 3]; 3]) -> Self {
        let [x, y, z, w] = orientation;
        let rotation = [[1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)], [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)], [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)]];
        Self { linear: multiply(&rotation, &scale_shear), translation: position }
    }

    pub fn apply_to_vector(&self, vector: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|row| self.linear[row][0] * vector[0] + self.linear[row][1] * vector[1] + self.linear[row][2] * vector[2])
    }

    pub fn apply_to_point(&self, point: [f32; 3]) -> [f32; 3] {
        let rotated = self.apply_to_vector(point);
        [rotated[0] + self.translation[0], rotated[1] + self.translation[1], rotated[2] + self.translation[2]]
    }

    /// The transform that applies `inner` first, then `self`.
    pub fn after(&self, inner: &Self) -> Self {
        Self { linear: multiply(&self.linear, &inner.linear), translation: self.apply_to_point(inner.translation) }
    }

    /// From a 4 x 4 matrix as Granny and Direct3D store it (`granny_matrix_4x4`, `D3DXMATRIX`): sixteen floats, row
    /// after row, applied to row vectors, so the translation is the fourth row. The fourth column is not looked at.
    pub fn from_row_vector_matrix(matrix: &[f32; 16]) -> Self {
        Self { linear: std::array::from_fn(|row| std::array::from_fn(|column| matrix[column * 4 + row])), translation: [matrix[12], matrix[13], matrix[14]] }
    }

    /// As a 4 x 4 matrix applied to column vectors, column after column (the layout of `glam::Mat4::to_cols_array_2d`
    /// and of a WGSL `mat4x4<f32>`).
    pub fn to_column_major_matrix(&self) -> [[f32; 4]; 4] {
        let column = |index: usize| [self.linear[0][index], self.linear[1][index], self.linear[2][index], 0.0];
        [column(0), column(1), column(2), [self.translation[0], self.translation[1], self.translation[2], 1.0]]
    }

    /// The transform that undoes this one; `None` when it flattens space (a zero scale) or is not finite.
    pub fn inverse(&self) -> Option<Self> {
        let [a, b, c] = self.linear;
        let cofactors = [[b[1] * c[2] - b[2] * c[1], a[2] * c[1] - a[1] * c[2], a[1] * b[2] - a[2] * b[1]], [b[2] * c[0] - b[0] * c[2], a[0] * c[2] - a[2] * c[0], a[2] * b[0] - a[0] * b[2]], [b[0] * c[1] - b[1] * c[0], a[1] * c[0] - a[0] * c[1], a[0] * b[1] - a[1] * b[0]]];
        let determinant = a[0] * cofactors[0][0] + a[1] * cofactors[1][0] + a[2] * cofactors[2][0];
        if !determinant.is_finite() || determinant.abs() < f32::MIN_POSITIVE {
            return None;
        }
        let linear = cofactors.map(|row| row.map(|value| value / determinant));
        let inverse = Self { linear, translation: [0.0; 3] };
        let translation = inverse.apply_to_vector(self.translation).map(|value| -value);
        Some(Self { translation, ..inverse })
    }
}

fn multiply(left: &[[f32; 3]; 3], right: &[[f32; 3]; 3]) -> [[f32; 3]; 3] {
    std::array::from_fn(|row| std::array::from_fn(|column| (0..3).map(|inner| left[row][inner] * right[inner][column]).sum()))
}

fn normalized(vector: [f32; 3]) -> [f32; 3] {
    let length = (vector[0] * vector[0] + vector[1] * vector[1] + vector[2] * vector[2]).sqrt();
    if length > 1e-12 { [vector[0] / length, vector[1] / length, vector[2] / length] } else { [0.0, 0.0, 1.0] }
}

/// Smooth normals from the triangles: every vertex gets the normalized sum of its triangles' face normals.
pub fn computed_normals(positions: &[[f32; 3]], indices: &[u32]) -> Vec<[f32; 3]> {
    let mut sums = vec![[0.0f32; 3]; positions.len()];
    for triangle in indices.as_chunks::<3>().0 {
        let corners = [triangle[0] as usize, triangle[1] as usize, triangle[2] as usize];
        if corners.iter().any(|corner| *corner >= positions.len()) {
            continue;
        }
        let [a, b, c] = corners.map(|corner| positions[corner]);
        let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
        let face = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        for corner in corners {
            for axis in 0..3 {
                sums[corner][axis] += face[axis];
            }
        }
    }
    sums.into_iter().map(normalized).collect()
}

/// A `granny_transform` in its stored, decomposed form: the parts an animation curve also produces. Applied to a
/// point as `position + rotation(orientation) * scale_shear * point`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoneTransform {
    pub position: [f32; 3],
    /// Unit quaternion (x, y, z, w).
    pub orientation: [f32; 4],
    /// Row major 3 x 3 scale / shear matrix.
    pub scale_shear: [[f32; 3]; 3],
}

impl BoneTransform {
    pub const IDENTITY: Self = Self { position: [0.0; 3], orientation: [0.0, 0.0, 0.0, 1.0], scale_shear: AffineTransform::IDENTITY.linear };

    pub fn to_affine(&self) -> AffineTransform {
        AffineTransform::from_parts(self.position, self.orientation, self.scale_shear)
    }
}

impl Default for BoneTransform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// Reads the stored transform member `name` of `object`.
fn stored_bone_transform(file: &GrannyFile, object: &ObjectView<'_>, name: &str) -> Option<BoneTransform> {
    let field = object.field(name)?;
    if field.member.kind != MemberKind::Transform {
        return None;
    }
    // u32 flags, then 3 + 4 + 9 floats.
    let number = |index: usize| file.read_f32(field.address + 4 + index * 4);
    let position = [number(0)?, number(1)?, number(2)?];
    let orientation = [number(3)?, number(4)?, number(5)?, number(6)?];
    let mut scale_shear = [[0.0; 3]; 3];
    for (row, values) in scale_shear.iter_mut().enumerate() {
        for (column, value) in values.iter_mut().enumerate() {
            *value = number(7 + row * 3 + column)?;
        }
    }
    Some(BoneTransform { position, orientation, scale_shear })
}

/// One bone of a skeleton (`granny_bone`).
#[derive(Debug, Clone, PartialEq)]
pub struct Bone {
    pub name: String,
    /// Index of the parent bone in [`Skeleton::bones`]; parents come before their children. `None` for a root.
    pub parent_index: Option<usize>,
    /// Rest pose relative to the parent. For a root bone this is what the exporter left after moving the model to
    /// the origin (see [`Skeleton::initial_placement`]).
    pub rest_transform: BoneTransform,
    /// Model space of the bind pose to this bone's space (`InverseWorld4x4`; `InverseWorldTransform` in Granny 2.4
    /// files). Vertices are bound to the bone through it: see [`Skeleton::skinning_transforms`].
    pub inverse_bind_world: AffineTransform,
}

impl Bone {
    /// A bone whose bind pose is not known yet (identity); [`Skeleton::with_inverse_bind_from_rest`] fills it in.
    pub fn new(name: impl Into<String>, parent_index: Option<usize>, rest_transform: BoneTransform) -> Self {
        Self { name: name.into(), parent_index, rest_transform, inverse_bind_world: AffineTransform::IDENTITY }
    }
}

/// A bone hierarchy with its rest pose (`granny_skeleton`). Animations name their tracks after these bones.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Skeleton {
    pub name: String,
    pub bones: Vec<Bone>,
    /// Where the model stood in the scene it was exported from (`granny_model::InitialPlacement`): the part of the
    /// root bone's transform the exporter removed. Putting it back in front of the rest pose gives the bind pose
    /// ([`Skeleton::bind_world_transforms`]); animations carry their own root placement and do not use it.
    pub initial_placement: BoneTransform,
}

impl Skeleton {
    /// Every skeleton of the file (models usually have one; animation files often carry a copy of it).
    pub fn all_from_file(file: &GrannyFile) -> Result<Vec<Self>, GrannyError> {
        let root = ObjectView::root(file)?;
        // The placement belongs to the model that uses the skeleton.
        let placements: HashMap<usize, BoneTransform> = root.objects("Models").iter().filter_map(|model| Some((model.object("Skeleton")?.address(), stored_bone_transform(file, model, "InitialPlacement")?))).collect();
        Ok(root
            .objects("Skeletons")
            .iter()
            .map(|skeleton| {
                let mut inverse_bind_is_missing = false;
                let bones = skeleton
                    .objects("Bones")
                    .iter()
                    .enumerate()
                    .map(|(index, bone)| {
                        let inverse_bind_world = stored_inverse_bind_world(bone);
                        inverse_bind_is_missing |= inverse_bind_world.is_none();
                        Bone {
                            name: bone.text("Name").unwrap_or_default(),
                            // A parent that does not come before the bone would break the hierarchy; it is dropped.
                            parent_index: bone.integer("ParentIndex").and_then(|parent| usize::try_from(parent).ok()).filter(|parent| *parent < index),
                            rest_transform: stored_bone_transform(file, bone, "Transform").or_else(|| stored_bone_transform(file, bone, "LocalTransform")).unwrap_or(BoneTransform::IDENTITY),
                            inverse_bind_world: inverse_bind_world.unwrap_or(AffineTransform::IDENTITY),
                        }
                    })
                    .collect();
                let skeleton = Skeleton { name: skeleton.text("Name").unwrap_or_default(), bones, initial_placement: placements.get(&skeleton.address()).copied().unwrap_or(BoneTransform::IDENTITY) };
                // A file without stored inverse bind matrices is bound in its placed rest pose.
                if inverse_bind_is_missing { skeleton.with_inverse_bind_from_rest() } else { skeleton }
            })
            .collect())
    }

    /// The same skeleton with every bone's inverse bind matrix computed from the placed rest pose
    /// ([`Skeleton::bind_world_transforms`]): for skeletons that are built by hand or stored without the matrices.
    pub fn with_inverse_bind_from_rest(mut self) -> Self {
        let bind_world = self.bind_world_transforms();
        for (bone, world) in self.bones.iter_mut().zip(bind_world) {
            bone.inverse_bind_world = world.inverse().unwrap_or(AffineTransform::IDENTITY);
        }
        self
    }

    /// Index of the bone called `name` (ASCII case insensitive).
    pub fn bone_index(&self, name: &str) -> Option<usize> {
        self.bones.iter().position(|bone| bone.name.eq_ignore_ascii_case(name))
    }

    /// Model space transforms of every bone from one local transform per bone (for example the rest pose or an
    /// animation sample). Missing entries count as the rest pose.
    pub fn world_transforms(&self, local_transforms: &[BoneTransform]) -> Vec<AffineTransform> {
        self.world_transforms_from(&AffineTransform::IDENTITY, local_transforms)
    }

    /// [`world_transforms`](Self::world_transforms) with the root bones placed by `root_offset` (the `Offset4x4` of
    /// `GrannyBuildWorldPose`): the world matrix of the bone a weapon is attached to, or the initial placement.
    pub fn world_transforms_from(&self, root_offset: &AffineTransform, local_transforms: &[BoneTransform]) -> Vec<AffineTransform> {
        let mut world: Vec<AffineTransform> = Vec::with_capacity(self.bones.len());
        for (index, bone) in self.bones.iter().enumerate() {
            let local = local_transforms.get(index).unwrap_or(&bone.rest_transform).to_affine();
            let pose = bone.parent_index.and_then(|parent| world.get(parent)).unwrap_or(root_offset).after(&local);
            world.push(pose);
        }
        world
    }

    /// The rest pose's local transforms, one per bone.
    pub fn rest_local_transforms(&self) -> Vec<BoneTransform> {
        self.bones.iter().map(|bone| bone.rest_transform).collect()
    }

    /// Model space transforms of every bone in the bind pose as far as the skeleton itself knows it: the rest pose
    /// put back where the exporter took it from. For the game's files this is the inverse of every bone's
    /// [`Bone::inverse_bind_world`], so the skinning matrices of this pose leave every vertex where it is stored.
    pub fn bind_world_transforms(&self) -> Vec<AffineTransform> {
        self.world_transforms_from(&self.initial_placement.to_affine(), &[])
    }

    /// The matrices that move bind pose vertices into a pose, one per bone: the bone's world transform in that pose
    /// times its inverse bind matrix (Granny's "composite" matrices, `GrannyGetWorldPoseComposite4x4Array`). Bones
    /// `world_transforms` does not cover stay unmoved.
    pub fn skinning_transforms(&self, world_transforms: &[AffineTransform]) -> Vec<AffineTransform> {
        self.bones.iter().enumerate().map(|(index, bone)| world_transforms.get(index).map_or(AffineTransform::IDENTITY, |world| world.after(&bone.inverse_bind_world))).collect()
    }
}

/// The stored inverse bind matrix of a bone, when the file has a usable one.
fn stored_inverse_bind_world(bone: &ObjectView<'_>) -> Option<AffineTransform> {
    let numbers = bone.field("InverseWorld4x4").or_else(|| bone.field("InverseWorldTransform"))?.numbers();
    let matrix: [f32; 16] = numbers.try_into().ok()?;
    matrix.iter().all(|value| value.is_finite()).then(|| AffineTransform::from_row_vector_matrix(&matrix))
}

/// For every mesh of the file (by image address): position in the file's skeleton list of the skeleton of the
/// model that binds the mesh (`granny_model::MeshBindings`).
fn mesh_skeleton_indices(root: &ObjectView<'_>) -> HashMap<usize, usize> {
    let skeleton_addresses: Vec<usize> = root.objects("Skeletons").iter().map(ObjectView::address).collect();
    let mut indices = HashMap::new();
    for model in root.objects("Models") {
        let Some(skeleton_index) = model.object("Skeleton").and_then(|skeleton| skeleton_addresses.iter().position(|address| *address == skeleton.address())) else {
            continue;
        };
        for mesh in model.objects("MeshBindings").iter().filter_map(|binding| binding.object("Mesh")) {
            indices.entry(mesh.address()).or_insert(skeleton_index);
        }
    }
    indices
}

/// Materials whose name starts with this keep their opacity texture in their second map.
const BLEND_MATERIAL_NAME_PREFIX: &str = "Blend";

/// The diffuse texture file name of a material: its own texture, or the texture of its "Diffuse Color" map (or of
/// any map when there is no such map).
fn material_texture(material: &ObjectView<'_>, depth: usize) -> Option<String> {
    if let Some(name) = material.object("Texture").and_then(|texture| texture.text("FromFileName")).filter(|name| !name.is_empty()) {
        return Some(name);
    }
    if depth == 0 {
        return None;
    }
    let maps = material.objects("Maps");
    let diffuse = maps.iter().filter(|map| map.text("Usage").is_some_and(|usage| usage.to_ascii_lowercase().contains("diffuse")));
    diffuse.chain(maps.iter()).find_map(|map| material_texture(&map.object("Map")?, depth - 1))
}

/// Whether the client draws a material with alpha (`CGrannyMaterial::CreateFromGrannyMaterialPointer`): it has an
/// opacity map with a texture, or it is a "Blend..." material whose second map carries the opacity.
fn material_uses_opacity(material: &ObjectView<'_>) -> bool {
    let maps = material.objects("Maps");
    let has_texture = |map: &ObjectView<'_>| map.object("Map").is_some_and(|mapped| material_texture(&mapped, 1).is_some());
    let is_blend_material = material.text("Name").is_some_and(|name| name.as_bytes().get(..BLEND_MATERIAL_NAME_PREFIX.len()).is_some_and(|prefix| prefix.eq_ignore_ascii_case(BLEND_MATERIAL_NAME_PREFIX.as_bytes())));
    if is_blend_material && maps.len() > 1 {
        return has_texture(&maps[1]);
    }
    maps.iter().any(|map| map.text("Usage").is_some_and(|usage| usage.to_ascii_lowercase().contains("opacity")) && has_texture(map))
}

/// Offsets of the vertex components this reader uses, inside one vertex.
struct VertexLayout {
    size: usize,
    position: usize,
    normal: Option<(usize, MemberKind)>,
    texture_coordinates: Option<(usize, MemberKind, usize)>,
    /// `BoneWeights` and `BoneIndices` of a skinned vertex.
    skin: Option<SkinLayout>,
}

/// Where a skinned vertex keeps its bones: offset, number kind, repetitions and size of one repetition.
struct SkinLayout {
    weights: (usize, MemberKind, usize, usize),
    indices: Option<(usize, MemberKind, usize, usize)>,
}

/// The four weights scaled to add up to one. Weights that are not usable (negative, not finite, all zero) leave the
/// vertex entirely to its first bone.
pub fn normalized_bone_weights(weights: [f32; MAXIMUM_BONE_INFLUENCES]) -> [f32; MAXIMUM_BONE_INFLUENCES] {
    const FIRST_BONE_ONLY: [f32; MAXIMUM_BONE_INFLUENCES] = [1.0, 0.0, 0.0, 0.0];
    if weights.iter().any(|weight| !weight.is_finite() || *weight < 0.0) {
        return FIRST_BONE_ONLY;
    }
    let sum: f32 = weights.iter().sum();
    if sum > 1e-6 { weights.map(|weight| weight / sum) } else { FIRST_BONE_ONLY }
}

/// A vertex's bones as the file stores them, made safe to use: an index outside the mesh's `binding_count` bindings
/// loses its weight and points at the first binding, and the weights are normalized.
pub fn sanitized_bone_influences(indices: [u32; MAXIMUM_BONE_INFLUENCES], weights: [f32; MAXIMUM_BONE_INFLUENCES], binding_count: usize) -> ([u8; MAXIMUM_BONE_INFLUENCES], [f32; MAXIMUM_BONE_INFLUENCES]) {
    let usable = |influence: usize| (indices[influence] as usize) < binding_count.clamp(1, usize::from(u8::MAX) + 1);
    let weights = normalized_bone_weights(std::array::from_fn(|influence| if usable(influence) { weights[influence] } else { 0.0 }));
    (std::array::from_fn(|influence| if usable(influence) { indices[influence] as u8 } else { 0 }), weights)
}

fn vertex_layout(file: &GrannyFile, vertex_type: usize) -> Result<Option<VertexLayout>, GrannyError> {
    let members = type_members(file, vertex_type)?;
    let find = |name: &str| members.iter().find(|member| member.name.eq_ignore_ascii_case(name));
    let Some(position) = find("Position").filter(|member| member.kind == MemberKind::Real32 && member.array_width >= 3) else {
        return Ok(None);
    };
    Ok(Some(VertexLayout {
        size: type_size(file, vertex_type)?,
        position: position.offset,
        normal: find("Normal").filter(|member| member.array_width >= 3).map(|member| (member.offset, member.kind)),
        texture_coordinates: find("TextureCoordinates0").filter(|member| member.array_width >= 2).map(|member| (member.offset, member.kind, member.element_size)),
        skin: find("BoneWeights").map(|weights| SkinLayout {
            weights: (weights.offset, weights.kind, weights.array_width, weights.element_size),
            indices: find("BoneIndices").map(|indices| (indices.offset, indices.kind, indices.array_width, indices.element_size)),
        }),
    }))
}

fn read_mesh(file: &GrannyFile, mesh: &ObjectView<'_>, skeleton_index: Option<usize>) -> Result<Option<ModelMesh>, GrannyError> {
    let Some((vertex_type, vertex_count, first_vertex)) = mesh.object("PrimaryVertexData").and_then(|data| data.field("Vertices")).and_then(|field| field.contiguous_array()) else {
        return Ok(None);
    };
    let Some(layout) = vertex_layout(file, vertex_type)? else {
        return Ok(None);
    };
    if vertex_count == 0 || file.bytes(first_vertex, vertex_count * layout.size).is_none() {
        return Ok(None);
    }
    let real = |address: usize| file.read_f32(address).unwrap_or(0.0);
    let mut positions = Vec::with_capacity(vertex_count);
    let mut normals = Vec::with_capacity(vertex_count);
    let mut texture_coordinates = Vec::with_capacity(vertex_count);
    for index in 0..vertex_count {
        let vertex = first_vertex + index * layout.size;
        positions.push([real(vertex + layout.position), real(vertex + layout.position + 4), real(vertex + layout.position + 8)]);
        if let Some((offset, kind)) = layout.normal {
            let size = if kind == MemberKind::Real32 { 4 } else { 1 };
            normals.push(std::array::from_fn(|axis| read_number(file, kind, vertex + offset + axis * size).unwrap_or(0.0)));
        }
        texture_coordinates.push(match layout.texture_coordinates {
            Some((offset, kind, size)) => [read_number(file, kind, vertex + offset).unwrap_or(0.0), read_number(file, kind, vertex + offset + size).unwrap_or(0.0)],
            None => [0.0, 0.0],
        });
    }

    let Some(topology) = mesh.object("PrimaryTopology") else {
        return Ok(None);
    };
    let mut indices: Vec<u32> = Vec::new();
    for (member_name, width) in [("Indices", 4usize), ("Indices16", 2usize)] {
        if let Some((_, count, first)) = topology.field(member_name).and_then(|field| field.contiguous_array())
            && count > 0
            && let Some(bytes) = file.bytes(first, count * width)
        {
            indices = bytes.chunks_exact(width).map(|chunk| if width == 4 { u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]) } else { u32::from(u16::from_le_bytes([chunk[0], chunk[1]])) }).collect();
            break;
        }
    }
    indices.truncate(indices.len() / 3 * 3);
    if indices.is_empty() || indices.iter().any(|index| *index as usize >= vertex_count) {
        return Ok(None);
    }

    // For every material binding: the diffuse texture and whether the material is drawn with alpha.
    let materials: Vec<(Option<String>, bool)> = mesh.objects("MaterialBindings").iter().map(|binding| binding.object("Material").map_or((None, false), |material| (material_texture(&material, 3), material_uses_opacity(&material)))).collect();
    let mut groups: Vec<TriangleGroup> = topology
        .objects("Groups")
        .iter()
        .filter_map(|group| {
            let first_index = usize::try_from(group.integer("TriFirst")?).ok()? * 3;
            let index_count = usize::try_from(group.integer("TriCount")?).ok()? * 3;
            let material = usize::try_from(group.integer("MaterialIndex")?).ok();
            let (texture_file_name, uses_opacity) = material.and_then(|material| materials.get(material).cloned()).unwrap_or((None, false));
            (index_count > 0 && first_index + index_count <= indices.len()).then_some(TriangleGroup { texture_file_name, uses_opacity, first_index, index_count })
        })
        .collect();
    if groups.is_empty() {
        let (texture_file_name, uses_opacity) = materials.first().cloned().unwrap_or((None, false));
        groups.push(TriangleGroup { texture_file_name, uses_opacity, first_index: 0, index_count: indices.len() });
    }

    if normals.len() != positions.len() || normals.iter().all(|normal| *normal == [0.0; 3]) {
        normals = computed_normals(&positions, &indices);
    }

    let vector = |object: &ObjectView<'_>, name: &str| object.field(name).map(|field| field.numbers()).and_then(|numbers| <[f32; 3]>::try_from(numbers).ok()).unwrap_or([0.0; 3]);
    let bone_bindings: Vec<BoneBinding> = mesh.objects("BoneBindings").iter().map(|binding| BoneBinding { bone_name: binding.text("BoneName").unwrap_or_default(), obb_minimum: vector(binding, "OBBMin"), obb_maximum: vector(binding, "OBBMax") }).collect();
    // A rigid mesh (and a skinned vertex format without indices) follows the first binding as a whole.
    let mut bone_indices = vec![[0u8; MAXIMUM_BONE_INFLUENCES]; vertex_count];
    let mut bone_weights = vec![normalized_bone_weights([0.0; MAXIMUM_BONE_INFLUENCES]); vertex_count];
    if let Some(SkinLayout { weights, indices: Some(indices) }) = &layout.skin {
        let component = |vertex: usize, (offset, kind, width, size): (usize, MemberKind, usize, usize), influence: usize| {
            if influence < width { read_number(file, kind, vertex + offset + influence * size).unwrap_or(0.0) } else { 0.0 }
        };
        for index in 0..vertex_count {
            let vertex = first_vertex + index * layout.size;
            (bone_indices[index], bone_weights[index]) = sanitized_bone_influences(std::array::from_fn(|influence| component(vertex, *indices, influence) as u32), std::array::from_fn(|influence| component(vertex, *weights, influence)), bone_bindings.len());
        }
    }
    Ok(Some(ModelMesh {
        name: mesh.text("Name").unwrap_or_default(),
        positions,
        normals,
        texture_coordinates,
        indices,
        groups,
        skinned: layout.skin.is_some(),
        bone_bindings,
        bone_indices,
        bone_weights,
        skeleton_index,
    }))
}

impl StaticModel {
    /// Reads every mesh of the file. Meshes without usable vertices or triangles are left out.
    pub fn from_file(file: &GrannyFile) -> Result<Self, GrannyError> {
        let root = ObjectView::root(file)?;
        let skeleton_indices = mesh_skeleton_indices(&root);
        let mut meshes = Vec::new();
        for mesh in root.objects("Meshes") {
            if let Some(mesh) = read_mesh(file, &mesh, skeleton_indices.get(&mesh.address()).copied())? {
                meshes.push(mesh);
            }
        }
        Ok(Self { meshes, skeletons: Skeleton::all_from_file(file)? })
    }

    /// Parses the bytes of a `.gr2` file.
    pub fn parse(bytes: &[u8]) -> Result<Self, GrannyError> {
        Self::from_file(&GrannyFile::parse(bytes)?)
    }

    pub fn vertex_count(&self) -> usize {
        self.meshes.iter().map(|mesh| mesh.positions.len()).sum()
    }

    pub fn triangle_count(&self) -> usize {
        self.meshes.iter().map(|mesh| mesh.indices.len() / 3).sum()
    }

    /// The smallest box around every vertex: (minimum corner, maximum corner).
    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let mut points = self.meshes.iter().flat_map(|mesh| mesh.positions.iter()).filter(|point| point.iter().all(|value| value.is_finite()));
        let first = *points.next()?;
        Some(points.fold((first, first), |(minimum, maximum), point| (std::array::from_fn(|axis| minimum[axis].min(point[axis])), std::array::from_fn(|axis| maximum[axis].max(point[axis])))))
    }

    /// Distinct texture file names, in first use order.
    pub fn texture_file_names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = Vec::new();
        for name in self.meshes.iter().flat_map(|mesh| mesh.groups.iter()).filter_map(|group| group.texture_file_name.as_deref()) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }
}

/// The pack path of a texture named by a model: full paths are used as they are, bare file names are looked up next
/// to the model.
pub fn texture_pack_path(model_path: &str, texture_file_name: &str) -> String {
    let texture = texture_file_name.replace('\\', "/").to_lowercase();
    if texture.contains(':') || texture.starts_with("ymir work/") {
        return if texture.starts_with("ymir work/") { format!("d:/{texture}") } else { texture };
    }
    let model = model_path.replace('\\', "/").to_lowercase();
    match model.rfind('/') {
        Some(separator) => format!("{}/{}", &model[..separator], texture.trim_start_matches("./")),
        None => texture,
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/granny/model.rs"]
mod tests;
