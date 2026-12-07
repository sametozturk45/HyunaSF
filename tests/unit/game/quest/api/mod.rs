//! Unit tests of `src/game/src/quest/api/mod.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn the_written_functions_are_listed_with_their_namespaces() {
    let names = written_function_names();
    for expected in ["say", "pc.getqf", "q.yield", "npc.open_shop", "get_locale_base_path"] {
        assert!(names.iter().any(|name| name == expected), "{expected} is missing from {names:?}");
    }
    assert!(names.windows(2).all(|pair| pair[0] <= pair[1]), "sorted");
}
