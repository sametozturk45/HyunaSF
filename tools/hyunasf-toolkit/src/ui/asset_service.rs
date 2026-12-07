//! Client assets for the interface: item icons as textures, and the "which item / mob has which icon and model"
//! index. All pack reading and decoding happens on worker threads; the frame loop only looks things up and uploads
//! finished images as textures.
//!
//! Start-up cost is one small file (the pack list). The pack indexes are read by the first worker that needs them.

use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use hyunasf_tools::client_assets::{ClientAssets, DecodedImage};
use hyunasf_tools::context::DataPaths;

/// Name of this application's folder under `build/cache`.
const CACHE_OWNER: &str = "hyunasf-toolkit";
const ICON_WORKER_COUNT: usize = 3;
/// Finished icons turned into textures per frame (keeps a frame short when a whole screen of icons arrives at once).
const TEXTURE_UPLOADS_PER_FRAME: usize = 96;

/// What is known about an image the interface asked for.
#[derive(Clone)]
pub enum IconState {
    Loading,
    Ready(TextureHandle),
    /// The packs do not hold it, or it cannot be decoded.
    Missing,
}

enum Message {
    ItemIndex { icons: HashMap<u32, Arc<str>>, models: HashMap<u32, String> },
    MobModels(HashMap<u32, String>),
    Icon(Arc<str>, Option<DecodedImage>),
}

pub struct AssetService {
    assets: Option<Arc<ClientAssets>>,
    /// Why the client packs cannot be used, in words for the user.
    problem: Option<String>,
    item_icons: Option<HashMap<u32, Arc<str>>>,
    item_models: HashMap<u32, String>,
    mob_models: Option<HashMap<u32, String>>,
    icons: HashMap<Arc<str>, IconState>,
    icon_jobs: Option<Sender<Arc<str>>>,
    messages: Receiver<Message>,
    pending_images: Vec<(Arc<str>, Option<DecodedImage>)>,
}

impl AssetService {
    /// Opens the client packs of the repository at `paths` and starts the workers.
    pub fn start(paths: &DataPaths, repaint: &egui::Context) -> Self {
        let (message_sender, messages) = channel();
        let mut service = Self { assets: None, problem: None, item_icons: None, item_models: HashMap::new(), mob_models: None, icons: HashMap::new(), icon_jobs: None, messages, pending_images: Vec::new() };
        let pack_directory = paths.client_pack_directory();
        let assets = match ClientAssets::open(&pack_directory, Some(&paths.cache_directory(CACHE_OWNER))) {
            Ok(assets) => Arc::new(assets),
            Err(_) => {
                service.problem = Some(format!("Oyun dosyaları bulunamadı ({}). Simgeler ve 3D modeller gösterilemiyor.", display_path(&pack_directory)));
                return service;
            }
        };
        service.assets = Some(Arc::clone(&assets));

        // The index: which vnum has which icon and model.
        {
            let (assets, sender, repaint) = (Arc::clone(&assets), message_sender.clone(), repaint.clone());
            std::thread::spawn(move || {
                let mut icons = HashMap::new();
                let mut models = HashMap::new();
                for (vnum, item) in assets.item_table().iter() {
                    icons.insert(vnum, Arc::<str>::from(item.icon_path.as_str()));
                    if let Some(model) = assets.item_model_path(vnum) {
                        models.insert(vnum, model);
                    }
                }
                let _ = sender.send(Message::ItemIndex { icons, models });
                repaint.request_repaint();
                let mob_models = assets.race_table().vnums().filter_map(|vnum| Some((vnum, assets.mob_model_path(vnum)?))).collect();
                let _ = sender.send(Message::MobModels(mob_models));
                repaint.request_repaint();
            });
        }

        let (job_sender, job_receiver) = channel::<Arc<str>>();
        let job_receiver = Arc::new(Mutex::new(job_receiver));
        for _ in 0..ICON_WORKER_COUNT {
            let (assets, jobs, sender, repaint) = (Arc::clone(&assets), Arc::clone(&job_receiver), message_sender.clone(), repaint.clone());
            std::thread::spawn(move || {
                loop {
                    let job = jobs.lock().unwrap_or_else(PoisonError::into_inner).recv();
                    let Ok(path) = job else { break };
                    let image = assets.load_image(&path).ok();
                    if sender.send(Message::Icon(path, image)).is_err() {
                        break;
                    }
                    repaint.request_repaint();
                }
            });
        }
        service.icon_jobs = Some(job_sender);
        service
    }

    /// The opened packs, for other loaders (the model viewer).
    pub fn client_assets(&self) -> Option<&Arc<ClientAssets>> {
        self.assets.as_ref()
    }

    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// Takes what the workers finished; call once per frame.
    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(message) = self.messages.try_recv() {
            match message {
                Message::ItemIndex { icons, models } => {
                    self.item_icons = Some(icons);
                    self.item_models = models;
                }
                Message::MobModels(models) => self.mob_models = Some(models),
                Message::Icon(path, image) => self.pending_images.push((path, image)),
            }
        }
        let upload_count = self.pending_images.len().min(TEXTURE_UPLOADS_PER_FRAME);
        for (path, image) in self.pending_images.drain(..upload_count) {
            let state = match image {
                Some(image) if image.width > 0 && image.height > 0 => {
                    let pixels = ColorImage::from_rgba_unmultiplied([image.width as usize, image.height as usize], &image.rgba);
                    IconState::Ready(ctx.load_texture(format!("icon:{path}"), pixels, TextureOptions::LINEAR))
                }
                _ => IconState::Missing,
            };
            self.icons.insert(path, state);
        }
        if !self.pending_images.is_empty() {
            ctx.request_repaint();
        }
    }

    /// The image at `path` as a texture; the first call queues the decoding.
    pub fn image(&mut self, path: &Arc<str>) -> IconState {
        if let Some(state) = self.icons.get(path) {
            return state.clone();
        }
        let queued = self.icon_jobs.as_ref().is_some_and(|jobs| jobs.send(Arc::clone(path)).is_ok());
        let state = if queued { IconState::Loading } else { IconState::Missing };
        self.icons.insert(Arc::clone(path), state.clone());
        state
    }

    /// The icon of an item (`Loading` until the index is there).
    pub fn item_icon(&mut self, vnum: u32) -> IconState {
        if self.assets.is_none() {
            return IconState::Missing;
        }
        let Some(icons) = &self.item_icons else { return IconState::Loading };
        match icons.get(&vnum).cloned() {
            Some(path) => self.image(&path),
            None => IconState::Missing,
        }
    }

    /// Path of the item's 3D model, when it has one.
    pub fn item_model(&self, vnum: u32) -> Option<&str> {
        self.item_models.get(&vnum).map(String::as_str)
    }

    /// Path of the mob's 3D model; the outer `None` means "not known yet".
    pub fn mob_model(&self, vnum: u32) -> Option<Option<&str>> {
        self.mob_models.as_ref().map(|models| models.get(&vnum).map(String::as_str))
    }

    /// How many icons and models the index knows, for the overview.
    pub fn index_counts(&self) -> Option<(usize, usize, usize)> {
        Some((self.item_icons.as_ref()?.len(), self.item_models.len(), self.mob_models.as_ref()?.len()))
    }
}

/// A path shortened to its last three components, so messages stay readable.
fn display_path(path: &Path) -> String {
    let components: Vec<String> = path.components().map(|component| component.as_os_str().to_string_lossy().into_owned()).collect();
    let tail = &components[components.len().saturating_sub(3)..];
    format!("…/{}", tail.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_paths_are_shortened() {
        assert_eq!(display_path(Path::new("/home/user/depo/extern/Source/Client/pack")), "…/Source/Client/pack");
        assert_eq!(display_path(Path::new("pack")), "…/pack");
    }
}
