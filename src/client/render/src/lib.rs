//! GPU rendering core of the Rust client, built on `wgpu`. It knows nothing about windows (the surface comes in as
//! a `wgpu::SurfaceTarget`) and nothing about the game's file formats (meshes and textures come in as plain arrays).
//!
//! Layers, bottom to top:
//!
//! * [`gpu_context`]: device, queue, the frame target (a window's surface, or an offscreen texture that can be read
//!   back) and the depth buffer; resizing and frame acquisition.
//! * [`camera`]: pure camera math for the Z-up, right-handed world, plus the orbit controller.
//! * [`texture`], [`mesh`]: GPU resources made from decoded pixels and vertex arrays.
//! * [`skinned_mesh`]: meshes whose vertices follow the bones of a skeleton; the pose comes with every draw.
//! * [`tree`]: trees (bark, fronds, camera facing leaves) swaying in the wind, instanced per place.
//! * [`sky_box`]: the six pictures around the eye that everything else is drawn in front of.
//! * [`terrain`], [`water`]: height grid patches with blended texture layers, and see-through water surfaces.
//! * [`particle`]: the quads of effect particles, turned toward the camera and blended over the world.
//! * [`text`]: font rasterizing, the glyph atlas and text layout (pure).
//! * [`interface_pass`]: the overlay of pictures, plain rectangles and text, drawn in submission order.
//! * [`visibility`]: which boxes a camera or a shadow map can see at all (pure).
//! * [`draw_list`], [`renderer`]: what a frame contains, and the object that turns it into GPU work.

pub mod camera;
pub mod draw_list;
pub mod gpu_context;
pub mod grass;
pub mod interface_pass;
pub mod mesh;
mod mesh_pass;
pub mod particle;
pub mod renderer;
mod resource_factory;
pub mod shadow;
mod shadow_maps;
mod shared_bindings;
pub mod skinned_mesh;
mod skinned_mesh_pass;
pub mod sky_box;
pub mod terrain;
pub mod text;
pub mod texture;
pub mod tree;
pub mod visibility;
pub mod water;

pub use camera::{Camera, CameraPose, FreeCameraController, OrbitCameraController, PerspectiveProjection, WORLD_UP};
pub use draw_list::{AlphaMode, DirectionalLight, DrawList, Fog, FrameView, InterfaceCut, InterfaceDraw, InterfaceDrawContent, InterfacePicture, InterfaceQuad, MeshDraw, PixelRectangle, TerrainLight, TerrainPatchDraw, TextDraw, WaterDraw};
pub use gpu_context::{AcquiredFrame, CapturedImage, FrameAcquisition, GpuContext, GpuContextError, GpuHandle, SurfaceSize};
pub use grass::{GRASS_SIGHT_DISTANCE, GpuGrassInstances, GrassDraw, GrassView};
pub use interface_pass::InterfaceImage;
pub use mesh::{GpuMesh, MeshVertex};
pub use particle::{CameraAxes, EffectCorner, EffectTriangles, ParticleBlend, ParticleBlendFactor, ParticleColorOperation, ParticleDraw, ParticleFacing, ParticleQuad};
pub use renderer::{FrameOutcome, MeshMaterial, PictureTarget, Renderer};
pub use resource_factory::WorldResourceFactory;
pub use shadow::ShadowView;
pub use draw_list::{SkinnedMeshDraw, SurfaceShine};
pub use skinned_mesh::{BONES_PER_VERTEX, GpuSkinnedMesh, SkinnedMeshVertex};
pub use skinned_mesh_pass::BoneMatrix;
pub use sky_box::{GpuSkyBox, SKY_BOX_FACE_COUNT, SkyBoxDescription};
pub use terrain::{GpuTerrainGrid, GpuTerrainPatch, TerrainLayerDescription, TerrainPatchDescription, TerrainVertex};
pub use text::font_face::FontFace;
pub use texture::{BlockCompression, GpuTexture, MipMapping, TextureError};
pub use tree::{GpuTreeInstances, GpuTreeMesh, TREE_ALPHA_REFERENCE, TreeDraw, TreeSurface, TreeVertex, TreeView, WIND_MATRIX_COUNT, wind_matrices};
pub use visibility::{BoundingBox, ViewVolume};
pub use water::{GpuWaterMesh, WaterVertex};
