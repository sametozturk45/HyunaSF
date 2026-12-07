-- =====================================================================================================================
-- account/020_account.sql
--
-- hyn_account.account: oyuncu hesapları.
--
-- Parola ve güvenlik kodu
--   Uygulama bunları bcrypt ile hash'ler; DB yalnızca hash'i saklar, düz metin hiçbir zaman DB'ye gelmez.
--   bcrypt tek yönlüdür (geri çözülemez). Doğrulama: uygulama girilen değeri, hash'in içindeki salt ile yeniden
--   hash'ler ve sonucu karşılaştırır.
--   bcrypt çıktısı her zaman 60 karakterdir:  $2b$12$<22 karakter salt><31 karakter hash>
--   Salt hash'in içinde saklandığı için ayrı bir salt kolonu yoktur.
--   ck_account_password / ck_account_security_code, kolona bcrypt biçiminde olmayan bir değerin (örn. yanlışlıkla
--   düz metin parola) yazılmasını engeller.
--
-- username
--   Yalnızca A-Z a-z 0-9 _ (Türkçe karakter yok). ascii_general_ci: "Admin" ve "admin" aynı kullanıcı adıdır.
--   Diğer tablolar bu kolona FOREIGN KEY ile bağlanır (uq_account_username buna izin verir). Bağlanan kolonun
--   tipi, karakter seti ve collation'ı birebir aynı olmalıdır: VARCHAR(50) CHARACTER SET ascii COLLATE ascii_general_ci
--
-- email
--   ck_account_email yalnızca sade adreslere izin verir:
--     yerel kısım : A-Z a-z 0-9 . _ -   ('+' YOK: "user+mail1@gmail.com" gibi alias adreslerle aynı kutuya
--                   bağlı birden fazla hesap açılamaz)
--     alan adı    : harf/rakam/tire etiketleri, noktayla ayrılmış, en az 2 harfli uzantı
--   Nokta ile başlayan/biten ya da art arda nokta içeren yerel kısım reddedilir.
--
-- Tarihler
--   UTC tutulur: sunucu saat dilimi +00:00 (conf/hyunasf.cnf). update_date satır her değiştiğinde otomatik dolar,
--   ilk kayıtta NULL'dır.
--
-- Idempotent: tablo varsa dokunulmaz.
-- =====================================================================================================================

SET SESSION lock_wait_timeout = 10;

CREATE TABLE IF NOT EXISTS hyn_account.account
(
    id            BIGINT UNSIGNED NOT NULL AUTO_INCREMENT
                  COMMENT 'Hesap kimliği',
    email         VARCHAR(80) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL
                  COMMENT 'E-posta adresi (benzersiz)',
    username      VARCHAR(50) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL
                  COMMENT 'Giriş adı (benzersiz, yalnızca A-Z a-z 0-9 _)',
    password      CHAR(60) CHARACTER SET ascii COLLATE ascii_bin NOT NULL
                  COMMENT 'Parolanın bcrypt hash''i (salt içinde)',
    security_code CHAR(60) CHARACTER SET ascii COLLATE ascii_bin NOT NULL
                  COMMENT 'Karaktere girişte istenen güvenlik kodunun bcrypt hash''i',
    is_active     BOOLEAN NOT NULL DEFAULT 0
                  COMMENT 'Hesap aktif mi (1) değil mi (0)',
    create_date   DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
                  COMMENT 'Oluşturulma zamanı (UTC)',
    update_date   DATETIME NULL DEFAULT NULL ON UPDATE CURRENT_TIMESTAMP
                  COMMENT 'Son güncellenme zamanı (UTC), hiç güncellenmediyse NULL',

    PRIMARY KEY (id),  -- MariaDB'de PK'nin adı her zaman PRIMARY'dir, isim verilemez
    CONSTRAINT uq_account_username UNIQUE (username),
    CONSTRAINT uq_account_email UNIQUE (email),

    CONSTRAINT ck_account_username      CHECK (username REGEXP '^[A-Za-z0-9_]+$'),
    CONSTRAINT ck_account_email         CHECK (email REGEXP
        '^[A-Za-z0-9_-]+(\\.[A-Za-z0-9_-]+)*@[A-Za-z0-9]([A-Za-z0-9-]*[A-Za-z0-9])?(\\.[A-Za-z0-9]([A-Za-z0-9-]*[A-Za-z0-9])?)*\\.[A-Za-z]{2,}$'),
    CONSTRAINT ck_account_password      CHECK (password REGEXP '^\\$2[aby]\\$[0-9]{2}\\$[./A-Za-z0-9]{53}$'),
    CONSTRAINT ck_account_security_code CHECK (security_code REGEXP '^\\$2[aby]\\$[0-9]{2}\\$[./A-Za-z0-9]{53}$'),
    CONSTRAINT ck_account_is_active     CHECK (is_active IN (0, 1))
)
ENGINE = InnoDB
DEFAULT CHARSET = utf8mb4
COLLATE = utf8mb4_turkish_ci
COMMENT = 'Oyuncu hesapları';
