//! Pictures of the interface: window parts, buttons, item icons. A picture is either a whole image file or, for a
//! `.sub` file, a rectangle of a sheet several pictures share. Sheets are uploaded once, at their full size only:
//! the interface draws them about as large as they are stored.

use anyhow::{Context, Result, anyhow};
use hyunasf_assets::client_pack::PackCollection;
use hyunasf_assets::decoded_image::DecodedImage;
use hyunasf_assets::formats::sub_image::SubImage;
use hyunasf_render::{GpuContext, GpuTexture, InterfaceImage, InterfacePicture, MipMapping, PixelRectangle, Renderer};

/// Extension of the files that describe a part of another image.
const SUB_IMAGE_EXTENSION: &str = ".sub";

/// Which image file a picture is cut from, and where. Pure: read from the packs without touching the GPU.
#[derive(Debug, Clone, PartialEq)]
pub struct PictureLocation {
    /// Pack path of the image file (the sheet).
    pub sheet_path: String,
    /// The picture's place on the sheet in texels; `None` for the whole image.
    pub source: Option<PixelRectangle>,
}

impl PictureLocation {
    /// Resolves the picture at `pack_path` (already normalized): a `.sub` file names its sheet and rectangle, any
    /// other file is itself the picture.
    pub fn resolve(packs: &PackCollection, pack_path: &str) -> Result<Self> {
        if !pack_path.ends_with(SUB_IMAGE_EXTENSION) {
            return Ok(Self { sheet_path: pack_path.to_owned(), source: None });
        }
        let bytes = packs.read(pack_path).with_context(|| format!("arayüz resmi bulunamadı: {pack_path}"))?;
        let sub_image = SubImage::parse(&bytes, pack_path).ok_or_else(|| anyhow!("'{pack_path}' alt resim tanımı olarak çözülemedi"))?;
        Ok(Self::from_sub_image(&sub_image))
    }

    fn from_sub_image(sub_image: &SubImage) -> Self {
        let source = PixelRectangle { left: sub_image.left as f32, top: sub_image.top as f32, right: sub_image.right as f32, bottom: sub_image.bottom as f32 };
        Self { sheet_path: sub_image.image_path.to_lowercase(), source: Some(source) }
    }
}

/// An image file uploaded for the interface.
pub struct InterfaceSheet {
    pub image: InterfaceImage,
}

impl InterfaceSheet {
    /// Decodes and uploads `bytes`; returns the sheet and the GPU memory it takes.
    pub fn upload(context: &GpuContext, renderer: &Renderer, pack_path: &str, bytes: &[u8]) -> Result<(Self, u64)> {
        let decoded = DecodedImage::decode(bytes, pack_path)?;
        let texture = GpuTexture::from_rgba8(&context.device, &context.queue, pack_path, decoded.width, decoded.height, &decoded.rgba, MipMapping::Disabled)?;
        let size_bytes = u64::from(texture.width) * u64::from(texture.height) * 4;
        Ok((Self { image: renderer.create_interface_image(context, &texture) }, size_bytes))
    }
}

/// A picture ready to draw: its sheet and its place on it.
#[derive(Clone)]
pub struct LoadedInterfacePicture {
    pub image: InterfaceImage,
    /// The picture's place on the sheet, in texels.
    pub source: PixelRectangle,
}

impl LoadedInterfacePicture {
    pub fn new(image: InterfaceImage, source: Option<PixelRectangle>) -> Self {
        let [width, height] = image.size().map(|side| side as f32);
        Self { source: source.unwrap_or(PixelRectangle { left: 0.0, top: 0.0, right: width, bottom: height }), image }
    }

    /// Width and height of the picture in texels: its size on screen at interface scale 1.
    pub fn size(&self) -> [f32; 2] {
        [self.source.width(), self.source.height()]
    }

    /// The picture as an interface quad draws it, unframed.
    pub fn picture(&self) -> InterfacePicture<'_> {
        InterfacePicture { image: &self.image, source: Some(self.source), frame_insets: None, frame_border_scale: 1.0, nearest: false }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/interface_pictures.rs"]
mod tests;
