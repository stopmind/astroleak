
struct VertexInput {
    @location(0) pos: vec3f,
    @location(1) color: vec4f,
    @location(2) uv: vec2f,
}

struct VertexOutput {
    @builtin(position) position: vec4f,
    @location(0) color: vec4f,
    @location(1) uv: vec2f
}

@group(0) @binding(0) var<uniform> camera: mat4x4f;

@vertex
fn main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.uv = in.uv;
    out.color = in.color;

    out.position = camera * vec4(in.pos, 1);

    return out;
}