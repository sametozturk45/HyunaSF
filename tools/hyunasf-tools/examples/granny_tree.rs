//! Developer aid: prints the object tree of a `.gr2` file from the client packs (`cargo run --example granny_tree --
//! "<path in pack>" [depth]`). Used to check the reader against real files.

use hyunasf_tools::client_pack::PackCollection;
use hyunasf_tools::context::DataPaths;
use hyunasf_tools::formats::granny::container::GrannyFile;
use hyunasf_tools::formats::granny::object_tree::{ObjectView, describe};

fn main() -> anyhow::Result<()> {
    let mut arguments = std::env::args().skip(1);
    let path = arguments.next().unwrap_or_else(|| "d:/ymir work/item/weapon/00010.gr2".to_string());
    let depth = arguments.next().and_then(|text| text.parse().ok()).unwrap_or(3);
    let collection = PackCollection::open(&DataPaths::built_in().client_pack_directory())?;
    let file = GrannyFile::parse(&collection.read(&path)?)?;
    println!("revision {} tag {:#x} image {} bytes, sections {:?}", file.revision, file.type_tag, file.image_size(), file.sections);
    print!("{}", describe(&ObjectView::root(&file)?, depth));
    Ok(())
}
