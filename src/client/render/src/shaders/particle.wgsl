// Particles of effects: quads already placed in world space, colored by their own color and their texture, unlit
// (the old client draws them with the texture factor and the texture on stage 0: `CEffectInstance::OnRender`,
// `CParticleSystemInstance::OnRender`). `frame.wgsl` is prepended.

@group(1) @binding(0) var particle_texture: texture_2d<f32>;
@group(1) @binding(1) var particle_sampler: sampler;

// `ParticleVertex::mode`: the low byte is the color operation (the `D3DTOP_*` number), then one flag.
const MODE_COLOR_OPERATION_MASK: u32 = 0xffu;
const MODE_FOG_FADES_COLOR: u32 = 0x100u;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) texture_coordinates: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) mode: u32,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_position: vec3<f32>,
    @location(1) texture_coordinates: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) @interpolate(flat) mode: u32,
};

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    output.clip_position = frame.view_projection * vec4<f32>(input.position, 1.0);
    output.world_position = input.position;
    output.texture_coordinates = input.texture_coordinates;
    output.color = input.color;
    output.mode = input.mode;
    return output;
}

// The particle's color (first argument) and the texture's (second) combined as texture stage 0 would.
fn combined_color(operation: u32, particle: vec3<f32>, texel: vec3<f32>) -> vec3<f32> {
    switch operation {
        case 2u: { return particle; }
        case 3u: { return texel; }
        case 5u: { return particle * texel * 2.0; }
        case 6u: { return particle * texel * 4.0; }
        case 7u: { return particle + texel; }
        case 8u: { return particle + texel - 0.5; }
        case 9u: { return (particle + texel - 0.5) * 2.0; }
        case 10u: { return particle - texel; }
        case 11u: { return particle + texel - particle * texel; }
        default: { return particle * texel; }
    }
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(particle_texture, particle_sampler, input.texture_coordinates);
    let color = clamp(combined_color(input.mode & MODE_COLOR_OPERATION_MASK, input.color.rgb, texel.rgb), vec3<f32>(0.0), vec3<f32>(1.0));
    // Fog takes a particle out of the picture instead of painting it in the fog's color: most particles add light.
    let visibility = 1.0 - fog_amount(input.world_position);
    let color_visibility = select(1.0, visibility, (input.mode & MODE_FOG_FADES_COLOR) != 0u);
    return vec4<f32>(color * color_visibility, input.color.a * texel.a * visibility);
}
