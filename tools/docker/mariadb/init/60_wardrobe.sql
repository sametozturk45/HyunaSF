-- Added by HyunaSF (docs/plans/wardrobe-system.md, F4.42): the wardrobe. A broken costume is gone for good and its look
-- belongs to the character that broke it, like the worn looks and the presets: all of it goes with the character and when it
-- changes its sex. The tables are InnoDB like `item`: breaking a costume deletes the item row and adds the look in one
-- transaction.
-- `slot` is the number of `LookSlot` in src/shared/protocol/src/wardrobe.rs: 1 body, 2 hair, 3 sash, 4 mount, 5 pet,
-- 6 sword, 7 dagger, 8 bow, 9 two-handed, 10 bell, 11 fan, 12 claw.
-- Existing volumes do not run init scripts again: run this file once by hand (it is idempotent), otherwise the
-- characters load without a wardrobe and no costume can be broken:
--   (from src/) docker compose exec -T mariadb sh -c 'exec mariadb -uroot -p"$MARIADB_ROOT_PASSWORD"' \
--       < ../tools/docker/mariadb/init/60_wardrobe.sql

-- One look per character and costume: the key is what makes a second one impossible. `item_id` is the item that was broken.
CREATE TABLE IF NOT EXISTS `srv1_player`.`wardrobe_collection` (
  `player_id` int(11) unsigned NOT NULL,
  `vnum` int(11) unsigned NOT NULL,
  `item_id` int(11) unsigned NOT NULL,
  `collected_at` datetime NOT NULL DEFAULT current_timestamp(),
  PRIMARY KEY (`player_id`, `vnum`)
) ENGINE=InnoDB DEFAULT CHARSET=latin1;

CREATE TABLE IF NOT EXISTS `srv1_player`.`wardrobe_look` (
  `player_id` int(11) unsigned NOT NULL,
  `slot` tinyint(3) unsigned NOT NULL,
  `vnum` int(11) unsigned NOT NULL,
  PRIMARY KEY (`player_id`, `slot`)
) ENGINE=InnoDB DEFAULT CHARSET=latin1;

-- `name` holds UTF-8 bytes (at most 16 characters); the connection of the db service is latin1.
CREATE TABLE IF NOT EXISTS `srv1_player`.`wardrobe_preset` (
  `player_id` int(11) unsigned NOT NULL,
  `number` tinyint(3) unsigned NOT NULL,
  `name` varbinary(64) NOT NULL,
  PRIMARY KEY (`player_id`, `number`)
) ENGINE=InnoDB DEFAULT CHARSET=latin1;

CREATE TABLE IF NOT EXISTS `srv1_player`.`wardrobe_preset_look` (
  `player_id` int(11) unsigned NOT NULL,
  `number` tinyint(3) unsigned NOT NULL,
  `slot` tinyint(3) unsigned NOT NULL,
  `vnum` int(11) unsigned NOT NULL,
  PRIMARY KEY (`player_id`, `number`, `slot`)
) ENGINE=InnoDB DEFAULT CHARSET=latin1;
