//! What a camera or a shadow map can see at all: boxes around geometry tested against the volume a view projection
//! shows. Geometry outside of it changes no pixel, but recording its draw costs the processor as much as any other
//! (the old client: `CCullingManager` with bounding spheres). Pure: numbers in, yes or no out.

use glam::{Mat4, Vec3, Vec4, Vec4Swizzles};

/// How far outside a plane (as a share of the numbers the distance is calculated from) still counts as inside.
/// Coordinates of a large map leave few digits for the distance; drawing too much is harmless, too little is not.
const PLANE_TOLERANCE: f32 = 1e-5;

/// A box along the axes of the space its geometry is in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoundingBox {
    center: Vec3,
    /// From the center to the sides.
    half_size: Vec3,
}

impl BoundingBox {
    /// The smallest box around `points`; a point without size at the origin when there are none.
    pub fn around(points: impl IntoIterator<Item = Vec3>) -> Self {
        let corners = points.into_iter().map(|point| (point, point)).reduce(|(minimum, maximum), (low, high)| (minimum.min(low), maximum.max(high)));
        let (minimum, maximum) = corners.unwrap_or_default();
        Self { center: (minimum + maximum) * 0.5, half_size: (maximum - minimum) * 0.5 }
    }

    /// The box with every side moved outward by `distance`.
    pub fn grown_by(self, distance: f32) -> Self {
        Self { half_size: self.half_size + Vec3::splat(distance), ..self }
    }
}

/// The part of the world a view projection shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewVolume {
    /// Left, right, bottom, top, near, far: `xyz · point + w` is negative for points outside.
    planes: [Vec4; 6],
}

impl ViewVolume {
    /// `view_projection` takes world space to a clip space with depth 0..1, as everything this crate draws with.
    pub fn of(view_projection: Mat4) -> Self {
        let [x, y, z, w] = [0, 1, 2, 3].map(|row| view_projection.row(row));
        Self { planes: [w + x, w - x, w + y, w - y, z, w - z] }
    }

    /// Whether any of `bounds`, put into the world by `model_matrix`, may be inside. Never "no" for something
    /// visible; a box near a corner of the volume may get a "yes" it does not deserve.
    pub fn may_show(&self, bounds: &BoundingBox, model_matrix: &Mat4) -> bool {
        self.may_show_moved(bounds, model_matrix, Vec3::ZERO)
    }

    /// As [`Self::may_show`] for everything the box passes through when it is moved by `movement` (world space): the
    /// way its shadow falls, for one.
    pub fn may_show_moved(&self, bounds: &BoundingBox, model_matrix: &Mat4, movement: Vec3) -> bool {
        let center = model_matrix.transform_point3(bounds.center);
        let half_axes = [model_matrix.x_axis.xyz() * bounds.half_size.x, model_matrix.y_axis.xyz() * bounds.half_size.y, model_matrix.z_axis.xyz() * bounds.half_size.z];
        !self.planes.iter().any(|plane| {
            let normal = plane.xyz();
            let reach: f32 = half_axes.iter().map(|axis| normal.dot(*axis).abs()).sum();
            let tolerance = PLANE_TOLERANCE * ((normal * center).abs().element_sum() + plane.w.abs());
            normal.dot(center) + normal.dot(movement).max(0.0) + plane.w + reach < -tolerance
        })
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/render/visibility.rs"]
mod tests;
