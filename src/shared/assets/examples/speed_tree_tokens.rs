//! Developer helper: prints every token of one `.spt` file from the packs with its payload decoded as text, as
//! `u32` and as `f32`, so that the meaning of a token id can be worked out from real values.
//!
//! `cargo run --release -p hyunasf-assets --example speed_tree_tokens -- <pack folder> <path of the .spt>`

use std::path::PathBuf;

use hyunasf_assets::client_pack::PackCollection;
use hyunasf_assets::formats::object::speed_tree::{PayloadKind, SpeedTree, payload_kind};

fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [pack_directory, tree_path] = arguments.as_slice() else {
        anyhow::bail!("kullanım: speed_tree_tokens <paket klasörü> <.spt yolu>");
    };
    let packs = PackCollection::open(&PathBuf::from(pack_directory))?;
    let data = packs.read(tree_path)?;
    let tree = SpeedTree::parse(&data)?;
    for token in &tree.tokens {
        let description = match payload_kind(token.id) {
            Some(PayloadKind::Empty) => String::new(),
            Some(PayloadKind::Byte) => format!("{}", token.payload[0]),
            Some(PayloadKind::Word) => format!("{} | {}", token.unsigned().unwrap_or_default(), token.real().unwrap_or_default()),
            Some(PayloadKind::Text) => format!("{:?}", token.text()),
            _ => format!("x{} {:?}", token.count, token.reals()),
        };
        println!("{:>6} {description}", token.id);
    }
    if let Some(offset) = tree.extension_offset {
        println!("uzantı bloğu: konum {offset}, {} bayt", data.len() - offset);
    }
    Ok(())
}
