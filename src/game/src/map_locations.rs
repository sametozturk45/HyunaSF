//! Which core hosts which map of which channel (original `CMapLocation`, fed by `DG_MAP_LOCATIONS`).

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::Mutex;

use hyunasf_protocol::generated::tables::MapLocation;

/// The channel that hosts war and event maps; characters standing there fall back to channel 1 and vice versa.
const SPECIAL_CHANNEL: u8 = 99;

/// Address of a core as the client wants it: the four octets in memory order (`inet_addr` result) and the port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoreAddress {
    pub octets: [u8; 4],
    pub port: u16,
}

#[derive(Default)]
pub struct MapLocations {
    by_channel_and_map: Mutex<HashMap<(u8, i32), CoreAddress>>,
}

impl MapLocations {
    /// Registers the maps of one announced core. An address that is no IPv4 address is ignored (the original
    /// `inet_addr` produced garbage for it). Known (channel, map) pairs keep their first core.
    pub fn insert(&self, location: &MapLocation) {
        let Ok(address) = location.host.to_text_lossy().parse::<Ipv4Addr>() else { return };
        let core = CoreAddress { octets: address.octets(), port: location.port };
        let mut known = self.by_channel_and_map.lock().expect("map locations poisoned");
        for map_index in location.maps.iter().copied().take_while(|map_index| *map_index != 0) {
            known.entry((location.channel, map_index)).or_insert(core);
        }
    }

    /// The core of a map in a channel; maps the channel does not host are looked up in the special channel
    /// (or channel 1 when asked for the special one), like the original.
    pub fn find(&self, channel: u8, map_index: i32) -> Option<CoreAddress> {
        if map_index == 0 {
            return None;
        }
        let known = self.by_channel_and_map.lock().expect("map locations poisoned");
        let fallback = if channel == SPECIAL_CHANNEL { 1 } else { SPECIAL_CHANNEL };
        known.get(&(channel, map_index)).or_else(|| known.get(&(fallback, map_index))).copied()
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/map_locations.rs"]
mod tests;
