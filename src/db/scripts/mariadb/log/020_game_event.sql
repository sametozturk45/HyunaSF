-- =====================================================================================================================
-- log/020_game_event.sql
--
-- hyn_log.game_event: oyunda olan her şey, olay başına bir satır (sohbet 030, yönetim aracı 040'ta).
--
-- Neden tek tablo
--   Eski srv1_log'da her sistemin ayrı tablosu vardı; "bu karakter ne yaptı" sorusu yirmi tabloyu birleştirmek
--   demekti. Burada bir karakterin zaman çizgisi tek sorgudur. Bedeli, olaya uymayan kolonların NULL kalmasıdır
--   (InnoDB'de NULL değer yer kaplamaz). "Yok" her zaman NULL'dır, 0 ya da '' değildir.
--
-- event_type
--   Okunur bir koddur (LOGIN, ITEM_PICKUP ...); kodların listesi ve hangi kolonları doldurdukları KURULUM.md
--   "hyn_log" bölümündedir. ck_game_event_event_type yalnız BİÇİMİ denetler, listeyi değil: kapalı bir liste olsaydı
--   sunucuya yeni bir olay eklemek kurulu sunucuda reddedilen (kaybolan) kayıt demek olurdu.
--
-- İki taraflı işlemler (ticaret, oyuncu dükkânı)
--   Her taraf için ayrı satır yazılır: character_id satırın sahibi, counterpart_* karşı taraftır. Bu yüzden karaktere
--   göre arama yalnız character_id'ye bakar, karşı taraf için index gerekmez. Bir işlemin bütün satırları aynı
--   operation_id'yi ve aynı event_date'i taşır.
--
-- Yabancı anahtar YOK
--   Hesap ya da karakter silinince kaydı kalmalıdır. character_name de bu yüzden olay anındaki hâliyle saklanır.
--
-- event_date
--   UTC. Olayın olduğu andır, yazıldığı an değil: kayıtlar toplu ve gecikmeli yazılabildiği için sunucu değeri kendisi
--   verir. Varsayılan UTC_TIMESTAMP(3)'tür (CURRENT_TIMESTAMP değil): eski yığının sunucusunun saat dilimi UTC olmak
--   zorunda değildir.
--
-- Index'ler (her biri bir okumaya cevap verir; yazma yoğun olduğu için fazlası yok)
--   event_date                : en yeniler önce, zaman aralığı, eski kayıtların parça parça silinmesi
--   character_id, event_date  : bir karakterin olayları
--   event_type, event_date    : bir türün olayları
--   Metin araması için FULLTEXT yok: her eklemeyi pahalılaştırır, oysa arama seyrektir. Arama LIKE ile, bir zaman
--   aralığı / karakter / tür koşuluyla birlikte yapılır.
--
-- Bölümleme YOK
--   Aylık bölümler eski ayı silmeyi ucuzlatırdı ama her ay yeni bölüm açan bir iş ister ve zaman koşulu olmayan
--   karakter aramasını bütün bölümlere yayar. Silme event_date index'iyle küçük parçalar hâlinde yapılabilir.
--
-- Motora özgü: REGEXP içeren CHECK, COMMENT, UTC_TIMESTAMP varsayılanı (MariaDB).
--
-- Idempotent: tablo varsa dokunulmaz.
-- =====================================================================================================================

SET SESSION lock_wait_timeout = 10;

CREATE TABLE IF NOT EXISTS hyn_log.game_event
(
    id                       BIGINT UNSIGNED NOT NULL AUTO_INCREMENT
                             COMMENT 'Kayıt kimliği',
    event_date               DATETIME(3) NOT NULL DEFAULT UTC_TIMESTAMP(3)
                             COMMENT 'Olayın olduğu an (UTC, milisaniye)',
    event_type               VARCHAR(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL
                             COMMENT 'Olay türünün kodu (LOGIN, ITEM_PICKUP ...); liste KURULUM.md''de',
    operation_id             BIGINT UNSIGNED NULL DEFAULT NULL
                             COMMENT 'Aynı işlemin satırlarını bağlayan, sunucunun ürettiği numara; tek satırlık olayda NULL',

    account_id               BIGINT UNSIGNED NULL DEFAULT NULL
                             COMMENT 'Hesap numarası',
    character_id             BIGINT UNSIGNED NULL DEFAULT NULL
                             COMMENT 'Karakter numarası',
    character_name           VARCHAR(24) NULL DEFAULT NULL
                             COMMENT 'Karakterin olay anındaki adı',
    character_level          SMALLINT UNSIGNED NULL DEFAULT NULL
                             COMMENT 'Karakterin olay anındaki seviyesi (LEVEL_UP''ta yeni seviye)',

    channel                  TINYINT UNSIGNED NULL DEFAULT NULL
                             COMMENT 'Kanal numarası',
    core_name                VARCHAR(32) CHARACTER SET ascii COLLATE ascii_general_ci NULL DEFAULT NULL
                             COMMENT 'Çekirdeğin adı (srv1-ch1-core1)',
    ip_address               VARCHAR(45) CHARACTER SET ascii COLLATE ascii_general_ci NULL DEFAULT NULL
                             COMMENT 'Oyuncunun IP adresi (IPv4 ya da IPv6, metin)',
    map_index                INT NULL DEFAULT NULL
                             COMMENT 'Harita numarası',
    position_x               INT NULL DEFAULT NULL
                             COMMENT 'Haritadaki dünya koordinatı, x',
    position_y               INT NULL DEFAULT NULL
                             COMMENT 'Haritadaki dünya koordinatı, y',

    item_id                  BIGINT UNSIGNED NULL DEFAULT NULL
                             COMMENT 'Eşyanın numarası',
    item_vnum                INT UNSIGNED NULL DEFAULT NULL
                             COMMENT 'Eşyanın türü (yükseltmede: denemeden önceki tür)',
    item_count               INT UNSIGNED NULL DEFAULT NULL
                             COMMENT 'Olaya giren adet',
    gold_change              BIGINT NULL DEFAULT NULL
                             COMMENT 'Karakterin Yang değişimi: kazandıysa artı, harcadıysa eksi',
    cheque_change            BIGINT NULL DEFAULT NULL
                             COMMENT 'Karakterin Won değişimi: kazandıysa artı, harcadıysa eksi',

    counterpart_character_id BIGINT UNSIGNED NULL DEFAULT NULL
                             COMMENT 'Karşı taraf bir karakterse numarası',
    counterpart_name         VARCHAR(24) NULL DEFAULT NULL
                             COMMENT 'Karşı taraf bir karakterse olay anındaki adı',
    counterpart_vnum         INT UNSIGNED NULL DEFAULT NULL
                             COMMENT 'Karşı taraf NPC ya da canavarsa türü',

    detail                   VARCHAR(512) NULL DEFAULT NULL
                             COMMENT 'Kısa ayrıntı: komut metni, görev adı, yükseltmenin sonucu ...',

    PRIMARY KEY (id),

    KEY ix_game_event_event_date              (event_date),
    KEY ix_game_event_character_id_event_date (character_id, event_date),
    KEY ix_game_event_event_type_event_date   (event_type, event_date),

    CONSTRAINT ck_game_event_event_type   CHECK (event_type REGEXP '^[A-Z][A-Z0-9_]*$'),
    CONSTRAINT ck_game_event_account_id   CHECK (account_id > 0),    -- "yok" NULL'dır, 0 değil
    CONSTRAINT ck_game_event_character_id CHECK (character_id > 0)
)
ENGINE = InnoDB
DEFAULT CHARSET = utf8mb4
COLLATE = utf8mb4_turkish_ci
COMMENT = 'Oyun olayları';
