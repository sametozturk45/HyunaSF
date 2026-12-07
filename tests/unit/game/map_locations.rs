//! Unit tests of `src/game/src/map_locations.rs`; compiled into that module as its `tests` child.

use super::*;
use hyunasf_protocol::wire::FixedCString;

impl MapLocations {
    pub fn len(&self) -> usize {
        self.by_channel_and_map.lock().expect("map locations poisoned").len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn location(channel: u8, host: &str, port: u16, maps: &[i32]) -> MapLocation {
    let mut location = MapLocation { channel, host: FixedCString::from_text(host), port, ..MapLocation::default() };
    location.maps[..maps.len()].copy_from_slice(maps);
    location
}

#[test]
fn maps_are_found_per_channel_with_the_special_channel_as_fallback() {
    let locations = MapLocations::default();
    locations.insert(&location(1, "127.0.0.1", 30003, &[1, 21]));
    locations.insert(&location(99, "10.0.0.9", 30900, &[81]));
    assert_eq!(locations.find(1, 21), Some(CoreAddress { octets: [127, 0, 0, 1], port: 30003 }));
    assert_eq!(locations.find(1, 81).unwrap().port, 30900, "war maps live in channel 99");
    assert_eq!(locations.find(99, 1).unwrap().port, 30003, "and channel 99 falls back to channel 1");
    assert_eq!(locations.find(2, 21).map(|core| core.port), None);
    assert_eq!(locations.find(1, 0), None);
    assert_eq!(locations.len(), 3);
}

#[test]
fn hosts_that_are_not_addresses_are_ignored() {
    let locations = MapLocations::default();
    locations.insert(&location(1, "db.example", 1, &[1]));
    assert_eq!(locations.len(), 0);
}
