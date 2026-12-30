use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;
use crate::effects::FxVertex;
use crate::rig::{Prim, Uniforms};

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct ScreenUniform {
    size: [f32; 2],
    _pad: [f32; 2],
}

pub struct GpuRenderer {
    cat_pipeline: wgpu::RenderPipeline,
    cat_bgl: wgpu::BindGroupLayout,
    fx_pipeline: wgpu::RenderPipeline,
    fx_bgl: wgpu::BindGroupLayout,
    cat_uniform_buf: wgpu::Buffer,
    cat_prim_buf: wgpu::Buffer,
    cat_bind_group: wgpu::BindGroup,
    fx_uniform_buf: wgpu::Buffer,
    fx_bind_group: wgpu::BindGroup,
    #[allow(dead_code)]
    pub format: wgpu::TextureFormat,
}

impl GpuRenderer {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let cat_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cat.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/cat.wgsl").into()),
        });
        let fx_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fx.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/fx.wgsl").into()),
        });

        let cat_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cat-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let cat_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cat-layout"),
            bind_group_layouts: &[&cat_bgl],
            push_constant_ranges: &[],
        });

        let blend_premul = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        let cat_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("cat-pipeline"),
            layout: Some(&cat_layout),
            vertex: wgpu::VertexState {
                module: &cat_shader,
                entry_point: Some("vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &cat_shader,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: blend_premul,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let fx_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fx-bgl"),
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
        let fx_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fx-layout"),
            bind_group_layouts: &[&fx_bgl],
            push_constant_ranges: &[],
        });
        let fx_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("fx-pipeline"),
            layout: Some(&fx_layout),
            vertex: wgpu::VertexState {
                module: &fx_shader,
                entry_point: Some("vs"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<FxVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &fx_shader,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: blend_premul,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let cat_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cat-uniforms"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let cat_prim_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cat-prims"),
            size: (std::mem::size_of::<Prim>() * 100) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let cat_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cat-bg"),
            layout: &cat_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: cat_uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: cat_prim_buf.as_entire_binding(),
                },
            ],
        });

        let fx_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fx-uniforms"),
            size: std::mem::size_of::<ScreenUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let fx_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("fx-bg"),
            layout: &fx_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: fx_uniform_buf.as_entire_binding(),
            }],
        });

        Self {
            cat_pipeline,
            cat_bgl,
            fx_pipeline,
            fx_bgl,
            cat_uniform_buf,
            cat_prim_buf,
            cat_bind_group,
            fx_uniform_buf,
            fx_bind_group,
            format,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_frame(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        uniforms: &Uniforms,
        prims: &[Prim],
        fx_verts: &[FxVertex],
    ) {
        let _ = (&self.cat_bgl, &self.fx_bgl);
        queue.write_buffer(&self.cat_uniform_buf, 0, bytemuck::bytes_of(uniforms));
        let mut padded = [Prim::default(); 100];
        let count = prims.len().min(100);
        padded[..count].copy_from_slice(&prims[..count]);
        queue.write_buffer(&self.cat_prim_buf, 0, bytemuck::cast_slice(&padded[..count.max(1)]));

        let su = ScreenUniform {
            size: [width as f32, height as f32],
            _pad: [0.0, 0.0],
        };
        queue.write_buffer(&self.fx_uniform_buf, 0, bytemuck::bytes_of(&su));

        let fx_vbuf = if !fx_verts.is_empty() {
            Some(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("fx-vbuf"),
                contents: bytemuck::cast_slice(fx_verts),
                usage: wgpu::BufferUsages::VERTEX,
            }))
        } else {
            None
        };

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("cat-frame"),
        });
        {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cat-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            if uniforms.screen[2] > 0.01 && count > 0 {
                rp.set_pipeline(&self.cat_pipeline);
                rp.set_bind_group(0, &self.cat_bind_group, &[]);
                rp.draw(0..6, 0..1);
            }
            if let Some(vb) = &fx_vbuf {
                rp.set_pipeline(&self.fx_pipeline);
                rp.set_bind_group(0, &self.fx_bind_group, &[]);
                rp.set_vertex_buffer(0, vb.slice(..));
                rp.draw(0..fx_verts.len() as u32, 0..1);
            }
        }
        queue.submit(Some(encoder.finish()));
    }
}

type Job = (Uniforms, Vec<Prim>, Vec<FxVertex>, u32, u32);

/// Draws characters into pictures instead of a window: the settings, and `--render-test`.
/// It works on a thread of its own, because OpenGL allows one context per thread and the settings window has that one.
pub struct Offscreen {
    jobs: std::sync::mpsc::Sender<Job>,
    done: std::sync::mpsc::Receiver<Result<Vec<u8>, String>>,
}

impl Offscreen {
    pub fn new() -> Result<Self, String> {
        let (jobs, todo) = std::sync::mpsc::channel::<Job>();
        let (tx, done) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut gpu = match OffscreenGpu::new() {
                Ok(g) => g,
                Err(e) => {
                    let _ = tx.send(Err(e));
                    return;
                }
            };
            let _ = tx.send(Ok(Vec::new()));
            while let Ok((u, prims, fx, w, h)) = todo.recv() {
                if tx.send(gpu.render(&u, &prims, &fx, w, h)).is_err() {
                    break;
                }
            }
        });
        done.recv().map_err(|_| "The graphics driver stopped".to_string())??;
        Ok(Self { jobs, done })
    }

    /// RGBA with premultiplied alpha, top row first.
    pub fn render(&mut self, u: &Uniforms, prims: &[Prim], fx: &[FxVertex], w: u32, h: u32) -> Result<Vec<u8>, String> {
        let gone = "The graphics driver stopped";
        self.jobs.send((*u, prims.to_vec(), fx.to_vec(), w, h)).map_err(|_| gone)?;
        self.done.recv().map_err(|_| gone)?
    }
}

struct OffscreenGpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: GpuRenderer,
    target: Option<Target>,
}

struct Target {
    w: u32,
    h: u32,
    row: u32, // bytes, rounded up as the GPU wants it
    tex: wgpu::Texture,
    buf: wgpu::Buffer,
}

impl OffscreenGpu {
    fn new() -> Result<Self, String> {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
            compatible_surface: None,
        }))
        .ok_or("No GPU adapter found")?;
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("offscreen-dev"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: Default::default(),
            },
            None,
        ))
        .map_err(|e| format!("request_device failed: {}", e))?;
        let renderer = GpuRenderer::new(&device, wgpu::TextureFormat::Rgba8Unorm);
        Ok(Self { device, queue, renderer, target: None })
    }

    fn render(&mut self, u: &Uniforms, prims: &[Prim], fx: &[FxVertex], w: u32, h: u32) -> Result<Vec<u8>, String> {
        if self.target.as_ref().map_or(true, |t| (t.w, t.h) != (w, h)) {
            let row = (w * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
            self.target = Some(Target {
                w,
                h,
                row,
                tex: self.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("offscreen-tex"),
                    size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                }),
                buf: self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("readback"),
                    size: (row * h) as u64,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                }),
            });
        }
        let t = self.target.as_ref().unwrap();
        let view = t.tex.create_view(&Default::default());
        self.renderer.render_frame(&self.device, &self.queue, &view, w, h, u, prims, fx);
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            t.tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &t.buf,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(t.row), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit(Some(enc.finish()));
        let slice = t.buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for line in slice.get_mapped_range().chunks(t.row as usize) {
            out.extend_from_slice(&line[..(w * 4) as usize]);
        }
        t.buf.unmap();
        Ok(out)
    }
}

/// Offscreen render of a posed character to an RGBA PNG (used by `--render-test`).
pub fn render_test_png(path: &str, style: &crate::style::Style) -> Result<(), String> {
    let scale = 2.0_f32;
    let w = (crate::rig::CANVAS_W * scale) as u32;
    let h = (crate::rig::CANVAS_H * scale) as u32;
    let mut anim = crate::pose::Animator::default();
    anim.heading = -2.2;
    anim.snap();
    let mut rig = crate::rig::build_rig(&anim.pose, style, anim.heading, anim.eyes(), -1.0, 0.4, 1.0, 0.0);
    rig.u.view[0] = scale;
    rig.u.view[1] = h as f32;
    rig.u.quad = [0.0, 0.0, w as f32, h as f32];
    rig.u.screen = [w as f32, h as f32, 1.0, 0.0];
    let img = Offscreen::new()?.render(&rig.u, &rig.prims, &[], w, h)?;
    image::save_buffer(path, &img, w, h, image::ColorType::Rgba8).map_err(|e| e.to_string())
}
