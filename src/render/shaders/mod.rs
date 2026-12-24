use wgpu::include_wgsl;

pub struct Shaders {
    pub fragment_default: wgpu::ShaderModule,
    pub vertex_3d: wgpu::ShaderModule,
    pub vertex_2d: wgpu::ShaderModule,
}

impl Shaders {
    pub fn load(device: &wgpu::Device) -> Shaders {
        Shaders {
            fragment_default: device.create_shader_module(include_wgsl!("frag_default.wgsl")),
            vertex_3d: device.create_shader_module(include_wgsl!("vertex_3d.wgsl")),
            vertex_2d: device.create_shader_module(include_wgsl!("vertex_2d.wgsl")),
        }
    }
}
