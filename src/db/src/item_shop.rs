//! Item shop catalog (`ishop_data`): what the web/ingame shop sells, grouped by category and sub category,
//! with the "top selling" ranking computed at load time (original `m_IShopManager`).

use std::collections::BTreeMap;

use bytes::{BufMut, Bytes, BytesMut};
use hyunasf_protocol::generated::constants::ITEMSHOP_LOAD;
use hyunasf_protocol::generated::tables::IShopData;
use hyunasf_protocol::wire::WireCodec;

/// Items of one sub category.
type SubCategory = Vec<IShopData>;

/// Most purchases of one item in a single request.
pub const MAX_PURCHASE_COUNT: i32 = 20;

#[derive(Default)]
pub struct ItemShopCatalog {
    /// Category -> sub category -> items.
    categories: BTreeMap<u8, BTreeMap<u8, SubCategory>>,
    /// Unix time of the last (re)load; cores compare it to know whether their copy is current.
    update_time: i32,
}

impl ItemShopCatalog {
    /// Builds the catalog from rows `(category, sub category, item)` in table order. Items that sold at least
    /// once are ranked by sales (best first, ties keep table order); the rank (1 based) is stored in
    /// `top_selling_index`, everything else gets -1.
    pub fn from_rows(rows: Vec<(u8, u8, IShopData)>, now: i32) -> Self {
        let mut ranked: Vec<(u32, i64)> = rows.iter().filter(|(_, _, item)| item.sell_count > 0).map(|(_, _, item)| (item.id, item.sell_count)).collect();
        ranked.sort_by_key(|(_, sell_count)| std::cmp::Reverse(*sell_count)); // stable: ties keep table order

        let mut catalog = Self { categories: BTreeMap::new(), update_time: now };
        for (category, sub_category, mut item) in rows {
            item.top_selling_index = -1;
            catalog.categories.entry(category).or_default().entry(sub_category).or_default().push(item);
        }
        for (position, (id, _)) in ranked.iter().enumerate() {
            for item in catalog.categories.values_mut().flat_map(|sub_categories| sub_categories.values_mut()).flatten().filter(|item| item.id == *id) {
                item.top_selling_index = i32::try_from(position + 1).unwrap_or(i32::MAX);
            }
        }
        catalog
    }

    pub fn update_time(&self) -> i32 {
        self.update_time
    }

    /// The first item with this id (ids are unique in the table).
    pub fn find_mut(&mut self, id: u32) -> Option<&mut IShopData> {
        self.categories.values_mut().flat_map(|sub_categories| sub_categories.values_mut()).flatten().find(|item| item.id == id)
    }

    /// Payload of the `ITEMSHOP_LOAD` packet: sub index, update time, "is a pushed update" flag and the catalog.
    ///
    /// Counts are single bytes in the original; a sub category with more than 255 items therefore only shows
    /// its first `count mod 256` items (kept as is).
    pub fn encode_load(&self, pushed: bool) -> Bytes {
        let mut payload = BytesMut::new();
        payload.put_u8(ITEMSHOP_LOAD as u8);
        payload.put_i32_le(self.update_time);
        payload.put_u8(u8::from(pushed));
        payload.put_i32_le(i32::try_from(self.categories.len()).unwrap_or(i32::MAX));
        for (category, sub_categories) in &self.categories {
            payload.put_u8(*category);
            payload.put_u8(sub_categories.len() as u8);
            for (sub_category, items) in sub_categories {
                payload.put_u8(*sub_category);
                let shown = items.len() as u8;
                payload.put_u8(shown);
                for item in items.iter().take(usize::from(shown)) {
                    item.encode(&mut payload);
                }
            }
        }
        payload.freeze()
    }
}

/// Price of `count` pieces: the unit price times the count, reduced by the discount percentage.
///
/// The discounted price is computed in floating point and truncated to a 32 bit `long`, like the original.
pub fn total_price(unit_price: i64, discount: u8, count: i32) -> i64 {
    let price = unit_price * i64::from(count);
    if discount == 0 {
        return price;
    }
    let discounted = (f64::from(price as f32) / 100.0) * f64::from((100 - i32::from(discount)) as f32);
    i64::from(discounted as i32)
}

#[cfg(test)]
#[path = "../../../tests/unit/db/item_shop.rs"]
mod tests;
