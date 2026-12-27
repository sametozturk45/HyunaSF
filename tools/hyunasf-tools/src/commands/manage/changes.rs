//! The changing commands: `give-item`, `edit-item`, `remove-item`, `set-money`, `change-cash`, `set-biologist`, `account-status`, `kick`, `announce`. Which way a
//! change takes (the running server or the database) is decided in [`crate::management::changes`].

use std::io::{self, Write};

use anyhow::{Context, Result, ensure};
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use hyunasf_management::requests::{ItemBonus, ItemGift};
use hyunasf_management::session::ToolKind;
use serde::Serialize;

use super::players::{NamedItem, item_name, item_names, write_items};
use super::{address, character_argument, character_of, mode_of, write_argument};
use crate::commands::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::management::biologist::{BiologistChange, BiologistMission, BiologistProgress};
use crate::management::changes::{CashChange, ChangeMode, ChangeService, ItemChange};
use crate::management::database::with_database;
use crate::management::items::apply_number;
use crate::management::placement::ItemEdit;
use crate::management::players::find_character;
use crate::output::Report;

const VNUM_ARGUMENT: &str = "vnum";
const COUNT_ARGUMENT: &str = "count";
const BONUS_ARGUMENT: &str = "bonus";
const STONE_ARGUMENT: &str = "stone";
const ITEM_ID_ARGUMENT: &str = "item-id";
const YANG_ARGUMENT: &str = "yang";
const WON_ARGUMENT: &str = "won";
const TEXT_ARGUMENT: &str = "text";
const STATUS_ARGUMENT: &str = "status";
const NO_BONUS_ARGUMENT: &str = "no-bonus";
const ADD_ARGUMENT: &str = "add";
const SET_ARGUMENT: &str = "set";
const MISSION_ARGUMENT: &str = "mission";
const COLLECTED_ARGUMENT: &str = "collected";
const END_WAIT_ARGUMENT: &str = "end-wait";
const STATUS_NAMES: [&str; 2] = ["block", "open"];

/// What a changing command did, or would do.
#[derive(Serialize)]
struct ChangeReport<Change: Serialize> {
    written: bool,
    /// The sentence the text output starts with.
    #[serde(skip)]
    sentence: String,
    #[serde(flatten)]
    change: Change,
    #[serde(skip_serializing_if = "Option::is_none")]
    named_item: Option<NamedItem>,
    /// The `note` of the change, for the text output.
    #[serde(skip)]
    advice: String,
}

impl<Change: Serialize> Report for ChangeReport<Change> {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        writeln!(output, "{}", self.sentence)?;
        if let Some(item) = &self.named_item {
            write_items(output, std::slice::from_ref(item))?;
        }
        if !self.advice.is_empty() {
            writeln!(output, "{}", self.advice)?;
        }
        if !self.written {
            writeln!(output, "Hiçbir şey yazılmadı; yapmak için --write ekle.")?;
        }
        Ok(())
    }
}

fn service(context: &ToolContext) -> Result<ChangeService> {
    ChangeService::of_stack(&context.paths, ToolKind::Tools)
}

fn character_id(arguments: &ArgMatches, context: &ToolContext) -> Result<u32> {
    with_database(&address(context)?, async |database| find_character(database, character_of(arguments)).await)
}

/// "Anna: verildi (yönetim kanalı): 5 x Kılıç+9 (19), eşya no 100".
fn emit_item_change(context: &ToolContext, mut change: ItemChange, done: &str, planned: &str, mode: ChangeMode) -> Result<()> {
    let names = item_names(context)?;
    let written = mode == ChangeMode::Apply;
    let number = if change.item_id == 0 { String::new() } else { format!(", eşya no {}", change.item_id) };
    let sentence = format!("{}: {} ({}): {} x {} ({}){number}", change.character, if written { done } else { planned }, change.route.label(), change.count, item_name(&names, change.vnum), change.vnum);
    let named_item = change.item.take().map(|item| NamedItem::new(item, &names));
    let advice = change.note.clone();
    context.emit(&ChangeReport { written, sentence, change, named_item, advice })
}

/// `MAX_HP=2000` as a bonus.
fn parse_bonus(text: &str) -> Result<ItemBonus> {
    let (name, value) = text.split_once('=').with_context(|| format!("efsun '{text}' anlaşılamadı (beklenen: TÜR=DEĞER, ör. MAX_HP=2000)"))?;
    let kind = apply_number(name).with_context(|| format!("'{name}' adında bir efsun türü yok"))?;
    let value = value.trim().parse::<i16>().with_context(|| format!("'{value}' geçerli bir efsun değeri değil"))?;
    Ok(ItemBonus { kind, value })
}

pub struct GiveItemCommand;

impl ToolCommand for GiveItemCommand {
    fn name(&self) -> &'static str {
        "give-item"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Yeni bir eşya oluşturup karakterin envanterine koyar")
            .arg(character_argument())
            .arg(Arg::new(VNUM_ARGUMENT).value_name("VNUM").required(true).value_parser(value_parser!(u32)).help("Eşya numarası"))
            .arg(Arg::new(COUNT_ARGUMENT).long(COUNT_ARGUMENT).value_name("ADET").default_value("1").value_parser(value_parser!(u32)).help("Adet (üst üste konan eşyalarda en çok 200)"))
            .arg(Arg::new(BONUS_ARGUMENT).long(BONUS_ARGUMENT).value_name("TÜR=DEĞER").action(ArgAction::Append).help("Efsun (ör. MAX_HP=2000); 7 taneye kadar tekrarlanabilir"))
            .arg(Arg::new(STONE_ARGUMENT).long(STONE_ARGUMENT).value_name("VNUM").action(ArgAction::Append).value_parser(value_parser!(u32)).help("Yuvasına takılacak taş; yuva sayısı kadar tekrarlanabilir"))
            .arg(write_argument())
            .after_help("Örnekler:\n  hyunasf-tools manage give-item Anna 27001 --count 200\n  hyunasf-tools manage give-item Anna 19 --bonus MAX_HP=2000 --bonus CRITICAL_PCT=10 --stone 28430 --write\n\nYönetim kanalı açıksa eşyayı çalışan sunucu verir ve oyundaki karakter hemen görür. Kapalıysa veritabanına yazılır; eşya, sunucu karakteri yeniden okuyunca görünür.")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let bonuses = arguments.get_many::<String>(BONUS_ARGUMENT).unwrap_or_default().map(|text| parse_bonus(text)).collect::<Result<Vec<_>>>()?;
        let gift = ItemGift {
            vnum: arguments.get_one::<u32>(VNUM_ARGUMENT).copied().unwrap_or(0), // clap requires it
            count: arguments.get_one::<u32>(COUNT_ARGUMENT).copied().unwrap_or(1),
            bonuses: (!bonuses.is_empty()).then_some(bonuses),
            stones: arguments.get_many::<u32>(STONE_ARGUMENT).unwrap_or_default().copied().collect(),
        };
        let mode = mode_of(arguments);
        let given = service(context)?.give_item(character_id(arguments, context)?, &gift, mode)?;
        emit_item_change(context, given, "verildi", "verilecek", mode)?;
        Ok(CommandOutcome::Success)
    }
}

pub struct EditItemCommand;

impl ToolCommand for EditItemCommand {
    fn name(&self) -> &'static str {
        "edit-item"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Karakterin bir eşyasının adedini, efsunlarını ya da taşlarını değiştirir")
            .arg(character_argument())
            .arg(Arg::new(ITEM_ID_ARGUMENT).value_name("EŞYA_NO").required(true).value_parser(value_parser!(u32)).help("Eşyanın kendi numarası ('manage player' çıktısındaki 'no', vnum değil)"))
            .arg(Arg::new(COUNT_ARGUMENT).long(COUNT_ARGUMENT).value_name("ADET").value_parser(value_parser!(u32)).help("Yeni adet (üst üste konan eşyalarda en çok 200)"))
            .arg(Arg::new(BONUS_ARGUMENT).long(BONUS_ARGUMENT).value_name("TÜR=DEĞER").action(ArgAction::Append).help("Efsun (ör. MAX_HP=2000); verilenler eskilerin hepsinin yerine geçer, 7 taneye kadar tekrarlanabilir"))
            .arg(Arg::new(NO_BONUS_ARGUMENT).long(NO_BONUS_ARGUMENT).action(ArgAction::SetTrue).conflicts_with(BONUS_ARGUMENT).help("Bütün efsunları siler"))
            .arg(Arg::new(STONE_ARGUMENT).long(STONE_ARGUMENT).value_name("VNUM").action(ArgAction::Append).value_parser(value_parser!(u32)).help("İlk yuvadan başlayarak takılacak taş, 0: yuvayı boşaltır; yuva sayısı kadar tekrarlanabilir"))
            .arg(write_argument())
            .after_help("Örnekler:\n  hyunasf-tools manage edit-item Anna 4280000001 --count 150 --write\n  hyunasf-tools manage edit-item Anna 4280000002 --bonus MAX_HP=2000 --stone 28430 --write\n\nVerilmeyen özellik olduğu gibi kalır. Yalnız hesap oyunda değilken (çıkalı 10 dakikayı geçince) yapılır.")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let bonuses = arguments.get_many::<String>(BONUS_ARGUMENT).unwrap_or_default().map(|text| parse_bonus(text)).collect::<Result<Vec<_>>>()?;
        let edit = ItemEdit {
            count: arguments.get_one::<u32>(COUNT_ARGUMENT).copied(),
            bonuses: (arguments.get_flag(NO_BONUS_ARGUMENT) || !bonuses.is_empty()).then_some(bonuses),
            stones: arguments.get_many::<u32>(STONE_ARGUMENT).map(|stones| stones.copied().collect()),
        };
        ensure!(edit != ItemEdit::default(), "--count, --bonus, --no-bonus ya da --stone gerekli");
        let item_id = arguments.get_one::<u32>(ITEM_ID_ARGUMENT).copied().unwrap_or(0); // clap requires it
        let mode = mode_of(arguments);
        let edited = service(context)?.edit_item(character_id(arguments, context)?, item_id, &edit, mode)?;
        emit_item_change(context, edited, "değiştirildi", "değiştirilecek", mode)?;
        Ok(CommandOutcome::Success)
    }
}

pub struct RemoveItemCommand;

impl ToolCommand for RemoveItemCommand {
    fn name(&self) -> &'static str {
        "remove-item"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Karakterin bir eşyasını siler")
            .arg(character_argument())
            .arg(Arg::new(ITEM_ID_ARGUMENT).value_name("EŞYA_NO").required(true).value_parser(value_parser!(u32)).help("Eşyanın kendi numarası ('manage player' çıktısındaki 'no', vnum değil)"))
            .arg(write_argument())
            .after_help("Örnek:\n  hyunasf-tools manage remove-item Anna 4280000001 --write\n\nYönetim kanalı kapalıysa ve depodaki eşyalarda, ancak hesap oyunda değilken silinir.")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let item_id = arguments.get_one::<u32>(ITEM_ID_ARGUMENT).copied().unwrap_or(0); // clap requires it
        let mode = mode_of(arguments);
        let removed = service(context)?.remove_item(character_id(arguments, context)?, item_id, mode)?;
        emit_item_change(context, removed, "silindi", "silinecek", mode)?;
        Ok(CommandOutcome::Success)
    }
}

pub struct SetMoneyCommand;

impl ToolCommand for SetMoneyCommand {
    fn name(&self) -> &'static str {
        "set-money"
    }

    fn definition(&self) -> Command {
        let amount = |name: &'static str, help: &'static str| Arg::new(name).long(name).value_name("MİKTAR").value_parser(value_parser!(u32)).help(help);
        Command::new(self.name())
            .about("Karakterin Yang ve Won miktarını değiştirir")
            .arg(character_argument())
            .arg(amount(YANG_ARGUMENT, "Yeni Yang miktarı (en çok 2 000 000 000)"))
            .arg(amount(WON_ARGUMENT, "Yeni Won miktarı (en çok 1000)"))
            .arg(write_argument())
            .after_help("Örnek:\n  hyunasf-tools manage set-money Anna --yang 1000000 --write\n\nYönetim kanalı kapalıysa ancak hesap oyunda değilken değiştirilir.")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let (gold, cheque) = (arguments.get_one::<u32>(YANG_ARGUMENT).copied(), arguments.get_one::<u32>(WON_ARGUMENT).copied());
        ensure!(gold.is_some() || cheque.is_some(), "--yang ya da --won gerekli");
        let mode = mode_of(arguments);
        let change = service(context)?.set_money(character_id(arguments, context)?, gold, cheque, mode)?;
        let sentence = format!("{} ({}): Yang {} > {}, Won {} > {}", change.character, change.route.label(), change.old_gold, change.new_gold, change.old_cheque, change.new_cheque);
        let advice = change.note.clone();
        context.emit(&ChangeReport { written: mode == ChangeMode::Apply, sentence, change, named_item: None, advice })?;
        Ok(CommandOutcome::Success)
    }
}

pub struct ChangeCashCommand;

impl ToolCommand for ChangeCashCommand {
    fn name(&self) -> &'static str {
        "change-cash"
    }

    fn definition(&self) -> Command {
        let amount = |name: &'static str, help: &'static str| Arg::new(name).long(name).value_name("MİKTAR").allow_hyphen_values(true).value_parser(value_parser!(i64)).help(help);
        Command::new(self.name())
            .about("Karakterin hesabına EP (nesne market parası) ekler ya da miktarını belirler")
            .arg(character_argument())
            .arg(amount(ADD_ARGUMENT, "Eklenecek EP; eksi değer düşer").conflicts_with(SET_ARGUMENT))
            .arg(amount(SET_ARGUMENT, "Hesabın yeni EP miktarı"))
            .arg(write_argument())
            .after_help("Örnek:\n  hyunasf-tools manage change-cash Anna --add 500 --write\n\nEP hesaba aittir, bütün karakterleri ortak kullanır. Oyuncu oyundayken de değiştirilebilir.")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let amount = |name: &str| arguments.get_one::<i64>(name).copied();
        let change = amount(ADD_ARGUMENT).map(CashChange::Add).or(amount(SET_ARGUMENT).map(CashChange::Set)).context("--add ya da --set gerekli")?;
        let mode = mode_of(arguments);
        let changed = service(context)?.change_cash(character_id(arguments, context)?, change, mode)?;
        let sentence = format!("{} (hesap no {}): EP {} > {}", changed.character, changed.account_id, changed.old_cash, changed.new_cash);
        context.emit(&ChangeReport { written: mode == ChangeMode::Apply, sentence, change: changed, named_item: None, advice: String::new() })?;
        Ok(CommandOutcome::Success)
    }
}

/// "3. görev, 4 / 15 eşya".
pub(super) fn progress_text(progress: BiologistProgress, missions: &[BiologistMission]) -> String {
    match missions.iter().find(|mission| mission.number == progress.mission) {
        Some(mission) => format!("{}. görev, {} / {} eşya", u32::from(progress.mission) + 1, progress.collected, mission.item_count),
        None => "bütün görevler bitti".to_string(),
    }
}

pub struct SetBiologistCommand;

impl ToolCommand for SetBiologistCommand {
    fn name(&self) -> &'static str {
        "set-biologist"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Karakterin biyolog görevlerindeki yerini değiştirir")
            .arg(character_argument())
            .arg(Arg::new(MISSION_ARGUMENT).long(MISSION_ARGUMENT).value_name("SIRA").value_parser(value_parser!(u8).range(1..)).help("Yapılacak görevin sırası, 1'den başlar; görev sayısının bir fazlası: hepsi bitti"))
            .arg(Arg::new(COLLECTED_ARGUMENT).long(COLLECTED_ARGUMENT).value_name("ADET").value_parser(value_parser!(u16)).help("O görevde teslim edilmiş eşya sayısı"))
            .arg(Arg::new(END_WAIT_ARGUMENT).long(END_WAIT_ARGUMENT).action(ArgAction::SetTrue).help("Bekleme süresini sıfırlar"))
            .arg(write_argument())
            .after_help("Örnek:\n  hyunasf-tools manage set-biologist Anna --mission 3 --collected 5 --write\n\nBaşka bir göreve geçince teslim sayısı ve bekleme sıfırlanır. Atlanan görevlerin kalıcı bonusları verilmez. Yalnız hesap oyunda değilken (çıkalı 10 dakikayı geçince) yapılır.")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let change = BiologistChange {
            mission: arguments.get_one::<u8>(MISSION_ARGUMENT).map(|position| position - 1), // clap starts at 1
            collected: arguments.get_one::<u16>(COLLECTED_ARGUMENT).copied(),
            end_wait: arguments.get_flag(END_WAIT_ARGUMENT),
        };
        ensure!(change != BiologistChange::default(), "--mission, --collected ya da --end-wait gerekli");
        let mode = mode_of(arguments);
        let changed = service(context)?.set_biologist(character_id(arguments, context)?, &change, mode)?;
        let sentence = format!("{}: biyolog {} > {}", changed.character, progress_text(changed.old, &changed.missions), progress_text(changed.new, &changed.missions));
        context.emit(&ChangeReport { written: mode == ChangeMode::Apply, sentence, change: changed, named_item: None, advice: String::new() })?;
        Ok(CommandOutcome::Success)
    }
}

pub struct AccountStatusCommand;

impl ToolCommand for AccountStatusCommand {
    fn name(&self) -> &'static str {
        "account-status"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Karakterin hesabını engeller ya da açar")
            .arg(character_argument())
            .arg(Arg::new(STATUS_ARGUMENT).value_name("DURUM").required(true).value_parser(STATUS_NAMES).help("block: giriş engellenir, open: engel kalkar"))
            .arg(write_argument())
            .after_help("Örnek:\n  hyunasf-tools manage account-status Anna block --write")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let blocked = arguments.get_one::<String>(STATUS_ARGUMENT).is_some_and(|status| status == STATUS_NAMES[0]);
        let mode = mode_of(arguments);
        let change = service(context)?.set_account_blocked(character_id(arguments, context)?, blocked, mode)?;
        let sentence = format!("{} numaralı hesap: {} > {}", change.account_id, change.old_status, change.new_status);
        let advice = change.note.to_string();
        context.emit(&ChangeReport { written: mode == ChangeMode::Apply, sentence, change, named_item: None, advice })?;
        Ok(CommandOutcome::Success)
    }
}

pub struct KickCommand;

impl ToolCommand for KickCommand {
    fn name(&self) -> &'static str {
        "kick"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Oyundaki karakteri kaydedip oyundan atar (yönetim kanalı açık olmalı)")
            .arg(character_argument())
            .arg(write_argument())
            .after_help("Örnek:\n  hyunasf-tools manage kick Anna --write\n\nYeniden girmesini de engellemek için önce: manage account-status Anna block --write")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let mode = mode_of(arguments);
        let character = service(context)?.kick(character_id(arguments, context)?, mode)?;
        let written = mode == ChangeMode::Apply;
        #[derive(Serialize)]
        struct Kicked {
            character: String,
        }
        context.emit(&ChangeReport { written, sentence: format!("{character}: oyundan {}", if written { "atıldı" } else { "atılacak" }), change: Kicked { character }, named_item: None, advice: String::new() })?;
        Ok(CommandOutcome::Success)
    }
}

pub struct AnnounceCommand;

impl ToolCommand for AnnounceCommand {
    fn name(&self) -> &'static str {
        "announce"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Bütün kanallarda oyundaki herkese bir satır duyuru gösterir (yönetim kanalı açık olmalı)")
            .arg(Arg::new(TEXT_ARGUMENT).value_name("METİN").required(true).help("Duyurunun metni: tek satır, en çok 255 karakter"))
            .arg(write_argument())
            .after_help("Örnek:\n  hyunasf-tools manage announce \"Sunucu 10 dakika sonra bakıma girecek\" --write")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let text = arguments.get_one::<String>(TEXT_ARGUMENT).cloned().unwrap_or_default(); // clap requires it
        let mode = mode_of(arguments);
        let reached = service(context)?.announce(&text, mode)?;
        let sentence = match reached {
            Some(reached) => format!("Duyuruldu, {reached} karakter gördü: {text}"),
            None => format!("Duyurulacak: {text}"),
        };
        #[derive(Serialize)]
        struct Announced {
            text: String,
            #[serde(skip_serializing_if = "Option::is_none")]
            reached: Option<u32>,
        }
        context.emit(&ChangeReport { written: mode == ChangeMode::Apply, sentence, change: Announced { text, reached }, named_item: None, advice: String::new() })?;
        Ok(CommandOutcome::Success)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bonuses_are_read_from_the_command_line() {
        assert_eq!(parse_bonus("MAX_HP=2000").unwrap(), ItemBonus { kind: 1, value: 2000 });
        assert_eq!(parse_bonus("apply_max_hp = -5").unwrap(), ItemBonus { kind: 1, value: -5 });
        for wrong in ["MAX_HP", "NOTHING_KNOWN=1", "MAX_HP=lots", "MAX_HP=40000"] {
            assert!(parse_bonus(wrong).is_err(), "{wrong}");
        }
    }
}
