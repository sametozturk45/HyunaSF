//! "Gelişmiş": the automatically generated command runner. Nothing here names a command: the list and the forms are
//! built from the clap definitions of the `hyunasf_tools` registry, the commands run in this process on a background
//! thread and their JSON output is shown by shape.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText};

use crate::command_model::{CommandNode, CommandTree};
use crate::invocation::{FormValues, build_arguments, command_line_text};
use crate::runner;
use crate::settings::Settings;
use crate::ui::results::{ResultAction, ResultView};
use crate::ui::theme::spacing;
use crate::ui::{command_list, form, widgets};

/// How often the elapsed time of a running command is redrawn.
const RUNNING_REPAINT_INTERVAL: Duration = Duration::from_millis(100);

/// The form and the last result of one command; kept while the application runs, so switching commands loses nothing.
#[derive(Default)]
struct CommandSession {
    values: FormValues,
    /// Why the last attempt to run did not start.
    problem: Option<String>,
    result: Option<ResultView>,
}

/// The command a worker thread is running.
struct RunningCommand {
    path: Vec<String>,
    started: Instant,
    receiver: Receiver<ResultView>,
}

pub struct AdvancedPage {
    tree: CommandTree,
    selected: Vec<String>,
    sessions: HashMap<Vec<String>, CommandSession>,
    running: Option<RunningCommand>,
    /// Run the selected command on the first frame the page is shown.
    run_at_start: bool,
}

/// The session of `command` in `sessions` (a free function so the caller can keep using the other fields).
fn session_of<'a>(sessions: &'a mut HashMap<Vec<String>, CommandSession>, settings: &Settings, command: &CommandNode) -> &'a mut CommandSession {
    sessions.entry(command.path.clone()).or_insert_with(|| CommandSession {
        values: settings.remembered_arguments.get(&command.display_path()).cloned().unwrap_or_default().reconciled(command),
        ..CommandSession::default()
    })
}

impl AdvancedPage {
    pub fn new(settings: &Settings, run_at_start: bool) -> Self {
        let tree = runner::command_tree();
        let selected = tree.find(&settings.last_command).filter(|command| command.runnable).or_else(|| tree.first_runnable()).map(|command| command.path.clone()).unwrap_or_default();
        Self { tree, selected, sessions: HashMap::new(), running: None, run_at_start }
    }

    /// Version of the command line program, for the navigation.
    pub fn program_version(&self) -> &str {
        &self.tree.version
    }

    fn select(&mut self, path: Vec<String>, settings: &mut Settings, settings_changed: &mut bool) {
        if self.selected != path {
            settings.last_command.clone_from(&path);
            self.selected = path;
            *settings_changed = true;
        }
    }

    /// Takes the result of the worker thread when it is ready; call once per frame.
    pub fn poll(&mut self, ctx: &egui::Context) {
        let Some(running) = &self.running else { return };
        match running.receiver.try_recv() {
            Ok(result) => {
                let path = running.path.clone();
                self.running = None;
                self.sessions.entry(path).or_default().result = Some(result);
            }
            Err(TryRecvError::Empty) => ctx.request_repaint_after(RUNNING_REPAINT_INTERVAL),
            Err(TryRecvError::Disconnected) => {
                let path = running.path.clone();
                self.running = None;
                self.sessions.entry(path).or_default().problem = Some("Komutu çalıştıran iş parçacığı sonuç vermeden sonlandı.".to_string());
            }
        }
    }

    /// Starts `command` with the values of its form on a worker thread (one command runs at a time).
    fn start_run(&mut self, ctx: &egui::Context, command: &CommandNode, settings: &mut Settings, settings_changed: &mut bool) {
        if self.running.is_some() || !command.runnable {
            return;
        }
        let values = session_of(&mut self.sessions, settings, command).values.clone();
        let tokens = match build_arguments(command, &values) {
            Ok(tokens) => tokens,
            Err(problem) => {
                session_of(&mut self.sessions, settings, command).problem = Some(problem.message());
                return;
            }
        };
        session_of(&mut self.sessions, settings, command).problem = None;
        settings.remembered_arguments.insert(command.display_path(), values.without_sensitive(command));
        *settings_changed = true;

        // What is shown and kept never contains a secret; the real tokens only go to the command.
        let shown_tokens = build_arguments(command, &values.masked(command)).unwrap_or_else(|_| command.path.clone());
        let command_line = command_line_text(&self.tree.program, &shown_tokens);
        let values_at_run = values.masked(command);
        let repository_override = settings.repository_override().map(str::to_string);
        let (sender, receiver) = channel();
        let repaint_context = ctx.clone();
        std::thread::spawn(move || {
            let output = runner::run_command(&tokens, repository_override.as_deref());
            // The receiver is gone only when the application is closing.
            let _ = sender.send(ResultView::new(output, command_line, values_at_run));
            repaint_context.request_repaint();
        });
        self.running = Some(RunningCommand { path: command.path.clone(), started: Instant::now(), receiver });
    }

    /// Draws the page; returns true when the settings changed and must be saved.
    pub fn show(&mut self, ui: &mut egui::Ui, settings: &mut Settings) -> bool {
        let mut settings_changed = false;
        widgets::page_header(ui, "Gelişmiş", "Komut satırı araçlarının tamamı. Soldan bir komut seç, alanları doldur ve çalıştır.");
        let clicked = egui::Panel::left("advanced_command_list")
            .resizable(true)
            .default_size(220.0)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.inner_margin(egui::Margin { left: 3, right: 0, top: 3, bottom: spacing::LARGE as i8 }))
            .show(ui, |ui| {
                let list = widgets::stone_panel(ui, egui::Margin::same(12), |ui| {
                    ui.set_min_size(ui.available_size());
                    command_list::show(ui, &self.tree, &self.selected)
                });
                list.inner
            })
            .inner;
        if let Some(path) = clicked {
            self.select(path, settings, &mut settings_changed);
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(egui::Margin { left: spacing::LARGE as i8, right: 3, top: 3, bottom: spacing::LARGE as i8 })).show(ui, |ui| {
            widgets::stone_panel(ui, egui::Margin::same(20), |ui| {
                ui.set_min_size(ui.available_size());
                self.show_command(ui, settings, &mut settings_changed);
            });
        });
        settings_changed
    }

    /// The selected command: description, form, run controls and the last result.
    fn show_command(&mut self, ui: &mut egui::Ui, settings: &mut Settings, settings_changed: &mut bool) {
        let Some(command) = self.tree.find(&self.selected).cloned() else {
            ui.label("Kayıt defterinde komut yok.");
            return;
        };
        ui.label(RichText::new(format!("{} {}", self.tree.program, command.display_path())).font(crate::ui::theme::semibold(20.0)));
        if !command.about.is_empty() {
            ui.label(&command.about);
        }
        if !command.after_help.is_empty() {
            egui::CollapsingHeader::new("Yardım ve örnekler").id_salt(("after_help", &command.path)).show(ui, |ui| {
                ui.label(RichText::new(&command.after_help).monospace());
            });
        }
        ui.add_space(4.0);

        let mut run_requested = std::mem::take(&mut self.run_at_start);
        let program = self.tree.program.clone();
        let running_this = self.running.as_ref().filter(|running| running.path == command.path).map(|running| running.started.elapsed());
        let another_is_running = self.running.is_some() && running_this.is_none();
        let session = session_of(&mut self.sessions, settings, &command);

        egui::CollapsingHeader::new("Argümanlar").id_salt(("arguments", &command.path)).default_open(true).show(ui, |ui| {
            run_requested |= form::show(ui, &command, &mut session.values);
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let can_run = running_this.is_none() && !another_is_running;
            run_requested |= ui.add_enabled_ui(can_run, |ui| widgets::primary_button(ui, None, "▶  Çalıştır").on_hover_text("Ctrl+Enter").clicked()).inner;
            run_requested |= can_run && ui.input(|input| input.modifiers.command && input.key_pressed(egui::Key::Enter));
            if widgets::ghost_button(ui, None, "Varsayılanlar").on_hover_text("Formu komutun varsayılan değerlerine döndürür").clicked() {
                session.values = FormValues::defaults(&command);
                session.problem = None;
            }
            if let Some(elapsed) = running_this {
                ui.spinner();
                ui.label(format!("Çalışıyor… {:.1} sn", elapsed.as_secs_f64()).replace('.', ","));
            } else if another_is_running {
                ui.label(RichText::new("Başka bir komut çalışıyor; bitince çalıştırılabilir.").weak());
            }
        });
        match build_arguments(&command, &session.values.masked(&command)) {
            Ok(tokens) => {
                let command_line = command_line_text(&program, &tokens);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&command_line).monospace().weak());
                    if ui.small_button("Kopyala").on_hover_text("Komut satırını kopyala").clicked() {
                        ui.ctx().copy_text(command_line.clone());
                    }
                });
            }
            Err(problem) => {
                ui.label(RichText::new(problem.message()).weak());
            }
        }
        if let Some(problem) = &session.problem {
            ui.label(RichText::new(problem).color(ui.visuals().error_fg_color));
        }
        ui.separator();

        let action = match &mut session.result {
            Some(result) => result.show(ui, &self.tree, &command),
            None => {
                ui.label(RichText::new("Henüz çalıştırılmadı.").weak());
                None
            }
        };

        if run_requested {
            self.start_run(ui.ctx(), &command, settings, settings_changed);
        }
        if let Some(ResultAction::OpenDetail { path, values }) = action
            && let Some(target) = self.tree.find(&path).cloned()
        {
            // A click on a table link: open that command with the values filled in and run it.
            session_of(&mut self.sessions, settings, &target).values = values;
            self.select(path, settings, settings_changed);
            self.start_run(ui.ctx(), &target, settings, settings_changed);
        }
    }
}
