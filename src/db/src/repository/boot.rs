//! Boot-time tables: everything the db serves to the game cores in `DG_BOOT` that lives in MariaDB
//! (port of the `Initialize*Table` functions of `ClientManagerBoot.cpp`).
//!
//! The original read these with `DirectQuery` on the player schema unless noted. Numeric columns are
//! `CAST` to `SIGNED` (see [`super::columns`]); MySQL `ENUM`/`SET` columns selected with `+0` yield
//! their ordinal / bit value, which is what the game protocol carries.

use std::collections::BTreeMap;

use hyunasf_protocol::generated::constants::{
    ATTRIBUTE_SET_ACCE, ATTRIBUTE_SET_BODY, ATTRIBUTE_SET_COSTUME_BODY, ATTRIBUTE_SET_COSTUME_HAIR, ATTRIBUTE_SET_COSTUME_WEAPON, ATTRIBUTE_SET_EAR,
    ATTRIBUTE_SET_FOOTS, ATTRIBUTE_SET_GLOVE, ATTRIBUTE_SET_HEAD, ATTRIBUTE_SET_NECK, ATTRIBUTE_SET_PENDANT, ATTRIBUTE_SET_SHIELD, ATTRIBUTE_SET_SHINE,
    ATTRIBUTE_SET_WEAPON, ATTRIBUTE_SET_WRIST, GM_GOD, GM_HIGH_WIZARD, GM_IMPLEMENTOR, GM_LOW_WIZARD, GM_WIZARD,
};
use hyunasf_protocol::generated::tables::{
    AdminInfo, MonarchInfo, BanwordTable, BiologMissionsProto, BiologMonstersProto, BiologRewardsProto, ItemAttrTable, Land, Object, ObjectMaterial, ObjectProto, RefineTable,
    ShopItemTable, ShopTable, SkillTable,
};
use hyunasf_protocol::wire::FixedCString;
use sqlx::{MySqlPool, Row};
use thiserror::Error;

use super::columns::{fixed_text, optional_signed, signed, signed_or_zero, text_bytes};

/// `SHOP_HOST_ITEM_MAX_NUM`: items a shop can hold on the wire.
const SHOP_ITEM_CAPACITY: usize = 40;
/// `REFINE_MATERIAL_MAX_NUM` and `OBJECT_MATERIAL_MAX_NUM`.
const REFINE_MATERIAL_CAPACITY: usize = 5;
const OBJECT_MATERIAL_CAPACITY: usize = 5;
/// Distance (in map units) the building NPC stands behind the object's region.
const OBJECT_NPC_Y_OFFSET: i32 = 300;

#[derive(Debug, Error)]
pub enum BootError {
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    /// The original aborted the whole boot when these tables were empty.
    #[error("table `{0}` returned no rows")]
    EmptyTable(&'static str),
    #[error("shop {shop_vnum} lists more than {SHOP_ITEM_CAPACITY} items")]
    ShopOverflow { shop_vnum: u32 },
    #[error("cannot read proto file {path}: {source}")]
    ProtoFile {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    Proto(#[from] hyunasf_proto::ProtoError),
}

#[derive(Clone)]
pub struct BootRepository {
    pool: MySqlPool,
    /// `srv1_common`: GM list and GM hosts.
    common_pool: MySqlPool,
    table_postfix: String,
}

impl BootRepository {
    pub fn new(player_pool: MySqlPool, common_pool: MySqlPool, table_postfix: String) -> Self {
        Self { pool: player_pool, common_pool, table_postfix }
    }

    fn table(&self, name: &str) -> String {
        format!("{name}{}", self.table_postfix)
    }

    /// `refine_proto`. An empty table is allowed (the original returned success and kept the old data).
    pub async fn load_refine_table(&self) -> Result<Vec<RefineTable>, BootError> {
        let sql = format!(
            "SELECT CAST(id AS SIGNED), CAST(cost AS SIGNED), CAST(prob AS SIGNED), \
             CAST(vnum0 AS SIGNED), CAST(count0 AS SIGNED), CAST(vnum1 AS SIGNED), CAST(count1 AS SIGNED), \
             CAST(vnum2 AS SIGNED), CAST(count2 AS SIGNED), CAST(vnum3 AS SIGNED), CAST(count3 AS SIGNED), \
             CAST(vnum4 AS SIGNED), CAST(count4 AS SIGNED) FROM {}",
            self.table("refine_proto")
        );
        let rows = sqlx::query(&sql).fetch_all(&self.pool).await?;
        rows.iter()
            .map(|row| {
                let mut refine = RefineTable {
                    id: signed(row, 0)? as u32,
                    cost: signed(row, 1)? as i32,
                    prob: signed(row, 2)? as i32,
                    material_count: REFINE_MATERIAL_CAPACITY as i16,
                    ..RefineTable::default()
                };
                for slot in 0..REFINE_MATERIAL_CAPACITY {
                    refine.materials[slot].vnum = signed(row, 3 + slot * 2)? as u32;
                    refine.materials[slot].count = signed(row, 4 + slot * 2)? as i32;
                    // The list ends at the first empty material (its count is still stored, like the original).
                    if refine.materials[slot].vnum == 0 {
                        refine.material_count = slot as i16;
                        break;
                    }
                }
                Ok(refine)
            })
            .collect()
    }

    /// `shop` joined with `shop_item`, one `ShopTable` per shop ordered by vnum.
    pub async fn load_shop_table(&self) -> Result<Vec<ShopTable>, BootError> {
        let sql = "SELECT CAST(shop.vnum AS SIGNED), CAST(shop.npc_vnum AS SIGNED), CAST(shop_item.item_vnum AS SIGNED), CAST(shop_item.count AS SIGNED) \
                   FROM shop LEFT JOIN shop_item ON shop.vnum = shop_item.shop_vnum ORDER BY shop.vnum, shop_item.item_vnum";
        let rows = sqlx::query(sql).fetch_all(&self.pool).await?;
        if rows.is_empty() {
            return Err(BootError::EmptyTable("shop"));
        }

        let mut shops: BTreeMap<u32, ShopTable> = BTreeMap::new();
        for row in &rows {
            let shop_vnum = signed(row, 0)? as u32;
            let shop = shops.entry(shop_vnum).or_insert_with(|| ShopTable { vnum: shop_vnum, ..ShopTable::default() });
            shop.npc_vnum = signed(row, 1)? as u32;
            // A shop without items shows up once with NULL item columns.
            let Some(item_vnum) = optional_signed(row, 2)? else { continue };
            let slot = shop.item_count as usize;
            if slot >= SHOP_ITEM_CAPACITY {
                return Err(BootError::ShopOverflow { shop_vnum });
            }
            shop.items[slot] = ShopItemTable { vnum: item_vnum as u32, count: signed(row, 3)? as i16, ..ShopItemTable::default() };
            shop.item_count += 1;
        }
        Ok(shops.into_values().collect())
    }

    /// `skill_proto` ordered by vnum.
    pub async fn load_skill_table(&self) -> Result<Vec<SkillTable>, BootError> {
        let sql = format!(
            "SELECT CAST(dwVnum AS SIGNED), szName, CAST(bType AS SIGNED), CAST(bMaxLevel AS SIGNED), CAST(dwSplashRange AS SIGNED), \
             CAST(szPointOn AS CHAR), szPointPoly, szSPCostPoly, szDurationPoly, szDurationSPCostPoly, \
             szCooldownPoly, szMasterBonusPoly, CAST(setFlag+0 AS SIGNED), CAST(setAffectFlag+0 AS SIGNED), \
             CAST(szPointOn2 AS CHAR), szPointPoly2, szDurationPoly2, CAST(setAffectFlag2+0 AS SIGNED), \
             CAST(szPointOn3 AS CHAR), szPointPoly3, szDurationPoly3, szGrandMasterAddSPCostPoly, \
             CAST(bLevelStep AS SIGNED), CAST(bLevelLimit AS SIGNED), CAST(prerequisiteSkillVnum AS SIGNED), \
             CAST(prerequisiteSkillLevel AS SIGNED), CAST(iMaxHit AS SIGNED), szSplashAroundDamageAdjustPoly, \
             CAST(eSkillType+0 AS SIGNED), CAST(dwTargetRange AS SIGNED) FROM {} ORDER BY dwVnum",
            self.table("skill_proto")
        );
        let rows = sqlx::query(&sql).fetch_all(&self.pool).await?;
        if rows.is_empty() {
            return Err(BootError::EmptyTable("skill_proto"));
        }
        rows.iter()
            .map(|row| {
                Ok(SkillTable {
                    vnum: signed(row, 0)? as u32,
                    name: fixed_text(row, 1)?,
                    kind: signed(row, 2)? as u8,
                    max_level: signed(row, 3)? as u8,
                    splash_range: signed(row, 4)? as u32,
                    point_on: fixed_text(row, 5)?,
                    point_poly: fixed_text(row, 6)?,
                    sp_cost_poly: fixed_text(row, 7)?,
                    duration_poly: fixed_text(row, 8)?,
                    duration_sp_cost_poly: fixed_text(row, 9)?,
                    cooldown_poly: fixed_text(row, 10)?,
                    master_bonus_poly: fixed_text(row, 11)?,
                    flag: signed_or_zero(row, 12)? as u32,
                    affect_flag: signed_or_zero(row, 13)? as u32,
                    point_on2: fixed_text(row, 14)?,
                    point_poly2: fixed_text(row, 15)?,
                    duration_poly2: fixed_text(row, 16)?,
                    affect_flag2: signed_or_zero(row, 17)? as u32,
                    point_on3: fixed_text(row, 18)?,
                    point_poly3: fixed_text(row, 19)?,
                    duration_poly3: fixed_text(row, 20)?,
                    grand_master_add_sp_cost_poly: fixed_text(row, 21)?,
                    level_step: signed(row, 22)? as u8,
                    level_limit: signed(row, 23)? as u8,
                    pre_skill_vnum: signed(row, 24)? as u32,
                    pre_skill_level: signed(row, 25)? as u8,
                    max_hit: signed(row, 26)? as i32,
                    splash_around_damage_adjust_poly: fixed_text(row, 27)?,
                    skill_attr_type: signed(row, 28)? as u8,
                    target_range: signed(row, 29)? as u32,
                })
            })
            .collect()
    }

    /// Normal item attributes (`item_attr`).
    pub async fn load_item_attr_table(&self) -> Result<Vec<ItemAttrTable>, BootError> {
        let sets = [
            ("weapon", ATTRIBUTE_SET_WEAPON), ("body", ATTRIBUTE_SET_BODY), ("wrist", ATTRIBUTE_SET_WRIST), ("foots", ATTRIBUTE_SET_FOOTS),
            ("neck", ATTRIBUTE_SET_NECK), ("head", ATTRIBUTE_SET_HEAD), ("shield", ATTRIBUTE_SET_SHIELD), ("ear", ATTRIBUTE_SET_EAR),
            ("pendant", ATTRIBUTE_SET_PENDANT), ("glove", ATTRIBUTE_SET_GLOVE),
        ];
        self.load_attribute_table("item_attr", &sets, false).await
    }

    /// Rare item attributes (`item_attr_rare`).
    pub async fn load_item_rare_table(&self) -> Result<Vec<ItemAttrTable>, BootError> {
        let sets = [
            ("weapon", ATTRIBUTE_SET_WEAPON), ("body", ATTRIBUTE_SET_BODY), ("wrist", ATTRIBUTE_SET_WRIST), ("foots", ATTRIBUTE_SET_FOOTS),
            ("neck", ATTRIBUTE_SET_NECK), ("head", ATTRIBUTE_SET_HEAD), ("shield", ATTRIBUTE_SET_SHIELD), ("ear", ATTRIBUTE_SET_EAR),
            ("costume_body", ATTRIBUTE_SET_COSTUME_BODY), ("costume_hair", ATTRIBUTE_SET_COSTUME_HAIR), ("costume_weapon", ATTRIBUTE_SET_COSTUME_WEAPON),
            ("pendant", ATTRIBUTE_SET_PENDANT), ("glove", ATTRIBUTE_SET_GLOVE),
        ];
        self.load_attribute_table("item_attr_rare", &sets, false).await
    }

    /// Costume attributes (`item_attr_costumes`, `ENABLE_ATTR_COSTUMES_NEW`); carries a `type` index.
    pub async fn load_item_attr_costume_table(&self) -> Result<Vec<ItemAttrTable>, BootError> {
        let sets = [
            ("costume_body", ATTRIBUTE_SET_COSTUME_BODY), ("costume_hair", ATTRIBUTE_SET_COSTUME_HAIR), ("costume_weapon", ATTRIBUTE_SET_COSTUME_WEAPON),
            ("costume_acce", ATTRIBUTE_SET_ACCE), ("costume_shine", ATTRIBUTE_SET_SHINE),
        ];
        self.load_attribute_table("item_attr_costumes", &sets, true).await
    }

    /// The three attribute tables share one shape: apply, probability, five level values and a
    /// per-equipment-set maximum level. `sets` maps a column to its `ATTRIBUTE_SET_*` slot.
    async fn load_attribute_table(&self, table: &'static str, sets: &[(&str, u32)], with_type_index: bool) -> Result<Vec<ItemAttrTable>, BootError> {
        let set_columns: String = sets.iter().map(|(column, _)| format!(", CAST({column} AS SIGNED)")).collect();
        let type_column = if with_type_index { ", CAST(`type`+0 AS SIGNED)" } else { "" };
        let sql = format!(
            "SELECT CAST(apply AS CHAR), CAST(apply+0 AS SIGNED), CAST(prob AS SIGNED), \
             CAST(lv1 AS SIGNED), CAST(lv2 AS SIGNED), CAST(lv3 AS SIGNED), CAST(lv4 AS SIGNED), CAST(lv5 AS SIGNED){set_columns}{type_column} \
             FROM {} ORDER BY apply",
            self.table(table)
        );
        let rows = sqlx::query(&sql).fetch_all(&self.pool).await?;
        if rows.is_empty() {
            return Err(BootError::EmptyTable(table));
        }
        const FIXED_COLUMNS: usize = 8;
        rows.iter()
            .map(|row| {
                let mut attribute = ItemAttrTable {
                    apply: FixedCString::from_bytes(&text_bytes(row, 0)?),
                    apply_index: signed(row, 1)? as u32,
                    prob: signed(row, 2)? as u32,
                    ..ItemAttrTable::default()
                };
                for (slot, value) in attribute.values.iter_mut().enumerate() {
                    *value = signed(row, 3 + slot)? as i32;
                }
                for (position, (_, set)) in sets.iter().enumerate() {
                    attribute.max_level_by_set[*set as usize] = signed(row, FIXED_COLUMNS + position)? as u8;
                }
                if with_type_index {
                    attribute.type_index = signed(row, FIXED_COLUMNS + sets.len())? as u8;
                }
                Ok(attribute)
            })
            .collect()
    }

    /// Forbidden words (`banword`; the original queried the player schema's copy).
    pub async fn load_banword_table(&self) -> Result<Vec<BanwordTable>, BootError> {
        let rows = sqlx::query("SELECT word FROM banword").fetch_all(&self.pool).await?;
        rows.iter()
            .map(|row| Ok(BanwordTable { word: FixedCString::from_bytes(&text_bytes(row, 0)?) }))
            .collect()
    }

    /// Guild lands that are enabled for sale.
    pub async fn load_land_table(&self) -> Result<Vec<Land>, BootError> {
        let sql = format!(
            "SELECT CAST(id AS SIGNED), CAST(map_index AS SIGNED), CAST(x AS SIGNED), CAST(y AS SIGNED), CAST(width AS SIGNED), \
             CAST(height AS SIGNED), CAST(guild_id AS SIGNED), CAST(guild_level_limit AS SIGNED), CAST(price AS SIGNED) \
             FROM {} WHERE enable = 'YES' ORDER BY id",
            self.table("land")
        );
        let rows = sqlx::query(&sql).fetch_all(&self.pool).await?;
        rows.iter()
            .map(|row| {
                Ok(Land {
                    id: signed(row, 0)? as u32,
                    map_index: signed(row, 1)? as i32,
                    x: signed(row, 2)? as i32,
                    y: signed(row, 3)? as i32,
                    width: signed(row, 4)? as i32,
                    height: signed(row, 5)? as i32,
                    guild_id: signed(row, 6)? as u32,
                    guild_level_limit: signed(row, 7)? as u8,
                    price: signed(row, 8)? as u32,
                })
            })
            .collect()
    }

    /// Building types (`object_proto`), including the NPC position derived from the object's region.
    pub async fn load_object_proto_table(&self) -> Result<Vec<ObjectProto>, BootError> {
        let sql = format!(
            "SELECT CAST(vnum AS SIGNED), CAST(price AS SIGNED), materials, CAST(upgrade_vnum AS SIGNED), CAST(upgrade_limit_time AS SIGNED), \
             CAST(life AS SIGNED), CAST(reg_1 AS SIGNED), CAST(reg_2 AS SIGNED), CAST(reg_3 AS SIGNED), CAST(reg_4 AS SIGNED), \
             CAST(npc AS SIGNED), CAST(group_vnum AS SIGNED), CAST(dependent_group AS SIGNED) FROM {} ORDER BY vnum",
            self.table("object_proto")
        );
        let rows = sqlx::query(&sql).fetch_all(&self.pool).await?;
        rows.iter()
            .map(|row| {
                let mut proto = ObjectProto {
                    vnum: signed(row, 0)? as u32,
                    price: signed(row, 1)? as u32,
                    upgrade_vnum: signed(row, 3)? as u32,
                    upgrade_limit_time: signed(row, 4)? as u32,
                    life: signed(row, 5)? as i32,
                    npc_vnum: signed(row, 10)? as u32,
                    group_vnum: signed(row, 11)? as u32,
                    depend_on_group_vnum: signed(row, 12)? as u32,
                    ..ObjectProto::default()
                };
                for (slot, material) in parse_material_pairs(&text_bytes(row, 2)?).into_iter().take(OBJECT_MATERIAL_CAPACITY).enumerate() {
                    proto.materials[slot] = ObjectMaterial { item_vnum: material.0 as u32, count: material.1 as u32 };
                }
                for (slot, region) in proto.region.iter_mut().enumerate() {
                    *region = signed(row, 6 + slot)? as i32;
                }
                proto.npcx = 0;
                proto.npcy = proto.region[1].max(proto.region[3]) + OBJECT_NPC_Y_OFFSET;
                Ok(proto)
            })
            .collect()
    }

    /// Buildings standing on guild lands, ordered by id.
    pub async fn load_object_table(&self) -> Result<Vec<Object>, BootError> {
        let sql = format!(
            "SELECT CAST(id AS SIGNED), CAST(land_id AS SIGNED), CAST(vnum AS SIGNED), CAST(map_index AS SIGNED), CAST(x AS SIGNED), CAST(y AS SIGNED), \
             x_rot, y_rot, z_rot, CAST(life AS SIGNED) FROM {} ORDER BY id",
            self.table("object")
        );
        let rows = sqlx::query(&sql).fetch_all(&self.pool).await?;
        rows.iter()
            .map(|row| {
                Ok(Object {
                    id: signed(row, 0)? as u32,
                    land_id: signed(row, 1)? as u32,
                    vnum: signed(row, 2)? as u32,
                    map_index: signed(row, 3)? as i32,
                    x: signed(row, 4)? as i32,
                    y: signed(row, 5)? as i32,
                    x_rot: row.try_get::<f32, _>(6)?,
                    y_rot: row.try_get::<f32, _>(7)?,
                    z_rot: row.try_get::<f32, _>(8)?,
                    life: signed(row, 9)? as i32,
                })
            })
            .collect()
    }

    /// The current monarch of every empire (`CMonarch::LoadMonarch`). No rows is fine: the original
    /// ignored the failure and served an all-zero record.
    pub async fn load_monarch(&self) -> Result<MonarchInfo, BootError> {
        let sql = format!(
            "SELECT CAST(a.empire AS SIGNED), CAST(a.pid AS SIGNED), b.name, CAST(a.money AS SIGNED), CAST(a.windate AS CHAR) \
             FROM monarch a, {} b WHERE a.pid = b.id",
            self.table("player")
        );
        let rows = sqlx::query(&sql).fetch_all(&self.pool).await?;
        let mut monarch = MonarchInfo::default();
        for row in &rows {
            // One entry per empire (1..=3); the arrays have four slots.
            let empire = signed(row, 0)? as usize;
            if empire >= monarch.pid.len() {
                continue;
            }
            monarch.pid[empire] = signed_or_zero(row, 1)? as u32;
            monarch.name[empire] = fixed_text(row, 2)?;
            monarch.money[empire] = signed_or_zero(row, 3)?;
            monarch.date[empire] = fixed_text(row, 4)?;
        }
        Ok(monarch)
    }

    /// Addresses allowed to use GM commands (`gmhost`).
    pub async fn load_gm_hosts(&self) -> Result<Vec<String>, BootError> {
        let rows = sqlx::query("SELECT mIP FROM gmhost").fetch_all(&self.common_pool).await?;
        rows.iter().map(|row| Ok(String::from_utf8_lossy(&text_bytes(row, 0)?).into_owned())).collect()
    }

    /// GM accounts valid for `server_ip` (`gmlist` rows for `ALL` or that address). Rows with an
    /// unknown authority (`PLAYER`) are skipped, like the original.
    pub async fn load_admins(&self, server_ip: &str) -> Result<Vec<AdminInfo>, BootError> {
        let rows = sqlx::query("SELECT CAST(mID AS SIGNED), mAccount, mName, mContactIP, mServerIP, CAST(mAuthority AS CHAR) FROM gmlist WHERE mServerIP = 'ALL' OR mServerIP = ?")
            .bind(server_ip)
            .fetch_all(&self.common_pool)
            .await?;
        let mut admins = Vec::new();
        for row in &rows {
            let Some(authority) = gm_authority(&text_bytes(row, 5)?) else { continue };
            let account = text_bytes(row, 1)?;
            admins.push(AdminInfo {
                id: signed(row, 0)? as i32,
                account: FixedCString::from_bytes(&account.to_ascii_lowercase()),
                name: fixed_text(row, 2)?,
                contact_ip: fixed_text(row, 3)?,
                server_ip: fixed_text(row, 4)?,
                authority: authority as i32,
            });
        }
        Ok(admins)
    }

    /// `biolog_missions` ordered by mission.
    pub async fn load_biolog_missions(&self) -> Result<Vec<BiologMissionsProto>, BootError> {
        let sql = "SELECT CAST(`mission` AS SIGNED), CAST(`required_lvl` AS SIGNED), CAST(`required_item` AS SIGNED), CAST(`required_item_count` AS SIGNED), \
                   CAST(`cooldown` AS SIGNED), CAST(`chance` AS SIGNED) FROM biolog_missions ORDER BY mission";
        let rows = sqlx::query(sql).fetch_all(&self.pool).await?;
        rows.iter()
            .map(|row| {
                Ok(BiologMissionsProto {
                    mission: signed(row, 0)? as u8,
                    required_level: signed(row, 1)? as u8,
                    required_item: signed(row, 2)? as u32,
                    required_item_count: signed(row, 3)? as u16,
                    cooldown: signed(row, 4)? as i32,
                    chance: signed(row, 5)? as u8,
                })
            })
            .collect()
    }

    /// `biolog_rewards` ordered by mission. `apply_type` is an `ENUM`; its ordinal (`+0`) is what the game uses.
    pub async fn load_biolog_rewards(&self) -> Result<Vec<BiologRewardsProto>, BootError> {
        let sql = "SELECT CAST(mission AS SIGNED), CAST(apply_type+0 AS SIGNED), CAST(apply_value AS SIGNED) FROM biolog_rewards ORDER BY mission";
        let rows = sqlx::query(sql).fetch_all(&self.pool).await?;
        rows.iter()
            .map(|row| Ok(BiologRewardsProto { mission: signed(row, 0)? as u8, apply_type: signed(row, 1)? as u32, apply_value: signed(row, 2)? as i32 }))
            .collect()
    }

    /// `biolog_monsters` ordered by mission.
    pub async fn load_biolog_monsters(&self) -> Result<Vec<BiologMonstersProto>, BootError> {
        let sql = "SELECT CAST(`mission` AS SIGNED), CAST(`mob_vnum` AS SIGNED), CAST(`chance` AS SIGNED) FROM biolog_monsters ORDER BY mission";
        let rows = sqlx::query(sql).fetch_all(&self.pool).await?;
        rows.iter()
            .map(|row| Ok(BiologMonstersProto { mission: signed(row, 0)? as u8, monster_vnum: signed(row, 1)? as u32, chance: signed(row, 2)? as u8 }))
            .collect()
    }
}

/// GM authority names of `gmlist.mAuthority` (`PLAYER` and anything else yields `None`).
fn gm_authority(name: &[u8]) -> Option<u32> {
    match name {
        b"IMPLEMENTOR" => Some(GM_IMPLEMENTOR),
        b"GOD" => Some(GM_GOD),
        b"HIGH_WIZARD" => Some(GM_HIGH_WIZARD),
        b"LOW_WIZARD" => Some(GM_LOW_WIZARD),
        b"WIZARD" => Some(GM_WIZARD),
        _ => None,
    }
}

/// Port of `parse_pair_number_string`: `"vnum,count/vnum,count"`. A segment counts only when it starts
/// with a digit; a missing count is 0.
pub fn parse_material_pairs(text: &[u8]) -> Vec<(i32, i32)> {
    text.split(|byte| *byte == b'/')
        .filter(|segment| segment.first().is_some_and(u8::is_ascii_digit))
        .map(|segment| {
            let (first, second) = match segment.iter().position(|byte| *byte == b',') {
                Some(comma) => (&segment[..comma], &segment[comma + 1..]),
                None => (segment, &b""[..]),
            };
            (hyunasf_proto::csv::parse_c_integer(first) as i32, hyunasf_proto::csv::parse_c_integer(second) as i32)
        })
        .collect()
}

#[cfg(test)]
#[path = "../../../../tests/unit/db/repository/boot.rs"]
mod tests;
