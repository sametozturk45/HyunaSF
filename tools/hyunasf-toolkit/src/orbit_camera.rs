//! The orbit camera of the 3D model viewer: it circles a target point (drag to rotate, wheel to zoom) and produces
//! the matrices the renderer needs. Pure mathematics; models use the game's convention (Z is up, units are
//! centimetres), matrices are column major as OpenGL expects.

/// A 4 x 4 matrix in column major order.
pub type Matrix = [f32; 16];

type Vector = [f32; 3];

fn subtract(left: Vector, right: Vector) -> Vector {
    [left[0] - right[0], left[1] - right[1], left[2] - right[2]]
}

fn cross(left: Vector, right: Vector) -> Vector {
    [left[1] * right[2] - left[2] * right[1], left[2] * right[0] - left[0] * right[2], left[0] * right[1] - left[1] * right[0]]
}

fn dot(left: Vector, right: Vector) -> f32 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

fn normalize(vector: Vector) -> Vector {
    let length = dot(vector, vector).sqrt().max(1e-12);
    [vector[0] / length, vector[1] / length, vector[2] / length]
}

/// `left * right` (applies `right` first).
pub fn multiply(left: &Matrix, right: &Matrix) -> Matrix {
    std::array::from_fn(|index| {
        let (column, row) = (index / 4, index % 4);
        (0..4).map(|inner| left[inner * 4 + row] * right[column * 4 + inner]).sum()
    })
}

/// Transforms a point and performs the perspective divide.
#[cfg(test)]
pub fn project(matrix: &Matrix, point: Vector) -> Vector {
    let component = |row: usize| matrix[row] * point[0] + matrix[4 + row] * point[1] + matrix[8 + row] * point[2] + matrix[12 + row];
    let w = component(3);
    [component(0) / w, component(1) / w, component(2) / w]
}

/// Vertical field of view of the viewer.
const FIELD_OF_VIEW: f32 = 0.6;
const MINIMUM_PITCH: f32 = -1.45;
const MAXIMUM_PITCH: f32 = 1.45;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrbitCamera {
    pub target: Vector,
    /// Angle around the up axis, radians.
    pub yaw: f32,
    /// Angle above the horizon, radians.
    pub pitch: f32,
    pub distance: f32,
    /// Radius of the sphere the model fits in; zoom limits and clip planes derive from it.
    pub model_radius: f32,
}

impl OrbitCamera {
    /// A three quarter view that shows the whole box `minimum..maximum`.
    pub fn framing(minimum: Vector, maximum: Vector) -> Self {
        let target = [(minimum[0] + maximum[0]) / 2.0, (minimum[1] + maximum[1]) / 2.0, (minimum[2] + maximum[2]) / 2.0];
        let diagonal = subtract(maximum, minimum);
        let model_radius = (dot(diagonal, diagonal).sqrt() / 2.0).max(1e-3);
        Self { target, yaw: 0.65, pitch: 0.3, distance: model_radius / (FIELD_OF_VIEW / 2.0).sin() * 1.08, model_radius }
    }

    /// Rotates by a pointer drag of `delta` points.
    pub fn rotate(&mut self, delta_x: f32, delta_y: f32) {
        self.yaw -= delta_x * 0.01;
        self.pitch = (self.pitch + delta_y * 0.01).clamp(MINIMUM_PITCH, MAXIMUM_PITCH);
    }

    /// Zooms by a wheel movement (positive = closer), within sensible limits.
    pub fn zoom(&mut self, scroll: f32) {
        let factor = (-scroll * 0.0025).exp();
        self.distance = (self.distance * factor).clamp(self.model_radius * 0.35, self.model_radius * 12.0);
    }

    /// Where the camera is.
    pub fn eye(&self) -> Vector {
        let horizontal = self.pitch.cos() * self.distance;
        [self.target[0] + horizontal * self.yaw.sin(), self.target[1] - horizontal * self.yaw.cos(), self.target[2] + self.pitch.sin() * self.distance]
    }

    /// World space to camera space (right handed, looking down -Z).
    pub fn view_matrix(&self) -> Matrix {
        let eye = self.eye();
        let forward = normalize(subtract(self.target, eye));
        let right = normalize(cross(forward, [0.0, 0.0, 1.0]));
        let up = cross(right, forward);
        [
            right[0], up[0], -forward[0], 0.0,
            right[1], up[1], -forward[1], 0.0,
            right[2], up[2], -forward[2], 0.0,
            -dot(right, eye), -dot(up, eye), dot(forward, eye), 1.0,
        ]
    }

    /// Camera space to clip space for a viewport of `aspect_ratio` (width / height).
    pub fn projection_matrix(&self, aspect_ratio: f32) -> Matrix {
        let near = (self.distance - self.model_radius * 1.5).max(self.model_radius * 0.02);
        let far = self.distance + self.model_radius * 3.0;
        let focal = 1.0 / (FIELD_OF_VIEW / 2.0).tan();
        let mut matrix = [0.0; 16];
        matrix[0] = focal / aspect_ratio.max(1e-3);
        matrix[5] = focal;
        matrix[10] = (far + near) / (near - far);
        matrix[11] = -1.0;
        matrix[14] = 2.0 * far * near / (near - far);
        matrix
    }

    pub fn view_projection_matrix(&self, aspect_ratio: f32) -> Matrix {
        multiply(&self.projection_matrix(aspect_ratio), &self.view_matrix())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera() -> OrbitCamera {
        OrbitCamera::framing([-10.0, -20.0, 0.0], [10.0, 20.0, 100.0])
    }

    #[test]
    fn the_target_is_at_the_centre_of_the_view() {
        let camera = camera();
        assert_eq!(camera.target, [0.0, 0.0, 50.0]);
        let centre = project(&camera.view_projection_matrix(1.5), camera.target);
        assert!(centre[0].abs() < 1e-4 && centre[1].abs() < 1e-4);
        assert!(centre[2] > -1.0 && centre[2] < 1.0);
    }

    #[test]
    fn the_whole_model_is_inside_the_view() {
        let camera = camera();
        let matrix = camera.view_projection_matrix(1.0);
        for corner in [[-10.0, -20.0, 0.0], [10.0, 20.0, 100.0], [10.0, -20.0, 100.0], [-10.0, 20.0, 0.0]] {
            let projected = project(&matrix, corner);
            assert!(projected.iter().all(|value| value.abs() <= 1.0), "{corner:?} -> {projected:?}");
        }
    }

    #[test]
    fn up_in_the_world_is_up_on_screen() {
        let camera = camera();
        let matrix = camera.view_projection_matrix(1.0);
        let above = project(&matrix, [0.0, 0.0, 60.0]);
        assert!(above[1] > 0.0 && above[0].abs() < 1e-4);
    }

    #[test]
    fn rotation_and_zoom_stay_within_limits() {
        let mut camera = camera();
        let distance = camera.distance;
        camera.rotate(0.0, 10_000.0);
        assert_eq!(camera.pitch, MAXIMUM_PITCH);
        camera.rotate(100.0, -100_000.0);
        assert_eq!(camera.pitch, MINIMUM_PITCH);
        camera.zoom(120.0);
        assert!(camera.distance < distance);
        camera.zoom(-1.0e6);
        assert_eq!(camera.distance, camera.model_radius * 12.0);
        camera.zoom(1.0e6);
        assert_eq!(camera.distance, camera.model_radius * 0.35);
        // The eye keeps its distance from the target.
        let offset = subtract(camera.eye(), camera.target);
        assert!((dot(offset, offset).sqrt() - camera.distance).abs() < 1e-3);
    }
}
