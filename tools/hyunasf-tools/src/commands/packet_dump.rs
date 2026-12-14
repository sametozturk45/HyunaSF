//! `packet-dump -d cg|gc [HEX...] [--file DOSYA] [--binary DOSYA] [--single]`: cuts plain (decrypted) packet bytes into
//! packets and shows every packet field by field with the generated protocol types (see [`crate::packets::dump`]).
//! Input: hex on the command line, a hex text file (`-` = standard input) or a raw binary file. With
//! `--shared-secret-file` the input may be a captured direction of a connection: the clear text handshake followed by
//! encrypted bytes, decrypted first (see [`crate::packets::stream_cipher`]). The secret is read from a file, never
//! from the command line, so it does not end up in the shell history or the process list.

use std::io::{self, Read, Write};

use anyhow::{Context as _, Result, bail};
use clap::{Arg, ArgAction, ArgMatches, Command};
use serde::Serialize;

use super::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::output::{Report, TextTable};
use crate::packets::catalog::{Direction, packet_catalog};
use crate::packets::debug_fields::shorten_value;
use crate::packets::dump::{FramingMode, PacketRecord, RecordStatus, dump_packets};
use crate::packets::hex_text::parse_hex_text;
use crate::packets::stream_cipher::{EncryptionStartSource, decrypt_stream};

const DIRECTION_ARGUMENT: &str = "direction";
const HEX_ARGUMENT: &str = "hex";
const FILE_ARGUMENT: &str = "file";
const BINARY_ARGUMENT: &str = "binary";
const SINGLE_ARGUMENT: &str = "single";
const SHARED_SECRET_FILE_ARGUMENT: &str = "shared-secret-file";
const ENCRYPTED_FROM_ARGUMENT: &str = "encrypted-from";

/// Longest field value the text output prints before shortening (JSON keeps everything).
const MAXIMUM_TEXT_VALUE_CHARACTERS: usize = 100;

pub struct PacketDumpCommand;

#[derive(Debug, Serialize)]
struct PacketDumpReport {
    direction: Direction,
    input_bytes: usize,
    /// Set when the input was decrypted.
    decryption: Option<DecryptionInfo>,
    packets: Vec<PacketRecord>,
}

#[derive(Debug, Serialize)]
struct DecryptionInfo {
    /// Offset of the first encrypted byte.
    encrypted_from: usize,
    source: EncryptionStartSource,
}

/// Human readable form of a record status.
fn describe_status(status: &RecordStatus) -> String {
    match status {
        RecordStatus::Complete => "tamam".to_string(),
        RecordStatus::Truncated { needed, available } => format!("yarım: {needed} bayt gerekli, {available} bayt var"),
        RecordStatus::UnknownHeader => "bilinmeyen başlık: kalan baytlar çerçevelenmedi".to_string(),
        RecordStatus::InvalidSize { announced } => format!("geçersiz boyut alanı: {announced}"),
    }
}

impl Report for PacketDumpReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        writeln!(output, "{}: {} bayt, {} paket", self.direction.label(), self.input_bytes, self.packets.len())?;
        if let Some(decryption) = &self.decryption {
            let reason = match decryption.source {
                EncryptionStartSource::AfterActivationPacket => "şifreyi açan paketten sonra",
                EncryptionStartSource::Given => "--encrypted-from ile verildi",
                EncryptionStartSource::WholeInput => "açık el sıkışma bulunamadı, girdinin tamamı şifreli sayıldı",
            };
            writeln!(output, "şifre çözüldü: {}. bayttan itibaren ({reason})", decryption.encrypted_from)?;
        }
        for (index, record) in self.packets.iter().enumerate() {
            writeln!(output)?;
            let name = record.name.unwrap_or("?");
            let decoded = record.decoded_as.map(|type_name| format!(" [{type_name}]")).unwrap_or_default();
            let length = record.raw.split_whitespace().count();
            writeln!(output, "#{} @{}  başlık {} (0x{:02x}) {name}{decoded}  {length} bayt  {}", index + 1, record.offset, record.header, record.header, describe_status(&record.status))?;
            if !record.fields.is_empty() {
                let mut table = TextTable::new(["alan", "değer"]);
                for field in &record.fields {
                    table.add_row([field.name.clone(), shorten_value(&field.value, MAXIMUM_TEXT_VALUE_CHARACTERS)]);
                }
                table.write_to(output)?;
            }
            if !record.extra.is_empty() {
                writeln!(output, "ek veri ({} bayt): {}", record.extra.split_whitespace().count(), shorten_value(&record.extra, MAXIMUM_TEXT_VALUE_CHARACTERS))?;
            }
            if record.fields.is_empty() {
                writeln!(output, "ham: {}", shorten_value(&record.raw, MAXIMUM_TEXT_VALUE_CHARACTERS))?;
            }
            for note in &record.notes {
                writeln!(output, "not: {note}")?;
            }
        }
        Ok(())
    }
}

/// Reads the input bytes from exactly one source.
fn read_input(arguments: &ArgMatches) -> Result<Vec<u8>> {
    if let Some(path) = arguments.get_one::<String>(BINARY_ARGUMENT) {
        return std::fs::read(path).with_context(|| format!("{path} okunamadı"));
    }
    let text = if let Some(path) = arguments.get_one::<String>(FILE_ARGUMENT) {
        if path == "-" {
            let mut text = String::new();
            io::stdin().read_to_string(&mut text).context("standart girdi okunamadı")?;
            text
        } else {
            std::fs::read_to_string(path).with_context(|| format!("{path} okunamadı"))?
        }
    } else {
        let parts: Vec<&str> = arguments.get_many::<String>(HEX_ARGUMENT).map(|values| values.map(String::as_str).collect()).unwrap_or_default();
        if parts.is_empty() {
            bail!("girdi yok: hex baytları yazın ya da --file / --binary verin (bkz. --help)");
        }
        parts.join(" ")
    };
    parse_hex_text(&text).context("hex girdisi okunamadı")
}

impl ToolCommand for PacketDumpCommand {
    fn name(&self) -> &'static str {
        "packet-dump"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Paket baytlarını paketlere böler ve protokol yapılarıyla alan alan gösterir (ortak anahtarla şifreli yakalamayı da çözer)")
            .arg(
                Arg::new(DIRECTION_ARGUMENT)
                    .short('d')
                    .long("direction")
                    .required(true)
                    .value_name("YÖN")
                    .value_parser(Direction::NAMES)
                    .help("Baytları kim gönderdi: cg / client (istemci -> oyun), gc / server (oyun -> istemci)"),
            )
            .arg(Arg::new(HEX_ARGUMENT).num_args(1..).value_name("HEX").help("Hex baytlar (01 02 0a, 01020a, 0x01,0x02, 01:02 ...)"))
            .arg(Arg::new(FILE_ARGUMENT).long("file").value_name("DOSYA").conflicts_with_all([HEX_ARGUMENT, BINARY_ARGUMENT]).help("Hex metni dosyası ('-' = standart girdi); satır başı ofsetleri ('0010:') ve # yorumları atlanır"))
            .arg(Arg::new(BINARY_ARGUMENT).long("binary").value_name("DOSYA").conflicts_with(HEX_ARGUMENT).help("Ham bayt dosyası"))
            .arg(
                Arg::new(SINGLE_ARGUMENT)
                    .long("single")
                    .action(ArgAction::SetTrue)
                    .help("Girdinin tamamı tek paket: yapıdan sonraki her şey ek veri (içeriğe göre ek veri taşıyan istemci paketleri için)"),
            )
            .arg(
                Arg::new(SHARED_SECRET_FILE_ARGUMENT)
                    .long(SHARED_SECRET_FILE_ARGUMENT)
                    .value_name("DOSYA")
                    .help("Bağlantının ortak anahtarı (hex metni dosyası): girdi önce çözülür. Açık el sıkışma girdideyse şifreli kısım kendiliğinden bulunur"),
            )
            .arg(
                Arg::new(ENCRYPTED_FROM_ARGUMENT)
                    .long(ENCRYPTED_FROM_ARGUMENT)
                    .value_name("OFSET")
                    .value_parser(clap::value_parser!(usize))
                    .requires(SHARED_SECRET_FILE_ARGUMENT)
                    .help("Şifreli kısmın başladığı bayt (varsayılan: oyun->istemci KEY_AGREEMENT_COMPLETED, istemci->oyun KEY_AGREEMENT paketinden sonrası)"),
            )
            .after_help(
                "Baytlar şifresiz olmalı (başlık baytı ilk bayt); şifreli yakalama için --shared-secret-file. Bilinmeyen başlıkta ya da yarım pakette durulur; çıkış kodu 1.\n\n\
                 Örnekler:\n  hyunasf-tools packet-dump -d gc 02 d2 04 00 00\n  hyunasf-tools packet-dump -d cg --file paket.txt\n  \
                 hyunasf-tools packet-dump -d cg --single 37 ...\n  hyunasf-tools packet-dump -d gc --binary oyun-istemci.bin --shared-secret-file anahtar.txt\n  xxd -p yakalama.bin | hyunasf-tools packet-dump -d gc --file - --format json",
            )
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let direction = Direction::from_name(arguments.get_one::<String>(DIRECTION_ARGUMENT).expect("required")).expect("checked by clap");
        let mode = if arguments.get_flag(SINGLE_ARGUMENT) { FramingMode::SinglePacket } else { FramingMode::Stream };
        let mut bytes = read_input(arguments)?;
        let catalog = packet_catalog(direction);
        let mut decryption = None;
        if let Some(path) = arguments.get_one::<String>(SHARED_SECRET_FILE_ARGUMENT) {
            let secret_text = std::fs::read_to_string(path).with_context(|| format!("{path} okunamadı"))?;
            let shared_secret = parse_hex_text(&secret_text).with_context(|| format!("{path}: ortak anahtar hex olarak okunamadı"))?;
            let decrypted = decrypt_stream(&bytes, direction, &catalog, &shared_secret, arguments.get_one::<usize>(ENCRYPTED_FROM_ARGUMENT).copied())?;
            decryption = Some(DecryptionInfo { encrypted_from: decrypted.encrypted_from, source: decrypted.source });
            bytes = decrypted.bytes;
        }
        let packets = dump_packets(&bytes, &catalog, mode);
        let has_problems = packets.iter().any(|record| record.status != RecordStatus::Complete);
        context.emit(&PacketDumpReport { direction, input_bytes: bytes.len(), decryption, packets })?;
        Ok(if has_problems { CommandOutcome::ProblemsFound } else { CommandOutcome::Success })
    }
}
