use glam::{Mat4, UVec2};
use log::warn;
use wgpu::include_wgsl;
use wgpu::util::DeviceExt;
use winit::window::Window;
use crate::render::camera::GlobalCamera;
use crate::render::utils;
use crate::render::utils::buffer_size;

struct Frame {
    surface_texture: wgpu::SurfaceTexture,
    encoder: wgpu::CommandEncoder,
    pass: wgpu::RenderPass<'static>,
}

pub struct Render {
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline_3d: wgpu::RenderPipeline,
    global_bind_group_3d: wgpu::BindGroup,
    camera_buffer_3d: wgpu::Buffer,
    frame: Option<Frame>,
}

impl Render {
    pub(super) fn init(window: Window) -> Self {
        let size = window.inner_size();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance
            .create_surface(window)
            .expect("Failed to create surface");
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::None,
            force_fallback_adapter: false,
            compatible_surface: Some(&surface),
            apply_limit_buckets: false,
        }))
            .expect("Failed to create adapter");

        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
                .expect("Failed to create device");

        let surface_config = surface
            .get_default_config(&adapter, size.width, size.height)
            .expect("Failed to get surface configuration");

        surface.configure(&device, &surface_config);

        let (global_bind_layout, render_pipeline) = make_render_pipeline(&device, surface_config.format);

        let camera_buffer_3d = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: buffer_size::<Mat4>().get(),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let global_bind_group_3d = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &global_bind_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &camera_buffer_3d,
                        offset: 0,
                        size: None,
                    }),
                }
            ],
        });

        Self {
            surface,
            device,
            queue,
            surface_config,
            pipeline_3d: render_pipeline,
            global_bind_group_3d,
            camera_buffer_3d,
            frame: None,
        }
    }

    /// returns false if frame skipped
    pub(super) fn begin_frame(&mut self) -> bool {
        use wgpu::CurrentSurfaceTexture::*;
        let surface_texture = match self.surface.get_current_texture() {
            Success(texture) | Suboptimal(texture) => texture,
            Outdated => {
                self.surface.configure(&self.device, &self.surface_config);
                return false;
            }
            Timeout => {
                return false;
            }
            Occluded => {
                return false;
            }
            Validation => {
                return false;
            }
            Lost => panic!("device LOST!"),
        };

        let view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let mut pass = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::GREEN),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            })
            .forget_lifetime();

        self.frame = Some(Frame {
            surface_texture,
            encoder,
            pass,
        });

        true
    }

    pub(super) fn end_frame(&mut self) {
        let Some(frame) = self.frame.take() else {
            return;
        };

        let Frame {
            surface_texture,
            encoder,
            pass,
        } = frame;

        drop(pass);

        let buffer = encoder.finish();
        self.queue.submit([buffer]);
        self.queue.present(surface_texture);
    }

    pub(super) fn set_3d_camera(&mut self, matrix: Mat4) {
        self.queue.write_buffer(&self.camera_buffer_3d, 0, bytemuck::bytes_of(&matrix))
    }

    pub(super) fn begin_3d(&mut self) {
        let Some(frame) = &mut self.frame else {
            return;
        };
        let pass = &mut frame.pass;

        pass.set_pipeline(&self.pipeline_3d);
        pass.set_bind_group(0, &self.global_bind_group_3d, &[]);
        pass.draw(0..6, 0..1);
    }

    pub(super) fn resize(&mut self, size: UVec2) {
        if size.x == 0 || size.y == 0 {
            warn!("surface can't have zero width or height");
            return;
        }
        self.surface_config.width = size.x;
        self.surface_config.height = size.y;
        self.surface.configure(&self.device, &self.surface_config);
    }
}

fn make_render_pipeline(device: &wgpu::Device, texture_format: wgpu::TextureFormat) -> (wgpu::BindGroupLayout, wgpu::RenderPipeline) {
    let vertex_module = device.create_shader_module(include_wgsl!("3d_vert.wgsl"));
    let fragment_module = device.create_shader_module(include_wgsl!("3d_frag.wgsl"));

    let camera_bind_group = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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
            }
        ],
    });

    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(&camera_bind_group)],
        immediate_size: 0,
    });

    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &vertex_module,
            entry_point: None,
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &fragment_module,
            entry_point: None,
            compilation_options: Default::default(),
            targets: &[
                Some(wgpu::ColorTargetState {
                    format: texture_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })
            ],
        }),
        multiview_mask: None,
        cache: None,
    });

    (camera_bind_group, pipeline)
}