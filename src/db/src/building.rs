//! Guild lands and the buildings (objects) on them (original `m_vec_kLandTable` / `m_map_pkObjectTable`).
//!
//! The tables are read at boot and then changed by the cores through the db; `GD_BOOT` hands the current
//! state to every booting core, so it lives here and not in the boot tables.

use std::collections::BTreeMap;

use hyunasf_protocol::generated::game_to_db::CreateObject;
use hyunasf_protocol::generated::tables::{Land, Object};

#[derive(Default)]
pub struct BuildingBook {
    lands: Vec<Land>,
    /// Objects by id (the original used an ordered map, which is also the order of the boot section).
    objects: BTreeMap<u32, Object>,
}

impl BuildingBook {
    /// Starts from what boot read.
    pub fn load(&mut self, lands: Vec<Land>, objects: Vec<Object>) {
        self.lands = lands;
        self.objects = objects.into_iter().map(|object| (object.id, object)).collect();
    }

    pub fn lands(&self) -> &[Land] {
        &self.lands
    }

    pub fn objects(&self) -> Vec<Object> {
        self.objects.values().cloned().collect()
    }

    /// A freshly built object with the id the database gave it (life starts at 0).
    pub fn add_object(&mut self, id: u32, request: &CreateObject) -> Object {
        let object = Object {
            id,
            land_id: request.land_id,
            vnum: request.vnum,
            map_index: request.map_index,
            x: request.x,
            y: request.y,
            x_rot: request.x_rot,
            y_rot: request.y_rot,
            z_rot: request.z_rot,
            life: 0,
        };
        self.objects.insert(id, object.clone());
        object
    }

    pub fn remove_object(&mut self, id: u32) -> Option<Object> {
        self.objects.remove(&id)
    }

    /// Gives a land to a guild (0 = no guild); returns the land afterwards, `None` when the land does not exist.
    pub fn assign_land(&mut self, land_id: u32, guild_id: u32) -> Option<Land> {
        let land = self.lands.iter_mut().find(|land| land.id == land_id)?;
        land.guild_id = guild_id;
        Some(land.clone())
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/db/building.rs"]
mod tests;
