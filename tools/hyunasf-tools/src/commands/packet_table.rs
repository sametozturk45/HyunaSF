//! `packet-table [cg|gc] [BAŞLIK|AD]`: the packet header table of one direction (header number, name, length rule,
//! generated type used for decoding). The Rust side of the former `tools/gen-client-packet-table.py` listing; the data comes
//! from the game's `client_packet_table` (client -> game) and the Rust client's `server_packets` (game -> client).

use std::io::{self, Write};

use anyhow::{Result, bail};
use clap::{Arg, ArgMatches, Command};
use serde::Serialize;

use super::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::output::{Report, TextTable};
use crate::packets::catalog::{Direction, PacketEntry, packet_catalog};

const DIRECTION_ARGUMENT: &str = "direction";
const FILTER_ARGUMENT: &str = "filter";

pub struct PacketTableCommand;

#[derive(Debug, Serialize)]
struct PacketTableReport {
    direction: Direction,
    packets: Vec<PacketEntry>,
}

impl Report for PacketTableReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        let decoded = self.packets.iter().filter(|entry| entry.decoder.is_some()).count();
        writeln!(output, "{}: {} başlık, {decoded} tanesi alan alan çözülebilir", self.direction.label(), self.packets.len())?;
        let mut table = TextTable::new(["başlık", "hex", "ad", "uzunluk", "çözüm türü"]);
        for entry in &self.packets {
            table.add_row([
                entry.header.to_string(),
                format!("0x{:02x}", entry.header),
                entry.name.to_string(),
                entry.length.describe(),
                entry.decoder.map(|decoder| decoder.type_name).unwrap_or("-").to_string(),
            ]);
        }
        table.write_to(output)
    }
}

/// Keeps the entries that match `filter`: a header number (decimal or `0x..`, exact) or else part of a name (case
/// insensitive).
fn filter_entries(entries: Vec<PacketEntry>, filter: &str) -> Vec<PacketEntry> {
    let header = filter.strip_prefix("0x").map_or_else(|| filter.parse::<u8>().ok(), |hex| u8::from_str_radix(hex, 16).ok());
    if let Some(header) = header {
        return entries.into_iter().filter(|entry| entry.header == header).collect();
    }
    let lowercase = filter.to_lowercase();
    entries.into_iter().filter(|entry| entry.name.to_lowercase().contains(&lowercase)).collect()
}

impl ToolCommand for PacketTableCommand {
    fn name(&self) -> &'static str {
        "packet-table"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Paket başlık tablosu: numara <-> ad <-> uzunluk <-> çözüm türü (istemci->oyun ya da oyun->istemci)")
            .arg(Arg::new(DIRECTION_ARGUMENT).value_name("YÖN").value_parser(Direction::NAMES).default_value("cg").help("cg / client: istemci -> oyun; gc / server: oyun -> istemci"))
            .arg(Arg::new(FILTER_ARGUMENT).value_name("BAŞLIK|AD").help("Sadece bu başlık numarası (10 ya da 0x0a) ya da adında bu metin geçenler"))
            .after_help(
                "Uzunluk sütunu: sayı = sabit uzunluk (başlık dahil); 'N+?' = en az N bayt, içeriğe bağlı ek veri gelebilir;\n\
                 'u16 boyut' / 'i32 boyut' = başlıktan sonraki alan paketin toplam uzunluğu.\n\n\
                 Örnekler:\n  hyunasf-tools packet-table\n  hyunasf-tools packet-table gc chat\n  hyunasf-tools packet-table gc 0x0f --format json",
            )
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let direction_name = arguments.get_one::<String>(DIRECTION_ARGUMENT).expect("has a default");
        let direction = Direction::from_name(direction_name).expect("checked by clap");
        let mut packets = packet_catalog(direction);
        if let Some(filter) = arguments.get_one::<String>(FILTER_ARGUMENT) {
            packets = filter_entries(packets, filter);
            if packets.is_empty() {
                bail!("'{filter}' ile eşleşen paket yok ({})", direction.label());
            }
        }
        context.emit(&PacketTableReport { direction, packets })?;
        Ok(CommandOutcome::Success)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_by_number_hex_and_name() {
        let catalog = packet_catalog(Direction::GameToClient);
        let chat = catalog.iter().find(|entry| entry.name == "Chat").unwrap().header;
        assert_eq!(filter_entries(catalog.clone(), &chat.to_string()).len(), 1);
        assert_eq!(filter_entries(catalog.clone(), &format!("0x{chat:02x}"))[0].name, "Chat");
        assert!(filter_entries(catalog.clone(), "CHAT").iter().all(|entry| entry.name.to_lowercase().contains("chat")));
        assert!(filter_entries(catalog, "no such packet").is_empty());
    }
}
