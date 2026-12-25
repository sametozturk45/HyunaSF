-- =====================================================================================================================
-- log/010_database.sql
--
-- hyn_log şemasını oluşturur: oyun olayları, sohbet ve yönetim işlemlerinin kayıtları.
--
-- Ayrı şema olmasının nedeni (karar: kullanıcı, 2026-12-24): kayıtlar oyun verisinden bağımsız büyür, yedeklenir ve
-- silinir; sunucunun kullanıcısı burada yalnız ekleyebilir. Şema adı varsayımdır (hyn_account düzenine göre).
-- Eski srv1_log ile ilgisi yoktur: ona dokunulmaz, satırları taşınmaz.
--
-- Başka şemaya bağımlı değildir (yabancı anahtar yok): tek başına, eski yığının MariaDB 10.6 sunucusuna da kurulabilir.
--
-- Idempotent: şema varsa dokunulmaz.
-- =====================================================================================================================

SET SESSION lock_wait_timeout = 10;

CREATE DATABASE IF NOT EXISTS hyn_log
    CHARACTER SET utf8mb4
    COLLATE utf8mb4_turkish_ci
    COMMENT 'Oyun olayları, sohbet ve yönetim işlemi kayıtları';
