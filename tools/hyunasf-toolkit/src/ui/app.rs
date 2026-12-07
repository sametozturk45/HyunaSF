//! The application: its state, the frame loop and the glue between the pages. Data is loaded on background threads
//! at start (items and mobs, quests) so the first frame appears immediately; pages show skeletons until it arrives.

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;
use hyunasf_tools::context::DataPaths;
use hyunasf_tools::game_data::GameDataIndex;
use hyunasf_tools::game_data::database::DatabaseTables;
use hyunasf_tools::localization::LanguageCode;

use super::asset_service::AssetService;
use super::loadable::Loadable;
use super::model_viewer::ModelViewer;
use super::navigation::{self, HistoryState, NavigationAction, Page};
use super::search_palette::SearchPalette;
use super::pages::PageEvent;
use super::relations::Relations;
use super::pages::advanced::AdvancedPage;
use super::pages::checks::ChecksPage;
use super::pages::home::{HomeData, HomePage};
use super::pages::items::ItemsPage;
use super::pages::mobs::MobsPage;
use super::pages::quests::QuestsPage;
use super::settings_window::{self, SettingsStatus};
use super::theme::{self, Palette, spacing};
use crate::catalog::checks::CheckSummary;
use crate::catalog::query::SearchHit;
use crate::navigation_history::History;
use crate::catalog::filters::RelationSets;
use crate::catalog::loader::{self, Catalog};
use crate::catalog::quests::QuestOverview;
use crate::runner;
use crate::settings::{RecentEntry, RecentKind, Settings, ThemeChoice};

/// When set, the advanced page's command is run right away with its remembered arguments (smoke tests).
const RUN_AT_START_VARIABLE: &str = "HYUNASF_TOOLKIT_RUN_AT_START";
/// Opens a page at start instead of the last one: a page key (`items`, `mobs`, `quests`, `checks`, `advanced`,
/// `home`), `item:<vnum>`, `mob:<vnum>`, or `model:item:<vnum>` / `model:mob:<vnum>` (smoke tests, screenshots).
const START_PAGE_VARIABLE: &str = "HYUNASF_TOOLKIT_START_PAGE";

/// Opens the detail pages on this tab (a number, 0 = the first; smoke tests, screenshots).
const START_TAB_VARIABLE: &str = "HYUNASF_TOOLKIT_START_TAB";
/// When set, the settings window is open at start (screenshots).
const START_SETTINGS_VARIABLE: &str = "HYUNASF_TOOLKIT_OPEN_SETTINGS";

/// When set, the global search palette is open at start (screenshots).
const START_SEARCH_VARIABLE: &str = "HYUNASF_TOOLKIT_OPEN_SEARCH";

/// A place the history can return to: a page, or the detail view of one of its records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Location {
    pub page: Page,
    pub detail: Option<u32>,
}

/// What [`START_PAGE_VARIABLE`] asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartRequest {
    Page(Page),
    Item { vnum: u32, show_model: bool },
    Mob { vnum: u32, show_model: bool },
}

impl StartRequest {
    pub fn parse(text: &str) -> Option<Self> {
        let parts: Vec<&str> = text.trim().split(':').collect();
        let (show_model, parts) = match parts.as_slice() {
            ["model", rest @ ..] => (true, rest),
            rest => (false, rest),
        };
        match parts {
            ["item", vnum] => Some(Self::Item { vnum: vnum.parse().ok()?, show_model }),
            ["mob", vnum] => Some(Self::Mob { vnum: vnum.parse().ok()?, show_model }),
            [key] if !show_model => Page::from_key(key).map(Self::Page),
            _ => None,
        }
    }
}

pub struct ToolkitApp {
    settings: Settings,
    settings_file: Option<PathBuf>,
    save_error: Option<String>,
    settings_window_open: bool,
    /// The dark / light mode that was applied last.
    applied_dark_mode: Option<bool>,
    /// The repository root in use, and whether the original data is there.
    resolved_repository: (PathBuf, bool),
    page: Page,
    catalog: Loadable<Arc<Catalog>>,
    /// The file based relation index (drops, spawns, chests, ...).
    game_data: Loadable<Arc<GameDataIndex>>,
    /// The database part of the relations; failed when the database does not answer (retried on demand).
    database: Loadable<Arc<DatabaseTables>>,
    /// The vnum sets of the relation filters, built when `game_data` arrives.
    relation_sets: Option<RelationSets>,
    quests: Loadable<QuestOverview>,
    /// `None` until the user (or the start request) runs the checks.
    checks: Option<Loadable<CheckSummary>>,
    assets: AssetService,
    home_page: HomePage,
    items_page: ItemsPage,
    mobs_page: MobsPage,
    quests_page: QuestsPage,
    checks_page: ChecksPage,
    advanced_page: AdvancedPage,
    /// Where the user has been, for back / forward.
    history: History<Location>,
    search_palette: SearchPalette,
    /// A model to show as soon as the asset index knows its path (start request).
    pending_model_request: Option<StartRequest>,
    /// The open 3D model window.
    model_viewer: Option<ModelViewer>,
    /// A model to open on the next frame: title and pack path.
    requested_model: Option<(String, String)>,
}

impl ToolkitApp {
    pub fn new(ctx: &egui::Context, settings_file: Option<PathBuf>) -> Self {
        theme::install_fonts(ctx);
        let settings = settings_file.as_deref().map(Settings::load).unwrap_or_default();
        let resolved_repository = runner::resolve_repository(settings.repository_override());
        let paths = DataPaths::new(&resolved_repository.0);
        let advanced_page = AdvancedPage::new(&settings, std::env::var_os(RUN_AT_START_VARIABLE).is_some());
        let mut app = Self {
            page: Page::from_key(&settings.last_page).unwrap_or(Page::Home),
            catalog: load_catalog(ctx, &paths, settings.preferred_language()),
            game_data: load_game_data(ctx, &paths),
            database: load_database(ctx, &paths),
            relation_sets: None,
            quests: load_quests(ctx, &paths),
            checks: None,
            assets: AssetService::start(&paths, ctx),
            settings,
            settings_file,
            save_error: None,
            settings_window_open: false,
            applied_dark_mode: None,
            resolved_repository,
            home_page: HomePage::default(),
            items_page: ItemsPage::default(),
            mobs_page: MobsPage::default(),
            quests_page: QuestsPage::default(),
            checks_page: ChecksPage::default(),
            advanced_page,
            history: History::new(Location { page: Page::Home, detail: None }),
            search_palette: SearchPalette::default(),
            pending_model_request: None,
            model_viewer: None,
            requested_model: None,
        };
        app.items_page.query.filters = app.settings.item_filters.clone();
        app.mobs_page.query.filters = app.settings.mob_filters.clone();
        let panel_open = app.settings.filter_panel_open.unwrap_or(true);
        app.items_page.filter_panel_open = panel_open;
        app.mobs_page.filter_panel_open = panel_open;
        if let Some(tab) = std::env::var(START_TAB_VARIABLE).ok().and_then(|tab| tab.parse().ok()) {
            app.items_page.detail_tab = tab;
            app.mobs_page.detail_tab = tab;
        }
        app.settings_window_open = std::env::var_os(START_SETTINGS_VARIABLE).is_some();
        if let Some(request) = std::env::var(START_PAGE_VARIABLE).ok().as_deref().and_then(StartRequest::parse) {
            app.apply_start_request(ctx, request);
        }
        if std::env::var_os(START_SEARCH_VARIABLE).is_some() {
            app.search_palette.open();
        }
        app.history = History::new(app.location());
        app
    }

    fn paths(&self) -> DataPaths {
        DataPaths::new(&self.resolved_repository.0)
    }

    fn apply_start_request(&mut self, ctx: &egui::Context, request: StartRequest) {
        match &request {
            StartRequest::Page(page) => {
                self.page = *page;
                if *page == Page::Checks {
                    self.run_checks(ctx);
                }
            }
            StartRequest::Item { vnum, show_model } => {
                self.page = Page::Items;
                self.items_page.selected = Some(*vnum);
                if *show_model {
                    self.pending_model_request = Some(request);
                }
            }
            StartRequest::Mob { vnum, show_model } => {
                self.page = Page::Mobs;
                self.mobs_page.selected = Some(*vnum);
                if *show_model {
                    self.pending_model_request = Some(request);
                }
            }
        }
    }

    /// Opens the viewer for a start request once the asset index can answer.
    fn resolve_pending_model_request(&mut self) {
        let model = match &self.pending_model_request {
            None => return,
            Some(StartRequest::Item { vnum, .. }) => {
                if self.assets.index_counts().is_none() {
                    return;
                }
                self.assets.item_model(*vnum).map(|path| (format!("Eşya {vnum}"), path.to_string()))
            }
            Some(StartRequest::Mob { vnum, .. }) => match self.assets.mob_model(*vnum) {
                None => return,
                Some(path) => path.map(|path| (format!("Canavar {vnum}"), path.to_string())),
            },
            Some(StartRequest::Page(_)) => None,
        };
        self.pending_model_request = None;
        self.requested_model = model;
    }

    /// Where the user is right now.
    fn location(&self) -> Location {
        let detail = match self.page {
            Page::Items => self.items_page.selected,
            Page::Mobs => self.mobs_page.selected,
            _ => None,
        };
        Location { page: self.page, detail }
    }

    /// Shows a place of the history.
    fn go_to(&mut self, location: Location) {
        match location.page {
            Page::Items => self.items_page.selected = location.detail,
            Page::Mobs => self.mobs_page.selected = location.detail,
            _ => {}
        }
        self.open_page(location.page);
    }

    /// Back / forward by keyboard (`Alt+←`, `Alt+→`) and by the side buttons of the mouse; `Ctrl+K` opens the search.
    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let (back, forward, search) = ctx.input_mut(|input| {
            (
                input.consume_key(egui::Modifiers::ALT, egui::Key::ArrowLeft) || input.pointer.button_pressed(egui::PointerButton::Extra1),
                input.consume_key(egui::Modifiers::ALT, egui::Key::ArrowRight) || input.pointer.button_pressed(egui::PointerButton::Extra2),
                input.consume_key(egui::Modifiers::COMMAND, egui::Key::K),
            )
        });
        if back && let Some(location) = self.history.go_back() {
            self.go_to(location);
        }
        if forward && let Some(location) = self.history.go_forward() {
            self.go_to(location);
        }
        if search {
            self.search_palette.open();
        }
    }

    fn show_search_palette(&mut self, ctx: &egui::Context) {
        let chosen = self.search_palette.show(ctx, self.catalog.ready().map(Arc::as_ref), self.quests.ready(), &mut self.assets);
        match chosen {
            Some(SearchHit::Item(vnum)) => self.handle_event(ctx, PageEvent::OpenItem(vnum)),
            Some(SearchHit::Mob(vnum)) => self.handle_event(ctx, PageEvent::OpenMob(vnum)),
            Some(SearchHit::Quest(name)) => {
                self.quests_page.search_text = name;
                self.open_page(Page::Quests);
            }
            None => {}
        }
    }

    fn save_settings(&mut self) {
        if let Some(file) = &self.settings_file {
            self.save_error = self.settings.save(file).err().map(|error| error.to_string());
        }
    }

    fn apply_theme(&mut self, ctx: &egui::Context) {
        let dark = match self.settings.theme {
            ThemeChoice::Dark => true,
            ThemeChoice::Light => false,
            // Dark unless the desktop clearly asks for light.
            ThemeChoice::System => ctx.system_theme() != Some(egui::Theme::Light),
        };
        if self.applied_dark_mode != Some(dark) {
            theme::apply(ctx, dark);
            self.applied_dark_mode = Some(dark);
        }
    }

    fn open_page(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            self.settings.last_page = page.key().to_string();
            self.save_settings();
        }
    }

    /// Shows the names in the newly chosen language: at once when the catalog is loaded, otherwise by loading again.
    fn apply_language(&mut self, ctx: &egui::Context) {
        let language = self.settings.preferred_language();
        match self.catalog.ready() {
            Some(catalog) => self.catalog = Loadable::Ready(Arc::new(catalog.with_language(language))),
            None => self.catalog = load_catalog(ctx, &self.paths(), language),
        }
    }

    /// Remembers the gallery filters once the user let go of the control that changed them.
    fn remember_filters(&mut self, ctx: &egui::Context) {
        if ctx.input(|input| input.pointer.any_down()) {
            return;
        }
        let panel_open = match self.page {
            Page::Mobs => self.mobs_page.filter_panel_open,
            _ => self.items_page.filter_panel_open,
        };
        self.items_page.filter_panel_open = panel_open;
        self.mobs_page.filter_panel_open = panel_open;
        if self.settings.item_filters != self.items_page.query.filters || self.settings.mob_filters != self.mobs_page.query.filters || self.settings.filter_panel_open.unwrap_or(true) != panel_open {
            self.settings.item_filters = self.items_page.query.filters.clone();
            self.settings.mob_filters = self.mobs_page.query.filters.clone();
            self.settings.filter_panel_open = Some(panel_open);
            self.save_settings();
        }
    }

    fn run_checks(&mut self, ctx: &egui::Context) {
        let paths = self.paths();
        self.checks = Some(Loadable::spawn(ctx, move || Ok(loader::run_checks(&paths))));
    }

    /// Starts everything over after the repository root changed.
    fn reload_data(&mut self, ctx: &egui::Context) {
        self.resolved_repository = runner::resolve_repository(self.settings.repository_override());
        let paths = self.paths();
        self.catalog = load_catalog(ctx, &paths, self.settings.preferred_language());
        self.game_data = load_game_data(ctx, &paths);
        self.database = load_database(ctx, &paths);
        self.relation_sets = None;
        self.quests = load_quests(ctx, &paths);
        self.checks = None;
        self.assets = AssetService::start(&paths, ctx);
    }

    fn handle_event(&mut self, ctx: &egui::Context, event: PageEvent) {
        match event {
            PageEvent::OpenPage(page) => self.open_page(page),
            PageEvent::OpenItem(vnum) => {
                self.items_page.selected = Some(vnum);
                self.settings.remember_recent(RecentEntry { kind: RecentKind::Item, vnum });
                self.page = Page::Items;
                self.settings.last_page = Page::Items.key().to_string();
                self.save_settings();
            }
            PageEvent::OpenMob(vnum) => {
                self.mobs_page.selected = Some(vnum);
                self.settings.remember_recent(RecentEntry { kind: RecentKind::Mob, vnum });
                self.page = Page::Mobs;
                self.settings.last_page = Page::Mobs.key().to_string();
                self.save_settings();
            }
            PageEvent::ShowModel { title, model_path } => self.requested_model = Some((title, model_path)),
            PageEvent::RunChecks => self.run_checks(ctx),
            PageEvent::RetryDatabase => self.database = load_database(ctx, &self.paths()),
        }
    }

    fn show_page(&mut self, ui: &mut egui::Ui) -> Option<PageEvent> {
        let catalog = self.catalog.ready();
        let relations = Relations { index: &self.game_data, database: &self.database, sets: self.relation_sets.as_ref() };
        match self.page {
            Page::Home => {
                let data = HomeData { catalog: &self.catalog, quests: &self.quests, checks: self.checks.as_ref(), recent_entries: &self.settings.recent_entries };
                self.home_page.show(ui, &data, &mut self.assets)
            }
            Page::Items => self.items_page.show(ui, catalog, &relations, &mut self.assets),
            Page::Mobs => self.mobs_page.show(ui, catalog, &relations, &mut self.assets),
            Page::Quests => self.quests_page.show(ui, &self.quests, catalog),
            Page::Checks => self.checks_page.show(ui, self.checks.as_ref()),
            Page::Advanced => {
                if self.advanced_page.show(ui, &mut self.settings) {
                    self.save_settings();
                }
                None
            }
        }
    }

    fn show_settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings_window_open {
            return;
        }
        let repository_before = self.settings.repository_root.clone();
        let language_before = self.settings.preferred_language();
        let status = SettingsStatus {
            resolved_repository: &self.resolved_repository.0,
            legacy_data_found: self.resolved_repository.1,
            settings_file: self.settings_file.as_deref(),
            save_error: self.save_error.as_deref(),
        };
        if settings_window::show(ctx, &mut self.settings_window_open, &mut self.settings, &status) {
            if self.settings.repository_root != repository_before {
                self.reload_data(ctx);
            } else if self.settings.preferred_language() != language_before {
                self.apply_language(ctx);
            }
            self.save_settings();
        }
    }

    /// Opens a requested model and draws the viewer window while it is open.
    fn show_model_viewer(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if let Some((title, model_path)) = self.requested_model.take() {
            self.model_viewer = Some(ModelViewer::open(ctx, self.assets.client_assets(), title, model_path));
        }
        if let Some(viewer) = &mut self.model_viewer
            && !viewer.show(ctx, frame.gl())
        {
            self.model_viewer = None;
        }
    }
}

fn load_catalog(ctx: &egui::Context, paths: &DataPaths, language: LanguageCode) -> Loadable<Arc<Catalog>> {
    let paths = paths.clone();
    Loadable::spawn(ctx, move || loader::load_catalog(&paths, language).map(Arc::new))
}

fn load_game_data(ctx: &egui::Context, paths: &DataPaths) -> Loadable<Arc<GameDataIndex>> {
    let paths = paths.clone();
    Loadable::spawn(ctx, move || Ok(Arc::new(GameDataIndex::load(&paths))))
}

fn load_database(ctx: &egui::Context, paths: &DataPaths) -> Loadable<Arc<DatabaseTables>> {
    let paths = paths.clone();
    Loadable::spawn(ctx, move || DatabaseTables::load(&paths).map(Arc::new))
}

fn load_quests(ctx: &egui::Context, paths: &DataPaths) -> Loadable<QuestOverview> {
    let paths = paths.clone();
    Loadable::spawn(ctx, move || loader::load_quest_overview(&paths))
}

impl eframe::App for ToolkitApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.apply_theme(&ctx);
        self.catalog.poll();
        self.game_data.poll();
        if self.relation_sets.is_none()
            && let Some(index) = self.game_data.ready()
        {
            self.relation_sets = Some(RelationSets::from_index(index));
        }
        self.database.poll();
        self.quests.poll();
        if let Some(checks) = &mut self.checks {
            checks.poll();
        }
        self.assets.poll(&ctx);
        self.advanced_page.poll(&ctx);
        self.resolve_pending_model_request();
        self.handle_shortcuts(&ctx);

        let palette = Palette::of(ui);
        let collapsed = self.settings.navigation_collapsed;
        let navigation_width = ctx.animate_value_with_time(egui::Id::unique("navigation_width"), if collapsed { navigation::COLLAPSED_WIDTH } else { navigation::EXPANDED_WIDTH }, 0.16);
        let navigation_frame = egui::Frame::new().fill(palette.sidebar).inner_margin(egui::Margin::symmetric(spacing::MEDIUM as i8, 0));
        let version = self.advanced_page.program_version().to_string();
        let history_state = HistoryState { can_go_back: self.history.can_go_back(), can_go_forward: self.history.can_go_forward() };
        let action = egui::Panel::left("navigation")
            .resizable(false)
            .exact_size(navigation_width)
            .show_separator_line(false)
            .frame(navigation_frame)
            .show(ui, |ui| navigation::show(ui, self.page, navigation_width < (navigation::COLLAPSED_WIDTH + navigation::EXPANDED_WIDTH) / 2.0, &version, history_state))
            .inner;
        match action {
            Some(NavigationAction::Open(page)) => {
                // Clicking the page that is already open returns from a detail view to its gallery.
                if self.page == page {
                    match page {
                        Page::Items => self.items_page.selected = None,
                        Page::Mobs => self.mobs_page.selected = None,
                        _ => {}
                    }
                }
                self.open_page(page);
            }
            Some(NavigationAction::OpenSettings) => self.settings_window_open = true,
            Some(NavigationAction::Back) => {
                if let Some(location) = self.history.go_back() {
                    self.go_to(location);
                }
            }
            Some(NavigationAction::Forward) => {
                if let Some(location) = self.history.go_forward() {
                    self.go_to(location);
                }
            }
            Some(NavigationAction::OpenSearch) => self.search_palette.open(),
            Some(NavigationAction::ToggleCollapsed) => {
                self.settings.navigation_collapsed = !collapsed;
                self.save_settings();
            }
            None => {}
        }

        let page_frame = egui::Frame::new().fill(palette.background).inner_margin(egui::Margin { left: spacing::GIANT as i8, right: spacing::HUGE as i8, top: 28, bottom: 0 });
        let event = egui::CentralPanel::default().frame(page_frame).show(ui, |ui| self.show_page(ui)).inner;
        if let Some(event) = event {
            self.handle_event(&ctx, event);
        }
        self.remember_filters(&ctx);
        self.show_search_palette(&ctx);
        let location = self.location();
        self.history.visit(location);
        self.show_settings_window(&ctx);
        self.show_model_viewer(&ctx, frame);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_requests_are_parsed() {
        assert_eq!(StartRequest::parse("items"), Some(StartRequest::Page(Page::Items)));
        assert_eq!(StartRequest::parse("item:19"), Some(StartRequest::Item { vnum: 19, show_model: false }));
        assert_eq!(StartRequest::parse("model:mob:101"), Some(StartRequest::Mob { vnum: 101, show_model: true }));
        assert_eq!(StartRequest::parse("model:items"), None);
        assert_eq!(StartRequest::parse("item:abc"), None);
        assert_eq!(StartRequest::parse(""), None);
    }
}
