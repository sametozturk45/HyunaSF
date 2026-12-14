//! `generate client-packet-table`: `src/game/src/client_packet_table.rs` from the original `packet_info.cpp`
//! (`CPacketInfoCG`: header, `sizeof(struct)`, name). Rust port of the former `tools/gen-client-packet-table.py`; the output is
//! byte for byte the script's.
//!
//! Rules (as the script): entries whose header has no constant in the generated protocol crate belong to features
//! switched off in this build and are skipped; the struct is looked up among the generated types by its C++ typedef
//! name without the `TPacket` / `TPacketCG` / `TPacketGC` / `TPacketGG` prefix (and, failing that, also without
//! `Packet`), the first generated file that declares it wins; `sizeof(BYTE)` packets are one byte long.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;
use std::sync::LazyLock;

use anyhow::{Context, Result, bail};
use regex::Regex;

use super::SourceGenerator;

const PACKET_INFO_SOURCE: &str = "extern/legacy/server/src/Server/game/src/packet_info.cpp";
const GENERATED_DIRECTORY: &str = "src/shared/protocol/src/generated";
/// Generated modules searched for packet structs, in the script's order (the first declaration wins).
const STRUCT_MODULES: [&str; 5] = ["client_to_game", "common_packets", "game_to_game", "game_to_client", "tables"];

const BLOCK_START: &str = "CPacketInfoCG::CPacketInfoCG()";
const BLOCK_END: &str = "CPacketInfoCG::~CPacketInfoCG";

static SET_CALL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"Set\(HEADER_CG_(\w+),\s*sizeof\(([\w:]+)\),\s*"(\w+)""#).expect("valid pattern"));
static CLIENT_HEADER_MODULE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)pub mod client_to_game \{(.*?)\n\}").expect("valid pattern"));
static HEADER_CONSTANT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"pub const (\w+): u8").expect("valid pattern"));
static STRUCT_DECLARATION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^pub struct (\w+)").expect("valid pattern"));
static TYPEDEF_PREFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^TPacket(CG|GC|GG)?").expect("valid pattern"));

/// One line of the generated match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientPacketLine {
    /// Header constant name without `HEADER_CG_`.
    pub header: String,
    pub name: String,
    /// The size expression (`1` or `<module::Type as WireCodec>::WIRE_SIZE`).
    pub size_expression: String,
}

/// The inputs, already read.
pub struct ClientPacketSources<'a> {
    pub packet_info: &'a str,
    pub headers: &'a str,
    /// `(module name, file text)` in [`STRUCT_MODULES`] order.
    pub struct_modules: Vec<(&'a str, &'a str)>,
}

/// The table lines and the modules they use.
pub fn collect_client_packets(sources: &ClientPacketSources) -> Result<(Vec<ClientPacketLine>, BTreeSet<String>)> {
    let (Some(start), Some(end)) = (sources.packet_info.find(BLOCK_START), sources.packet_info.find(BLOCK_END)) else {
        bail!("packet_info.cpp içinde CPacketInfoCG kurucusu bulunamadı")
    };
    let block = sources.packet_info.get(start..end).context("CPacketInfoCG kurucusu yıkıcıdan sonra geliyor")?;
    let Some(module) = CLIENT_HEADER_MODULE.captures(sources.headers) else { bail!("headers.rs içinde client_to_game modülü yok") };
    let constants: HashSet<&str> = HEADER_CONSTANT.captures_iter(module.get(1).expect("group").as_str()).map(|captures| captures.get(1).expect("group").as_str()).collect();

    let mut struct_module: BTreeMap<&str, &str> = BTreeMap::new();
    for (module_name, text) in &sources.struct_modules {
        for captures in STRUCT_DECLARATION.captures_iter(text) {
            struct_module.entry(captures.get(1).expect("group").as_str()).or_insert(module_name);
        }
    }

    let mut lines = Vec::new();
    let mut used_modules = BTreeSet::new();
    for captures in SET_CALL.captures_iter(block) {
        let (header, typedef, name) = (&captures[1], &captures[2], &captures[3]);
        if !constants.contains(header) {
            continue; // feature switched off in this build
        }
        let size_expression = if typedef == "BYTE" {
            "1".to_string()
        } else {
            let base = TYPEDEF_PREFIX.replace(typedef, "").into_owned();
            let candidates = [base.clone(), base.replace("Packet", "")];
            let Some((found, module_name)) = candidates.iter().find_map(|candidate| struct_module.get(candidate.as_str()).map(|module_name| (candidate.clone(), *module_name))) else {
                continue;
            };
            used_modules.insert(module_name.to_string());
            format!("<{module_name}::{found} as WireCodec>::WIRE_SIZE")
        };
        lines.push(ClientPacketLine { header: header.to_string(), name: name.to_string(), size_expression });
    }
    Ok((lines, used_modules))
}

/// The Rust source of the table.
pub fn render_client_packet_table(lines: &[ClientPacketLine], used_modules: &BTreeSet<String>) -> String {
    let modules: Vec<&str> = used_modules.iter().map(String::as_str).collect();
    let mut output = vec![
        "//! GENERATED by `hyunasf-tools generate client-packet-table` from the original `packet_info.cpp`; do not edit.".to_string(),
        String::new(),
        "use hyunasf_protocol::generated::headers::client_to_game as header;".to_string(),
        format!("use hyunasf_protocol::generated::{{{}}};", modules.join(", ")),
        "use hyunasf_protocol::wire::WireCodec;".to_string(),
        String::new(),
        "/// Fixed length (header byte included) and name of a client packet. Packets of variable length announce their".to_string(),
        "/// extra bytes in their own fixed part; the connection layer asks the phase handler for them.".to_string(),
        "pub fn client_packet_info(packet_header: u8) -> Option<(usize, &'static str)> {".to_string(),
        "    Some(match packet_header {".to_string(),
    ];
    for line in lines {
        output.push(format!("        header::{} => ({}, \"{}\"),", line.header, line.size_expression, line.name));
    }
    output.extend(["        _ => return None,", "    })", "}", ""].map(String::from));
    output.join("\n")
}

pub struct ClientPacketTableGenerator;

impl SourceGenerator for ClientPacketTableGenerator {
    fn name(&self) -> &'static str {
        "client-packet-table"
    }

    fn description(&self) -> &'static str {
        "İstemci paket tablosu (orijinal packet_info.cpp CPacketInfoCG) -> oyunun client_packet_table.rs dosyası"
    }

    fn target(&self) -> &'static str {
        "src/game/src/client_packet_table.rs"
    }

    fn generate(&self, repository_root: &Path) -> Result<String> {
        let read = |relative: String| -> Result<String> {
            let path = repository_root.join(&relative);
            let bytes = std::fs::read(&path).with_context(|| format!("{} okunamadı", path.display()))?;
            Ok(String::from_utf8_lossy(&bytes).into_owned())
        };
        let packet_info = read(PACKET_INFO_SOURCE.to_string())?;
        let headers = read(format!("{GENERATED_DIRECTORY}/headers.rs"))?;
        let module_texts: Vec<String> = STRUCT_MODULES.iter().map(|module| read(format!("{GENERATED_DIRECTORY}/{module}.rs"))).collect::<Result<_>>()?;
        let sources = ClientPacketSources { packet_info: &packet_info, headers: &headers, struct_modules: STRUCT_MODULES.iter().copied().zip(module_texts.iter().map(String::as_str)).collect() };
        let (lines, used_modules) = collect_client_packets(&sources)?;
        Ok(render_client_packet_table(&lines, &used_modules))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PACKET_INFO: &str = r#"
CPacketInfoCG::CPacketInfoCG()
{
	Set(HEADER_CG_LOGIN, sizeof(TPacketCGLogin), "Login", true);
	Set(HEADER_CG_PONG, sizeof(BYTE), "Pong", true);
	Set(HEADER_CG_KEY_AGREEMENT, sizeof(TPacketKeyAgreement), "KeyAgreement", true);
	Set(HEADER_CG_SWITCHED_OFF, sizeof(TPacketCGOff), "Off", true);
	Set(HEADER_CG_UNKNOWN_TYPE, sizeof(TPacketCGNoSuchStruct), "Unknown", true);
}

CPacketInfoCG::~CPacketInfoCG()
{
	Set(HEADER_CG_AFTER, sizeof(BYTE), "After", true);
}
"#;
    const HEADERS: &str = "pub mod client_to_game {\n    pub const LOGIN: u8 = 1;\n    pub const PONG: u8 = 254;\n    pub const KEY_AGREEMENT: u8 = 251;\n    pub const UNKNOWN_TYPE: u8 = 9;\n    pub const AFTER: u8 = 8;\n}\n";

    fn collect() -> (Vec<ClientPacketLine>, BTreeSet<String>) {
        let sources = ClientPacketSources {
            packet_info: PACKET_INFO,
            headers: HEADERS,
            struct_modules: vec![("client_to_game", "pub struct Login {\n}\n"), ("common_packets", "pub struct KeyAgreement {\n}\npub struct Login {\n}\n")],
        };
        collect_client_packets(&sources).unwrap()
    }

    #[test]
    fn follows_the_script_rules() {
        let (lines, modules) = collect();
        let headers: Vec<&str> = lines.iter().map(|line| line.header.as_str()).collect();
        // SWITCHED_OFF has no constant, UNKNOWN_TYPE no struct, AFTER is outside the constructor.
        assert_eq!(headers, ["LOGIN", "PONG", "KEY_AGREEMENT"]);
        assert_eq!(lines[0].size_expression, "<client_to_game::Login as WireCodec>::WIRE_SIZE");
        assert_eq!(lines[1].size_expression, "1");
        assert_eq!(lines[2].size_expression, "<common_packets::KeyAgreement as WireCodec>::WIRE_SIZE");
        assert_eq!(modules.into_iter().collect::<Vec<_>>(), ["client_to_game", "common_packets"]);
    }

    #[test]
    fn renders_the_match() {
        let (lines, modules) = collect();
        let text = render_client_packet_table(&lines, &modules);
        assert!(text.contains("use hyunasf_protocol::generated::{client_to_game, common_packets};\n"));
        assert!(text.contains("        header::PONG => (1, \"Pong\"),\n"));
        assert!(text.ends_with("        _ => return None,\n    })\n}\n"));
    }
}
