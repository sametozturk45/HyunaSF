//! The GPU side every drawing layer shares: device, queue, the target frames are drawn into and its depth buffer.
//!
//! The target is either a window's surface (frames are presented) or an offscreen texture (frames are read back
//! with [`GpuContext::capture_image`]: screenshots without a window, and image tests). Everything above this module
//! draws the same way into both.

use thiserror::Error;

use crate::texture::GpuTexture;

#[derive(Debug, Error)]
pub enum GpuContextError {
    #[error("çizim yüzeyi oluşturulamadı: {0}")]
    SurfaceCreation(#[from] wgpu::CreateSurfaceError),
    #[error("uygun bir ekran kartı bulunamadı: {0}")]
    AdapterRequest(#[from] wgpu::RequestAdapterError),
    #[error("ekran kartı aygıtı açılamadı: {0}")]
    DeviceRequest(#[from] wgpu::RequestDeviceError),
    #[error("ekran kartı bu yüzeye çizemiyor")]
    UnsupportedSurface,
    #[error("çizim hedefinin boyutu geçersiz: {width}x{height} (en fazla {maximum_side})")]
    InvalidTargetSize { width: u32, height: u32, maximum_side: u32 },
    #[error("görüntü yalnızca ekran dışı hedeften geri okunabilir")]
    NotOffscreen,
    #[error("çizilen görüntü ekran kartından geri okunamadı: {0}")]
    ImageReadback(String),
}

/// Size of the target in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfaceSize {
    pub width: u32,
    pub height: u32,
}

impl SurfaceSize {
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    /// A target can not have a zero side (a minimized window reports one).
    pub fn is_drawable(&self) -> bool {
        self.width > 0 && self.height > 0
    }
}

/// A frame read back from an offscreen target: tightly packed RGBA8, rows top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl CapturedImage {
    /// The pixel at (`x`, `y`), origin top left.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let start = ((y * self.width + x) * 4) as usize;
        [self.rgba[start], self.rgba[start + 1], self.rgba[start + 2], self.rgba[start + 3]]
    }
}

/// Bytes of one row in a buffer a texture is copied into: GPUs require a multiple of
/// `wgpu::COPY_BYTES_PER_ROW_ALIGNMENT`.
pub(crate) fn padded_bytes_per_row(width: u32) -> u32 {
    (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT
}

/// Drops the alignment bytes at the end of every row.
pub(crate) fn without_row_padding(padded: &[u8], width: u32, height: u32) -> Vec<u8> {
    let (row_bytes, padded_row_bytes) = ((width * 4) as usize, padded_bytes_per_row(width) as usize);
    let mut rgba = Vec::with_capacity(row_bytes * height as usize);
    for row in padded.chunks(padded_row_bytes).take(height as usize) {
        rgba.extend_from_slice(&row[..row_bytes]);
    }
    rgba
}

/// Where frames go.
enum FrameTarget {
    Surface { surface: wgpu::Surface<'static>, configuration: wgpu::SurfaceConfiguration },
    Offscreen { texture: wgpu::Texture },
}

/// The color view one frame is drawn into. Hand it back with [`GpuContext::finish_frame`].
pub struct AcquiredFrame {
    color_view: wgpu::TextureView,
    /// Present for window surfaces only.
    surface_texture: Option<wgpu::SurfaceTexture>,
}

impl AcquiredFrame {
    pub fn color_view(&self) -> &wgpu::TextureView {
        &self.color_view
    }
}

/// Result of asking the target for the next frame.
pub enum FrameAcquisition {
    Ready(AcquiredFrame),
    /// Nothing can be drawn right now (minimized, hidden, or the surface was just rebuilt); try again next frame.
    Skipped,
}

/// The device and its queue: all that making GPU resources takes. Clones share them, so another thread can upload
/// while this one draws.
#[derive(Clone)]
pub struct GpuHandle {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

/// The device together with what frames are drawn into. It stands in for its [`GpuHandle`] wherever one is asked for.
pub struct GpuContext {
    handle: GpuHandle,
    target: FrameTarget,
    color_format: wgpu::TextureFormat,
    size: SurfaceSize,
    depth_view: wgpu::TextureView,
    adapter_description: String,
}

impl std::ops::Deref for GpuContext {
    type Target = GpuHandle;

    fn deref(&self) -> &GpuHandle {
        &self.handle
    }
}

impl GpuContext {
    pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
    /// Offscreen frames are stored the way they are read back.
    pub const OFFSCREEN_COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
    /// What the client uses when the graphics card offers it and does without otherwise: block compressed
    /// textures (the DXT1 / DXT3 / DXT5 files of the packs stay compressed in GPU memory).
    const OPTIONAL_FEATURES: wgpu::Features = wgpu::Features::TEXTURE_COMPRESSION_BC;

    /// Opens the default GPU for `target` (a window, in practice). The caller keeps this crate free of any window
    /// library by passing anything `wgpu` accepts as a surface target.
    pub async fn new(target: impl Into<wgpu::SurfaceTarget<'static>>, size: SurfaceSize) -> Result<Self, GpuContextError> {
        let instance = Self::create_instance();
        let surface = instance.create_surface(target)?;
        let (adapter, device, queue) = Self::open_device(&instance, Some(&surface)).await?;

        let capabilities = surface.get_capabilities(&adapter);
        let color_format = Self::preferred_color_format(&capabilities.formats).ok_or(GpuContextError::UnsupportedSurface)?;
        let mut configuration = surface.get_default_config(&adapter, size.width.max(1), size.height.max(1)).ok_or(GpuContextError::UnsupportedSurface)?;
        configuration.format = color_format;
        // Frames are not held back for the monitor's refresh (no frame rate limit); a limit becomes a setting later.
        configuration.present_mode = wgpu::PresentMode::AutoNoVsync;
        // The window is never see-through; without this the desktop could shine through blended pixels.
        if capabilities.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            configuration.alpha_mode = wgpu::CompositeAlphaMode::Opaque;
        }
        surface.configure(&device, &configuration);

        let size = SurfaceSize::new(configuration.width, configuration.height);
        let depth_view = Self::create_depth_view(&device, size);
        let adapter_description = format!("{} · yüzey {color_format:?} (sunulanlar: {:?})", Self::describe(&adapter), capabilities.formats);
        Ok(Self { handle: GpuHandle { device, queue }, target: FrameTarget::Surface { surface, configuration }, color_format, size, depth_view, adapter_description })
    }

    /// Opens the default GPU without any window: frames are drawn into a texture of `size` and read back with
    /// [`capture_image`](Self::capture_image).
    pub async fn new_offscreen(size: SurfaceSize) -> Result<Self, GpuContextError> {
        let instance = Self::create_instance();
        let (adapter, device, queue) = Self::open_device(&instance, None).await?;
        Self::validate_offscreen_size(&device, size)?;
        let texture = Self::create_offscreen_texture(&device, size);
        let depth_view = Self::create_depth_view(&device, size);
        Ok(Self { handle: GpuHandle { device, queue }, target: FrameTarget::Offscreen { texture }, color_format: Self::OFFSCREEN_COLOR_FORMAT, size, depth_view, adapter_description: Self::describe(&adapter) })
    }

    fn create_instance() -> wgpu::Instance {
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env())
    }

    async fn open_device(instance: &wgpu::Instance, compatible_surface: Option<&wgpu::Surface<'static>>) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue), GpuContextError> {
        let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, compatible_surface, ..Default::default() }).await?;
        // Asked for only where the card has it; without it textures are uploaded as plain pixels (see `GpuTexture`).
        let required_features = adapter.features() & Self::OPTIONAL_FEATURES;
        let (device, queue) = adapter.request_device(&wgpu::DeviceDescriptor { label: Some("hyunasf device"), required_features, ..Default::default() }).await?;
        Ok((adapter, device, queue))
    }

    fn describe(adapter: &wgpu::Adapter) -> String {
        let information = adapter.get_info();
        format!("{} ({:?})", information.name, information.backend)
    }

    /// The surface formats that show the colors the shaders write exactly as written, best first.
    const UNCONVERTED_COLOR_FORMATS: [wgpu::TextureFormat; 2] = [wgpu::TextureFormat::Bgra8Unorm, wgpu::TextureFormat::Rgba8Unorm];

    /// The old client lights and blends in gamma space (Direct3D 8/9 fixed function, no sRGB conversion). To keep its
    /// look, colors must reach the screen as they are written: an eight bit format without automatic sRGB encoding.
    /// The first format "without sRGB" a surface offers is not good enough: on a desktop that can show wide colors
    /// that is `Rgba16Float`, whose values the desktop takes for linear light, and the whole picture comes out pale.
    /// A surface with neither of the wanted formats gets its first one.
    fn preferred_color_format(available: &[wgpu::TextureFormat]) -> Option<wgpu::TextureFormat> {
        Self::UNCONVERTED_COLOR_FORMATS.into_iter().find(|format| available.contains(format)).or_else(|| available.first().copied())
    }

    fn validate_offscreen_size(device: &wgpu::Device, size: SurfaceSize) -> Result<(), GpuContextError> {
        let maximum_side = device.limits().max_texture_dimension_2d;
        if !size.is_drawable() || size.width > maximum_side || size.height > maximum_side {
            return Err(GpuContextError::InvalidTargetSize { width: size.width, height: size.height, maximum_side });
        }
        Ok(())
    }

    fn create_target_texture(device: &wgpu::Device, label: &str, size: SurfaceSize, format: wgpu::TextureFormat, usage: wgpu::TextureUsages) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: size.width, height: size.height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    }

    fn create_offscreen_texture(device: &wgpu::Device, size: SurfaceSize) -> wgpu::Texture {
        Self::create_target_texture(device, "offscreen color target", size, Self::OFFSCREEN_COLOR_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC)
    }

    /// The color texture (in the format every pass draws in) and the depth buffer of a picture that is drawn first and
    /// shown by the interface afterwards. The size is held to what the device can make.
    pub(crate) fn create_picture_textures(&self, size: SurfaceSize) -> (GpuTexture, wgpu::TextureView) {
        let maximum_side = self.device.limits().max_texture_dimension_2d;
        let size = SurfaceSize::new(size.width.clamp(1, maximum_side), size.height.clamp(1, maximum_side));
        let texture = Self::create_target_texture(&self.device, "interface picture target", size, self.color_format, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let memory_bytes = u64::from(size.width) * u64::from(size.height) * 4;
        (GpuTexture { texture, view, width: size.width, height: size.height, memory_bytes }, Self::create_depth_view(&self.device, size))
    }

    fn create_depth_view(device: &wgpu::Device, size: SurfaceSize) -> wgpu::TextureView {
        Self::create_target_texture(device, "depth buffer", size, Self::DEPTH_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT).create_view(&wgpu::TextureViewDescriptor::default())
    }

    /// Follows a change of the target's size. Sizes that can not be drawn into are ignored.
    pub fn resize(&mut self, size: SurfaceSize) {
        if !size.is_drawable() || size == self.size {
            return;
        }
        if matches!(self.target, FrameTarget::Offscreen { .. }) && Self::validate_offscreen_size(&self.device, size).is_err() {
            return;
        }
        self.size = size;
        self.rebuild_target();
    }

    /// Makes the target and the depth buffer match `self.size` again.
    fn rebuild_target(&mut self) {
        match &mut self.target {
            FrameTarget::Surface { surface, configuration } => {
                configuration.width = self.size.width;
                configuration.height = self.size.height;
                surface.configure(&self.handle.device, configuration);
            }
            FrameTarget::Offscreen { texture } => *texture = Self::create_offscreen_texture(&self.handle.device, self.size),
        }
        self.depth_view = Self::create_depth_view(&self.handle.device, self.size);
    }

    pub fn size(&self) -> SurfaceSize {
        self.size
    }

    pub fn color_format(&self) -> wgpu::TextureFormat {
        self.color_format
    }

    pub fn depth_view(&self) -> &wgpu::TextureView {
        &self.depth_view
    }

    pub fn is_offscreen(&self) -> bool {
        matches!(self.target, FrameTarget::Offscreen { .. })
    }

    /// Name and backend of the GPU in use, for logs and the on-screen overlay.
    pub fn adapter_description(&self) -> &str {
        &self.adapter_description
    }

    /// The view the next frame is drawn into. A surface that went stale is rebuilt here, so the caller only has to
    /// skip the frame. An offscreen target is always ready.
    pub fn acquire_frame(&mut self) -> FrameAcquisition {
        let surface_texture = match &self.target {
            FrameTarget::Offscreen { texture } => return FrameAcquisition::Ready(AcquiredFrame { color_view: texture.create_view(&wgpu::TextureViewDescriptor::default()), surface_texture: None }),
            FrameTarget::Surface { surface, .. } => surface.get_current_texture(),
        };
        match surface_texture {
            wgpu::CurrentSurfaceTexture::Success(frame) => FrameAcquisition::Ready(AcquiredFrame { color_view: frame.texture.create_view(&wgpu::TextureViewDescriptor::default()), surface_texture: Some(frame) }),
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                // Still drawable; the configuration is refreshed for the frames after this one.
                drop(frame);
                self.rebuild_target();
                FrameAcquisition::Skipped
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.rebuild_target();
                FrameAcquisition::Skipped
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded | wgpu::CurrentSurfaceTexture::Validation => FrameAcquisition::Skipped,
        }
    }

    /// Ends a frame after its commands were submitted: a window's frame is shown, an offscreen one simply stays in
    /// its texture.
    pub fn finish_frame(&self, frame: AcquiredFrame) {
        if let Some(surface_texture) = frame.surface_texture {
            self.queue.present(surface_texture);
        }
    }

    /// Reads the last frame drawn into the offscreen target back from the GPU. Blocks until the copy is done.
    pub fn capture_image(&self) -> Result<CapturedImage, GpuContextError> {
        let FrameTarget::Offscreen { texture } = &self.target else { return Err(GpuContextError::NotOffscreen) };
        let SurfaceSize { width, height } = self.size;
        let padded_row_bytes = padded_bytes_per_row(width);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("offscreen readback"),
            size: u64::from(padded_row_bytes) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("offscreen readback") });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded_row_bytes), rows_per_image: Some(height) } },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.queue.submit([encoder.finish()]);

        let (sender, receiver) = std::sync::mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |result| {
            // The receiver only goes away when this function already returned an error.
            let _ = sender.send(result);
        });
        self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|error| GpuContextError::ImageReadback(error.to_string()))?;
        receiver.recv().map_err(|error| GpuContextError::ImageReadback(error.to_string()))?.map_err(|error| GpuContextError::ImageReadback(error.to_string()))?;
        let mapped = buffer.get_mapped_range(..).map_err(|error| GpuContextError::ImageReadback(error.to_string()))?;
        let rgba = without_row_padding(&mapped, width, height);
        drop(mapped);
        buffer.unmap();
        Ok(CapturedImage { width, height, rgba })
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/render/gpu_context.rs"]
mod tests;
