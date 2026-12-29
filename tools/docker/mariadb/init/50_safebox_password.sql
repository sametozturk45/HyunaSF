-- Added by HyunaSF (docs/database/phase3-s5-helpers.md, S5b): the safebox password is stored as a hash
-- (`pbkdf2-sha256$<iterations>$<salt>$<hash>`, 118 characters) instead of readable text, so the column of the original
-- dump (varchar(6)) is too short. The db service turns readable passwords into hashes when it starts.
-- Existing volumes do not run init scripts again: run this file once by hand, BEFORE the new db service starts
-- (it is idempotent), otherwise the service refuses to start when a readable password is stored:
--   (from src/) docker compose exec -T mariadb sh -c 'exec mariadb -uroot -p"$MARIADB_ROOT_PASSWORD"' \
--       < ../tools/docker/mariadb/init/50_safebox_password.sql
SET SESSION lock_wait_timeout = 10;
ALTER TABLE `srv1_player`.`safebox` MODIFY COLUMN `password` varchar(128) NOT NULL DEFAULT '';
