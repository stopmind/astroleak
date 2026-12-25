struct VertexOutput {
    @builtin(position) position: vec4f,
    @location(0) color: vec4f,
    @location(1) uv: vec2f
}

@group(0) @binding(1) var global_sampler: sampler;
@group(1) @binding(0) var texture: texture_2d<f32>;

@fragment
fn main(vert: VertexOutput) -> @location(0) vec4f {
    return vert.color * textureSample(texture, global_sampler, vert.uv);
}
