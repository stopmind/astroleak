
struct VertexInput {
    @location(0) pos: vec2f,
    @location(1) uv: vec2f,
    @location(2) color: vec4f
}

struct VertexOutput {
    @builtin(position) position: vec4f,
    @location(0) color: vec4f,
    @location(1) uv: vec2f
}

@group(0) @binding(0) var<uniform> screen_size: vec2f;

@vertex
fn main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.uv = in.uv;
    out.color = in.color;

    let pos = in.pos / screen_size * 2.0 - vec2(1);
    out.position = vec4(pos.x, -pos.y, 0, 1);
    return out;
}