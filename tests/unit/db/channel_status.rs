//! Unit tests of `src/db/src/channel_status.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn updates_overwrite_and_snapshot_is_port_ordered() {
    let statuses = ChannelStatusRegistry::default();
    statuses.update(13002, 1);
    statuses.update(13001, 2);
    statuses.update(13002, 3);
    assert_eq!(statuses.snapshot(), vec![(13001, 2), (13002, 3)]);
}
