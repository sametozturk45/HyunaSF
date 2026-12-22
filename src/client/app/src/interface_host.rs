//! The interface of a running client: the open themed screens (`hyunasf_ui::Desktop`) together with what it
//! takes to draw them with the renderer. Screens are prepared for drawing once and again only when their look
//! changed, not every frame.
//!
//! The host also remembers which screens were opened and what their logic needs of a theme, so that the theme can
//! be changed while the game runs ([`InterfaceHost::set_theme_directory`]) and read anew when its files are edited
//! ([`InterfaceHost::reload_changed_theme`]). Either way the screens stay what they are (handle, shown or not,
//! where the user dragged them); only their looks are built anew, and the screens' logic writes its state into
//! them again (`game::screens::ThemedScreen::refresh`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::Result;
use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_render::{DrawList, GpuContext, Renderer};
use hyunasf_ui::{Desktop, InterfaceSurface, ScreenHandle, ScreenRole, ScreenView};

use crate::interface_theme::{STRUCTURE_EXTENSION, ThemeFilesStamp, load_checked_screen_view};
use crate::interface_view::{EmbeddedContents, EmbeddedPiece, PreparedPaint, RendererContentMeasurer};
use crate::resource_manager::ResourceManager;

/// The theme that lends its look to a screen the theme in use has no files for.
const LENDING_THEME_NAME: &str = "modern";

/// A screen's drawing steps and the look ([`hyunasf_ui::ScreenView::revision`]) they were prepared for.
struct PreparedScreen {
    revision: u64,
    paint: PreparedPaint,
}

/// A screen on the desktop and what it takes to read it from another theme.
struct OpenedScreen {
    handle: ScreenHandle,
    screen_name: String,
    /// The ids the screen's logic cannot do without.
    required_ids: Vec<&'static str>,
}

pub struct InterfaceHost {
    pub desktop: Desktop,
    /// The folder of the theme in use.
    theme_directory: PathBuf,
    opened_screens: Vec<OpenedScreen>,
    /// What the theme's files looked like when they were last read; `None` while nobody watches them.
    watched_files_stamp: Option<ThemeFilesStamp>,
    /// What the `@KEY` texts of theme files stand for.
    texts: InterfaceTexts,
    prepared_screens: HashMap<ScreenHandle, PreparedScreen>,
    /// The shown screens in the order they are drawn, as of the last [`Self::prepare_frame`].
    draw_order: Vec<ScreenHandle>,
    /// The tooltip or the carried item, as of the last [`Self::prepare_frame`].
    overlay: PreparedPaint,
    /// What the program draws inside the parts that ask for it (style `content`), by name.
    embedded_contents: EmbeddedContents,
    /// What could not be drawn, one sentence each; the same sentence is kept once.
    pub problems: Vec<String>,
}

impl InterfaceHost {
    /// `texts` translates the `@KEY` texts of the theme files; a key it does not have is shown as it is written.
    pub fn new(theme_directory: PathBuf, texts: InterfaceTexts) -> Self {
        Self { desktop: Desktop::new(), theme_directory, opened_screens: Vec::new(), watched_files_stamp: None, texts, prepared_screens: HashMap::new(), draw_order: Vec::new(), overlay: PreparedPaint::default(), embedded_contents: EmbeddedContents::new(), problems: Vec::new() }
    }

    /// The translation table the `@KEY` texts of the theme files come from.
    pub fn texts(&self) -> &InterfaceTexts {
        &self.texts
    }

    /// The folder of the theme in use.
    pub fn theme_directory(&self) -> &Path {
        &self.theme_directory
    }

    /// The folder the screen `screen_name` is read from while `theme_directory` is in use: that one, or the lending
    /// theme beside it when the theme has no structure file for the screen. A theme somebody made before the client
    /// had the screen stays usable that way, and the player does not lose the screen; one that has the file has to
    /// keep the screen's contract.
    fn source_directory(theme_directory: &Path, screen_name: &str) -> PathBuf {
        let has_screen = |directory: &Path| directory.join(format!("{screen_name}.{STRUCTURE_EXTENSION}")).is_file();
        let lending_theme = theme_directory.parent().map(|themes| themes.join(LENDING_THEME_NAME));
        lending_theme.filter(|lending_theme| theme_directory.is_dir() && !has_screen(theme_directory) && has_screen(lending_theme)).unwrap_or_else(|| theme_directory.to_owned())
    }

    /// The screens the theme in use borrows from the lending theme.
    pub fn borrowed_screens(&self) -> impl Iterator<Item = &str> {
        self.opened_screens.iter().map(|opened| opened.screen_name.as_str()).filter(|screen_name| Self::source_directory(&self.theme_directory, screen_name) != self.theme_directory)
    }

    /// Reads a screen from `theme_directory`, checked against `required_ids` and with its `@KEY` texts translated.
    fn load_view(&self, theme_directory: &Path, screen_name: &str, required_ids: &[&str]) -> Result<ScreenView> {
        let mut view = load_checked_screen_view(&Self::source_directory(theme_directory, screen_name), screen_name, required_ids)?;
        view.translate_texts(&|key| self.texts.get(key).map(str::to_owned));
        Ok(view)
    }

    /// Reads the screen `screen_name` of the theme in use and puts it on top of the others. A theme whose screen
    /// lacks one of `required_ids` (the parts the screen's logic writes to) is refused, here and whenever the
    /// theme changes.
    pub fn open_screen(&mut self, screen_name: &str, required_ids: &[&'static str], role: ScreenRole) -> Result<ScreenHandle> {
        let view = self.load_view(&self.theme_directory, screen_name, required_ids)?;
        let handle = self.desktop.open(view, role);
        self.opened_screens.push(OpenedScreen { handle, screen_name: screen_name.to_owned(), required_ids: required_ids.to_vec() });
        Ok(handle)
    }

    /// Makes `theme_directory` the theme in use: every opened screen is read from it and takes the place of its
    /// old look. All or nothing: when one screen cannot be read or breaks its contract, the theme in use stays
    /// and the error says why. Afterwards the screens' logic has to write its state into the new parts.
    pub fn set_theme_directory(&mut self, theme_directory: PathBuf) -> Result<()> {
        let views = self.opened_screens.iter().map(|opened| self.load_view(&theme_directory, &opened.screen_name, &opened.required_ids)).collect::<Result<Vec<_>>>()?;
        for (opened, view) in self.opened_screens.iter().zip(views) {
            self.desktop.replace_view(opened.handle, view);
        }
        // Drawing prepared for the old looks must not pass for the new ones', and neither must their problems.
        self.prepared_screens.clear();
        self.problems.clear();
        if self.watched_files_stamp.is_some() {
            self.watched_files_stamp = Some(ThemeFilesStamp::of(&theme_directory));
        }
        self.theme_directory = theme_directory;
        Ok(())
    }

    /// Reads the theme in use from its files again.
    pub fn reload_theme(&mut self) -> Result<()> {
        self.set_theme_directory(self.theme_directory.clone())
    }

    /// Starts noticing edits of the theme's files ([`Self::reload_changed_theme`]).
    pub fn watch_theme_files(&mut self) {
        self.watched_files_stamp = Some(ThemeFilesStamp::of(&self.theme_directory));
    }

    /// Reads the theme anew when one of its files was written, added or removed since they were last looked at.
    /// `None`: nothing changed (or nobody watches). `Some(Err)`: the files changed but cannot be used as they
    /// are (a mistake half way through an edit); the screens keep their looks until the next edit.
    pub fn reload_changed_theme(&mut self) -> Option<Result<()>> {
        let current_stamp = ThemeFilesStamp::of(&self.theme_directory);
        if self.watched_files_stamp.as_ref().is_none_or(|stamp| *stamp == current_stamp) {
            return None;
        }
        // Remembered whether the reload works or not: a mistake is reported once per edit, not once per look.
        self.watched_files_stamp = Some(current_stamp);
        Some(self.reload_theme())
    }

    /// Says what is drawn from now on inside the parts whose style asks for `name` (`content: <name>`); it
    /// replaces what was drawn there before. The pieces lie in the part's own units from its top left corner.
    pub fn set_embedded_content(&mut self, name: &str, pieces: Vec<EmbeddedPiece>) {
        self.embedded_contents.insert(name.to_owned(), pieces);
    }

    /// The pieces last given for `name`.
    pub fn embedded_content(&self, name: &str) -> &[EmbeddedPiece] {
        self.embedded_contents.get(name).map(Vec::as_slice).unwrap_or_default()
    }

    fn note_problems(&mut self, problems: &[String]) {
        for problem in problems {
            if !self.problems.contains(problem) {
                self.problems.push(problem.clone());
            }
        }
    }

    /// Lays the shown screens out on `surface`, so that the pointer can be told where their parts are before a
    /// frame is drawn ([`Self::prepare_frame`] does this by itself).
    pub fn layout(&mut self, surface: InterfaceSurface, context: &GpuContext, renderer: &mut Renderer, resources: &ResourceManager) {
        let content_measurer = RendererContentMeasurer::new(context, renderer, resources);
        self.desktop.layout(surface, &content_measurer);
        let unreadable_pictures = content_measurer.into_unreadable_pictures();
        self.note_problems(&unreadable_pictures);
    }

    /// Lays the shown screens out on `surface` and prepares what [`Self::draw`] needs.
    pub fn prepare_frame(&mut self, surface: InterfaceSurface, context: &GpuContext, renderer: &mut Renderer, resources: &ResourceManager) {
        // (screen, its drawing steps when they have to be prepared anew)
        let (repainted, overlay_commands, unreadable_pictures) = {
            let content_measurer = RendererContentMeasurer::new(context, renderer, resources);
            self.desktop.layout(surface, &content_measurer);
            let repainted: Vec<_> = self.desktop.shown_screens().map(|(handle, view)| {
                let is_current = self.prepared_screens.get(&handle).is_some_and(|prepared| prepared.revision == view.revision());
                (handle, view.revision(), (!is_current).then(|| view.paint(&content_measurer)))
            }).collect();
            let overlay_commands = self.desktop.paint_overlay(&content_measurer);
            (repainted, overlay_commands, content_measurer.into_unreadable_pictures())
        };
        self.note_problems(&unreadable_pictures);
        self.draw_order = repainted.iter().map(|(handle, ..)| *handle).collect();
        self.prepared_screens.retain(|handle, _| self.draw_order.contains(handle));
        let mut new_problems = Vec::new();
        for (handle, revision, commands) in repainted {
            if let Some(commands) = commands {
                let paint = PreparedPaint::new(commands, surface.scale, context, renderer, resources);
                new_problems.extend(paint.problems.iter().cloned());
                self.prepared_screens.insert(handle, PreparedScreen { revision, paint });
            }
        }
        self.overlay = PreparedPaint::new(overlay_commands, surface.scale, context, renderer, resources);
        new_problems.extend(self.overlay.problems.iter().cloned());
        self.note_problems(&new_problems);
    }

    /// Adds the interface to `draw_list`, over everything submitted before it: the screens back to front, then
    /// the tooltip or the carried item.
    pub fn draw<'host>(&'host self, draw_list: &mut DrawList<'host>) {
        for prepared in self.draw_order.iter().filter_map(|handle| self.prepared_screens.get(handle)) {
            prepared.paint.draw(draw_list, &self.embedded_contents);
        }
        self.overlay.draw(draw_list, &self.embedded_contents);
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/interface_host.rs"]
mod tests;
