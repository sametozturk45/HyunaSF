-- =====================================================================================================================
-- log/030_chat_message.sql
--
-- hyn_log.chat_message: sohbet ve bağırma mesajları.
--
-- Neden game_event'ten ayrı
--   Kişisel yazışmadır: saklama süresi oyun olaylarınınkinden kısa tutulabilmeli ve erişimi ayrı kısıtlanabilmelidir.
--   Sayısı da çoktur; oyun olaylarının index'lerini şişirmez.
--
-- chat_type
--   TALK, SHOUT, PARTY, GUILD. Yalnız biçimi denetlenir (nedeni 020_game_event.sql'de).
--   Fısıltılar (WHISPER) KAYDEDİLMEZ (karar: kullanıcı, 2026-12-28); sunucu bu türü yazmaz. Alıcı kolonları
--   (receiver_*) karardan önce, fısıltı için kondu; kullanılmaz, her zaman NULL'dır.
--
-- Saklama süresi
--   30 gün (karar: kullanıcı, 2026-12-28); süresi dolanı 050_retention.sql siler.
--
-- Zaman, yabancı anahtar, index, metin araması ve bölümleme kuralları 020_game_event.sql ile aynıdır.
--
-- Motora özgü: REGEXP içeren CHECK, COMMENT, UTC_TIMESTAMP varsayılanı (MariaDB).
--
-- Idempotent: tablo varsa dokunulmaz.
-- =====================================================================================================================

SET SESSION lock_wait_timeout = 10;

CREATE TABLE IF NOT EXISTS hyn_log.chat_message
(
    id                    BIGINT UNSIGNED NOT NULL AUTO_INCREMENT
                          COMMENT 'Kayıt kimliği',
    event_date            DATETIME(3) NOT NULL DEFAULT UTC_TIMESTAMP(3)
                          COMMENT 'Mesajın yazıldığı an (UTC, milisaniye)',
    chat_type             VARCHAR(16) CHARACTER SET ascii COLLATE ascii_bin NOT NULL
                          COMMENT 'TALK, SHOUT, PARTY, GUILD, WHISPER',

    account_id            BIGINT UNSIGNED NULL DEFAULT NULL
                          COMMENT 'Yazanın hesap numarası',
    character_id          BIGINT UNSIGNED NULL DEFAULT NULL
                          COMMENT 'Yazanın karakter numarası',
    character_name        VARCHAR(24) NULL DEFAULT NULL
                          COMMENT 'Yazanın o anki karakter adı',

    channel               TINYINT UNSIGNED NULL DEFAULT NULL
                          COMMENT 'Kanal numarası',
    core_name             VARCHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NULL DEFAULT NULL
                          COMMENT 'Çekirdeğin adı (srv1-ch1-core1)',
    ip_address            VARCHAR(45) CHARACTER SET ascii COLLATE ascii_general_ci NULL DEFAULT NULL
                          COMMENT 'Yazanın IP adresi (IPv4 ya da IPv6, metin)',
    map_index             INT NULL DEFAULT NULL
                          COMMENT 'Harita numarası',

    receiver_character_id BIGINT UNSIGNED NULL DEFAULT NULL
                          COMMENT 'Yalnız WHISPER: alıcının karakter numarası',
    receiver_name         VARCHAR(24) NULL DEFAULT NULL
                          COMMENT 'Yalnız WHISPER: alıcının o anki adı',

    message               VARCHAR(512) NOT NULL
                          COMMENT 'Mesajın metni (oyundaki sınır CHAT_MAX_LEN = 512 bayt)',

    PRIMARY KEY (id),

    KEY ix_chat_message_event_date              (event_date),
    KEY ix_chat_message_character_id_event_date (character_id, event_date),
    KEY ix_chat_message_chat_type_event_date    (chat_type, event_date),

    CONSTRAINT ck_chat_message_chat_type    CHECK (chat_type REGEXP '^[A-Z][A-Z0-9_]*$'),
    CONSTRAINT ck_chat_message_account_id   CHECK (account_id > 0),    -- "yok" NULL'dır, 0 değil
    CONSTRAINT ck_chat_message_character_id CHECK (character_id > 0)
)
ENGINE = InnoDB
DEFAULT CHARSET = utf8mb4
COLLATE = utf8mb4_turkish_ci
COMMENT = 'Sohbet ve bağırma mesajları';
