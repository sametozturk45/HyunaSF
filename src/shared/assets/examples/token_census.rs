//! Developer helper: reads every pack file ending with a suffix as a grouped text script (`TokenGroup`) and counts
//! how often each key appears, by group path (digits in group names folded to `#`, so `Event00` and `Event01` count
//! together). Shows which keys and variants the real data uses before a reader is written.
//!
//! `cargo run --release -p hyunasf-assets --example token_census -- <pack folder> .msa [--values key]`

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use hyunasf_assets::client_pack::PackCollection;
use hyunasf_assets::formats::eter_pack_index::normalize_pack_path;
use hyunasf_assets::formats::token_text::TokenGroup;

fn fold_digits(name: &str) -> String {
    let folded: String = name.chars().map(|character| if character.is_ascii_digit() { '#' } else { character }).collect();
    let mut collapsed = String::new();
    for character in folded.chars() {
        if !(character == '#' && collapsed.ends_with('#')) {
            collapsed.push(character);
        }
    }
    collapsed
}

fn visit(group: &TokenGroup, path: &str, counts: &mut BTreeMap<String, usize>, values: &mut BTreeMap<String, BTreeMap<String, usize>>, value_keys: &[String]) {
    for key in group.keys() {
        let full = format!("{path}/{key}");
        *counts.entry(full.clone()).or_default() += 1;
        if value_keys.iter().any(|wanted| wanted == key) {
            let value = group.tokens(key).unwrap_or_default().join(" ");
            *values.entry(full).or_default().entry(value).or_default() += 1;
        }
    }
    for child in &group.children {
        let child_path = format!("{path}/{}", fold_digits(&child.name));
        *counts.entry(format!("{child_path}/")).or_default() += 1;
        visit(child, &child_path, counts, values, value_keys);
    }
}

fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [pack_directory, suffix, rest @ ..] = arguments.as_slice() else {
        anyhow::bail!("kullanım: token_census <paket klasörü> <sonek> [--values anahtar]...");
    };
    let value_keys: Vec<String> = rest.chunks(2).filter(|pair| pair[0] == "--values" && pair.len() == 2).map(|pair| pair[1].to_ascii_lowercase()).collect();
    let packs = PackCollection::open(&PathBuf::from(pack_directory))?;
    let paths: BTreeSet<String> = packs.archives().into_iter().filter_map(|(_, archive)| archive.ok()).flat_map(|archive| archive.entries().iter().map(|entry| normalize_pack_path(&entry.filename))).collect();
    let mut counts = BTreeMap::new();
    let mut values = BTreeMap::new();
    let (mut read, mut failed) = (0, Vec::new());
    for path in paths.iter().filter(|path| path.ends_with(suffix.as_str())) {
        match packs.read(path).map_err(|error| error.to_string()).and_then(|data| TokenGroup::parse(&data).map_err(|error| error.to_string())) {
            Ok(group) => {
                read += 1;
                visit(&group, "", &mut counts, &mut values, &value_keys);
            }
            Err(error) => failed.push(format!("{path}: {error}")),
        }
    }
    println!("{read} dosya okundu, {} okunamadı", failed.len());
    for failure in failed.iter().take(20) {
        println!("  HATA {failure}");
    }
    for (key, count) in &counts {
        println!("{count:>7} {key}");
    }
    for (key, distribution) in values {
        println!("== {key}");
        let mut sorted: Vec<_> = distribution.into_iter().collect();
        sorted.sort_by_key(|entry| std::cmp::Reverse(entry.1));
        for (value, count) in sorted.iter().take(40) {
            println!("{count:>7} {value}");
        }
    }
    Ok(())
}
