//! The window's picture, drawn by the GPU in two passes (shaders/*.wgsl):
//! 1. compose: the PPU's palette indices become colors, laid out in the frame the way
//!    src/video_geometry.c lays them out, with the settings panel on top, at 1 texel per NES pixel;
//! 2. present: that frame scaled onto the window with square pixels.
//! Pass 2 is where a shader chain goes; pass 1 is where palette work and the remaster's layers go.
use std::sync::Arc;

use winit::window::Window;

use crate::ffi::{self, VideoPiece, SCREEN_H, SCREEN_W};

pub const MAX_FRAME_W: u32 = 864; // kFrameMaxWidth

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Instance {
    dst: [f32; 4],
    src: [f32; 4],
}

/// What the remastered layout needs from the window for one frame (src/layout.rs).
pub struct Remaster<'a> {
    pub quads: Vec<crate::ui::Quad>, // back to front (src/ui.rs)
    pub sprites: &'a [u8],           // 112 x 112 RGBA: what the game draws over the picture
    pub exits_ink: &'a [u8],         // EXITS_W x EXITS_H RGBA: the exits map, inked
}

pub const EXITS_W: u32 = 0xBB - 0x86;
pub const EXITS_H: u32 = 0xE5 - 0xB4;

struct Tex {
    bind: wgpu::BindGroup,
}

/// The remastered layout's drawing: textured rectangles in the window's pixels (shaders/quad.wgsl).
struct Quads {
    pipeline: wgpu::RenderPipeline,
    window_uniform: wgpu::Buffer,
    window_bind: wgpu::BindGroup,
    texture_layout: wgpu::BindGroupLayout,
    instances: wgpu::Buffer,
    composed: Tex,
    sprites: wgpu::Texture,
    sprites_tex: Tex,
    paintings: std::collections::HashMap<u8, Tex>,
    layers: std::collections::HashMap<u8, Vec<Tex>>,
    exits: wgpu::Texture,
    exits_tex: Tex,
    ui: std::collections::HashMap<crate::ui::UiImg, Tex>,
    atlas: Option<Tex>,
    white: Tex,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct QuadInstance {
    dst: [f32; 4],
    src: [f32; 4],
    tint: [f32; 4],
}

const MAX_QUADS: usize = 4096;

/// The built-in filters (shaders/present.wgsl's modes).
pub const BUILTIN_NEAREST: u32 = 0;
pub const BUILTIN_SHARP: u32 = 1;
pub const BUILTIN_CRT: u32 = 2;
pub const BUILTIN_LCD: u32 = 3;

enum Look {
    Builtin(u32),
    Preset(Box<librashader::runtime::wgpu::FilterChain>),
}

struct Shaded {
    width: u32,
    height: u32,
    view: wgpu::TextureView,
    bind: wgpu::BindGroup,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct LookUniform {
    used: [f32; 2],
    source: [f32; 2],
    output: [f32; 2],
    mode: u32,
    _pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FrameUniform {
    size: [f32; 2],
    _pad: [f32; 2],
}

/// Where the frame goes in the window, in the window's pixels.
#[derive(Clone, Copy, Debug)]
pub struct Viewport {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
}

/// A picture of the window's frame, as RGB rows.
pub struct Shot {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

pub struct Panel<'a> {
    pub pixels: &'a [u8], // RGBA
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
}

pub struct Gpu {
    instance: wgpu::Instance,
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    view_format: wgpu::TextureFormat,
    picture: wgpu::Texture,
    palette: wgpu::Texture,
    panel: wgpu::Texture,
    composed: wgpu::Texture,
    composed_view: wgpu::TextureView,
    uniform: wgpu::Buffer,
    instances: wgpu::Buffer,
    compose_pipeline: wgpu::RenderPipeline,
    compose_bind: wgpu::BindGroup,
    present_pipeline: wgpu::RenderPipeline,
    present_bind: wgpu::BindGroup,
    present_uniform: wgpu::Buffer,
    present_layout: wgpu::BindGroupLayout,
    nearest: wgpu::Sampler,
    linear: wgpu::Sampler,
    shaded_uniform: wgpu::Buffer,
    look: Look,
    // For a RetroArch preset: the frame at exactly its own size (librashader takes a whole texture),
    // and the preset's output at the viewport's size, with what copies it onto the window.
    source: Option<(u32, wgpu::Texture)>,
    shaded: Option<Shaded>,
    frame_count: usize,
    palette_uploaded: bool,
    quads: Quads,
}

const PANEL_MAX_W: u32 = 256;
const PANEL_MAX_H: u32 = 240;

impl Gpu {
    pub fn new(window: Arc<Window>) -> Result<Gpu, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("dejavu"),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps.formats[0];
        // The palette's colors are already what the screen should show (sRGB bytes), so the view
        // the frame is drawn through mustn't convert them again.
        let view_format = format.remove_srgb_suffix();
        let present_mode = [wgpu::PresentMode::Mailbox, wgpu::PresentMode::Immediate]
            .into_iter()
            .find(|m| caps.present_modes.contains(m))
            .unwrap_or(wgpu::PresentMode::Fifo);
        let size = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            view_formats: if view_format != format { vec![view_format] } else { vec![] },
            alpha_mode: caps.alpha_modes[0],
            width: size.width.max(1),
            height: size.height.max(1),
            desired_maximum_frame_latency: 2,
            present_mode,
            ..surface.get_default_config(&adapter, size.width.max(1), size.height.max(1)).unwrap()
        };
        surface.configure(&device, &config);

        let texture = |label, width, height, format, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let copy_dst = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
        let picture = texture("picture", SCREEN_W as u32, SCREEN_H as u32, wgpu::TextureFormat::R16Uint, copy_dst);
        let palette = texture("palette", ffi::PPU_COLORS as u32, 1, wgpu::TextureFormat::Rgba8Unorm, copy_dst);
        let panel = texture("panel", PANEL_MAX_W, PANEL_MAX_H, wgpu::TextureFormat::Rgba8Unorm, copy_dst);
        let composed = texture(
            "composed",
            MAX_FRAME_W,
            SCREEN_H as u32,
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        );
        let composed_view = composed.create_view(&Default::default());

        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame"),
            size: std::mem::size_of::<FrameUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pieces"),
            size: (std::mem::size_of::<Instance>() * 8) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // Pass 1.
        let compose_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("compose"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/compose.wgsl").into()),
        });
        let tex_entry = |binding, sample_type| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let compose_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("compose"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                tex_entry(1, wgpu::TextureSampleType::Uint),
                tex_entry(2, wgpu::TextureSampleType::Float { filterable: false }),
                tex_entry(3, wgpu::TextureSampleType::Float { filterable: false }),
            ],
        });
        let compose_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("compose"),
            layout: &compose_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&picture.create_view(&Default::default())),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&palette.create_view(&Default::default())),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&panel.create_view(&Default::default())),
                },
            ],
        });
        let compose_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("compose"),
            layout: Some(&device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("compose"),
                bind_group_layouts: &[Some(&compose_layout)],
                ..Default::default()
            })),
            vertex: wgpu::VertexState {
                module: &compose_shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &compose_shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::TextureFormat::Rgba8Unorm.into())],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        // Pass 2.
        let present_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("present"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/present.wgsl").into()),
        });
        let present_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("present"),
            entries: &[
                tex_entry(0, wgpu::TextureSampleType::Float { filterable: true }),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let linear = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("linear"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let nearest = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("nearest"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let present_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("used"),
            size: std::mem::size_of::<LookUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shaded_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shaded look"),
            size: std::mem::size_of::<LookUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let present_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("present"),
            layout: &present_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&composed_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&nearest) },
                wgpu::BindGroupEntry { binding: 2, resource: present_uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&linear) },
            ],
        });
        let present_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("present"),
            layout: Some(&device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("present"),
                bind_group_layouts: &[Some(&present_layout)],
                ..Default::default()
            })),
            vertex: wgpu::VertexState {
                module: &present_shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &present_shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(view_format.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        let quads = {
            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("quad"),
                source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/quad.wgsl").into()),
            });
            let window_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("quad window"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });
            let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("quad texture"),
                entries: &[
                    tex_entry(0, wgpu::TextureSampleType::Float { filterable: true }),
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });
            let window_uniform = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("quad window"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let window_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("quad window"),
                layout: &window_layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: window_uniform.as_entire_binding() }],
            });
            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("quad"),
                layout: Some(&device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("quad"),
                    bind_group_layouts: &[Some(&window_layout), Some(&texture_layout)],
                    ..Default::default()
                })),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<QuadInstance>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4],
                    })],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: view_format,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            });
            let instances = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("quads"),
                size: (std::mem::size_of::<QuadInstance>() * MAX_QUADS) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bind_texture = |view: &wgpu::TextureView, sampler: &wgpu::Sampler| Tex {
                bind: device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("quad texture"),
                    layout: &texture_layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
                    ],
                }),
            };
            let composed_tex = bind_texture(&composed_view, &nearest);
            let sprites = texture(
                "sprites",
                crate::layout::PICTURE.2 as u32,
                crate::layout::PICTURE.3 as u32,
                wgpu::TextureFormat::Rgba8Unorm,
                copy_dst,
            );
            let sprites_tex = bind_texture(&sprites.create_view(&Default::default()), &nearest);
            let exits = texture("exits", EXITS_W, EXITS_H, wgpu::TextureFormat::Rgba8Unorm, copy_dst);
            let exits_tex = bind_texture(&exits.create_view(&Default::default()), &nearest);
            let white_texture = texture("white", 1, 1, wgpu::TextureFormat::Rgba8Unorm, copy_dst);
            queue.write_texture(
                white_texture.as_image_copy(),
                &[255, 255, 255, 255],
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4), rows_per_image: None },
                wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            );
            let white = bind_texture(&white_texture.create_view(&Default::default()), &nearest);
            Quads {
                pipeline,
                window_uniform,
                window_bind,
                texture_layout,
                instances,
                composed: composed_tex,
                sprites,
                sprites_tex,
                paintings: Default::default(),
                layers: Default::default(),
                exits,
                exits_tex,
                ui: Default::default(),
                atlas: None,
                white,
            }
        };

        Ok(Gpu {
            instance,
            window,
            surface,
            device,
            queue,
            config,
            view_format,
            picture,
            palette,
            panel,
            composed,
            composed_view,
            uniform,
            instances,
            compose_pipeline,
            compose_bind,
            present_pipeline,
            present_bind,
            present_uniform,
            present_layout,
            nearest,
            linear,
            shaded_uniform,
            look: Look::Builtin(BUILTIN_SHARP),
            source: None,
            shaded: None,
            frame_count: 0,
            palette_uploaded: false,
            quads,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
        }
    }

    fn upload_image(&self, image: &crate::art::Image) -> Tex {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("painting"),
            size: wgpu::Extent3d { width: image.width, height: image.height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            texture.as_image_copy(),
            &image.rgba,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(image.width * 4), rows_per_image: None },
            wgpu::Extent3d { width: image.width, height: image.height, depth_or_array_layers: 1 },
        );
        let view = texture.create_view(&Default::default());
        Tex {
            bind: self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("painting"),
                layout: &self.quads.texture_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.linear) },
                ],
            }),
        }
    }

    /// A scene's painting (src/art.rs), kept on the GPU for the remastered layout.
    pub fn add_painting(&mut self, scene: u8, image: &crate::art::Image) {
        let tex = self.upload_image(image);
        self.quads.paintings.insert(scene, tex);
    }

    pub fn add_ui(&mut self, which: crate::ui::UiImg, image: &crate::art::Image) {
        let tex = self.upload_image(image);
        self.quads.ui.insert(which, tex);
    }

    pub fn set_atlas(&mut self, image: &crate::art::Image) {
        let tex = self.upload_image(image);
        self.quads.atlas = Some(tex);
    }

    pub fn add_layer(&mut self, scene: u8, image: &crate::art::Image) {
        let tex = self.upload_image(image);
        self.quads.layers.entry(scene).or_default().push(tex);
    }

    pub fn set_builtin(&mut self, mode: u32) {
        self.look = Look::Builtin(mode);
    }

    /// A RetroArch slang preset (.slangp), through librashader.
    pub fn load_preset(&mut self, path: &std::path::Path) -> Result<(), String> {
        let chain = librashader::runtime::wgpu::FilterChain::load_from_path(
            path,
            librashader::presets::ShaderFeatures::NONE,
            &self.device,
            &self.queue,
            None,
        )
        .map_err(|e| e.to_string())?;
        self.look = Look::Preset(Box::new(chain));
        Ok(())
    }

    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    fn upload_palette(&mut self) {
        let rgb = unsafe { std::slice::from_raw_parts(ffi::dv_palette_rgb(), ffi::PPU_COLORS) };
        let rgba: Vec<u8> = rgb
            .iter()
            .flat_map(|&c| [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255])
            .collect();
        self.queue.write_texture(
            self.palette.as_image_copy(),
            &rgba,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(ffi::PPU_COLORS as u32 * 4), rows_per_image: None },
            wgpu::Extent3d { width: ffi::PPU_COLORS as u32, height: 1, depth_or_array_layers: 1 },
        );
        self.palette_uploaded = true;
    }

    /// Draws a frame: the game's picture (indices) in its pieces, the panel if any, into a frame
    /// frame_width wide, shown at `viewport`. Returns false if there was nothing to draw into.
    pub fn draw(
        &mut self,
        frame_width: i32,
        pieces: &[VideoPiece],
        panel: Option<Panel>,
        viewport: Viewport,
        capture: bool,
        remaster: Option<&Remaster>,
    ) -> Option<Shot> {
        if !self.palette_uploaded {
            self.upload_palette();
        }
        let indices = unsafe { std::slice::from_raw_parts(ffi::dv_picture_indexed(), SCREEN_W * SCREEN_H) };
        self.queue.write_texture(
            self.picture.as_image_copy(),
            bytemuck::cast_slice(indices),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SCREEN_W as u32 * 2), rows_per_image: None },
            wgpu::Extent3d { width: SCREEN_W as u32, height: SCREEN_H as u32, depth_or_array_layers: 1 },
        );
        let mut list: Vec<Instance> = pieces
            .iter()
            .map(|p| Instance {
                dst: [p.x as f32, p.y as f32, p.width as f32, p.height as f32],
                src: [p.src_x as f32, p.src_y as f32, 0.0, 0.0],
            })
            .collect();
        if let Some(panel) = &panel {
            self.queue.write_texture(
                self.panel.as_image_copy(),
                panel.pixels,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(panel.width * 4), rows_per_image: None },
                wgpu::Extent3d { width: panel.width, height: panel.height, depth_or_array_layers: 1 },
            );
            list.push(Instance {
                dst: [panel.x as f32, panel.y as f32, panel.width as f32, panel.height as f32],
                src: [0.0, 0.0, 1.0, 0.0],
            });
        }
        self.queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&list));
        self.queue.write_buffer(
            &self.uniform,
            0,
            bytemuck::bytes_of(&FrameUniform { size: [frame_width as f32, SCREEN_H as f32], _pad: [0.0; 2] }),
        );

        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) => t,
            wgpu::CurrentSurfaceTexture::Suboptimal(t) => {
                drop(t);
                self.surface.configure(&self.device, &self.config);
                return None;
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.config);
                return None;
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                if let Ok(surface) = self.instance.create_surface(self.window.clone()) {
                    self.surface = surface;
                    self.surface.configure(&self.device, &self.config);
                }
                return None;
            }
            _ => return None,
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.view_format),
            ..Default::default()
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("compose"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.composed_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_viewport(0.0, 0.0, frame_width as f32, SCREEN_H as f32, 0.0, 1.0);
            pass.set_pipeline(&self.compose_pipeline);
            pass.set_bind_group(0, &self.compose_bind, &[]);
            pass.set_vertex_buffer(0, self.instances.slice(..));
            pass.draw(0..4, 0..list.len() as u32);
        }
        let (w, h) = (self.config.width as f32, self.config.height as f32);
        // The viewport may reach past the window when it's being dragged smaller; wgpu wants it inside.
        let vx = viewport.x.max(0.0);
        let vy = viewport.y.max(0.0);
        let vw = (frame_width as f32 * viewport.scale).min(w - vx).floor();
        let vh = (SCREEN_H as f32 * viewport.scale).min(h - vy).floor();
        let source = [frame_width as f32, SCREEN_H as f32];
        let mut bind = &self.present_bind;
        let mut mode = match &self.look {
            Look::Builtin(mode) => *mode,
            Look::Preset(_) => BUILTIN_NEAREST,
        };
        if let (Look::Preset(chain), true) = (&mut self.look, vw >= 1.0 && vh >= 1.0) {
            // The frame at its own size, for the preset to read whole.
            let fw = frame_width as u32;
            if self.source.as_ref().map(|s| s.0) != Some(fw) {
                let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("preset source"),
                    size: wgpu::Extent3d { width: fw, height: SCREEN_H as u32, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                });
                self.source = Some((fw, texture));
            }
            let (vw_u, vh_u) = (vw as u32, vh as u32);
            if self.shaded.as_ref().map(|s| (s.width, s.height)) != Some((vw_u, vh_u)) {
                let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("preset output"),
                    size: wgpu::Extent3d { width: vw_u, height: vh_u, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                });
                let view = texture.create_view(&Default::default());
                let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("shaded"),
                    layout: &self.present_layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.nearest) },
                        wgpu::BindGroupEntry { binding: 2, resource: self.shaded_uniform.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.linear) },
                    ],
                });
                self.shaded = Some(Shaded { width: vw_u, height: vh_u, view, bind });
            }
            let input = &self.source.as_ref().unwrap().1;
            encoder.copy_texture_to_texture(
                self.composed.as_image_copy(),
                input.as_image_copy(),
                wgpu::Extent3d { width: fw, height: SCREEN_H as u32, depth_or_array_layers: 1 },
            );
            let shaded = self.shaded.as_ref().unwrap();
            let output = librashader::runtime::wgpu::WgpuOutputView::new_from_raw(
                &shaded.view,
                librashader::runtime::Size::new(vw_u, vh_u),
                wgpu::TextureFormat::Rgba8Unorm,
            );
            let target = librashader::runtime::Viewport { x: 0.0, y: 0.0, mvp: None, output, size: librashader::runtime::Size::new(vw_u, vh_u) };
            self.frame_count += 1;
            match chain.frame(input, &target, &mut encoder, self.frame_count, None) {
                Ok(()) => {
                    let copy = LookUniform { used: [1.0, 1.0], source: [vw, vh], output: [vw, vh], mode: BUILTIN_NEAREST, _pad: 0 };
                    self.queue.write_buffer(&self.shaded_uniform, 0, bytemuck::bytes_of(&copy));
                    bind = &shaded.bind;
                }
                Err(e) => {
                    eprintln!("dejavu: the shader preset failed, back to sharp: {e}");
                    mode = BUILTIN_SHARP;
                    self.look = Look::Builtin(BUILTIN_SHARP);
                }
            }
        }
        if let Some(rm) = remaster {
            return self.present_remastered(rm, encoder, frame, &view, capture);
        }
        let look = LookUniform {
            used: [frame_width as f32 / MAX_FRAME_W as f32, 1.0],
            source,
            output: [vw, vh],
            mode,
            _pad: 0,
        };
        self.queue.write_buffer(&self.present_uniform, 0, bytemuck::bytes_of(&look));
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("present"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if vw >= 1.0 && vh >= 1.0 {
                pass.set_viewport(vx, vy, vw, vh, 0.0, 1.0);
                pass.set_pipeline(&self.present_pipeline);
                pass.set_bind_group(0, bind, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        // F12: the same present pass again, into a texture of the viewport's size, which can be read
        // back (a window's own surface often can't): the picture as the window shows it, filter and all.
        let shot = if capture && vw >= 1.0 && vh >= 1.0 {
            let (sw, sh) = (vw as u32, vh as u32);
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("shot"),
                size: wgpu::Extent3d { width: sw, height: sh, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.view_format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let target = texture.create_view(&Default::default());
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("shot"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&self.present_pipeline);
                pass.set_bind_group(0, bind, &[]);
                pass.draw(0..3, 0..1);
            }
            Some((texture, sw, sh))
        } else {
            None
        };
        self.queue.submit([encoder.finish()]);
        self.window.pre_present_notify();
        self.queue.present(frame);
        let (texture, sw, sh) = shot?;
        let bgra = matches!(self.view_format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb);
        let rgb = self.read_texture(&texture, sw, sh, bgra)?;
        Some(Shot { width: sw, height: sh, rgb })
    }

    /// The remastered layout's present: the painting (or the NES picture, large), the sprites the game
    /// draws over the picture, any painted layers, and the panels, all as rectangles in the window.
    fn present_remastered(
        &mut self,
        rm: &Remaster,
        mut encoder: wgpu::CommandEncoder,
        frame: wgpu::SurfaceTexture,
        view: &wgpu::TextureView,
        capture: bool,
    ) -> Option<Shot> {
        use crate::ui::Tex as T;
        let (w, h) = (self.config.width, self.config.height);
        self.queue.write_buffer(&self.quads.window_uniform, 0, bytemuck::cast_slice(&[w as f32, h as f32, 0.0, 0.0]));
        self.queue.write_texture(
            self.quads.sprites.as_image_copy(),
            rm.sprites,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(112 * 4), rows_per_image: None },
            wgpu::Extent3d { width: 112, height: 112, depth_or_array_layers: 1 },
        );
        self.queue.write_texture(
            self.quads.exits.as_image_copy(),
            rm.exits_ink,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(EXITS_W * 4), rows_per_image: None },
            wgpu::Extent3d { width: EXITS_W, height: EXITS_H, depth_or_array_layers: 1 },
        );
        // Rectangles in order; a run of them from one texture is one draw.
        let list: Vec<&crate::ui::Quad> = rm.quads.iter().take(MAX_QUADS).collect();
        let instances: Vec<QuadInstance> = list.iter().map(|q| QuadInstance { dst: q.dst, src: q.src, tint: q.tint }).collect();
        self.queue.write_buffer(&self.quads.instances, 0, bytemuck::cast_slice(&instances));
        let mut runs: Vec<(T, u32, u32)> = Vec::new();
        for (i, q) in list.iter().enumerate() {
            match runs.last_mut() {
                Some(run) if run.0 == q.tex => run.2 = i as u32 + 1,
                _ => runs.push((q.tex, i as u32, i as u32 + 1)),
            }
        }
        let draws = runs;
        let record = |pass: &mut wgpu::RenderPass, quads: &Quads| {
            pass.set_pipeline(&quads.pipeline);
            pass.set_bind_group(0, &quads.window_bind, &[]);
            pass.set_vertex_buffer(0, quads.instances.slice(..));
            for (tex, from, to) in &draws {
                let bind = match *tex {
                    T::Composed => Some(&quads.composed),
                    T::Sprites => Some(&quads.sprites_tex),
                    T::ExitsInk => Some(&quads.exits_tex),
                    T::Painting(s) => quads.paintings.get(&s),
                    T::Layer(s, l) => quads.layers.get(&s).and_then(|v| v.get(l)),
                    T::Ui(which) => quads.ui.get(&which),
                    T::Atlas => quads.atlas.as_ref(),
                    T::White => Some(&quads.white),
                };
                if let Some(bind) = bind {
                    pass.set_bind_group(1, &bind.bind, &[]);
                    pass.draw(0..4, *from..*to);
                }
            }
        };
        let begin = |encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView| {
            encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("remastered"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            })
            .forget_lifetime()
        };
        {
            let mut pass = begin(&mut encoder, view);
            record(&mut pass, &self.quads);
        }
        let shot = if capture {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("shot"),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.view_format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let target = texture.create_view(&Default::default());
            {
                let mut pass = begin(&mut encoder, &target);
                record(&mut pass, &self.quads);
            }
            Some(texture)
        } else {
            None
        };
        self.queue.submit([encoder.finish()]);
        self.window.pre_present_notify();
        self.queue.present(frame);
        let texture = shot?;
        let bgra = matches!(self.view_format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb);
        let rgb = self.read_texture(&texture, w, h, bgra)?;
        Some(Shot { width: w, height: h, rgb })
    }

    /// A texture's pixels as RGB rows.
    fn read_texture(&self, texture: &wgpu::Texture, width: u32, height: u32, bgra: bool) -> Option<Vec<u8>> {
        let row = (width * 4).div_ceil(256) * 256;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shot"),
            size: (row * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        rx.recv().ok()?.ok()?;
        let data = slice.get_mapped_range().ok()?;
        let mut rgb = Vec::with_capacity((width * height * 3) as usize);
        for y in 0..height {
            let line = &data[(y * row) as usize..];
            for x in 0..width as usize {
                let p = &line[x * 4..x * 4 + 3];
                if bgra {
                    rgb.extend_from_slice(&[p[2], p[1], p[0]]);
                } else {
                    rgb.extend_from_slice(p);
                }
            }
        }
        Some(rgb)
    }
}
