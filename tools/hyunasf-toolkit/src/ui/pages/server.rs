//! "Sunucu": the services of the stack, the management channel, who is in the game, the game masters and the server wide
//! rates. Starting and stopping the server stays on the command line; announcements can be made from here.

use eframe::egui::{self, Align2, RichText, Sense};
use hyunasf_management::requests::OnlineCharacter;
use hyunasf_tools::management::clock::age_text;
use hyunasf_tools::management::presence::Presence;
use hyunasf_tools::management::stack::ServiceState;

use super::PageEvent;
use super::players::{character_row, map_text};
use crate::catalog::labels::grouped_number;
use crate::catalog::players::authority_label;
use crate::ui::icons::{self, Icon};
use crate::ui::management::{GameFacts, Management, Overview};
use crate::ui::navigation::Page;
use crate::ui::theme::{self, Palette, spacing, text_size};
use crate::ui::widgets::{self, Tone};

#[derive(Default)]
pub struct ServerPage;

/// "12 yeniden başlama" is worth a warning; none is not mentioned.
fn service_caption(service: &ServiceState, now: i64) -> String {
    let started = match service.started_at {
        Some(started_at) if service.running => format!("{} başladı", age_text(now - started_at)),
        _ => format!("Çalışmıyor ({})", service.state),
    };
    if service.restart_count > 0 { format!("{started} · {} kez kendiliğinden yeniden başladı", service.restart_count) } else { started }
}

fn service_tile(ui: &mut egui::Ui, width: f32, service: &ServiceState, now: i64) {
    let palette = Palette::of(ui);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 84.0), Sense::hover());
    widgets::paint_card_background(ui, rect, &response);
    let tone = match (service.running, service.restart_count) {
        (false, _) => Tone::Danger,
        (true, 0) => Tone::Success,
        (true, _) => Tone::Warning,
    };
    let color = tone.color(&palette);
    let center = egui::pos2(rect.left() + 40.0, rect.center().y);
    widgets::paint_medallion(ui, center, 20.0, color);
    icons::paint(ui.painter(), egui::Rect::from_center_size(center, egui::Vec2::splat(20.0)), if service.running { Icon::Check } else { Icon::Cross }, color);
    let left = rect.left() + 74.0;
    let text_width = rect.right() - left - 14.0;
    ui.painter().text(egui::pos2(left, rect.top() + 16.0), Align2::LEFT_TOP, service.kind.label(), theme::semibold(text_size::BODY), palette.text_bright);
    ui.painter().text(egui::pos2(rect.right() - 14.0, rect.top() + 18.0), Align2::RIGHT_TOP, &service.service, theme::regular(text_size::TINY), palette.text_faint);
    let caption = widgets::clipped_text(ui, &service_caption(service, now), theme::regular(text_size::SMALL), palette.text_muted, text_width, 2);
    ui.painter().galley(egui::pos2(left, rect.top() + 38.0), caption, palette.text_muted);
}

/// Whether changes reach the running server, and the announcement button when they do.
fn show_channel(ui: &mut egui::Ui, overview: &Overview) -> Option<PageEvent> {
    let mut event = None;
    match &overview.online {
        Ok(_) => {
            ui.horizontal(|ui| {
                widgets::badge(ui, "Yönetim kanalı açık", Tone::Success).on_hover_text("Eşya, para ve atma işlerini çalışan sunucu yapar; oyundaki karakter hemen görür.");
                if widgets::ghost_button(ui, Some(Icon::Players), "Duyuru yap").clicked() {
                    event = Some(PageEvent::WriteAnnouncement);
                }
            });
        }
        Err(problem) if problem.is_closed => widgets::notice(ui, Tone::Neutral, &format!("{} Oyundaki karakterlerde para ve eşya silme yapılamaz, atma ve duyuru kapalıdır. Açmak için: docs/architecture/management-channel.md", problem.text)),
        Err(problem) => widgets::notice(ui, Tone::Danger, &format!("{} Bu düzelene kadar eşya ve para değiştirilemez.", problem.text)),
    }
    ui.add_space(spacing::MEDIUM);
    event
}

/// The characters in the game, as the running server says.
fn show_online(ui: &mut egui::Ui, online: &[OnlineCharacter], overview: &Overview) -> Option<PageEvent> {
    let palette = Palette::of(ui);
    let mut event = None;
    widgets::card(ui, |ui| {
        widgets::section_title(ui, &format!("Oyundakiler ({})", online.len()));
        ui.add_space(spacing::SMALL);
        if online.is_empty() {
            ui.label(RichText::new("Şu an oyunda kimse yok.").color(palette.text_muted));
        }
        for character in online {
            ui.horizontal(|ui| {
                if widgets::link(ui, &character.character_name).clicked() {
                    event = Some(PageEvent::OpenPlayer(character.player_id));
                }
                ui.label(RichText::new(format!("Seviye {} · hesap {}", character.level, character.account_name)).font(theme::regular(text_size::SMALL)).color(palette.text_muted));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(format!("Kanal {} · {}", character.channel, map_text(overview, i64::from(character.map_index)))).font(theme::regular(text_size::SMALL)).color(palette.text)).on_hover_text(&character.core_name);
                });
            });
        }
    });
    event
}

/// The accounts that are connected, from the output of the db service: all there is without the management channel.
fn show_connected_accounts(ui: &mut egui::Ui, facts: &GameFacts, overview: &Overview) -> Option<PageEvent> {
    let palette = Palette::of(ui);
    let mut event = None;
    let online: Vec<_> = facts.characters.iter().filter(|character| matches!(character.presence, Presence::Online { .. })).collect();
    widgets::card(ui, |ui| {
        widgets::section_title(ui, "Oyundaki hesaplar");
        ui.label(RichText::new("Yönetim kanalı kapalıyken yalnız hangi hesabın bağlı olduğu biliniyor, hangi karakterle oynandığı bilinmiyor; bağlı hesapların bütün karakterleri listelenir.").font(theme::regular(text_size::SMALL)).color(palette.text_faint));
        ui.add_space(spacing::SMALL);
        if online.is_empty() {
            ui.label(RichText::new("Şu an oyunda kimse yok.").color(palette.text_muted));
        }
        for character in online {
            if character_row(ui, character, overview, false) {
                event = Some(PageEvent::OpenPlayer(character.id));
            }
        }
    });
    event
}

/// The line under the header: when the data was read, and the button that reads it again.
pub fn refresh_line(ui: &mut egui::Ui, management: &mut Management) {
    let palette = Palette::of(ui);
    ui.horizontal(|ui| {
        if widgets::icon_button(ui, Icon::Refresh, "Şimdi yenile (kendiliğinden 15 saniyede bir yenilenir)").clicked() {
            let ctx = ui.ctx().clone();
            management.refresh(&ctx);
        }
        let text = if management.overview.is_loading() { "Yenileniyor…" } else { "15 saniyede bir yenilenir" };
        ui.label(RichText::new(text).font(theme::regular(text_size::SMALL)).color(palette.text_faint));
    });
}

impl ServerPage {
    pub fn show(&mut self, ui: &mut egui::Ui, management: &mut Management) -> Option<PageEvent> {
        let ctx = ui.ctx().clone();
        management.keep_overview_fresh(&ctx);
        let mut event = None;
        egui::ScrollArea::vertical().id_salt("server_scroll").auto_shrink(false).show(ui, |ui| {
            ui.set_width(ui.available_width() - spacing::MEDIUM);
            widgets::page_header(ui, "Sunucu", "Oyunun şu anki durumu: servisler, oyundakiler, yetkililer ve oranlar.");
            refresh_line(ui, management);
            ui.add_space(spacing::SMALL);
            match management.overview.value().cloned() {
                Some(overview) => event = show_overview(ui, &overview),
                None => match management.overview.problem() {
                    Some(problem) => widgets::notice(ui, Tone::Danger, problem),
                    None => widgets::skeleton_grid(ui, 84.0),
                },
            }
            ui.add_space(spacing::GIANT);
        });
        event
    }
}

fn show_overview(ui: &mut egui::Ui, overview: &Overview) -> Option<PageEvent> {
    let palette = Palette::of(ui);
    let mut event = None;
    let now = overview.stack.taken_at;
    let width = ui.available_width();
    if let Some(problem) = &overview.stack.problem {
        widgets::notice(ui, Tone::Danger, &format!("Servislerin durumu okunamadı: {problem}"));
    } else if overview.stack.services.is_empty() {
        widgets::notice(ui, Tone::Warning, "Sunucu bu bilgisayarda hiç başlatılmamış.");
    }
    let columns = if width >= 1000.0 { 3 } else { 2 };
    let tile_width = (width - spacing::LARGE * (columns as f32 - 1.0)) / columns as f32;
    for row in overview.stack.services.chunks(columns) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = spacing::LARGE;
            for service in row {
                service_tile(ui, tile_width, service, now);
            }
        });
        ui.add_space(spacing::TINY);
    }
    ui.add_space(spacing::MEDIUM);

    event = event.or(show_channel(ui, overview));

    let facts = match &overview.facts {
        Ok(facts) => facts,
        Err(problem) => {
            widgets::notice(ui, Tone::Danger, &format!("Veritabanı okunamadı: {problem}"));
            return event;
        }
    };
    let counts = [("Hesap", facts.population.accounts), ("Karakter", facts.population.characters), ("Lonca", facts.population.guilds), ("Oyunculardaki eşya", facts.population.items)];
    widgets::card(ui, |ui| {
        widgets::fact_grid(ui, &counts.map(|(label, count)| (label.to_string(), grouped_number(count))));
    });
    ui.add_space(spacing::LARGE);

    if let Ok(online) = &overview.online {
        event = event.or(show_online(ui, online, overview));
    } else {
        event = event.or(show_connected_accounts(ui, facts, overview));
    }
    ui.add_space(spacing::LARGE);

    ui.columns(2, |columns| {
        widgets::card(&mut columns[0], |ui| {
            widgets::section_title(ui, "Yetkililer");
            ui.add_space(spacing::SMALL);
            for master in &facts.game_masters {
                ui.horizontal(|ui| {
                    match facts.characters.iter().find(|character| character.name == master.character) {
                        Some(character) => {
                            if widgets::link(ui, &master.character).clicked() {
                                event = Some(PageEvent::OpenPlayer(character.id));
                            }
                        }
                        None => {
                            ui.label(RichText::new(&master.character).color(palette.text_muted)).on_hover_text("Bu adda bir karakter yok");
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| widgets::badge(ui, authority_label(&master.authority), Tone::Accent));
                });
            }
        });
        widgets::card(&mut columns[1], |ui| {
            widgets::section_title(ui, "Oranlar");
            ui.add_space(spacing::SMALL);
            for rate in &facts.rates {
                let scope = match rate.scope.as_str() {
                    "EMPIRE" if rate.scope_id == 0 => "herkes".to_string(),
                    "EMPIRE" => format!("{}. imparatorluk", rate.scope_id),
                    "GUILD" => format!("{}. lonca", rate.scope_id),
                    _ => format!("{}. karakter", rate.scope_id),
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(rate.rate).color(palette.text));
                    ui.label(RichText::new(scope).font(theme::regular(text_size::SMALL)).color(palette.text_muted));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(format!("%{}", rate.percent)).font(theme::semibold(text_size::BODY)).color(palette.text_bright)).on_hover_text(format!("{} tarihine kadar", rate.until));
                    });
                });
            }
            ui.add_space(spacing::SMALL);
            ui.label(RichText::new("Oranlar veritabanındaki kayıttır; buradan değiştirilmez.").font(theme::regular(text_size::SMALL)).color(palette.text_faint));
        });
    });
    ui.add_space(spacing::LARGE);
    if widgets::ghost_button(ui, Some(Icon::Logs), "Sunucunun günlüğünü aç").clicked() {
        event = Some(PageEvent::OpenPage(Page::Logs));
    }
    event
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyunasf_tools::management::stack::ServiceKind;

    #[test]
    fn a_services_state_is_told_in_words() {
        let service = ServiceState { service: "db".to_string(), kind: ServiceKind::DbService, running: true, state: "running".to_string(), started_at: Some(100), restart_count: 0, container: String::new() };
        assert_eq!(service_caption(&service, 400), "5 dakika önce başladı");
        assert!(service_caption(&ServiceState { restart_count: 2, ..service.clone() }, 400).contains("2 kez"));
        assert_eq!(service_caption(&ServiceState { running: false, state: "exited".to_string(), ..service }, 400), "Çalışmıyor (exited)");
    }
}
