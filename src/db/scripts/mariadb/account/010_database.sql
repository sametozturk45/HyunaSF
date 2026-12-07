-- =====================================================================================================================
-- account/010_database.sql
--
-- hyn_account şemasını oluşturur: hesap ve kimlik bilgileri.
--
-- Varsayılan karakter seti utf8mb4 / utf8mb4_turkish_ci. Login, e-posta, hash gibi kolonlar tablo tanımında
-- kolon bazında ascii olarak ezilir.
--
-- Idempotent: şema varsa dokunulmaz.
-- =====================================================================================================================

SET SESSION lock_wait_timeout = 10;

CREATE DATABASE IF NOT EXISTS hyn_account
    CHARACTER SET utf8mb4
    COLLATE utf8mb4_turkish_ci
    COMMENT 'Hesap ve kimlik bilgileri';
