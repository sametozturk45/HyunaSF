#!/usr/bin/env python3
"""Rewrites the [[test]] entries of tests/Cargo.toml from the files under tests/.

Cargo only finds test files directly in `tests/`, so every file in the subfolders (modules, database, in-game,
player, inventory, gamemaster, ...) is listed with its path. Folders named `common` hold shared helpers and are
not tests themselves; `unit` holds the unit tests, which the crates under `src/` compile into their own modules
(`#[path]`), so they are no test binaries either. Run it after adding or removing an integration test file:

    tools/gen-tests-manifest.py
"""
from pathlib import Path

# The unit tests are compiled by the crates they test, not as test binaries of this package.
UNIT_TESTS_FOLDER = "unit"

root = Path(__file__).resolve().parent.parent / "tests"
manifest = root / "Cargo.toml"
text = manifest.read_text()
head = text[: text.index("# The test files live in subfolders")]
tail = text[text.index("[dev-dependencies]"):]

entries = []
for file in sorted(root.rglob("*.rs")):
    relative = file.relative_to(root)
    if "common" in relative.parts or relative.parts[0] == UNIT_TESTS_FOLDER:
        continue
    name = "_".join(list(relative.parts[:-1]) + [relative.stem]).replace("-", "_")
    entries.append((name, relative.as_posix()))

body = "# The test files live in subfolders, so every one is listed here with its path (tools/gen-tests-manifest.py).\n"
for name, path in entries:
    body += f'[[test]]\nname = "{name}"\npath = "{path}"\n\n'
manifest.write_text(head + body + tail)
print(len(entries), "test files")
