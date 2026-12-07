//! The quest engine: one Lua state with the original quest library loaded, and the registry of quests and scripts.
//!
//! Boot follows the original `CQuestManager::InitializeLua`: host functions, then `settings.lua`, `questlib.lua`
//! (which loads the libraries), `translate.lua`, the quest `locale.lua` and the state file of every quest.
//! The Lua state is single threaded (`Rc` inside), so the engine lives on one thread of its own.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use hyunasf_lua::{Lua, LuaError, Value};
use thiserror::Error;

use super::context::QuestContext;
use super::registry::QuestRegistry;
use super::script_index::QuestScriptIndex;
use super::world_settings::WorldSettings;

/// Where the quest files are.
#[derive(Debug, Clone)]
pub struct QuestPaths {
    /// The locale directory of the original server (holds `settings.lua`, `translate.lua` and `quest/`).
    pub locale_directory: PathBuf,
}

impl QuestPaths {
    pub fn quest_directory(&self) -> PathBuf {
        self.locale_directory.join("quest")
    }
}

#[derive(Debug, Error)]
pub enum QuestBootError {
    #[error("cannot read {path}: {source}")]
    Unreadable { path: PathBuf, source: std::io::Error },
    #[error("{path} failed: {message}")]
    ScriptFailed { path: PathBuf, message: String },
}

/// What booting the engine found; the problems of single state files do not stop the boot.
#[derive(Debug, Default)]
pub struct BootReport {
    pub quest_count: usize,
    pub script_count: usize,
    pub warnings: Vec<String>,
}

pub struct QuestEngine {
    lua: Lua,
    context: Rc<RefCell<QuestContext>>,
    script_index: QuestScriptIndex,
    world_settings: Rc<RefCell<WorldSettings>>,
}

/// The text of a Lua error, for logs.
pub fn describe_error(error: &LuaError) -> String {
    match error.value() {
        Value::Str(text) => String::from_utf8_lossy(text).into_owned(),
        other => format!("(error object is a {} value)", other.type_name()),
    }
}

/// Runs a Lua file in the engine's state.
fn run_file(lua: &Lua, path: &Path) -> Result<(), QuestBootError> {
    let bytes = std::fs::read(path).map_err(|source| QuestBootError::Unreadable { path: path.to_path_buf(), source })?;
    let chunk_name = path.file_name().map_or_else(|| "?".to_string(), |name| name.to_string_lossy().into_owned());
    lua.load(&bytes, &chunk_name)
        .and_then(|chunk| lua.call(&chunk, Vec::new()))
        .map(|_| ())
        .map_err(|error| QuestBootError::ScriptFailed { path: path.to_path_buf(), message: describe_error(&error) })
}

impl QuestEngine {
    /// Boots the engine from the quest files (original `InitializeLua` + `Initialize`).
    pub fn boot(paths: &QuestPaths) -> Result<(Self, BootReport), QuestBootError> {
        let lua = Lua::new();
        lua.open_standard_library();
        let world_settings = Rc::new(RefCell::new(WorldSettings::default()));
        let context = Rc::new(RefCell::new(QuestContext::new()));
        super::api::register(&lua, paths, &world_settings, &context);

        let quest_directory = paths.quest_directory();
        // Like the original, a failure in these four stops the boot.
        run_file(&lua, &paths.locale_directory.join("settings.lua"))?;
        run_file(&lua, &quest_directory.join("questlib.lua"))?;
        run_file(&lua, &paths.locale_directory.join("translate.lua"))?;
        run_file(&lua, &quest_directory.join("locale.lua"))?;

        let mut report = BootReport::default();
        let registry = Self::load_states(&lua, &quest_directory, &mut report);
        context.borrow_mut().registry = registry;
        Self::load_categories(&quest_directory.parent().unwrap_or(&quest_directory).join("questcategory.txt"), &mut context.borrow_mut().registry);
        let script_index = QuestScriptIndex::load(&quest_directory, &context.borrow().registry)
            .map_err(|source| QuestBootError::Unreadable { path: quest_directory.join("questnpc.txt"), source })?;
        report.quest_count = context.borrow().registry.quest_count();
        report.script_count = script_index.script_count();
        report.warnings.extend(script_index.warnings.iter().cloned());
        Ok((Self { lua, context, script_index, world_settings }, report))
    }

    /// Runs the state file of every quest (`object/state/<quest>`): it defines a global table named like the quest
    /// that maps the state names to their numbers.
    fn load_states(lua: &Lua, quest_directory: &Path, report: &mut BootReport) -> QuestRegistry {
        let mut registry = QuestRegistry::default();
        let state_directory = quest_directory.join("object").join("state");
        let Ok(entries) = std::fs::read_dir(&state_directory) else {
            report.warnings.push(format!("no state directory {}", state_directory.display()));
            return registry;
        };
        let mut quest_names: Vec<String> = entries.flatten().filter_map(|entry| entry.file_name().into_string().ok()).filter(|name| !name.starts_with('.')).collect();
        quest_names.sort();
        for quest_name in quest_names {
            let quest_index = registry.register_quest(&quest_name);
            if let Err(error) = run_file(lua, &state_directory.join(&quest_name)) {
                report.warnings.push(error.to_string());
                continue;
            }
            let Value::Table(states) = lua.get_global(&quest_name) else {
                report.warnings.push(format!("state file of {quest_name} defines no table"));
                continue;
            };
            let mut key = Value::Nil;
            loop {
                let next = states.borrow().next(&key);
                let Ok(Some((state_key, state_value))) = next else { break };
                if let (Some(name), Some(number)) = (state_key.to_text(), state_value.to_number()) {
                    registry.register_state(quest_index, &String::from_utf8_lossy(&name), number as i32);
                }
                key = state_key;
            }
        }
        registry
    }

    /// Reads `questcategory.txt` (`<category> <quest name>` per line): the page of the quest list a quest belongs to.
    /// A missing file only means every quest is on the first page.
    fn load_categories(path: &Path, registry: &mut QuestRegistry) {
        let Ok(text) = std::fs::read_to_string(path) else { return };
        for line in text.lines() {
            let Some((category, name)) = line.trim().split_once(char::is_whitespace) else { continue };
            let (Ok(category), name) = (category.parse::<u16>(), name.trim()) else { continue };
            // A number in the name position is a header line of the file, not a quest.
            if let Some(quest_index) = registry.quest_index(name).filter(|_| name.parse::<i64>().is_err()) {
                registry.set_category(quest_index, category);
            }
        }
    }

    pub fn registry(&self) -> std::cell::Ref<'_, QuestRegistry> {
        std::cell::Ref::map(self.context.borrow(), |context| &context.registry)
    }

    /// The state the quest functions share (current player, dialogue page).
    pub fn context(&self) -> &Rc<RefCell<QuestContext>> {
        &self.context
    }

    pub fn script_index(&self) -> &QuestScriptIndex {
        &self.script_index
    }

    pub fn world_settings(&self) -> std::cell::Ref<'_, WorldSettings> {
        self.world_settings.borrow()
    }

    pub fn lua(&self) -> &Lua {
        &self.lua
    }
}
