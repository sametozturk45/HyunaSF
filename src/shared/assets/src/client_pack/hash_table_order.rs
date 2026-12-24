//! The order in which the original client's hash tables hand out their entries.
//!
//! The shipped packs hold the same path in several packs and the same property CRC in several files. Which copy the
//! original client uses was never decided by anyone: it follows from the inner order of `boost::unordered_multimap`
//! (`EterPack/EterPack.h` `CEterFileDict`) and `boost::unordered_map` (`TDataPositionMap`). The maps were built by
//! people who looked at that result, so this module reproduces it instead of choosing a rule of its own.
//!
//! The tables are those of boost 1.83 in a 32-bit build (`boost/unordered/detail/{implementation,fca,prime_fmod}.hpp`)
//! with the default load factor of 1. Checked against the dictionary in the memory of the running original client:
//! all 3169 paths that are in more than one pack come out in the same order.

use std::collections::HashMap;
use std::hash::Hash;

/// Bucket counts a table grows through (`BOOST_UNORDERED_PRIME_FMOD_SIZES_32BIT`). A table grows to the next count
/// when it holds as many entries as buckets.
const BUCKET_COUNTS: [usize; 19] = [13, 29, 53, 97, 193, 389, 769, 1_543, 3_079, 6_151, 12_289, 24_593, 49_157, 98_317, 196_613, 393_241, 786_433, 1_572_869, 3_145_739];
/// Buckets of one group: one bit each in a 32-bit `size_t`.
const BUCKETS_PER_GROUP: usize = 32;

/// The bucket count of a table that has to hold `entry_count` entries.
fn bucket_count_for(entry_count: usize) -> usize {
    *BUCKET_COUNTS.iter().find(|&&count| count >= entry_count).expect("a pack table never holds more than three million entries")
}

/// Entries of one key, in the order the table links them.
#[derive(Debug)]
struct Chain<Value> {
    values: Vec<Value>,
    /// How often the table had grown when `values` was last brought up to date.
    growth_count: usize,
}

/// A `boost::unordered_multimap` reduced to what decides a lookup: the order of the entries that share a key.
///
/// A new entry is linked behind the first one of its key, and every time the table grows each chain is turned
/// around (its entries are moved one by one to the front of their new bucket). The key's hash value plays no part.
#[derive(Debug)]
pub struct EqualKeyChains<Key, Value> {
    chains: HashMap<Key, Chain<Value>>,
    entry_count: usize,
    bucket_count: usize,
    growth_count: usize,
}

impl<Key, Value> Default for EqualKeyChains<Key, Value> {
    fn default() -> Self {
        Self { chains: HashMap::new(), entry_count: 0, bucket_count: 0, growth_count: 0 }
    }
}

impl<Key: Eq + Hash, Value> EqualKeyChains<Key, Value> {
    pub fn insert(&mut self, key: Key, value: Value) {
        self.entry_count += 1;
        if self.entry_count > self.bucket_count {
            self.bucket_count = bucket_count_for(self.entry_count);
            self.growth_count += 1;
        }
        let growth_count = self.growth_count;
        let chain = self.chains.entry(key).or_insert_with(|| Chain { values: Vec::with_capacity(1), growth_count });
        if (growth_count - chain.growth_count) % 2 == 1 {
            chain.values.reverse();
        }
        chain.growth_count = growth_count;
        chain.values.insert(chain.values.len().min(1), value);
    }

    /// The entry a lookup finds for every key: the first of its chain.
    pub fn into_first_values(self) -> HashMap<Key, Value> {
        let growth_count = self.growth_count;
        let first_of = |mut chain: Chain<Value>| if (growth_count - chain.growth_count) % 2 == 1 { chain.values.pop() } else { Some(chain.values.swap_remove(0)) };
        self.chains.into_iter().filter_map(|(key, chain)| first_of(chain).map(|value| (key, value))).collect()
    }
}

/// The order in which a `boost::unordered_map<DWORD, _>` that got `keys` one after the other is walked, as positions
/// in `keys`. A key that is already in the table is not inserted again.
pub fn unordered_map_walk(keys: &[u32]) -> Vec<usize> {
    let mut table = BucketTable::with_bucket_count(0);
    let mut known_keys = std::collections::HashSet::new();
    for (position, &key) in keys.iter().enumerate() {
        if !known_keys.insert(key) {
            continue;
        }
        if known_keys.len() > table.buckets.len() {
            let mut grown = BucketTable::with_bucket_count(bucket_count_for(known_keys.len()));
            // Entries move bucket by bucket, in the order of the bucket array (not of the groups).
            for moved in table.buckets.iter().flat_map(|bucket| bucket.iter().rev()) {
                grown.insert(keys[*moved], *moved);
            }
            table = grown;
        }
        table.insert(key, position);
    }
    table.walk()
}

/// The buckets of a table and the order its bucket groups came into use, which is the order of a walk.
struct BucketTable {
    /// Positions of the entries; the table links new entries in front, so the last one here is the first of a walk.
    buckets: Vec<Vec<usize>>,
    /// Groups in the order their first bucket was filled, without the group at the end of the array: the table's end
    /// marker lives there and keeps it linked from the start.
    used_groups: Vec<usize>,
    is_group_used: Vec<bool>,
}

impl BucketTable {
    fn with_bucket_count(bucket_count: usize) -> Self {
        let end_group = bucket_count / BUCKETS_PER_GROUP;
        let mut is_group_used = vec![false; end_group + 1];
        is_group_used[end_group] = true;
        Self { buckets: vec![Vec::new(); bucket_count], used_groups: Vec::new(), is_group_used }
    }

    fn insert(&mut self, key: u32, position: usize) {
        let bucket = key as usize % self.buckets.len();
        let group = bucket / BUCKETS_PER_GROUP;
        if !self.is_group_used[group] {
            self.is_group_used[group] = true;
            self.used_groups.push(group);
        }
        self.buckets[bucket].push(position);
    }

    /// The group used last comes first and the end group last; inside a group the buckets follow the array.
    fn walk(&self) -> Vec<usize> {
        let end_group = self.is_group_used.len() - 1;
        self.used_groups.iter().rev().chain([&end_group]).flat_map(|group| self.buckets.iter().skip(group * BUCKETS_PER_GROUP).take(BUCKETS_PER_GROUP)).flat_map(|bucket| bucket.iter().rev().copied()).collect()
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/client_pack/hash_table_order.rs"]
mod tests;
