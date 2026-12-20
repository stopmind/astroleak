
struct VertexInput {
    @builtin(vertex_index) index: u32
}

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>
}

@group(0) @binding(0) var<uniform> camera: mat4x4<f32>;

@vertex
fn main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.color = vec4(1.0);
    if in.index == 0 {
        out.position = vec4(-1.0,  1.0, 1.0, 1.0);
    } else if in.index == 1 {
        out.position = vec4(-1.0, -1.0, 1.0, 1.0);
    } else if in.index == 2 {
        out.position = vec4( 1.0,  1.0, 1.0, 1.0);
    } else if in.index == 3 {
        out.position = vec4(-1.0, -1.0, 1.0, 1.0);
    } else if in.index == 4 {
        out.position = vec4( 1.0, -1.0, 1.0, 1.0);
    } else if in.index == 5 {
        out.position = vec4( 1.0,  1.0, 1.0, 1.0);
    }

    out.position = camera * out.position;

    return out;
}