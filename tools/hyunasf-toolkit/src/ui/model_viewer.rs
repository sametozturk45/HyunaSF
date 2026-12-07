//! The 3D model viewer: a window that shows a model from the client packs with its textures, an orbit camera (drag
//! to rotate, wheel to zoom) and neutral studio lighting.
//!
//! The model and its textures are read and decoded on a background thread (`hyunasf_tools::formats::granny`,
//! `client_assets`). Drawing happens inside egui's frame through a paint callback with the same OpenGL context
//! (`egui_glow`); the GPU objects are created on first draw and deleted when the window closes.

use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui::{self, Color32, Rect, RichText, Sense};
use eframe::glow::{self, HasContext};
use hyunasf_tools::client_assets::{ClientAssets, DecodedImage};
use hyunasf_tools::formats::granny::model::{StaticModel, texture_pack_path};

use super::icons::Icon;
use super::loadable::Loadable;
use super::theme::{self, CARD_RADIUS, Palette, spacing, text_size};
use super::widgets;
use crate::orbit_camera::{Matrix, OrbitCamera};

/// Floats per vertex in the vertex buffer: position, normal, texture coordinates.
const VERTEX_FLOATS: usize = 8;

/// Triangles of one mesh drawn with one texture.
struct DrawGroup {
    /// Position in [`LoadedModel::textures`].
    texture: Option<usize>,
    first_index: usize,
    index_count: usize,
}

struct MeshData {
    /// Interleaved position / normal / texture coordinate floats.
    vertices: Vec<f32>,
    indices: Vec<u32>,
    groups: Vec<DrawGroup>,
}

/// A model ready for the GPU, produced on the loading thread.
pub struct LoadedModel {
    meshes: Vec<MeshData>,
    textures: Vec<DecodedImage>,
    bounds: ([f32; 3], [f32; 3]),
    vertex_count: usize,
    triangle_count: usize,
    /// Textures the model names but the packs do not hold.
    missing_texture_count: usize,
    skinned: bool,
}

/// Reads the model at `model_path` and its textures.
pub fn load_model(assets: &ClientAssets, model_path: &str) -> anyhow::Result<LoadedModel> {
    let model = StaticModel::parse(&assets.packs().read(model_path)?)?;
    let bounds = model.bounds().ok_or_else(|| anyhow::anyhow!("modelde gösterilecek geometri yok"))?;
    let mut texture_paths: Vec<String> = Vec::new();
    let mut textures: Vec<Option<DecodedImage>> = Vec::new();
    let mut meshes = Vec::with_capacity(model.meshes.len());
    for mesh in &model.meshes {
        let mut vertices = Vec::with_capacity(mesh.positions.len() * VERTEX_FLOATS);
        for ((position, normal), coordinates) in mesh.positions.iter().zip(&mesh.normals).zip(&mesh.texture_coordinates) {
            vertices.extend_from_slice(position);
            vertices.extend_from_slice(normal);
            vertices.extend_from_slice(coordinates);
        }
        let groups = mesh
            .groups
            .iter()
            .map(|group| {
                let texture = group.texture_file_name.as_deref().map(|name| {
                    let path = texture_pack_path(model_path, name);
                    texture_paths.iter().position(|known| *known == path).unwrap_or_else(|| {
                        textures.push(assets.load_image(&path).ok());
                        texture_paths.push(path);
                        texture_paths.len() - 1
                    })
                });
                DrawGroup { texture, first_index: group.first_index, index_count: group.index_count }
            })
            .collect();
        meshes.push(MeshData { vertices, indices: mesh.indices.clone(), groups });
    }
    // Missing textures are dropped; the groups that used them are drawn untextured.
    let missing_texture_count = textures.iter().filter(|texture| texture.is_none()).count();
    let mut new_position = Vec::with_capacity(textures.len());
    let mut kept = Vec::new();
    for texture in textures {
        new_position.push(texture.is_some().then_some(kept.len()));
        kept.extend(texture);
    }
    for group in meshes.iter_mut().flat_map(|mesh| mesh.groups.iter_mut()) {
        group.texture = group.texture.and_then(|position| new_position[position]);
    }
    Ok(LoadedModel { meshes, textures: kept, bounds, vertex_count: model.vertex_count(), triangle_count: model.triangle_count(), missing_texture_count, skinned: model.meshes.iter().any(|mesh| mesh.skinned) })
}

const VERTEX_SHADER: &str = r"
uniform mat4 u_view_projection;
in vec3 a_position;
in vec3 a_normal;
in vec2 a_texture_coordinates;
out vec3 v_normal;
out vec3 v_position;
out vec2 v_texture_coordinates;
void main() {
    v_normal = a_normal;
    v_position = a_position;
    v_texture_coordinates = a_texture_coordinates;
    gl_Position = u_view_projection * vec4(a_position, 1.0);
}
";

/// Studio lighting: a warm key light from the camera's upper left, a cool fill from the other side, a soft sky /
/// ground ambient and a thin rim so dark models stay readable.
const FRAGMENT_SHADER: &str = r"
uniform sampler2D u_texture;
uniform float u_has_texture;
uniform vec3 u_eye;
uniform vec3 u_key_direction;
uniform vec3 u_fill_direction;
in vec3 v_normal;
in vec3 v_position;
in vec2 v_texture_coordinates;
out vec4 out_color;
void main() {
    vec3 base = mix(vec3(0.62, 0.64, 0.68), texture(u_texture, v_texture_coordinates).rgb, u_has_texture);
    vec3 normal = normalize(v_normal);
    vec3 to_eye = normalize(u_eye - v_position);
    if (dot(normal, to_eye) < 0.0) { normal = -normal; }
    float key = max(dot(normal, u_key_direction), 0.0);
    float fill = max(dot(normal, u_fill_direction), 0.0);
    float sky = normal.z * 0.5 + 0.5;
    vec3 ambient = mix(vec3(0.30, 0.29, 0.31), vec3(0.50, 0.52, 0.56), sky);
    float rim = pow(1.0 - max(dot(normal, to_eye), 0.0), 3.0);
    vec3 light = ambient + key * vec3(0.78, 0.74, 0.68) + fill * vec3(0.20, 0.23, 0.30);
    vec3 color = base * light + rim * vec3(0.10, 0.11, 0.14);
    out_color = vec4(pow(color, vec3(0.92)), 1.0);
}
";

struct GpuMesh {
    vertex_array: glow::VertexArray,
    vertex_buffer: glow::Buffer,
    index_buffer: glow::Buffer,
    groups: Vec<DrawGroup>,
}

/// The GPU side of the viewer. Lives behind a mutex shared with the paint callback.
struct Renderer {
    /// The model waiting to be uploaded on the next draw.
    pending: Option<LoadedModel>,
    program: Option<glow::Program>,
    meshes: Vec<GpuMesh>,
    textures: Vec<glow::Texture>,
    /// Why drawing is impossible (shader compilation failed, ...).
    problem: Option<String>,
}

impl Renderer {
    /// Compiles the shaders and uploads the pending model.
    ///
    /// # Safety
    /// `gl` must be the current context.
    unsafe fn prepare(&mut self, gl: &glow::Context) -> Result<(), String> {
        unsafe {
            if self.program.is_none() {
                let header = if gl.version().is_embedded { "#version 300 es\nprecision highp float;\n" } else { "#version 330 core\n" };
                let program = gl.create_program()?;
                for (kind, source) in [(glow::VERTEX_SHADER, VERTEX_SHADER), (glow::FRAGMENT_SHADER, FRAGMENT_SHADER)] {
                    let shader = gl.create_shader(kind)?;
                    gl.shader_source(shader, &format!("{header}{source}"));
                    gl.compile_shader(shader);
                    if !gl.get_shader_compile_status(shader) {
                        return Err(gl.get_shader_info_log(shader));
                    }
                    gl.attach_shader(program, shader);
                    gl.delete_shader(shader);
                }
                for (location, name) in [(0, "a_position"), (1, "a_normal"), (2, "a_texture_coordinates")] {
                    gl.bind_attrib_location(program, location, name);
                }
                gl.link_program(program);
                if !gl.get_program_link_status(program) {
                    return Err(gl.get_program_info_log(program));
                }
                self.program = Some(program);
            }
            let Some(model) = self.pending.take() else { return Ok(()) };
            self.delete_model(gl);
            for image in &model.textures {
                let texture = gl.create_texture()?;
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, image.width as i32, image.height as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&image.rgba)));
                gl.generate_mipmap(glow::TEXTURE_2D);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::REPEAT as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::REPEAT as i32);
                self.textures.push(texture);
            }
            let stride = (VERTEX_FLOATS * size_of::<f32>()) as i32;
            for mesh in model.meshes {
                let vertex_array = gl.create_vertex_array()?;
                gl.bind_vertex_array(Some(vertex_array));
                let vertex_buffer = gl.create_buffer()?;
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(vertex_buffer));
                gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, float_bytes(&mesh.vertices).as_slice(), glow::STATIC_DRAW);
                for (location, size, offset) in [(0u32, 3, 0), (1, 3, 3), (2, 2, 6)] {
                    gl.enable_vertex_attrib_array(location);
                    gl.vertex_attrib_pointer_f32(location, size, glow::FLOAT, false, stride, offset * size_of::<f32>() as i32);
                }
                let index_buffer = gl.create_buffer()?;
                gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(index_buffer));
                let index_bytes: Vec<u8> = mesh.indices.iter().flat_map(|index| index.to_ne_bytes()).collect();
                gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, &index_bytes, glow::STATIC_DRAW);
                gl.bind_vertex_array(None);
                self.meshes.push(GpuMesh { vertex_array, vertex_buffer, index_buffer, groups: mesh.groups });
            }
            Ok(())
        }
    }

    /// Draws the model into the viewport egui gave the callback.
    ///
    /// # Safety
    /// `gl` must be the current context.
    unsafe fn paint(&mut self, gl: &glow::Context, info: &egui::PaintCallbackInfo, camera: &OrbitCamera) {
        unsafe {
            if self.problem.is_some() {
                return;
            }
            if let Err(problem) = self.prepare(gl) {
                self.problem = Some(problem);
                return;
            }
            let Some(program) = self.program else { return };
            let viewport = info.viewport_in_pixels();
            let clip = info.clip_rect_in_pixels();
            gl.viewport(viewport.left_px, viewport.from_bottom_px, viewport.width_px, viewport.height_px);
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(clip.left_px, clip.from_bottom_px, clip.width_px, clip.height_px);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.depth_mask(true);
            gl.clear_depth_f32(1.0);
            gl.clear(glow::DEPTH_BUFFER_BIT);
            gl.disable(glow::BLEND);
            gl.disable(glow::CULL_FACE);

            gl.use_program(Some(program));
            let aspect_ratio = viewport.width_px as f32 / viewport.height_px.max(1) as f32;
            let view_projection: Matrix = camera.view_projection_matrix(aspect_ratio);
            gl.uniform_matrix_4_f32_slice(gl.get_uniform_location(program, "u_view_projection").as_ref(), false, &view_projection);
            let eye = camera.eye();
            gl.uniform_3_f32(gl.get_uniform_location(program, "u_eye").as_ref(), eye[0], eye[1], eye[2]);
            // The lights follow the camera, so every side of the model can be turned into the light.
            let (sine, cosine) = camera.yaw.sin_cos();
            let key = normalized([sine * 0.55 - cosine * 0.6, -cosine * 0.55 - sine * 0.6, 0.75]);
            let fill = normalized([sine * 0.4 + cosine * 0.8, -cosine * 0.4 + sine * 0.8, 0.15]);
            gl.uniform_3_f32(gl.get_uniform_location(program, "u_key_direction").as_ref(), key[0], key[1], key[2]);
            gl.uniform_3_f32(gl.get_uniform_location(program, "u_fill_direction").as_ref(), fill[0], fill[1], fill[2]);
            gl.uniform_1_i32(gl.get_uniform_location(program, "u_texture").as_ref(), 0);
            let has_texture = gl.get_uniform_location(program, "u_has_texture");
            gl.active_texture(glow::TEXTURE0);
            for mesh in &self.meshes {
                gl.bind_vertex_array(Some(mesh.vertex_array));
                for group in &mesh.groups {
                    let texture = group.texture.and_then(|position| self.textures.get(position)).copied();
                    gl.bind_texture(glow::TEXTURE_2D, texture);
                    gl.uniform_1_f32(has_texture.as_ref(), if texture.is_some() { 1.0 } else { 0.0 });
                    gl.draw_elements(glow::TRIANGLES, group.index_count as i32, glow::UNSIGNED_INT, (group.first_index * size_of::<u32>()) as i32);
                }
            }
            gl.bind_vertex_array(None);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.use_program(None);
            gl.disable(glow::DEPTH_TEST);
        }
    }

    /// # Safety
    /// `gl` must be the current context.
    unsafe fn delete_model(&mut self, gl: &glow::Context) {
        unsafe {
            for mesh in self.meshes.drain(..) {
                gl.delete_vertex_array(mesh.vertex_array);
                gl.delete_buffer(mesh.vertex_buffer);
                gl.delete_buffer(mesh.index_buffer);
            }
            for texture in self.textures.drain(..) {
                gl.delete_texture(texture);
            }
        }
    }

    /// # Safety
    /// `gl` must be the current context.
    unsafe fn delete_everything(&mut self, gl: &glow::Context) {
        unsafe {
            self.delete_model(gl);
            if let Some(program) = self.program.take() {
                gl.delete_program(program);
            }
        }
    }
}

fn normalized(vector: [f32; 3]) -> [f32; 3] {
    let length = (vector[0] * vector[0] + vector[1] * vector[1] + vector[2] * vector[2]).sqrt().max(1e-12);
    [vector[0] / length, vector[1] / length, vector[2] / length]
}

fn float_bytes(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_ne_bytes()).collect()
}

/// What the window shows about the loaded model.
struct ModelFacts {
    vertex_count: usize,
    triangle_count: usize,
    texture_count: usize,
    missing_texture_count: usize,
    skinned: bool,
    bounds: ([f32; 3], [f32; 3]),
}

pub struct ModelViewer {
    title: String,
    loading: Loadable<LoadedModel>,
    facts: Option<ModelFacts>,
    camera: Option<OrbitCamera>,
    renderer: Arc<Mutex<Renderer>>,
}

impl ModelViewer {
    /// Starts loading `model_path` in the background.
    pub fn open(ctx: &egui::Context, assets: Option<&Arc<ClientAssets>>, title: String, model_path: String) -> Self {
        let loading = match assets {
            Some(assets) => {
                let assets = Arc::clone(assets);
                Loadable::spawn(ctx, move || load_model(&assets, &model_path))
            }
            None => Loadable::Failed("Oyun dosyaları bulunamadı.".to_string()),
        };
        Self { title, loading, facts: None, camera: None, renderer: Arc::new(Mutex::new(Renderer { pending: None, program: None, meshes: Vec::new(), textures: Vec::new(), problem: None })) }
    }

    /// Hands a finished model to the renderer.
    fn take_loaded_model(&mut self) {
        self.loading.poll();
        if matches!(self.loading, Loadable::Ready(_))
            && let Loadable::Ready(model) = std::mem::replace(&mut self.loading, Loadable::Failed(String::new()))
        {
            self.facts = Some(ModelFacts { vertex_count: model.vertex_count, triangle_count: model.triangle_count, texture_count: model.textures.len(), missing_texture_count: model.missing_texture_count, skinned: model.skinned, bounds: model.bounds });
            self.camera = Some(OrbitCamera::framing(model.bounds.0, model.bounds.1));
            self.renderer.lock().unwrap_or_else(PoisonError::into_inner).pending = Some(model);
        }
    }

    /// Draws the window; returns false when it was closed. `gl` is needed to free the GPU objects on close.
    pub fn show(&mut self, ctx: &egui::Context, gl: Option<&Arc<glow::Context>>) -> bool {
        self.take_loaded_model();
        let palette = Palette::for_mode(ctx.theme() == egui::Theme::Dark);
        let screen = ctx.content_rect();
        let size = egui::vec2((screen.width() * 0.62).clamp(520.0, 1200.0), (screen.height() * 0.8).clamp(420.0, 900.0));
        let title = format!("3D model  ·  {}", self.title);
        // The shared modal closes on its close button, on `Esc` and on a click on the dimmed backdrop.
        let open = widgets::modal(ctx, "model_viewer", &title, size, |ui| self.show_contents(ui, &palette));
        if !open && let Some(gl) = gl {
            // SAFETY: eframe makes its context current for the whole frame.
            unsafe { self.renderer.lock().unwrap_or_else(PoisonError::into_inner).delete_everything(gl) };
        }
        open
    }

    fn show_contents(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let footer_height = 44.0;
        let canvas_size = egui::vec2(ui.available_width(), (ui.available_height() - footer_height).max(160.0));
        let (rect, response) = ui.allocate_exact_size(canvas_size, Sense::click_and_drag());
        paint_backdrop(ui, rect, palette);

        let render_problem = self.renderer.lock().unwrap_or_else(PoisonError::into_inner).problem.clone();
        match (&self.loading, self.camera.as_mut()) {
            (Loadable::Loading(_), _) => {
                ui.put(Rect::from_center_size(rect.center(), egui::vec2(40.0, 40.0)), egui::Spinner::new().size(32.0));
            }
            (_, Some(camera)) if render_problem.is_none() => {
                if response.dragged() {
                    let delta = response.drag_delta();
                    camera.rotate(delta.x, delta.y);
                }
                if response.hovered() {
                    let scroll = ui.input(|input| input.smooth_scroll_delta.y);
                    if scroll != 0.0 {
                        camera.zoom(scroll);
                    }
                }
                if response.double_clicked()
                    && let Some(facts) = &self.facts
                {
                    *camera = OrbitCamera::framing(facts.bounds.0, facts.bounds.1);
                }
                let (renderer, camera) = (Arc::clone(&self.renderer), *camera);
                let callback = eframe::egui_glow::CallbackFn::new(move |info, painter| {
                    // SAFETY: egui_glow calls this with its context current.
                    unsafe { renderer.lock().unwrap_or_else(PoisonError::into_inner).paint(painter.gl(), &info, &camera) };
                });
                ui.painter().add(egui::PaintCallback { rect: rect.shrink(1.0), callback: Arc::new(callback) });
            }
            _ => {
                let message = render_problem.map(|problem| format!("Ekran kartı modeli çizemedi: {problem}")).or_else(|| self.loading.failure().map(|failure| format!("Model gösterilemiyor: {failure}"))).unwrap_or_default();
                ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink(spacing::GIANT)), |ui| {
                    ui.centered_and_justified(|ui| {
                        ui.label(RichText::new(message).color(palette.text_muted));
                    });
                });
            }
        }

        ui.add_space(spacing::SMALL);
        ui.horizontal(|ui| {
            if let Some(facts) = &self.facts {
                widgets::badge(ui, &format!("{} üçgen", crate::catalog::labels::grouped_number(facts.triangle_count as i64)), widgets::Tone::Neutral);
                widgets::badge(ui, &format!("{} köşe", crate::catalog::labels::grouped_number(facts.vertex_count as i64)), widgets::Tone::Neutral);
                widgets::badge(ui, &format!("{} doku", facts.texture_count), widgets::Tone::Neutral);
                if facts.missing_texture_count > 0 {
                    widgets::badge(ui, &format!("{} doku eksik", facts.missing_texture_count), widgets::Tone::Warning).on_hover_text("Modelin istediği bazı doku dosyaları oyun paketlerinde yok; o bölümler gri çizilir.");
                }
                if facts.skinned {
                    widgets::badge(ui, "Duruş pozu", widgets::Tone::Accent).on_hover_text("Bu model oyunda iskeletle hareket eder; burada hareketsiz duruş pozunda gösterilir.");
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::ghost_button(ui, Some(Icon::Cube), "Görünümü sıfırla").clicked()
                    && let Some(facts) = &self.facts
                {
                    self.camera = Some(OrbitCamera::framing(facts.bounds.0, facts.bounds.1));
                }
                ui.label(RichText::new("Sürükle: döndür  ·  Tekerlek: yakınlaştır").font(theme::regular(text_size::SMALL)).color(palette.text_faint));
            });
        });
    }
}

/// The studio backdrop behind the model: a soft vertical gradient with rounded corners.
fn paint_backdrop(ui: &egui::Ui, rect: Rect, palette: &Palette) {
    let (top, bottom) = if palette.dark { (Color32::from_rgb(52, 56, 70), Color32::from_rgb(20, 22, 29)) } else { (Color32::from_rgb(246, 247, 251), Color32::from_rgb(204, 208, 220)) };
    ui.painter().rect_filled(rect, egui::CornerRadius::same(CARD_RADIUS), bottom);
    let inner = rect.shrink(1.0);
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(inner.left_top(), top);
    mesh.colored_vertex(inner.right_top(), top);
    mesh.colored_vertex(inner.right_bottom(), bottom);
    mesh.colored_vertex(inner.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(mesh));
}
