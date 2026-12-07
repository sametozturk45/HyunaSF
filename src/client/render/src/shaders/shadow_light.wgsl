// Shared by the shaders that draw into a shadow map: the light the map is seen from. Bound as group 0.

struct ShadowLightUniform {
    // World space to the map's clip space.
    view_projection: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> shadow_light: ShadowLightUniform;
