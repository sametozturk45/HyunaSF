//! Unit tests of `src/shared/assets/src/client_pack/hash_table_order.rs`; compiled into that module as its `tests`
//! child. The expected orders were printed by a program built with the original client's boost 1.83.

use super::*;

/// The value found for key 0 after `value_count` entries of that key and `other_count` entries of other keys.
fn first_of_key(value_count: u32, other_count: u32) -> u32 {
    let mut chains = EqualKeyChains::default();
    (0..value_count).for_each(|value| chains.insert(0, value));
    (0..other_count).for_each(|other| chains.insert(1 + other, 0));
    chains.into_first_values()[&0]
}

#[test]
fn the_first_entry_of_a_key_is_found_until_the_table_grows() {
    assert_eq!(first_of_key(2, 11), 0);
}

#[test]
fn growing_the_table_turns_the_entries_of_a_key_around() {
    assert_eq!(first_of_key(2, 12), 1, "13 buckets are full, the 14th entry makes the table grow");
    assert_eq!(first_of_key(2, 27), 1);
    assert_eq!(first_of_key(2, 28), 0, "grown twice");
    // Linked 0, 2, 1: later entries go behind the first one.
    assert_eq!(first_of_key(3, 11), 1);
}

#[test]
fn a_map_is_walked_from_the_bucket_group_used_last() {
    assert_eq!(unordered_map_walk(&[]), Vec::<usize>::new());
    assert_eq!(unordered_map_walk(&[14, 0, 1, 14]), [1, 2, 0], "one group: bucket order, the newer entry of a bucket first");
}

#[test]
fn a_map_of_several_groups_is_walked_as_boost_walks_it() {
    let mut key = 1u32;
    let keys: Vec<u32> = (0..60).map(|_| { key = key.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); key }).collect();
    let expected = [48, 40, 52, 41, 59, 25, 18, 2, 50, 12, 39, 11, 4, 24, 58, 57, 3, 30, 15, 49, 26, 5, 29, 42, 51, 31, 20, 56, 43, 37, 34, 38, 16, 35, 36, 46, 9, 19, 14, 47, 8, 13, 53, 45, 33, 6, 23, 55, 1, 54, 32, 17, 22, 21, 0, 44, 28, 27, 7, 10];
    assert_eq!(unordered_map_walk(&keys), expected);
}
