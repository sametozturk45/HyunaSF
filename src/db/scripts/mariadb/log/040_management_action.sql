-- =====================================================================================================================
-- log/040_management_action.sql
--
-- hyn_log.management_action: yönetim aracından (hyunasf-tools / ToolKit) yapılan işlemler: kim, ne yaptı.
--
-- Neden game_event'ten ayrı
--   İşlemi yapan bir karakter değil, aracı kullanan kişidir; işlemin hedefi ayrıca tutulur. Denetim kaydıdır: oyun
--   olayları süresi dolunca silinse de bu tablo kalabilmelidir. Oyun içinden verilen GM komutları buraya değil
--   game_event'e (GM_COMMAND) yazılır.
--
-- operator_name
--   Aracın "kim" olarak bildirdiği ad (ör. işletim sistemi kullanıcısı). Veritabanı doğrulamaz; CURRENT_USER()
--   yetmezdi, çünkü araç herkes için aynı veritabanı kullanıcısıyla bağlanır.
--
-- is_success
--   Reddedilen ya da yarıda kalan işlem de yazılır (0); nedeni detail'dedir.
--
-- Satır sayısı azdır (elle yapılan işler): türe göre index gerekmez. Zaman, yabancı anahtar ve metin araması kuralları
-- 020_game_event.sql ile aynıdır.
--
-- Motora özgü: REGEXP içeren CHECK, COMMENT, UTC_TIMESTAMP varsayılanı (MariaDB).
--
-- Idempotent: tablo varsa dokunulmaz.
-- =====================================================================================================================

SET SESSION lock_wait_timeout = 10;

CREATE TABLE IF NOT EXISTS hyn_log.management_action
(
    id                    BIGINT UNSIGNED NOT NULL AUTO_INCREMENT
                          COMMENT 'Kayıt kimliği',
    event_date            DATETIME(3) NOT NULL DEFAULT UTC_TIMESTAMP(3)
                          COMMENT 'İşlemin yapıldığı an (UTC, milisaniye)',
    operator_name         VARCHAR(64) NOT NULL
                          COMMENT 'İşlemi yapan kişi (aracın bildirdiği ad)',
    source                VARCHAR(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL
                          COMMENT 'İşlemin geldiği yer: TOOLKIT, TOOLS, SERVER',
    action_type           VARCHAR(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL
                          COMMENT 'İşlemin kodu (GIVE_ITEM, SET_MONEY ...); liste KURULUM.md''de',
    is_success            BOOLEAN NOT NULL DEFAULT 1
                          COMMENT 'İşlem uygulandı mı (1), reddedildi / başarısız mı (0)',
    ip_address            VARCHAR(45) CHARACTER SET ascii COLLATE ascii_general_ci NULL DEFAULT NULL
                          COMMENT 'Aracın bağlandığı IP adresi, biliniyorsa',

    target_account_id     BIGINT UNSIGNED NULL DEFAULT NULL
                          COMMENT 'Etkilenen hesap',
    target_character_id   BIGINT UNSIGNED NULL DEFAULT NULL
                          COMMENT 'Etkilenen karakter',
    target_character_name VARCHAR(24) NULL DEFAULT NULL
                          COMMENT 'Etkilenen karakterin o anki adı',

    item_id               BIGINT UNSIGNED NULL DEFAULT NULL
                          COMMENT 'Eşyanın numarası',
    item_vnum             INT UNSIGNED NULL DEFAULT NULL
                          COMMENT 'Eşyanın türü',
    item_count            INT UNSIGNED NULL DEFAULT NULL
                          COMMENT 'Adet',
    gold_change           BIGINT NULL DEFAULT NULL
                          COMMENT 'Hedefin Yang değişimi (işaretli)',
    cheque_change         BIGINT NULL DEFAULT NULL
                          COMMENT 'Hedefin Won değişimi (işaretli)',

    detail                VARCHAR(512) NULL DEFAULT NULL
                          COMMENT 'Kısa ayrıntı: eski ve yeni değer, duyuru metni, ret nedeni ...',

    PRIMARY KEY (id),

    KEY ix_management_action_event_date                     (event_date),
    KEY ix_management_action_target_character_id_event_date (target_character_id, event_date),

    CONSTRAINT ck_management_action_operator_name       CHECK (operator_name <> ''),
    CONSTRAINT ck_management_action_source              CHECK (source REGEXP '^[A-Z][A-Z0-9_]*$'),
    CONSTRAINT ck_management_action_action_type         CHECK (action_type REGEXP '^[A-Z][A-Z0-9_]*$'),
    CONSTRAINT ck_management_action_is_success          CHECK (is_success IN (0, 1)),
    CONSTRAINT ck_management_action_target_account_id   CHECK (target_account_id > 0),    -- "yok" NULL'dır, 0 değil
    CONSTRAINT ck_management_action_target_character_id CHECK (target_character_id > 0)
)
ENGINE = InnoDB
DEFAULT CHARSET = utf8mb4
COLLATE = utf8mb4_turkish_ci
COMMENT = 'Yönetim aracının işlemleri';
