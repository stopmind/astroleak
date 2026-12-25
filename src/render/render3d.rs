use crate::render::{
    RenderBackend, backend::Frame, color::Color, shaders::Shaders, utils::buffer_size,
};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec2, Vec3, Vec4};
use wgpu::Queue;

#[repr(C)]
#[derive(Pod, Zeroable, Copy, Clone, Default)]
pub struct Vertex3D {
    pub pos: Vec3,
    _padding: u32,
    pub color: Color,
    pub uv: Vec2,
}

impl Vertex3D {
    pub fn new(pos: Vec3, color: Color, uv: Vec2) -> Vertex3D {
        Vertex3D {
            pos,
            _padding: 0,
            color,
            uv,
        }
    }

    const fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRIBS: &[wgpu::VertexAttribute] = &[
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x3,
                offset: 0,
                shader_location: 0,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: buffer_size::<Vec4>().get(),
                shader_location: 1,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: buffer_size::<Vec4>().get() * 2,
                shader_location: 2,
            },
        ];

        wgpu::VertexBufferLayout {
            array_stride: buffer_size::<Self>().get(),
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: ATTRIBS,
        }
    }
}

pub struct Render3D {
    queue: Queue,
    pipeline: wgpu::RenderPipeline,

    main_bind: wgpu::BindGroup,
    matrix_buffer: wgpu::Buffer,
}

impl Render3D {
    pub fn new(backend: &RenderBackend, shaders: &Shaders) -> Render3D {
        let queue = backend.queue().clone();
        let device = backend.device();

        let main_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: Some(buffer_size::<Mat4>()),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                    count: None,
                }
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[
                Some(&main_group_layout),
                Some(&backend.texture_bind_group_layout)
            ],
            immediate_size: 0,
        });

        let pipeline = backend.create_render_pipeline(
            &layout,
            true,
            &shaders.vertex_3d,
            &shaders.fragment_default,
            &[Some(Vertex3D::layout())],
        );

        let matrix_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: buffer_size::<Mat4>().get(),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let main_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &main_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &matrix_buffer,
                        offset: 0,
                        size: None,
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&backend.sampler),
                }
            ],
        });

        Render3D {
            queue,
            pipeline,
            main_bind,
            matrix_buffer,
        }
    }

    pub fn update_matrix(&self, matrix: Mat4) {
        self.queue
            .write_buffer(&self.matrix_buffer, 0, bytemuck::bytes_of(&matrix))
    }

    pub fn begin(&self, frame: &mut Frame) {
        let pass = frame.pass_mut();
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.main_bind, &[]);
    }
}
