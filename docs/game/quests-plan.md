# Quest system (Lua) – analysis and plan

## What the original does
* `quest/*.quest` sources are compiled by `qc` (+ `pre_qc.py` defines) into **plain Lua text** files under
  `quest/object/<npc vnum or name>/<event>/<quest>.<state>[.<n>.when|script|arg]` (210 folders, 2959 files; present in
  `extern/legacy/server/main/srv1/share/locale/english/quest/object`). `object/state/<quest>` registers the states of a quest.
* `questnpc.txt` maps NPC vnum -> script name (88 lines); `quest_list` lists the sources.
* Boot (`questlua.cpp`): runs `settings`, `questlib.lua` (1834 lines), translate / `locale.lua`, `quest_functions` (1014 lines)
  and every `object/state/*` file in one Lua state. Default dialect is **Lua 5.0** (`ENABLE_LUA_5_VERSION = 0`; scripts use
  `tinsert`, `getn`, `strfind`...).
* Events (`questmanager.cpp`): click, chat, kill, party_kill, login, logout, levelup, timer, server_timer, use, take, pick,
  enter/leave state, letter, button, info, target, in/out (attr), unmount, sig_use, item_informer, die, boot, dnd.
* Per player quest flags are stored in the `quest` table (`GD_QUEST_SAVE` already handled by the db service).
* The Lua API is 18.8K lines of C++ (`questlua_*.cpp`): `pc.`, `npc.`, `item.`, `q.`, `party.`, `guild.`, `game.`, `target.`,
  `dungeon.`, `say()`... `pc` (3960) and `global` (1967) are the biggest.
* Dialogue wire: server sends `GC_SCRIPT` (text with the `[SELECT]`/`[INPUT]`... markup), client answers `CG_SCRIPT_ANSWER`,
  `CG_SCRIPT_SELECT_ITEM`, `CG_QUEST_INPUT_STRING`, `CG_QUEST_CONFIRM`; quest list uses `GC_QUEST_INFO`.

## Decision (user, 2026-11-29)
Everything is Rust, **no C / C++ dependency**. So there is no `mlua`; the quest engine gets its own Lua interpreter.

### Interpreter design (`src/shared/lua`, crate `hyunasf-lua`)
* Lua 5.0/5.1 dialect of the original scripts: numbers are `f64` only, `arg` table for varargs, 5.0 global aliases
  (`getn`, `tinsert`, `strfind`, `format`, `gsub`, `foreach`...), Lua patterns, metatables, closures, `coroutine.*`.
* Lexer -> parser (locals/upvalues resolved to slots at parse time) -> tree walking evaluator written as **async** code that is
  polled by hand. A Lua thread (coroutine) is a pinned boxed future; `yield` is a future that returns `Pending` once. This is the
  same trick as the original `lua_yield` / `lua_resume`: the quest `wait()`, `select()`, `input()`, `confirm()` suspend the
  script, the host stores the thread per player and resumes it when the client answers. No OS threads, no tokio inside the VM.
* Host natives (`pc.getqf` ...) are plain Rust closures; a native may ask for a yield (`NativeResult::Yield`).
* The VM is single threaded (`Rc`); the quest engine runs on one dedicated thread (like the original single Lua state) and gets
  events from the connections through channels.

## Plan (stages)
| Stage | Content |
|---|---|
| Q1a | `hyunasf-lua`: lexer, parser, evaluator, values/tables/metatables, errors |
| Q1b | stdlib: base, string (patterns, format), table, math, os, coroutine + 5.0 aliases |
| Q1c | load the original `questlib.lua`, quest_functions list, `object/state/*` and the quest/NPC registry (host crate side) |
| Q2 | Player quest state (flags `quest.flag`, current state per quest), load from / save to the db service |
| Q3 | NPC click -> `chat`/`click` event -> dialogue: `say`, `select`, `wait`, `input`, `confirm`, `GC_SCRIPT` + answers, `setskin`, `title`, `GC_QUEST_INFO` |
| Q4 | Lua API by need: `pc`, `npc`, `item`, `q`, `game`, `target`, `party`, later `guild`, `dungeon`, `horse`... |
| Q5 | Events: kill, login, levelup, timers, item use/take/pick, enter/leave state |
| Q6 | Run the village starter quests end to end (Wine client test) |

Quest scripts: the existing compiled `object/` tree is used now; a Rust port of `qc` (quest compiler) is a later tool.

## Status
* **Q1a + Q1b done** (2026-11-29): `src/shared/lua` (`hyunasf-lua`, 39 unit tests + 1 integration test).
  * Lexer/parser/evaluator, tables with metatables, closures, `arg` varargs, error messages with `chunk:line:` and variable names.
  * Threads: `Lua::spawn` + `Lua::resume`; a native returns `NativeReturn::Yield` (or the script calls `coroutine.yield`) to suspend.
  * Standard library: base, `string` (full Lua patterns, `format`), `table`, `math`, `os` (time/date, UTC), `coroutine`, and the
    5.0 global aliases. No file, process or network access from scripts except `dofile`.
  * Dialect extras of the original server's modified Lua: `begin` = `do`, `!` = `not`, `!=` = `~=`.
  * Integration test `tests/original_scripts.rs` parses all 2.9K compiled quest chunks + `questlib.lua` + `libraries/` of the
    original server (all pass). `.quest` sources (`systems/*.lua`, `dungeons/`) are `qc` input, not plain Lua.
* **Q1c done** (2026-11-29): `src/game/src/quest/`.
  * `engine.rs` (`QuestEngine::boot`): same order as the original `InitializeLua` – host functions, `settings.lua`,
    `questlib.lua` (+ the 5 libraries it `dofile`s), `translate.lua`, quest `locale.lua`, then the state file of each quest.
    The four first files are fatal on error, a bad state file only becomes a warning.
  * `registry.rs`: quest name <-> number (from 1), state name <-> number (the hash in the state file).
  * `script_index.rs`: reads `questnpc.txt` + `object/<npc>/<event>/...` into `NpcScripts` (plain scripts per
    event/quest/state, labelled scripts with `when`/`arg`/`script` for chat and target). Item/runtime-registered NPCs
    (numeric folders) are loaded later with `load_npc`.
  * `events.rs`: the 26 events and their directory names. `world_settings.rs`: `/goto` destinations, map music, arena slots
    declared by `settings.lua`.
  * `api/`: host functions by namespace (`globals.rs` so far). Every name listed in `quest/quest_functions` that is not
    written yet gets a stub that raises "quest function `x` is not implemented yet" (never silent).
  * Test `tests/quest_boot.rs`: boots on the real tree – 68 quests, 89 NPCs, 1351 scripts, no warnings.
* **Q2 done** (2026-11-29): `quest/player_quests.rs` (`PlayerQuests`, a field of `PlayerCharacter`).
  * Flags `<quest>.<flag>` (0 = deleted), state per started quest (`<quest>.__status`), only changed flags are saved.
  * `DG_QUEST_LOAD` fills it on login (`on_quests_loaded`), `save_character` (timer, logout, ...) sends the changed rows as
    `GD_QUEST_SAVE`. Like the original, a quest in the start state (0) is not stored: after a relog it counts as not started.
  * States are keyed by quest name, so the player data does not depend on the engine thread.
* **Q3 done** (2026-11-29): NPC click -> chat menu / click event -> dialogue.
  * `quest/runtime.rs` (`QuestRuntime`): click -> chat menu (entries whose `when` holds, labels evaluated like `ScriptToString`)
    or the `click` event scripts (quests the player is in, plus start scripts of quests he could begin); `select`/`wait`/
    `input`/`select_item` suspensions, `[DONE]`/`[NEXT]` rules of `SendScript`, `setstate` applied at the end of the script.
  * `quest/host.rs` (`QuestHost`): the engine on its own thread (64 MiB stack) fed by `QuestCommand`s from the connections.
  * `quest/player_link.rs` (`PlayerLink`): the quest thread reaches a player by shipping a closure to his connection
    (`run` waits for the answer, `post` does not). The character is never locked; quest functions read/write the real data.
  * Natives so far: `say`, `raw_script`, `set_skin`/`setskin`, `q.yield`, `q.setstate`, `q.no_send`, `q.getcurrentquestname/index`,
    `pc.get_level/getmoney/get_job/getempire/getname/changemoney/countitem/getqf/setqf/getf/setf`.
  * Wire: `CG_ON_CLICK`, `CG_SCRIPT_ANSWER` (answer > 250 means "next"), `CG_SCRIPT_SELECT_ITEM`, `CG_QUEST_INPUT_STRING`; `GC_SCRIPT`.
  * Test `tests/quest_dialogue.rs`: the fisher NPC (9009) menu, the rod quest question and refusal, the closing entry.
  * Script folders named after a vnum (e.g. `object/9009`) are loaded at boot for every vnum (original: on first spawn).
  * Deviations from the original: a new click replaces an abandoned dialogue (the original refuses while one is "running");
    `begin_condition` files are not read (the tree has none); no click distance check yet.
  * **Host permission note:** the compose containers run as uid 10001, so `quest/object` must be world readable
    (`chmod -R o+rX .../english/quest/object`; it was 750).
* Next: **Q4** (more natives by need: `npc.*` incl. `open_shop`, `item.*`, `pc.give_item2`, `pc.remove_item`, `q.start/done/set_title`
  quest list `GC_QUEST_INFO`, `chat/notice/cmdchat`, `game.*`, `target.*`), then Q5 events (kill, login, levelup, timers, use/take),
  Q6 starter quests with the Wine client. Old line: **Q3** (NPC click ->
  `chat` menu -> dialogue with `say`/`select`/`wait`, runs on a dedicated quest thread).

* **Q3 follow-up** (2026-11-29): more natives (`pc.is_gm/get_gm_level/get_empire/give_item2/remove_item/...`, `npc.get_race/lock/unlock/open_shop`,
  `game.get_event_flag`, `horse.*`, no-op `q.start/done/set_title`), `PlayerAccess` carries item changes and connection requests.
  Confirmed in the Wine client: armor shop opens, buy/sell works (F4.15).
* Next: Q4 quest list (`q.start/done/set_title`, `GC_QUEST_INFO`, `chat/notice/cmdchat`, `pc.warp`, `target.*`), then Q5 events.

* **Q4a done** (2026-11-29): quest list + state events + login.
  * `quest/quest_info.rs` (`QuestPresentation`): `q.start/done/set_title/set_clock_*/set_counter_*/set_icon`; `GC_QUEST_INFO` with only the
    changed parts (category from `questcategory.txt`), sent when the script ends.
  * State change at script end runs the `leave`, `enter` and `letter` events of the no-target scripts (original `PC::EndRunning`).
  * `Login` command at enter-game: `login` event (pages suppressed, scripts must not wait) then `letter` event (rebuilds the quest list).
    `CG_SCRIPT_BUTTON` runs the `button` event of the clicked quest. With the highest bit of the index set (a click on the quest in the
    quest list) it runs the quest's `info` event instead (`QuestRuntime::info`, 2026-12-15): never in place of a
    running dialogue, and only for a quest the player is in.
  * Natives: `chat/syschat/notice/big_notice/cmdchat`, `pc.get_map_index/getx/gety`, `get_time`, `q.set_state`/`set_state`.
  * Seen in logs (to write next): `horse.set_level`, `find_npc_by_vnum`, `d.regen_file`, `guild.get_any_war`, `pc.warp`, `target.*`.
* Next: Q5 events (kill, levelup, timers, use/take/pick, logout), then Q6 starter quests with the Wine client.

* **Q5a done** (2026-11-29): events kill, levelup, logout, timers.
  * `kill`: the top damage dealer's connection sends `QuestCommand::Kill{monster vnum}` after the loot (scripts of that race, then the
    no-target `kill` scripts; races below 9 are players). `levelup` after a level up. `logout`: the connection keeps serving the
    quest functions (up to 3 s) while the quest thread runs the logout scripts, then saves the character.
  * Timers (`quest/timers.rs`, `TimerQueue`): `timer(seconds)`, `timer(name, seconds)`, `loop_timer`, `cleartimer`; the quest thread
    sleeps until the next one (`recv_timeout`). A named timer runs the scripts of the folder of that name (`ss_exit`...: such
    folders get a number at boot, like the original `LoadTimerScript`; they are not bugs of the data). A player in a dialogue
    postpones a one-time timer by 0.5 s.
  * New natives: `char_log`, `is_test_server`, `number`, `item_name`, `mob_name`, `pc.warp`, `pc.warp_local`, `pc.give_exp2`,
    `npc.is_pc`, no-op `target.*`. `ConnectionRequest::{Warp, GiveExperience}` carry warps and experience to the connection.
  * Not yet: ~~`party_kill`~~ (F4.36c, 2026-12-29), `server_timer`, item events (`use`/`take`/`pick`), `target.*` markers, PvP kills, `die` event.

* **Q5b done** (2026-11-29): item events and `item.*`.
  * `use`: double click on an `ITEM_QUEST` item without `QUEST_USE`/`QUEST_USE_MULTIPLE` runs the scripts of that item vnum;
    `take`: `CG_ITEM_GIVE` (item handed to an NPC) runs the `take` scripts of the NPC; `pick`: picking an item up runs the scripts
    of that item vnum. The item of the event is a snapshot in `QuestContext::item` (`QuestItem`).
  * Natives: `item.get_vnum/get_count/get_type/get_sub_type/get_size/get_cell/get_name/get_socket/get_value`, `item.remove`,
    `item.set_count`.
  * Still missing (see `hyunasf-tools quest-inspect natives --missing`): skill group functions (`pc.set_skill_group`, `pc.clear_skill`,
    `pc.get_skill_level`: with F4.12b), guild/marriage/horse/dungeon (`d.*`) functions, `server_timer`. (`party_kill`: F4.36c, 2026-12-29.)
* Next: Q6 (starter quests end to end with the Wine client).

* **Q5c done** (2026-11-29): quest targets (the arrow above an NPC / minimap mark).
  * `quest/targets.rs` (`TargetBook`), natives `target.vid/npc/pc/pos/delete/clear`, `find_npc_by_vnum`; packets `GC_TARGET_CREATE/UPDATE/DELETE`.
  * The runtime checks targets once a second: the arrow follows a moving character, arriving within 500 units fires the `arrive`
    event, a vanished character fires `die` and deletes the target; clicking the targeted character fires the `click` target event
    before the chat menu. Not yet: `target.id`.
  * If NPCs that merely *offer* a quest should show an arrow too, that is a different mechanism (not in this source); to be checked
    against the client during Q6.

* **Q6a done** (2026-12-20): the patrol starter quest (`patrol_townaround`) runs end to end on the live stack (a new level 1
  warrior of the test account, driven by a throwaway bot built on `hyunasf-client`: soldier 20340 -> patrol entry ->
  quest button -> five arrows walked to -> reward button: page, 135 experience, quest leaves the list).
  * **Login fix** (`connection.rs` `on_quests_loaded`): the quest flags of the character may arrive after it entered the
    game (a fast client sends `CG_ENTERGAME` before the db service's `DG_QUEST_LOAD` is handled). The login scripts and
    the letters then never ran: no quest list, and a new character never got its starter gift. As in the original
    (`CInputDB::QuestLoad`: `Login` in the game phase, otherwise `quest_login_event` waits for it), flags that come in
    the game phase start `Login` now; at enter-game it only runs when the flags are already there. Verified live (the
    gift and the quest list came); no automated test (the test fixture has no quest engine).
  * **`set_quest_state(quest, state)`** / **`get_quest_state(quest)`** (`api/dialogue.rs`): for the running quest the
    same as `set_state`; another quest changes when the running script ends, with its `leave`, `enter` and letter scripts
    (`runtime.rs` `change_state`, original `PC::SetQuestState` -> `DoQuestStateChange`). The changes travel with the
    running script (`RunningQuest::state_changes`), so a script that waits keeps its own. As in the original a quest that
    does not exist is only logged (the patrol reward names `levelup`, which the tree does not have) and an unknown state
    counts as the start state. Tests: `tests/quest/dialogue.rs` (patrol reward completes the quest; the skill reset
    scroll 71100 moves `skill_group` back to `run`).
  * **Findings (data, the user's call):** `find_squareguard` cannot start: its `start` state is empty and no script
    moves it to `run` (its Korean original was started by another quest). The login scripts of `suffering_souls_zone`
    (`d.regen_file`, `pc.get_player_id`) and `guild_war_join` (`guild.get_any_war`) stop with "not implemented" at every
    login (harmless, the scripts just end).
  * `find_senior_soldier` and `skill_group`: see Q6b.

* **Q6b done** (2026-12-22): `find_senior_soldier` and `skill_group` run end to end.
  * **`find_pc_cond(lowest, highest, job conditions)`** (`api/target.rs`; the rule is `World::find_player`, original
    `FindSpecifyPC`): a random other player on the same map with the level, class and skill group. The world now knows
    the level and the skill group of every player (`PlayerProgress`; told at enter-game, at a level up and when a quest
    changes them).
  * **`affect.add(apply, value, seconds)`** (`api/affect.rs`): a timed bonus of kind 1000 (`AFFECT_QUEST`). One bonus per
    point at a time: the original meant that too, but compared the apply number with the stored point number
    (`legacy-findings.md`). An apply this server does not model stops the script with a message.
  * **Targets on players**: the arrow follows another player, `die` fires when that player leaves, and a click on the
    player runs the `click` script (`QuestCommand::ClickPlayer`). As in the original a click on a player no quest points
    at does nothing.
  * **NPC empire** (found by the live run): an NPC without an empire in the table belongs to the empire of its map
    (`map_regions::empire_of_map`, original `SpawnMob`). It was 0 before, so `npc_is_same_empire()` was never true and the
    quest was never offered; shops also showed the tripled foreign price to everybody (what was charged was right).
  * An attribute bonus (strength, health, ...) that starts or ends now sends every point that follows from it, and
    `POINT_HP_REGEN` raises the natural recovery (original `recovery_event`; items with the bonus profit too).
  * Tests: `tests/quest/dialogue.rs` (both quests with the real tree, the failure and the senior who leaves),
    `tests/unit/game/{world,player_character,non_player}.rs`, `tests/in-game/world.rs`.
  * Live (test account, throwaway bot): the soldier offers the quest, it starts, finds nobody and ends with the failure
    page. **Not verified live:** a real senior (needs two accounts), the bonus, `skill_group` (the level 5 character of the
    test account has a group already), the shop prices.

* **`ds.*` done** (2026-12-23, F4.24; `api/dragon_soul.rs`): `ds.open_refine_window`, `ds.give_qualification` and
  `ds.is_qualified`, which says 1 to everybody (original build: `ENABLE_NO_DSS_QUALIFICATION`). The alchemist's quest
  `dragon_soul_refine` runs end to end (`tests/in-game/dragon_soul.rs`).

* **Parties done** (F4.36c, 2026-12-29): the `party_kill` event (for the leader of the party, or the killer without one) and eleven
  `party.*` functions. Rules, differences and what is still missing: `phase4-game-service.md` F4.36c. The horse exams that listen to
  `party_kill` cannot be started yet (`horse.*` is missing).
  * **Finding (the user's call):** in the original no event script starts while a dialogue of the player waits
    (`NPC::HandleEvent`, `HandleReceiveAllEvent`: `PC::IsRunning`). Here `kill`, `levelup`, item and logout events still run the
    first script, and one that waits for an answer replaces the open dialogue. `party_kill` and timers follow the original.

* **The storekeeper done** (F4.37, 2026-12-29; `api/world.rs`): `game.open_safebox`, `game.open_mall` and `game.set_safebox_level`. The quest `stash`
  (NPC 9005) sells the safebox and opens both storages (`tests/quest/dialogue.rs`). `game.get_safebox_level` is not written: no script calls it.

* **The change of the sex done** (F4.42, 2026-12-31; `api/player.rs`): `pc.change_sex`, `pc.get_sex` and `pc.is_polymorphed` (always no: polymorphing is
  not ported). The quest `item_change_sex` (item 71048) runs to its end; beyond the original it empties the wardrobe and says so before it asks
  (`tests/quest/dialogue.rs`, `tests/in-game/client_wardrobe.rs`).
