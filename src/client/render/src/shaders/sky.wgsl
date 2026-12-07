// The sky box behind everything: a box around the eye whose six faces each show a picture. The box moves with the
// eye, so a pixel's face and place on it follow from the direction the pixel looks in alone; one triangle over the
// whole target is enough to draw it. `frame.wgsl` is prepended.

struct SkyBoxUniform {
    // xyz: half the box's size along the world's X, Y and Z axes.
    half_extents: vec4<f32>,
    // x: one bit per face (bit 0 the front face, ...), set when the face is drawn.
    drawn_faces: vec4<u32>,
};

@group(1) @binding(0) var<uniform> sky_box: SkyBoxUniform;
@group(1) @binding(1) var face_sampler: sampler;
@group(1) @binding(2) var front_face: texture_2d<f32>;
@group(1) @binding(3) var back_face: texture_2d<f32>;
@group(1) @binding(4) var left_face: texture_2d<f32>;
@group(1) @binding(5) var right_face: texture_2d<f32>;
@group(1) @binding(6) var top_face: texture_2d<f32>;
@group(1) @binding(7) var bottom_face: texture_2d<f32>;

// Face numbers, in the order of the bindings (and of `SKY_BOX_FACE_COUNT` faces in `sky_box.rs`).
const FRONT_FACE: u32 = 0u;
const BACK_FACE: u32 = 1u;
const LEFT_FACE: u32 = 2u;
const RIGHT_FACE: u32 = 3u;
const TOP_FACE: u32 = 4u;
const BOTTOM_FACE: u32 = 5u;

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) clip_xy: vec2<f32>,
};

@vertex
fn vertex_main(@builtin(vertex_index) vertex_index: u32) -> VertexOutput {
    // One triangle that covers the whole target, at the far plane.
    let corners = array<vec2<f32>, 3>(vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0));
    var output: VertexOutput;
    output.clip_position = vec4<f32>(corners[vertex_index], 1.0, 1.0);
    output.clip_xy = corners[vertex_index];
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let far_point = frame.inverse_view_projection * vec4<f32>(input.clip_xy, 1.0, 1.0);
    let direction = far_point.xyz / far_point.w - frame.camera_position.xyz;

    // How quickly the direction reaches the box's wall along each axis; the quickest axis names the face. The point
    // where it leaves the box is then expressed on a cube of side 2 (-1..1 along every axis), as the old client's
    // face corners are.
    let reach = abs(direction) / sky_box.half_extents.xyz;
    let longest_reach = max(reach.x, max(reach.y, reach.z));
    let cube_point = direction / (sky_box.half_extents.xyz * longest_reach);

    // Texture coordinates follow the corner order of the old client's faces (`CSkyBox::Refresh`): V runs down the
    // side faces, and every face is seen unmirrored from inside the box.
    var face: u32;
    var coordinates: vec2<f32>;
    if (reach.y >= reach.x && reach.y >= reach.z) {
        if (cube_point.y < 0.0) {
            face = FRONT_FACE;
            coordinates = vec2<f32>(1.0 - cube_point.x, 1.0 - cube_point.z);
        } else {
            face = BACK_FACE;
            coordinates = vec2<f32>(1.0 + cube_point.x, 1.0 - cube_point.z);
        }
    } else if (reach.x >= reach.z) {
        if (cube_point.x > 0.0) {
            face = LEFT_FACE;
            coordinates = vec2<f32>(1.0 - cube_point.y, 1.0 - cube_point.z);
        } else {
            face = RIGHT_FACE;
            coordinates = vec2<f32>(1.0 + cube_point.y, 1.0 - cube_point.z);
        }
    } else {
        if (cube_point.z > 0.0) {
            face = TOP_FACE;
            coordinates = vec2<f32>(1.0 - cube_point.x, 1.0 - cube_point.y);
        } else {
            face = BOTTOM_FACE;
            coordinates = vec2<f32>(1.0 - cube_point.x, 1.0 + cube_point.y);
        }
    }
    coordinates = coordinates * 0.5;

    // A face that is not drawn leaves the frame's clear color.
    if (((sky_box.drawn_faces.x >> face) & 1u) == 0u) {
        discard;
    }
    // The faces are seen about as large as they are stored, so the full size image is read (which also keeps the
    // sampling legal inside this branching).
    var color: vec4<f32>;
    switch face {
        case FRONT_FACE: { color = textureSampleLevel(front_face, face_sampler, coordinates, 0.0); }
        case BACK_FACE: { color = textureSampleLevel(back_face, face_sampler, coordinates, 0.0); }
        case LEFT_FACE: { color = textureSampleLevel(left_face, face_sampler, coordinates, 0.0); }
        case RIGHT_FACE: { color = textureSampleLevel(right_face, face_sampler, coordinates, 0.0); }
        case TOP_FACE: { color = textureSampleLevel(top_face, face_sampler, coordinates, 0.0); }
        default: { color = textureSampleLevel(bottom_face, face_sampler, coordinates, 0.0); }
    }
    // The pictures' alpha channel is not looked at; the sky is never fogged or lit.
    return vec4<f32>(color.rgb, 1.0);
}
