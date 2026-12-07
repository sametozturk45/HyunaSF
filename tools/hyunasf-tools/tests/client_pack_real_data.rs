//! The pack reader and the asset tables against the real client packs. Every test returns silently when the client
//! is not in the repository (`extern/` is not always present).

use std::path::PathBuf;

use hyunasf_tools::client_assets::ClientAssets;
use hyunasf_tools::client_pack::PackCollection;
use hyunasf_tools::context::DataPaths;

fn pack_directory() -> Option<PathBuf> {
    let directory = DataPaths::built_in().client_pack_directory();
    directory.join("Index").is_file().then_some(directory)
}

fn cache_directory(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("hyunasf-client-assets-test-{name}-{}", std::process::id()))
}

#[test]
fn every_listed_pack_opens_and_text_files_decode() {
    let Some(directory) = pack_directory() else { return };
    let collection = PackCollection::open(&directory).unwrap();
    assert!(collection.pack_names().len() >= 30);
    for (name, archive) in collection.archives() {
        let archive = archive.unwrap_or_else(|error| panic!("{name}: {error:#}"));
        assert!(!archive.entries().is_empty(), "{name}");
    }
    assert!(collection.distinct_path_count() > 100_000);

    // Decryption + decompression + checksum: a text file whose content is recognisable.
    let item_list = collection.read("ITEM_LIST.TXT").unwrap();
    assert!(item_list.starts_with(b"1\tETC\ticon/item/money.tga"));
    let race_description = collection.read("d:\\ymir work\\monster\\wolf\\wolf.msm").unwrap();
    assert!(String::from_utf8_lossy(&race_description).contains("RaceDataScript"));
    assert!(collection.read("no/such/file.txt").is_err());
}

#[test]
fn one_pack_reads_completely() {
    let Some(directory) = pack_directory() else { return };
    let collection = PackCollection::open(&directory).unwrap();
    // The icon pack is small (16 MB): every entry must decode.
    let archive = collection.archive("icon").unwrap();
    for entry in archive.entries() {
        archive.read(entry).unwrap_or_else(|error| panic!("{}: {error:#}", entry.filename));
    }
}

#[test]
fn item_and_mob_assets_resolve() {
    let Some(directory) = pack_directory() else { return };
    let cache = cache_directory("assets");
    let assets = ClientAssets::open(&directory, Some(&cache)).unwrap();
    assert!(assets.item_table().len() > 10_000);
    assert!(assets.race_table().len() > 2_000);

    assert_eq!(assets.item_icon_path(19), Some("icon/item/00010.tga"));
    assert_eq!(assets.item_model_path(19).as_deref(), Some("d:/ymir work/item/weapon/00010.gr2"));
    assert_eq!(assets.mob_model_path(101).as_deref(), Some("d:/ymir work/monster/stray_dog/stray_dog.gr2"));
    assert_eq!(assets.mob_model_path(4_000_000_000), None);

    // Decoded once from the pack, then again from the disk cache: same pixels.
    let icon = assets.load_item_icon(19).unwrap();
    assert_eq!((icon.width, icon.height), (32, 64));
    assert!(icon.rgba.as_chunks::<4>().0.iter().any(|pixel| pixel[3] != 0));
    assert!(std::fs::read_dir(cache.join("images")).unwrap().count() >= 1);
    assert_eq!(assets.load_item_icon(19).unwrap(), icon);
    let _ = std::fs::remove_dir_all(&cache);
}

#[test]
fn every_icon_format_in_the_item_list_decodes() {
    let Some(directory) = pack_directory() else { return };
    let assets = ClientAssets::open(&directory, None).unwrap();
    // One sample per extension / folder keeps the test fast.
    for path in ["icon/item/00010.tga", "icon/hair/45019.sub", "icon/item/money.tga"] {
        let image = assets.load_image(path).unwrap_or_else(|error| panic!("{path}: {error:#}"));
        assert!(image.width > 0 && image.height > 0, "{path}");
        assert_eq!(image.rgba.len() as u32, image.width * image.height * 4, "{path}");
    }
}

#[test]
fn nearly_every_item_icon_of_the_proto_decodes() {
    let Some(directory) = pack_directory() else { return };
    let assets = ClientAssets::open(&directory, None).unwrap();
    let mut paths: Vec<&str> = (0..200_000).filter_map(|vnum| assets.item_icon_path(vnum)).collect();
    paths.sort_unstable();
    paths.dedup();
    let failures: Vec<String> = paths.iter().filter_map(|path| assets.load_image(path).err().map(|error| format!("{path}: {error:#}"))).collect();
    assert!(failures.len() * 50 < paths.len(), "{} of {} icons fail, e.g. {:?}", failures.len(), paths.len(), &failures[..failures.len().min(5)]);
    eprintln!("{} distinct icons, {} unreadable: {:?}", paths.len(), failures.len(), &failures[..failures.len().min(8)]);
}
