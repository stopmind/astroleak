use crate::render::{
    RenderBackend, backend::Frame, color::Color, shaders::Shaders, utils::buffer_size,
};
use bytemuck::{Pod, Zeroable};
use glam::Vec2;
use std::num::NonZeroU32;
use wgpu::util::{DeviceExt, StagingBelt};
use crate::render::texture::Texture;

#[repr(C)]
#[derive(Pod, Zeroable, Copy, Clone, Default)]
pub struct Vertex2D {
    pub pos: Vec2,
    pub uv: Vec2,
    pub color: Color,
}

impl Vertex2D {
    pub fn new(pos: Vec2, uv: Vec2, color: Color) -> Vertex2D {
        Vertex2D { pos, uv, color }
    }

    const fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRIBS: &[wgpu::VertexAttribute] = &[
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 0,
                shader_location: 0,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: buffer_size::<Vec2>().get(),
                shader_location: 1,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: buffer_size::<Vec2>().get() * 2,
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

struct Batch {
    count: NonZeroU32,
    texture_bind: Option<wgpu::BindGroup>,
}

pub struct Canvas {
    pipeline: wgpu::RenderPipeline,
    staging: StagingBelt,
    vertexes: Vec<Vertex2D>,
    batches: Vec<Batch>,

    main_bind: wgpu::BindGroup,
    screen_size_buffer: wgpu::Buffer,
    empty_texture_bind: wgpu::BindGroup
}

impl Canvas {
    pub fn new(backend: &RenderBackend, shaders: &Shaders, screen_size: Vec2) -> Canvas {
        let device = backend.device();
        let staging = StagingBelt::new_with_buffer_usages(
            device.clone(),
            buffer_size::<Vertex2D>().get() * 20,
            wgpu::BufferUsages::VERTEX,
        );

        let main_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: None,
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::VERTEX,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: Some(buffer_size::<Vec2>()),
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
                Some(&main_bind_group_layout),
                Some(&backend.texture_bind_group_layout)
            ],
            immediate_size: 0,
        });
        let pipeline = backend.create_render_pipeline(
            &layout,
            false,
            &shaders.vertex_2d,
            &shaders.fragment_default,
            &[Some(Vertex2D::layout())],
        );

        let screen_size_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::bytes_of(&screen_size),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::UNIFORM,
        });

        let main_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &main_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &screen_size_buffer,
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
        
        Canvas {
            pipeline,
            staging,
            vertexes: vec![],
            batches: vec![],
            main_bind,
            screen_size_buffer,
            empty_texture_bind: backend.empty_texture.bind().clone()
        }
    }

    pub fn finish(&mut self, frame: &mut Frame) {
        let pass = frame.pass_mut();

        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.main_bind, &[]);

        let mut offset = 0usize;
        for batch in self.batches.drain(..) {
            let size = buffer_size::<Vertex2D>()
                .checked_mul(batch.count.into())
                .unwrap();
            let buffer = self.staging.allocate(size, buffer_size::<Color>());

            let end = offset + batch.count.get() as usize;
            buffer
                .get_mapped_range_mut()
                .unwrap()
                .copy_from_slice(bytemuck::cast_slice(&self.vertexes[offset..end]));

            let texture_bind = batch.texture_bind.as_ref().unwrap_or(&self.empty_texture_bind);
            pass.set_bind_group(1, texture_bind, &[]);
            pass.set_vertex_buffer(0, buffer);
            pass.draw(0..batch.count.get(), 0..1);

            offset = end;
        }

        self.staging.finish_and_recall_on_submit(frame.encoder());
    }

    pub fn set_screen_size(&self, queue: &wgpu::Queue, screen_size: Vec2) {
        queue.write_buffer(
            &self.screen_size_buffer,
            0,
            bytemuck::bytes_of(&screen_size),
        );
    }

    pub fn draw_vertexes(&mut self, texture: Option<&Texture>, vertexes: impl IntoIterator<Item = Vertex2D>) {
        let old = self.vertexes.len();
        self.vertexes.extend(vertexes);
        let count = self.vertexes.len() - old;

        if let Some(count) = NonZeroU32::new(count as _) {
            if let Some(batch) = self.batches.last_mut() && 
                batch.texture_bind.as_ref() == texture.map(|t| t.bind())
            {
                batch.count = batch.count.checked_add(count.get()).unwrap();
            } else {
                self.batches.push(Batch {
                    count,
                    texture_bind: texture.map(|t| t.bind().clone())
                })
            }
        }
    }

    pub fn draw(
        &mut self,
        texture: Option<&Texture>,
        src_pos: Vec2,
        src_size: Vec2,
        dest_pos: Vec2,
        dest_size: Vec2,
        color: Color,
    ) {
        let lt = dest_pos;
        let lb = dest_pos + dest_size.with_x(0.);
        let rt = dest_pos + dest_size.with_y(0.);
        let rb = dest_pos + dest_size;

        let lt_uv = src_pos;
        let lb_uv = src_pos + src_size.with_x(0.);
        let rt_uv = src_pos + src_size.with_y(0.);
        let rb_uv = src_pos + src_size;

        self.draw_vertexes(texture, [
            Vertex2D::new(lt, lt_uv, color),
            Vertex2D::new(rb, rb_uv, color),
            Vertex2D::new(rt, rt_uv, color),
            Vertex2D::new(lt, lt_uv, color),
            Vertex2D::new(lb, lb_uv, color),
            Vertex2D::new(rb, rb_uv, color),
        ]);
    }
}
