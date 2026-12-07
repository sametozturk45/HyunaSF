//! The surfaces of placed objects characters walk on: the deck of a bridge, the steps of a stair, a castle wall.
//! A building's `.mdatr` file carries them as triangle lists in model space
//! (`hyunasf_assets::formats::object::attribute_data`); here they stand in the world, where the object was placed.
//!
//! Port of `CAttributeInstance::RefreshObject`, `IsInHeight` and `GetHeight` (`EterLib/AttributeInstance.cpp`). The
//! map asks every surface near a point and takes the highest answer, the ground included
//! (`CMapOutdoor::GetHeight`): whoever stands under a bridge stands on it.

use glam::{Mat4, Vec2, Vec3};
use hyunasf_assets::formats::object::attribute_data::AttributeData;

/// The walkable triangles of one placed object, in world space.
#[derive(Debug, Clone, PartialEq)]
pub struct WalkableSurface {
    /// Where the object stands (the translation of its placement).
    center: Vec2,
    /// Points farther than this from `center` are not on the object (`CAttributeData::GetMaximizeRadius`).
    radius: f32,
    triangles: Vec<[Vec3; 3]>,
}

impl WalkableSurface {
    /// The height meshes of `attribute_data` for an object placed with `model_matrix`; `None` when the object has
    /// nothing to walk on.
    pub fn place(attribute_data: &AttributeData, model_matrix: Mat4) -> Option<Self> {
        let corners: Vec<Vec3> = attribute_data.height_meshes.iter().flat_map(|mesh| &mesh.vertices).map(|vertex| model_matrix.transform_point3(Vec3::from(*vertex))).collect();
        // A list that does not end on a whole triangle loses its last corners, as in the old client's loop.
        let triangles: Vec<[Vec3; 3]> = corners.chunks_exact(3).map(|triangle| [triangle[0], triangle[1], triangle[2]]).collect();
        (!triangles.is_empty()).then(|| Self { center: model_matrix.w_axis.truncate().truncate(), radius: attribute_data.maximum_radius(), triangles })
    }

    /// The height (world z) of the surface over the world point `point`: the highest of the triangles the point
    /// lies in, `None` when it lies in none. Upright triangles (walls) carry nobody.
    pub fn height_at(&self, point: Vec2) -> Option<f32> {
        if self.center.distance(point) > self.radius {
            return None;
        }
        self.triangles.iter().filter_map(|triangle| Self::triangle_height_at(triangle, point)).reduce(f32::max)
    }

    /// The height of the plane of `triangle` at `point`, when the point is inside the triangle seen from above.
    fn triangle_height_at(triangle: &[Vec3; 3], point: Vec2) -> Option<f32> {
        let [first, second, third] = triangle.map(Vec3::truncate);
        if !Self::is_in_triangle(first, second, third, point) {
            return None;
        }
        let normal = (triangle[1] - triangle[0]).cross(triangle[2] - triangle[0]).try_normalize()?;
        // The plane through the first corner, solved for z.
        (normal.z != 0.0).then(|| (normal.dot(triangle[0]) - normal.truncate().dot(point)) / normal.z)
    }

    /// `IsInTriangle2D` (`EterLib/GrpMath.cpp`): strictly inside, or on an edge within the triangle's box.
    fn is_in_triangle(first: Vec2, second: Vec2, third: Vec2, point: Vec2) -> bool {
        let sides = [(second - first).perp_dot(point - first), (third - second).perp_dot(point - second), (first - third).perp_dot(point - third)];
        if sides[0] * sides[1] > 0.0 && sides[0] * sides[2] > 0.0 {
            return true;
        }
        let (lowest, highest) = (first.min(second).min(third), first.max(second).max(third));
        sides[0] * sides[1] * sides[2] == 0.0 && point.cmpge(lowest).all() && point.cmple(highest).all()
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/walkable_surface.rs"]
mod tests;
