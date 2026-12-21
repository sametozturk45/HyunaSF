-- Added by HyunaSF (docs/plans/apply-random.md, AR3): the rolled random base bonuses of an item (APPLY_RANDOM),
-- three times (type, value, path) in the order of the apply slots of its item table row. All zero = nothing rolled
-- (items from before this column set, and items whose row has no APPLY_RANDOM). Type and path are unsigned bytes
-- (the new apply types are 214..244), the value is signed (the serpent armour's movement speed is -15 at +0).
-- Schema by DB Admin (2026-12-21). This file runs after the dumps (10_*.sql) because their INSERTs into `item`
-- give the values by column position (28 values).
-- Existing volumes do not run init scripts again: run this file once by hand, BEFORE the new db service starts
-- (it is idempotent), otherwise loading items fails with "Unknown column":
--   (from src/) docker compose exec -T mariadb sh -c 'exec mariadb -uroot -p"$MARIADB_ROOT_PASSWORD"' \
--       < ../tools/docker/mariadb/init/30_item_apply_random.sql
SET SESSION lock_wait_timeout = 10;
ALTER TABLE `srv1_player`.`item`
    ADD COLUMN IF NOT EXISTS `random_apply_type0`  tinyint(3) unsigned NOT NULL DEFAULT 0 AFTER `attrvalue6`,
    ADD COLUMN IF NOT EXISTS `random_apply_value0` smallint(6)         NOT NULL DEFAULT 0 AFTER `random_apply_type0`,
    ADD COLUMN IF NOT EXISTS `random_apply_path0`  tinyint(3) unsigned NOT NULL DEFAULT 0 AFTER `random_apply_value0`,
    ADD COLUMN IF NOT EXISTS `random_apply_type1`  tinyint(3) unsigned NOT NULL DEFAULT 0 AFTER `random_apply_path0`,
    ADD COLUMN IF NOT EXISTS `random_apply_value1` smallint(6)         NOT NULL DEFAULT 0 AFTER `random_apply_type1`,
    ADD COLUMN IF NOT EXISTS `random_apply_path1`  tinyint(3) unsigned NOT NULL DEFAULT 0 AFTER `random_apply_value1`,
    ADD COLUMN IF NOT EXISTS `random_apply_type2`  tinyint(3) unsigned NOT NULL DEFAULT 0 AFTER `random_apply_path1`,
    ADD COLUMN IF NOT EXISTS `random_apply_value2` smallint(6)         NOT NULL DEFAULT 0 AFTER `random_apply_type2`,
    ADD COLUMN IF NOT EXISTS `random_apply_path2`  tinyint(3) unsigned NOT NULL DEFAULT 0 AFTER `random_apply_value2`;
