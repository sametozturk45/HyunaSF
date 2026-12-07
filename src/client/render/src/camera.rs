//! Camera math for the game world: right-handed, Z up, one unit is one centimetre (the old client builds its
//! matrices with `D3DXMatrixLookAtRH` / `D3DXMatrixPerspectiveFovRH` in `EterLib/Camera.cpp` and `GrpBase.cpp`).
//!
//! A [`Camera`] is only a pose and a projection. Controllers decide the pose: [`OrbitCameraController`] turns around
//! a point (model viewer, character select); the in-game camera will be another controller writing the same pose.

use glam::{Mat4, Vec2, Vec3, Vec4};

/// The world's up direction.
pub const WORLD_UP: Vec3 = Vec3::Z;

/// Where the camera is and what it looks at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraPose {
    pub eye: Vec3,
    pub target: Vec3,
    pub up: Vec3,
}

impl CameraPose {
    pub fn view_matrix(&self) -> Mat4 {
        glam::camera::rh::view::look_at_mat4(self.eye, self.target, self.up)
    }
}

/// A perspective projection with depth running from 0 (near plane) to 1 (far plane).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PerspectiveProjection {
    pub vertical_field_of_view_radians: f32,
    /// Width divided by height.
    pub aspect_ratio: f32,
    pub near_plane: f32,
    pub far_plane: f32,
}

impl PerspectiveProjection {
    /// The old client's defaults: 30 degrees, near plane at one metre (`CPythonApplication`, `SetPerspective`).
    pub fn game_default(aspect_ratio: f32) -> Self {
        Self { vertical_field_of_view_radians: 30f32.to_radians(), aspect_ratio, near_plane: 100.0, far_plane: 500_000.0 }
    }

    pub fn projection_matrix(&self) -> Mat4 {
        glam::camera::rh::proj::directx::perspective(self.vertical_field_of_view_radians, self.aspect_ratio.max(f32::EPSILON), self.near_plane, self.far_plane)
    }

    /// Keeps the picture undistorted after the surface changed size.
    pub fn set_viewport_size(&mut self, width: u32, height: u32) {
        self.aspect_ratio = width.max(1) as f32 / height.max(1) as f32;
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub pose: CameraPose,
    pub projection: PerspectiveProjection,
}

impl Camera {
    pub fn view_projection_matrix(&self) -> Mat4 {
        self.projection.projection_matrix() * self.pose.view_matrix()
    }

    /// The pixel a world point is drawn at (origin top left, Y down), or `None` when the point is behind the camera
    /// or outside the depth range. Name labels above characters are placed with this.
    pub fn project_to_screen(&self, world_point: Vec3, viewport_size: Vec2) -> Option<Vec2> {
        let clip: Vec4 = self.view_projection_matrix() * world_point.extend(1.0);
        if clip.w <= f32::EPSILON {
            return None;
        }
        let normalized = clip.truncate() / clip.w;
        if !(0.0..=1.0).contains(&normalized.z) {
            return None;
        }
        Some(Vec2::new((normalized.x * 0.5 + 0.5) * viewport_size.x, (0.5 - normalized.y * 0.5) * viewport_size.y))
    }
}

/// Turns the camera around a target point. With zero yaw the camera stands on the -Y side of the target and looks
/// toward +Y; positive yaw moves it counter-clockwise seen from above; positive pitch lifts it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrbitCameraController {
    pub target: Vec3,
    pub distance: f32,
    pub yaw_radians: f32,
    pub pitch_radians: f32,
    pub minimum_distance: f32,
    pub maximum_distance: f32,
}

impl OrbitCameraController {
    /// Just short of straight up / straight down, where the up vector would become ambiguous.
    pub const PITCH_LIMIT_RADIANS: f32 = 1.553_343; // 89 degrees
    /// Distance change of one zoom step, as a fraction of the current distance.
    pub const ZOOM_STEP_FRACTION: f32 = 0.1;

    pub fn new(target: Vec3, distance: f32) -> Self {
        Self { target, distance, yaw_radians: 0.0, pitch_radians: 0.0, minimum_distance: distance * 0.02, maximum_distance: distance * 50.0 }
    }

    /// A controller that shows the whole axis-aligned box `[minimum, maximum]` with the given projection, seen
    /// slightly from above and from the side.
    pub fn framing_bounds(minimum: Vec3, maximum: Vec3, projection: &PerspectiveProjection) -> Self {
        let center = (minimum + maximum) * 0.5;
        let radius = ((maximum - minimum).length() * 0.5).max(1.0);
        // The narrower of the two view angles decides how far back the camera must stand.
        let half_vertical = projection.vertical_field_of_view_radians * 0.5;
        let half_horizontal = (half_vertical.tan() * projection.aspect_ratio).atan();
        let distance = radius / half_vertical.min(half_horizontal).sin();
        let mut controller = Self::new(center, distance);
        controller.yaw_radians = 25f32.to_radians();
        controller.pitch_radians = 15f32.to_radians();
        controller
    }

    /// Unit vector from the target toward the camera.
    pub fn direction_to_eye(&self) -> Vec3 {
        let (yaw_sine, yaw_cosine) = self.yaw_radians.sin_cos();
        let (pitch_sine, pitch_cosine) = self.pitch_radians.sin_cos();
        Vec3::new(yaw_sine * pitch_cosine, -yaw_cosine * pitch_cosine, pitch_sine)
    }

    pub fn pose(&self) -> CameraPose {
        CameraPose { eye: self.target + self.direction_to_eye() * self.distance, target: self.target, up: WORLD_UP }
    }

    pub fn rotate(&mut self, yaw_delta_radians: f32, pitch_delta_radians: f32) {
        self.yaw_radians = (self.yaw_radians + yaw_delta_radians).rem_euclid(std::f32::consts::TAU);
        self.pitch_radians = (self.pitch_radians + pitch_delta_radians).clamp(-Self::PITCH_LIMIT_RADIANS, Self::PITCH_LIMIT_RADIANS);
    }

    /// Positive steps move the camera closer.
    pub fn zoom(&mut self, steps: f32) {
        self.distance = (self.distance * (1.0 - Self::ZOOM_STEP_FRACTION).powf(steps)).clamp(self.minimum_distance, self.maximum_distance);
    }

    /// Slides the target in the screen plane; the amounts are fractions of the current distance (right, up).
    pub fn pan(&mut self, right_fraction: f32, up_fraction: f32) {
        let forward = -self.direction_to_eye();
        let right = forward.cross(WORLD_UP).normalize_or_zero();
        let up = right.cross(forward);
        self.target += (right * right_fraction + up * up_fraction) * self.distance;
    }
}

/// A camera that flies freely: it stands at a position and looks along a heading. With zero yaw it looks toward +Y;
/// positive yaw turns it counter-clockwise seen from above (to the left); positive pitch looks up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FreeCameraController {
    pub position: Vec3,
    pub yaw_radians: f32,
    pub pitch_radians: f32,
}

impl FreeCameraController {
    pub fn new(position: Vec3, yaw_radians: f32, pitch_radians: f32) -> Self {
        let mut controller = Self { position, yaw_radians: 0.0, pitch_radians: 0.0 };
        controller.rotate(yaw_radians, pitch_radians);
        controller
    }

    /// Unit vector the camera looks along.
    pub fn forward(&self) -> Vec3 {
        let (yaw_sine, yaw_cosine) = self.yaw_radians.sin_cos();
        let (pitch_sine, pitch_cosine) = self.pitch_radians.sin_cos();
        Vec3::new(-yaw_sine * pitch_cosine, yaw_cosine * pitch_cosine, pitch_sine)
    }

    /// Unit vector to the camera's right, level with the ground.
    pub fn right(&self) -> Vec3 {
        let (yaw_sine, yaw_cosine) = self.yaw_radians.sin_cos();
        Vec3::new(yaw_cosine, yaw_sine, 0.0)
    }

    pub fn pose(&self) -> CameraPose {
        CameraPose { eye: self.position, target: self.position + self.forward(), up: WORLD_UP }
    }

    pub fn rotate(&mut self, yaw_delta_radians: f32, pitch_delta_radians: f32) {
        self.yaw_radians = (self.yaw_radians + yaw_delta_radians).rem_euclid(std::f32::consts::TAU);
        self.pitch_radians = (self.pitch_radians + pitch_delta_radians).clamp(-OrbitCameraController::PITCH_LIMIT_RADIANS, OrbitCameraController::PITCH_LIMIT_RADIANS);
    }

    /// Moves by distances along the view direction, to the right, and straight up.
    pub fn fly(&mut self, forward_distance: f32, right_distance: f32, up_distance: f32) {
        self.position += self.forward() * forward_distance + self.right() * right_distance + WORLD_UP * up_distance;
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/render/camera.rs"]
mod tests;
