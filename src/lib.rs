use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{HtmlCanvasElement, Window};

use wgpu::util::DeviceExt;
use bytemuck::{Pod, Zeroable};

const EARTH_RADIUS_M: f64 = 6378137.0; // meters
const MAX_LAT: f64 = 85.05112878; // Web Mercator clamp
const WORLD_HALF_EXTENT: f64 = std::f64::consts::PI * EARTH_RADIUS_M; // ~20037508.34

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CameraUniform {
    center: [f32; 2],      // Mercator meters
    scale: f32,            // pixels per meter
    _pad0: f32,            // padding to 16-byte alignment
    canvas_size: [f32; 2], // pixels
    _pad1: [f32; 2],       // padding to 32-byte struct size
}

#[wasm_bindgen]
pub struct MapApp {
    instance: wgpu::Instance,
    device: wgpu::Device,
    queue: wgpu::Queue,
    canvas: HtmlCanvasElement,
    format: wgpu::TextureFormat,
    alpha_mode: wgpu::CompositeAlphaMode,
    config: wgpu::SurfaceConfiguration,

    pipeline: wgpu::RenderPipeline,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,

    vertex_buffer: wgpu::Buffer,
    num_vertices: u32,
    pos_buf: Option<wgpu::Buffer>,
    color_buf: Option<wgpu::Buffer>,

    // CPU-side dataset for indexing/culling
    positions_cpu: Vec<[f32; 2]>,
    colors_cpu: Vec<[f32; 3]>,

    // camera state
    center_merc: [f32; 2],
    zoom_scale: f32, // multiplicative
    base_scale: f32, // computed from canvas width vs world extent
    canvas_size: [f32; 2],

    // keep animation closure alive
    anim_closure: Option<Closure<dyn FnMut()>>, 
    // debug state
    last_logged_vertices: u32,
}

fn window() -> Window {
    web_sys::window().expect("no global `window` exists")
}

fn canvas_by_id(id: &str) -> HtmlCanvasElement {
    let document = window().document().expect("should have a document on window");
    let element = document
        .get_element_by_id(id)
        .expect("canvas element not found");
    element.dyn_into::<HtmlCanvasElement>().expect("element is not a canvas")
}

fn set_canvas_resolution(canvas: &HtmlCanvasElement) -> (u32, u32) {
    let dpr = window().device_pixel_ratio() as f64;
    let width = canvas.client_width() as f64;
    let height = canvas.client_height() as f64;
    let rw = (width * dpr).round() as u32;
    let rh = (height * dpr).round() as u32;
    canvas.set_width(rw);
    canvas.set_height(rh);
    (rw, rh)
}

fn create_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
) -> (wgpu::RenderPipeline, wgpu::BindGroupLayout) {
    let shader_src = r#"
struct Camera {
    center: vec2<f32>,
    scale: f32,
    _pad0: f32,
    canvas_size: vec2<f32>,
    _pad1: vec2<f32>,
};

@group(0) @binding(0)
var<uniform> camera: Camera;

struct VSOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec3<f32>,
};

@vertex
fn vs_main(@location(0) merc: vec2<f32>, @location(1) color: vec3<f32>) -> VSOut {
    // Map-style transform: screen = center_on_canvas + (merc - center) * scale
    let canvas_center = camera.canvas_size * 0.5;
    let screen = canvas_center + (merc - camera.center) * camera.scale;
    let ndc = vec2<f32>(
        screen.x / camera.canvas_size.x * 2.0 - 1.0,
        1.0 - screen.y / camera.canvas_size.y * 2.0,
    );
    var out: VSOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.color = color;
    return out;
}

@fragment
fn fs_main(in: VSOut) -> @location(0) vec4<f32> {
    return vec4<f32>(in.color, 1.0);
}
"#;

    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("map_shader"),
        source: wgpu::ShaderSource::Wgsl(shader_src.into()),
    });

    let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("camera_bind_group_layout"),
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

    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("pipeline_layout"),
        bind_group_layouts: &[&camera_layout],
        push_constant_ranges: &[],
    });

    let vertex_buffers = [
        // mercator positions
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<[f32; 2]>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x2],
        },
        // colors
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<[f32; 3]>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![1 => Float32x3],
        },
    ];

    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("map_pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: "vs_main",
            buffers: &vertex_buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::LineList,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: "fs_main",
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview: None,
    });

    (pipeline, camera_layout)
}

fn build_grid_vertices() -> (Vec<[f32; 2]>, Vec<[f32; 3]>) {
    // Simple geographic grid: a few parallels and meridians
    let lats = [-60.0_f64, -30.0, 0.0, 30.0, 60.0];
    let lons = [-180.0_f64, -120.0, -60.0, 0.0, 60.0, 120.0, 180.0];

    let mut positions: Vec<[f32; 2]> = Vec::new();
    let mut colors: Vec<[f32; 3]> = Vec::new();

    // horizontal lines (parallels)
    for &lat in &lats {
        let lat_clamped = lat.clamp(-MAX_LAT, MAX_LAT);
        // y = R * ln(tan(pi/4 + lat/2))
        let merc_y = EARTH_RADIUS_M
            * ((std::f64::consts::PI / 4.0 + lat_clamped.to_radians() / 2.0).tan()).ln();

        for w in lons.windows(2) {
            let x0 = EARTH_RADIUS_M * w[0].to_radians();
            let x1 = EARTH_RADIUS_M * w[1].to_radians();
            positions.push([x0 as f32, merc_y as f32]);
            positions.push([x1 as f32, merc_y as f32]);
            colors.push([0.2, 0.7, 0.9]);
            colors.push([0.2, 0.7, 0.9]);
        }
    }

    // vertical lines (meridians)
    let lat_seq: Vec<f64> = (-80..=80).step_by(20).map(|v| v as f64).collect();
    for &lon in &lons {
        for w in lat_seq.windows(2) {
            let y0 = EARTH_RADIUS_M * ((std::f64::consts::PI / 4.0 + w[0].to_radians() / 2.0).tan()).ln();
            let y1 = EARTH_RADIUS_M * ((std::f64::consts::PI / 4.0 + w[1].to_radians() / 2.0).tan()).ln();
            let x = EARTH_RADIUS_M * lon.to_radians();
            positions.push([x as f32, y0 as f32]);
            positions.push([x as f32, y1 as f32]);
            colors.push([0.7, 0.7, 0.7]);
            colors.push([0.7, 0.7, 0.7]);
        }
    }

    (positions, colors)
}

fn compute_base_scale(canvas_width: f32) -> f32 {
    // Fit entire world width into canvas at zoom_scale = 1.0
    let world_width = (WORLD_HALF_EXTENT * 2.0) as f32;
    canvas_width / world_width
}

#[wasm_bindgen]
impl MapApp {
    #[wasm_bindgen]
    pub async fn init(canvas_id: String) -> Result<MapApp, JsValue> {
        console_error_panic_hook::set_once();
        console_log("Initializing MapApp");
        let canvas = canvas_by_id(&canvas_id);
        let (width, height) = set_canvas_resolution(&canvas);

        // WGPU setup
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::GL, // enable WebGL2 fallback if WebGPU limits unsupported
            ..Default::default()
        });
        #[cfg(target_arch = "wasm32")]
        let adapter = request_adapter_web(&instance, &canvas).await?;
        #[cfg(not(target_arch = "wasm32"))]
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: None,
                force_fallback_adapter: false,
            })
            .await
            .ok_or_else(|| JsValue::from_str("Failed to request adapter"))?;

        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("device"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::downlevel_webgl2_defaults(),
                },
                None,
            )
            .await
            .map_err(|e| JsValue::from_str(&format!("request_device error: {e}")))?;

        // Query surface capabilities on web; provide defaults for non-web builds
        #[cfg(target_arch = "wasm32")]
        let (format, alpha_mode) = query_surface_caps_web(&instance, &canvas, &adapter)?;
        #[cfg(not(target_arch = "wasm32"))]
        let (format, alpha_mode) = (
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::CompositeAlphaMode::Opaque,
        );

        let mut config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width,
            height,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        // configure on actual render

        // Pipeline and bind groups
        let (pipeline, camera_layout) = create_pipeline(&device, format);
        console_log(&format!("Pipeline created with format: {:?}", format));
        let camera_uniform = CameraUniform {
            center: [0.0, 0.0],
            scale: compute_base_scale(width as f32),
            _pad0: 0.0,
            canvas_size: [width as f32, height as f32],
            _pad1: [0.0, 0.0],
        };
        let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("camera_uniform_buffer"),
            contents: bytemuck::bytes_of(&camera_uniform),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("camera_bind_group"),
            layout: &camera_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
        });

        // Build sample dataset: simple geographic grid
    let (positions, colors) = build_grid_vertices();
        let pos_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("positions_buffer"),
            contents: bytemuck::cast_slice(&positions),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let color_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("colors_buffer"),
            contents: bytemuck::cast_slice(&colors),
            usage: wgpu::BufferUsages::VERTEX,
        });

        // We interleave buffers by setting both as vertex buffers
        let vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("dummy_vertex_buffer_combined"),
            size: 1,
            usage: wgpu::BufferUsages::VERTEX,
            mapped_at_creation: false,
        });

        let num_vertices = positions.len() as u32;

        let mut app = MapApp {
            instance,
            device,
            queue,
            canvas,
            format,
            alpha_mode,
            config,
            pipeline,
            camera_buffer,
            camera_bind_group,
            vertex_buffer,
            num_vertices,
            pos_buf: Some(pos_buf),
            color_buf: Some(color_buf),
            positions_cpu: positions.clone(),
            colors_cpu: colors.clone(),
            center_merc: [0.0, 0.0],
            zoom_scale: 1.0,
            base_scale: compute_base_scale(width as f32),
            canvas_size: [width as f32, height as f32],
            anim_closure: None,
            last_logged_vertices: 0,
        };

        // Initial frame
        app.render();

        Ok(app)
    }

    fn update_camera_uniform(&self) {
        let uniform = CameraUniform {
            center: self.center_merc,
            scale: self.base_scale * self.zoom_scale,
            _pad0: 0.0,
            canvas_size: self.canvas_size,
            _pad1: [0.0, 0.0],
        };
        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniform));
    }

    #[wasm_bindgen]
    pub fn render(&mut self) {
        #[cfg(target_arch = "wasm32")]
        {
            self.render_on_web();
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            // Non-web target: no rendering
        }
    }

    #[wasm_bindgen]
    pub fn pan_pixels(&mut self, dx: f32, dy: f32) {
        let scale = self.base_scale * self.zoom_scale;
        // Map-style: dragging content by dx dy updates center inversely
        self.center_merc[0] -= dx / scale;
        self.center_merc[1] += dy / scale; // y screen grows downwards
        self.update_camera_uniform();
    }

    #[wasm_bindgen]
    pub fn zoom_by_factor(&mut self, factor: f32) {
        // Scale around canvas center: center stays, scale changes
        let min_zoom = 0.25f32; // prevent too small
        let max_zoom = 64.0f32; // prevent too large
        self.zoom_scale = (self.zoom_scale * factor).clamp(min_zoom, max_zoom);
        self.update_camera_uniform();
    }

    #[wasm_bindgen]
    pub fn mercator_to_screen(&self, x: f64, y: f64) -> Vec<f64> {
        let scale = (self.base_scale * self.zoom_scale) as f64;
        let sx = self.canvas_size[0] as f64 / 2.0 + (x - self.center_merc[0] as f64) * scale;
        let sy = self.canvas_size[1] as f64 / 2.0 - (y - self.center_merc[1] as f64) * scale;
        vec![sx, sy]
    }
}

// Helper: query capabilities on web
#[cfg(target_arch = "wasm32")]
fn query_surface_caps_web(
    instance: &wgpu::Instance,
    canvas: &HtmlCanvasElement,
    adapter: &wgpu::Adapter,
) -> Result<(wgpu::TextureFormat, wgpu::CompositeAlphaMode), JsValue> {
    let temp_surface = instance
        .create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
        .map_err(|e| JsValue::from_str(&format!("surface error: {:?}", e)))?;
    let caps = temp_surface.get_capabilities(adapter);
    Ok((caps.formats[0], caps.alpha_modes[0]))
}

// Web-only rendering path kept separate to avoid host diagnostics
#[cfg(target_arch = "wasm32")]
impl MapApp {
    fn update_visible_subset(&mut self) {
        // Compute visible mercator bbox from current camera
        let scale = self.base_scale * self.zoom_scale;
        let half_w = self.canvas_size[0] / (2.0 * scale);
        let half_h = self.canvas_size[1] / (2.0 * scale);
        let min_x = self.center_merc[0] - half_w;
        let max_x = self.center_merc[0] + half_w;
        let min_y = self.center_merc[1] - half_h;
        let max_y = self.center_merc[1] + half_h;

        // Filter line segments: keep segment if either endpoint is within bbox
        let mut vis_pos: Vec<[f32; 2]> = Vec::new();
        let mut vis_col: Vec<[f32; 3]> = Vec::new();
        for (i, seg) in self.positions_cpu.chunks(2).enumerate() {
            if seg.len() == 2 {
                let p0 = seg[0];
                let p1 = seg[1];
                let in0 = p0[0] >= min_x && p0[0] <= max_x && p0[1] >= min_y && p0[1] <= max_y;
                let in1 = p1[0] >= min_x && p1[0] <= max_x && p1[1] >= min_y && p1[1] <= max_y;
                if in0 || in1 {
                    vis_pos.push(p0);
                    vis_pos.push(p1);
                    let c0 = self.colors_cpu[i * 2];
                    let c1 = self.colors_cpu[i * 2 + 1];
                    vis_col.push(c0);
                    vis_col.push(c1);
                }
            }
        }

        // Fallback: if too few vertices, use full dataset to avoid blank screen
        if vis_pos.len() < 2 {
            vis_pos = self.positions_cpu.clone();
            vis_col = self.colors_cpu.clone();
        }

        // Upload filtered buffers
        let pos_buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("positions_buffer_visible"),
            contents: bytemuck::cast_slice(&vis_pos),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let color_buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("colors_buffer_visible"),
            contents: bytemuck::cast_slice(&vis_col),
            usage: wgpu::BufferUsages::VERTEX,
        });
        self.num_vertices = vis_pos.len() as u32;
        if self.num_vertices != self.last_logged_vertices {
            console_log(&format!(
                "Visible vertices: {} · scale: {:.4} · center: ({:.2}, {:.2})",
                self.num_vertices,
                self.base_scale * self.zoom_scale,
                self.center_merc[0],
                self.center_merc[1]
            ));
            self.last_logged_vertices = self.num_vertices;
        }
        self.pos_buf = Some(pos_buf);
        self.color_buf = Some(color_buf);
    }
    fn render_on_web(&mut self) {
        // Recompute visible subset each frame based on camera state
        self.update_visible_subset();
        if let (Some(ref pos), Some(ref col)) = (&self.pos_buf, &self.color_buf) {
            self.update_camera_uniform();
            let surface = match self
                .instance
                .create_surface(wgpu::SurfaceTarget::Canvas(self.canvas.clone()))
            {
                Ok(s) => s,
                Err(_) => return,
            };
            let mut cfg = self.config.clone();
            cfg.format = self.format;
            cfg.alpha_mode = self.alpha_mode;
            self.config = cfg.clone();
            surface.configure(&self.device, &cfg);
            let frame = match surface.get_current_texture() {
                Ok(f) => f,
                Err(_) => {
                    surface.configure(&self.device, &self.config);
                    surface
                        .get_current_texture()
                        .expect("Failed to acquire next surface texture")
                }
            };
            let view = frame
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default());
            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("render_encoder"),
                });
            {
                let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("map_render_pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: 0.10,
                                g: 0.12,
                                b: 0.15,
                                a: 1.0,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    occlusion_query_set: None,
                    timestamp_writes: None,
                });
                rpass.set_pipeline(&self.pipeline);
                rpass.set_bind_group(0, &self.camera_bind_group, &[]);
                rpass.set_vertex_buffer(0, pos.slice(..));
                rpass.set_vertex_buffer(1, col.slice(..));
                rpass.draw(0..self.num_vertices, 0..1);
            }
            self.queue.submit(Some(encoder.finish()));
            frame.present();
        }
    }
}
// Helper to drive requestAnimationFrame
struct RcRefCellClosure {
    closure: std::rc::Rc<std::cell::RefCell<Option<Closure<dyn FnMut()>>>>,
}

impl RcRefCellClosure {
    fn new<F: 'static + FnMut()>(f: F) -> Self {
        let closure = Closure::new(f);
        Self { closure: std::rc::Rc::new(std::cell::RefCell::new(Some(closure))) }
    }
    fn request_animation_frame(&self) {
        let window = window();
        let cb = self.closure.borrow();
        let handle = cb.as_ref().unwrap();
        let _ = window.request_animation_frame(handle.as_ref().unchecked_ref());
    }
}

#[wasm_bindgen]
pub fn lon_lat_to_mercator(lon: f64, lat: f64) -> Vec<f64> {
    let lat_clamped = lat.clamp(-MAX_LAT, MAX_LAT);
    let x = EARTH_RADIUS_M * lon.to_radians();
    let y = EARTH_RADIUS_M * ((std::f64::consts::PI / 4.0 + lat_clamped.to_radians() / 2.0).tan()).ln();
    vec![x, y]
}

#[wasm_bindgen]
pub fn mercator_to_screen(
    x: f64,
    y: f64,
    center_x: f64,
    center_y: f64,
    zoom: f32,
    canvas_width: f32,
    canvas_height: f32,
) -> Vec<f64> {
    let base_scale = compute_base_scale(canvas_width) as f64;
    let scale = base_scale * zoom as f64;
    let sx = canvas_width as f64 / 2.0 + (x - center_x) * scale;
    let sy = canvas_height as f64 / 2.0 - (y - center_y) * scale;
    vec![sx, sy]
}

fn console_log(msg: &str) {
    web_sys::console::log_1(&JsValue::from_str(msg));
}
// Web-only helper: request adapter with a canvas-compatible surface
#[cfg(target_arch = "wasm32")]
async fn request_adapter_web(
    instance: &wgpu::Instance,
    canvas: &HtmlCanvasElement,
) -> Result<wgpu::Adapter, JsValue> {
    let surface = instance
        .create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
        .map_err(|e| JsValue::from_str(&format!("surface error: {:?}", e)))?;
    instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        })
        .await
        .ok_or_else(|| JsValue::from_str("Failed to request adapter"))
}