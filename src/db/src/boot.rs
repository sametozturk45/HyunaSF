//! Everything the db serves to the game cores in `DG_BOOT`, loaded in the order of the original
//! `CClientManager::InitializeTables`.

use std::path::Path;

use hyunasf_proto::item_proto::{ItemLanguage, ItemProtoSources, load_item_proto};
use hyunasf_proto::mob_proto::load_mob_proto;
use hyunasf_protocol::generated::tables::{
    BanwordTable, MonarchInfo, TMonarchCandidacy, BiologMissionsProto, BiologMonstersProto, BiologRewardsProto, ItemAttrTable, ItemTable, Land, MobTable, Object, ObjectProto, RefineTable,
    ShopTable, SkillTable,
};
use tracing::{info, warn};

use crate::repository::boot::{BootError, BootRepository};

/// Directory (below the proto directory) with the optional per-language item names.
const LANGUAGE_NAMES_DIRECTORY: &str = "ikashop_search";

/// The boot tables. Vectors are in the order the original sends them (protos sorted by vnum,
/// SQL tables as ordered by their queries).
#[derive(Debug, Default)]
pub struct BootData {
    pub mobs: Vec<MobTable>,
    pub items: Vec<ItemTable>,
    pub shops: Vec<ShopTable>,
    pub skills: Vec<SkillTable>,
    pub refines: Vec<RefineTable>,
    pub item_attrs: Vec<ItemAttrTable>,
    pub item_rares: Vec<ItemAttrTable>,
    pub item_attr_costumes: Vec<ItemAttrTable>,
    pub banwords: Vec<BanwordTable>,
    pub lands: Vec<Land>,
    pub object_protos: Vec<ObjectProto>,
    pub objects: Vec<Object>,
    pub biolog_missions: Vec<BiologMissionsProto>,
    pub biolog_rewards: Vec<BiologRewardsProto>,
    pub biolog_monsters: Vec<BiologMonstersProto>,
    pub monarch: MonarchInfo,
    /// Candidates of the running election. The original never loaded them from SQL: they only exist in memory.
    pub monarch_candidacy: Vec<TMonarchCandidacy>,
    /// Non-fatal findings in the proto files (unknown flag names, raised sell prices, ...).
    pub warnings: Vec<String>,
}

impl BootData {
    /// Loads proto files from `proto_dir` and every SQL table. Any failure aborts the load, like the
    /// original, which refused to start the db when a boot table could not be read.
    pub async fn load(repository: &BootRepository, proto_dir: &Path) -> Result<Self, BootError> {
        let mut data = Self {
            biolog_missions: repository.load_biolog_missions().await?,
            biolog_rewards: repository.load_biolog_rewards().await?,
            biolog_monsters: repository.load_biolog_monsters().await?,
            ..Self::default()
        };

        let mob_set = load_mob_proto(&read_required(proto_dir, "mob_proto.txt").await?, &read_optional(proto_dir, "mob_names.txt").await)?;
        data.mobs = mob_set.mobs;
        data.warnings.extend(mob_set.warnings);

        let proto = read_required(proto_dir, "item_proto.txt").await?;
        let names = read_optional(proto_dir, "item_names.txt").await;
        let mut language_files = Vec::new();
        for language in ItemLanguage::ALL {
            let path = Path::new(LANGUAGE_NAMES_DIRECTORY).join(language.code()).join("item_names.txt");
            if let Ok(bytes) = tokio::fs::read(proto_dir.join(path)).await {
                language_files.push((language, bytes));
            }
        }
        let language_names: Vec<(ItemLanguage, &[u8])> = language_files.iter().map(|(language, bytes)| (*language, bytes.as_slice())).collect();
        let item_set = load_item_proto(&ItemProtoSources { proto: &proto, names: &names, language_names: &language_names })?;
        data.items = item_set.items;
        data.warnings.extend(item_set.warnings);

        data.shops = repository.load_shop_table().await?;
        data.skills = repository.load_skill_table().await?;
        data.refines = repository.load_refine_table().await?;
        data.item_attrs = repository.load_item_attr_table().await?;
        data.item_rares = repository.load_item_rare_table().await?;
        data.item_attr_costumes = repository.load_item_attr_costume_table().await?;
        data.banwords = repository.load_banword_table().await?;
        data.lands = repository.load_land_table().await?;
        data.object_protos = repository.load_object_proto_table().await?;
        data.objects = repository.load_object_table().await?;
        data.monarch = repository.load_monarch().await?;

        info!(
            mobs = data.mobs.len(),
            items = data.items.len(),
            shops = data.shops.len(),
            skills = data.skills.len(),
            refines = data.refines.len(),
            warnings = data.warnings.len(),
            "boot tables loaded"
        );
        if !data.warnings.is_empty() {
            warn!(count = data.warnings.len(), first = %data.warnings[0], "proto files contain values the original silently ignored");
        }
        Ok(data)
    }
}

async fn read_required(directory: &Path, file_name: &str) -> Result<Vec<u8>, BootError> {
    let path = directory.join(file_name);
    tokio::fs::read(&path).await.map_err(|source| BootError::ProtoFile { path: path.display().to_string(), source })
}

/// Name files are optional: the original printed a notice and went on without them.
async fn read_optional(directory: &Path, file_name: &str) -> Vec<u8> {
    match tokio::fs::read(directory.join(file_name)).await {
        Ok(bytes) => bytes,
        Err(error) => {
            warn!(file = file_name, %error, "name file not available, using proto names");
            Vec::new()
        }
    }
}
