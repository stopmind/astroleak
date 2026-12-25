use glam::UVec2;
use log::warn;
use wgpu::util::DeviceExt;
use winit::window::Window;
use crate::render::Texture;
use crate::render::texture::{create_texture_bind_group_layout, make_texture_descriptor};

pub struct Frame {
    surface_texture: wgpu::SurfaceTexture,
    encoder: wgpu::CommandEncoder,
    pass: wgpu::RenderPass<'static>,
}

impl Frame {
    pub fn encoder(&self) -> &wgpu::CommandEncoder {
        &self.encoder
    }

    pub fn pass_mut(&mut self) -> &mut wgpu::RenderPass<'static> {
        &mut self.pass
    }
}

pub struct RenderBackend {
    device: wgpu::Device,
    queue: wgpu::Queue,

    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    pub(super) texture_bind_group_layout: wgpu::BindGroupLayout,
    pub(super) empty_texture: Texture,
    pub(super) sampler: wgpu::Sampler,

    frame: Option<Frame>,
}

impl RenderBackend {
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

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_features: wgpu::Features::MAPPABLE_PRIMARY_BUFFERS,
            ..Default::default()
        }))
        .expect("Failed to create device");

        let texture_bind_group_layout = create_texture_bind_group_layout(&device);

        let empty_texture = {
            let inner = device.create_texture_with_data(
                &queue,
                &make_texture_descriptor(UVec2::ONE),
                wgpu::util::TextureDataOrder::LayerMajor,
                &[0xFF, 0xFF, 0xFF, 0xFF],
            );
            Texture::from_inner(&device, &texture_bind_group_layout, inner)
        };

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: None,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });

        let surface_config = surface
            .get_default_config(&adapter, size.width, size.height)
            .expect("Failed to get surface configuration");

        surface.configure(&device, &surface_config);

        Self {
            surface,
            device,
            queue,
            surface_config,
            texture_bind_group_layout,
            empty_texture,
            sampler,
            frame: None,
        }
    }

    pub(super) fn create_render_pipeline(
        &self,
        layout: &wgpu::PipelineLayout,
        cull_faces: bool,
        vertex_module: &wgpu::ShaderModule,
        fragment_module: &wgpu::ShaderModule,
        vertex_buffers: &[Option<wgpu::VertexBufferLayout>],
    ) -> wgpu::RenderPipeline {
        self.device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: vertex_module,
                    entry_point: None,
                    compilation_options: Default::default(),
                    buffers: vertex_buffers,
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    strip_index_format: None,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: cull_faces.then_some(wgpu::Face::Back),
                    unclipped_depth: false,
                    polygon_mode: wgpu::PolygonMode::Fill,
                    conservative: false,
                },
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: fragment_module,
                    entry_point: None,
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: self.surface_config.format,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
    }

    pub fn create_texture(&self, size: UVec2) -> Texture {
        let inner = self.device.create_texture(&make_texture_descriptor(size));
        Texture::from_inner(&self.device, &self.texture_bind_group_layout, inner)
    }

    /// returns false if frame skipped
    pub(super) fn begin_frame(&mut self) -> Option<&mut Frame> {
        use wgpu::CurrentSurfaceTexture::*;
        let surface_texture = match self.surface.get_current_texture() {
            Success(texture) | Suboptimal(texture) => texture,
            Outdated => {
                self.surface.configure(&self.device, &self.surface_config);
                return None;
            }
            Timeout => {
                return None;
            }
            Occluded => {
                return None;
            }
            Validation => {
                return None;
            }
            Lost => panic!("device LOST!"),
        };

        let view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let pass = encoder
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

        self.frame.as_mut()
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

    pub(super) fn resize(&mut self, size: UVec2) {
        if size.x == 0 || size.y == 0 {
            warn!("surface can't have zero width or height");
            return;
        }
        self.surface_config.width = size.x;
        self.surface_config.height = size.y;
        self.surface.configure(&self.device, &self.surface_config);
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    pub fn frame_mut(&mut self) -> Option<&mut Frame> {
        self.frame.as_mut()
    }
}
