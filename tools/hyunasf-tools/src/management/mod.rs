//! Managing the running game: characters and their items, accounts, logs and the state of the server stack. Used by the
//! `manage` command and by the ToolKit's management pages.
//!
//! * [`players`]: accounts, characters and the items they own, as the database has them;
//! * [`changes`]: what can be changed, and whether the running server or the database is asked to do it;
//! * [`channel`]: the connection to the running server; [`direct`]: the changes of the database;
//! * [`presence`]: is an account in the game right now (pure; decides whether a change of the database is safe);
//! * [`placement`]: making a new item and finding its place, changing one, with the game server's own rules (pure);
//! * [`biologist`]: the biologist's missions and a character's progress (pure);
//! * [`items`], [`item_pages`]: an owned item with its columns named, and the pages its cells form (pure);
//! * [`event_logs`]: the log database of the new server; [`game_logs`]: every log there is, the original server's tables
//!   included; [`server_log`]: the lines the services print (pure);
//! * [`stack`]: the containers of the compose stack (runs the `docker` program, read only);
//! * [`database`]: the connections; [`audit`]: every change made in the database leaves a row in the log.
//!
//! **Why changes of the database are guarded.** The db service keeps characters and items in a write-behind cache
//! (`src/db/src/cache`): while a character is in the game, and up to ten minutes after it left, a row changed in
//! MariaDB behind its back is silently overwritten. With the management channel open the server itself makes the change
//! and this does not matter. Without it, changes of existing rows are refused unless the account is known to be out of
//! the cache ([`presence::Presence::allows_changes`]). A **new** item row is safe at any time: the cache never touches a
//! row it does not know, and the game moves an item whose cell is taken; it only becomes visible when the character is
//! next loaded from the database.

pub mod audit;
pub mod biologist;
pub mod changes;
pub mod channel;
pub mod clock;
pub mod database;
mod direct;
pub mod event_logs;
pub mod game_logs;
pub mod item_pages;
pub mod items;
pub mod placement;
pub mod players;
pub mod presence;
pub mod server_log;
pub mod stack;
