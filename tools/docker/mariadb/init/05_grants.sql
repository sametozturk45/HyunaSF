-- Runs before the schema dumps (alphabetical order). The `mt2` user itself is
-- created by the MariaDB image from MARIADB_USER / MARIADB_PASSWORD.
CREATE DATABASE IF NOT EXISTS `srv1_hotbackup`;
GRANT ALL PRIVILEGES ON `srv1\_%`.* TO 'mt2'@'%';
FLUSH PRIVILEGES;
