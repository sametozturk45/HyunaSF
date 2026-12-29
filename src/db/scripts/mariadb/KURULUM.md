# HyunaSF MariaDB Kurulum Rehberi

Bu rehber HyunaSF veritabanını **sıfırdan** kurar. Veritabanı hiçbir zaman `ALTER` / yama scriptleriyle
güncellenmez: her değişiklikten sonra sunucu verisiyle birlikte silinir ve bu klasördeki scriptlerin tamamı
baştan çalıştırılır. Bu rehberdeki adımlar her kurulumda birebir uygulanarak doğrulanır.

| Bilgi | Değer |
|---|---|
| Motor | MariaDB 12.3 LTS (`mariadb:12.3` Docker imajı) |
| Container | `hyunasf-db` |
| Port | `127.0.0.1:3307` (yalnızca bu bilgisayardan erişilebilir) |
| Varsayılan karakter seti | `utf8mb4` / `utf8mb4_turkish_ci` |
| Saat dilimi | UTC (`+00:00`) |

## 1. Gereksinimler

- Docker ve Docker Compose v2 (`docker compose version` çalışmalı)
- `bash`, `openssl`
- 3307 portu boş olmalı (`ss -ltn | grep 3307` boş dönmeli). Doluysa `.env` içindeki `HYUNASF_DB_HOST_PORT` değiştirilir.

## 2. Parolaları hazırlama (yalnızca ilk kurulumda)

```bash
cd src/db/scripts/mariadb
cp .env.example .env
chmod 600 .env
```

Geliştirme ortamında `.env.example` içindeki parolalar (hepsi `1234`) olduğu gibi kullanılır.
Canlı ortamda her parola değiştirilmelidir. Rastgele parola üretmek için:

```bash
openssl rand -hex 24
```

Kural: parolalar yalnızca `A-Z a-z 0-9 . _ -` içerebilir. `rebuild.sh` kurala uymayan parolayla çalışmaz.
`.env` git'e eklenmez (`.gitignore`).

## 3. Kurulum

```bash
cd src/db/scripts/mariadb
./rebuild.sh
```

`rebuild.sh` onay ister (`-y` ile onaysız çalışır) ve sırasıyla:

1. `hyunasf-db` container'ını ve `hyunasf-db-data` volume'unu **siler**
2. MariaDB'yi başlatır, `healthy` olmasını bekler
3. `SCRIPT_DIRS` listesindeki klasörlerde bulunan `*.sql` dosyalarını sırayla çalıştırır; ilk hatada durur
4. Kullanıcıları, tabloları ve yetkileri listeler

Başarılı bir kurulumun sonu şöyle görünür (çıktıda `Warning` / `HATA` satırı olmamalıdır):

```
==> _init/010_users.sql
==> account/010_database.sql
==> account/020_account.sql
==> account/900_grants.sql
==> log/010_database.sql
==> log/020_game_event.sql
==> log/030_chat_message.sql
==> log/040_management_action.sql
==> log/050_retention.sql
==> log/900_grants.sql
==> Kullanicilar
+-----------+------+-----------------------+
| User      | Host | plugin                |
+-----------+------+-----------------------+
| hyn_auth  | %    | mysql_native_password |
| hyn_game  | %    | mysql_native_password |
| hyn_read  | %    | mysql_native_password |
| hyn_super | %    | mysql_native_password |
+-----------+------+-----------------------+
==> Tablolar
+--------------+-------------------+--------+--------------------+
| table_schema | table_name        | engine | table_collation    |
+--------------+-------------------+--------+--------------------+
| hyn_account  | account           | InnoDB | utf8mb4_turkish_ci |
| hyn_log      | chat_message      | InnoDB | utf8mb4_turkish_ci |
| hyn_log      | game_event        | InnoDB | utf8mb4_turkish_ci |
| hyn_log      | management_action | InnoDB | utf8mb4_turkish_ci |
+--------------+-------------------+--------+--------------------+
==> Yetkiler
GRANT USAGE ON *.* TO `hyn_read`@`%`
GRANT SELECT ON `hyn_account`.* TO `hyn_read`@`%`
GRANT SELECT ON `hyn_log`.* TO `hyn_read`@`%`
GRANT USAGE ON *.* TO `hyn_auth`@`%`
GRANT SELECT ON `hyn_account`.`account` TO `hyn_auth`@`%`
GRANT USAGE ON *.* TO `hyn_super`@`%`
GRANT ALL PRIVILEGES ON `hyn_account`.* TO `hyn_super`@`%`
GRANT ALL PRIVILEGES ON `hyn_log`.* TO `hyn_super`@`%`
GRANT USAGE ON *.* TO `hyn_game`@`%`
GRANT INSERT ON `hyn_log`.`chat_message` TO `hyn_game`@`%`
GRANT INSERT ON `hyn_log`.`game_event` TO `hyn_game`@`%`
GRANT INSERT ON `hyn_log`.`management_action` TO `hyn_game`@`%`
==> Tamamlandi
```

> `USAGE` "yalnızca bağlanabilir, hiçbir şeye erişemez" demektir. Her şemanın yetki scripti (`900_grants.sql`)
> bu listeye kendi satırlarını ekler.

### 3.1 `hyn_log`'u var olan bir sunucuya, silmeden kurma

`hyn_log` başka şemaya bağlı olmadığı için var olan bir sunucuya da kurulabilir; betikler var olan
şemalara dokunmaz. Kurulumdan sonra zamanlanmış işler `hyn_log`'un süresi dolan satırlarını siler (6.1, "Saklama süresi").

**Çalışan yığın** (`src/docker-compose.yml`, MariaDB 10.6, `srv1_*`): kurulum aşağıdaki komutla değil,
`tools/docker/mariadb/init/40_hyn_log.sh` ile yapılır. Adımlar: `docs/setup/infrastructure.md`, "Log veritabanı
`hyn_log`".

- `log/0*.sql` betiklerini çalıştırır. `900_grants.sql` ve `hyn_*` kullanıcıları atlanır; yığının kendi hesabına
  (`MARIADB_USER`) `hyn_log` üzerinde yalnız `SELECT, INSERT` verilir.
- `log/` klasörüne eklenen, adı `0` ile başlayan her betik bu yolla da çalışır. Yetki betikleri bu yüzden `9xx`
  numarasında kalır: `hyn_*` kullanıcıları o sunucuda yoktur, `GRANT` hata verir.

> Çalışan oyunun sunucusuna **sahibinin onayı olmadan uygulanmaz**.

**Başka bir sunucu:** aşağıdaki komut uygulama kullanıcılarını (`hyn_*`) ve yetkilerini de kurar; parolaları bu
klasörün `.env` dosyasındakiyle aynı olur. Geçici bir 10.6 sunucusunda denendi. `container` değerine sunucunun
konteyner adını yazın.

```bash
cd src/db/scripts/mariadb
bash -c '
set -euo pipefail
container=KONTEYNER_ADI
set -a; source .env; set +a
{
    for name in HYN_READ_PASSWORD HYN_AUTH_PASSWORD HYN_SUPER_PASSWORD HYN_GAME_PASSWORD; do
        printf "SET @%s = \"%s\";\n" "${name,,}" "${!name}"
    done
    cat _init/010_users.sql log/*.sql
} | docker exec -i "$container" sh -c "MYSQL_PWD=\"\$MARIADB_ROOT_PASSWORD\" mariadb -uroot --batch --show-warnings"
'
```

İlk çalıştırmada çıktı boştur. İkinci çalıştırmada yalnız "already exists" / "database exists" notları görünür.

## 4. Kurulumu doğrulama

Hosttan bir uygulama kullanıcısıyla bağlanılabildiğini ve sunucu ayarlarını kontrol edin
(bilgisayarda `mariadb` istemcisi kurulu değilse aynı imajın istemcisi kullanılır):

```bash
source .env
docker run --rm --network host -e MYSQL_PWD="$HYN_READ_PASSWORD" mariadb:12.3 \
    mariadb -h127.0.0.1 -P3307 -uhyn_read -N \
    -e "SELECT CURRENT_USER(), @@character_set_server, @@collation_server, @@time_zone, VERSION()"
```

Beklenen çıktı:

```
hyn_read@%	utf8mb4	utf8mb4_turkish_ci	+00:00	12.3.x-MariaDB-...
```

`root` dışarıdan bağlanamamalıdır (beklenen: `Access denied`):

```bash
docker run --rm --network host -e MYSQL_PWD="$MARIADB_ROOT_PASSWORD" mariadb:12.3 \
    mariadb -h127.0.0.1 -P3307 -uroot -e "SELECT 1"
```

Zamanlayıcı açık (`ON`) ve `hyn_log`'un iki silme işi kurulu olmalıdır:

```bash
MYSQL_PWD="$MARIADB_ROOT_PASSWORD" docker exec -e MYSQL_PWD hyunasf-db mariadb -uroot --table -e "
    SELECT @@event_scheduler;
    SELECT event_name, status, interval_value, interval_field, starts FROM information_schema.events
    WHERE event_schema = 'hyn_log' ORDER BY event_name;"
```

```
+-------------------+
| @@event_scheduler |
+-------------------+
| ON                |
+-------------------+
+--------------------------------+---------+----------------+----------------+---------------------+
| event_name                     | status  | interval_value | interval_field | starts              |
+--------------------------------+---------+----------------+----------------+---------------------+
| ev_chat_message_delete_expired | ENABLED | 1              | HOUR           | 2026-01-01 00:40:00 |
| ev_game_event_delete_expired   | ENABLED | 1              | HOUR           | 2026-01-01 00:10:00 |
+--------------------------------+---------+----------------+----------------+---------------------+
```

## 5. Kullanıcılar

| Kullanıcı | Amaç | Yetki |
|---|---|---|
| `hyn_read` | Araçlar, analiz, raporlama | Sadece okuma |
| `hyn_auth` | Auth servisi (giriş) | Account üzerinde okuma + kısıtlı yazma |
| `hyn_super` | Yönetim (yönetim aracının yazma işleri) | **Yalnızca uygulama şemalarında** tam yetki; `mysql` şeması ve sunucu yönetimi root'ta kalır |
| `hyn_game` | Oyun servisleri | Oyunun ihtiyacına göre tablo bazlı; `hyn_log`'da **yalnız ekleme** |
| `root` | Kurulum (`rebuild.sh`) | Her şey; **yalnızca container içinden** bağlanabilir |

- Parolalar `.env` dosyasındadır, scriptlerde yazılı değildir.
- Kullanıcılar `_init/010_users.sql` ile oluşturulur. **Yetkiler bu dosyada verilmez**; her şema kendi klasöründe
  kendi yetki scriptini taşır.
- Host `%` olarak tanımlıdır. Dış erişim, portun yalnızca `127.0.0.1`'e yayınlanmasıyla engellenir.

## 6. Klasör yapısı

```
src/db/scripts/mariadb/
├── KURULUM.md            bu rehber
├── docker-compose.yml    hyunasf-db sunucusu
├── conf/hyunasf.cnf      sunucu ayarları (charset, collation, UTC, kilit zaman aşımları, zamanlayıcı)
├── .env.example          parola şablonu (.env olarak kopyalanır)
├── rebuild.sh            sil + başlat + tüm scriptleri çalıştır + doğrula
├── _init/                sunucu seviyesi hazırlık (şemalardan önce çalışır)
│   └── 010_users.sql     uygulama kullanıcıları
├── account/              hyn_account şeması
│   ├── 010_database.sql  şemanın kendisi
│   ├── 020_account.sql   hyn_account.account (oyuncu hesapları)
│   └── 900_grants.sql    şemanın yetkileri
└── log/                  hyn_log şeması
    ├── 010_database.sql           şemanın kendisi
    ├── 020_game_event.sql         hyn_log.game_event (oyun olayları)
    ├── 030_chat_message.sql       hyn_log.chat_message (sohbet ve bağırma)
    ├── 040_management_action.sql  hyn_log.management_action (yönetim aracının işlemleri)
    ├── 050_retention.sql          süresi dolan kayıtları silen zamanlanmış işler
    └── 900_grants.sql             şemanın yetkileri
```

## 6.1 Şemalar ve tablolar

### `hyn_account`: hesap ve kimlik bilgileri

**`account`**: oyuncu hesapları

| Kolon | Tip | Boş? | Varsayılan | Açıklama |
|---|---|---|---|---|
| `id` | `BIGINT UNSIGNED` | hayır | `AUTO_INCREMENT` | PK |
| `email` | `VARCHAR(80)` ascii | hayır | | Benzersiz, büyük/küçük harf duyarsız, yerel kısımda yalnızca `A-Z a-z 0-9 . _ -` (`+` alias yok) |
| `username` | `VARCHAR(50)` ascii | hayır | | Benzersiz, büyük/küçük harf duyarsız, yalnızca `A-Z a-z 0-9 _`. Diğer tabloların FK hedefi |
| `password` | `CHAR(60)` ascii_bin | hayır | | bcrypt hash (salt içinde) |
| `security_code` | `CHAR(60)` ascii_bin | hayır | | Karakter giriş kodunun bcrypt hash'i |
| `is_active` | `BOOLEAN` | hayır | `0` | Hesap aktif mi |
| `create_date` | `DATETIME` | hayır | `CURRENT_TIMESTAMP` | UTC |
| `update_date` | `DATETIME` | evet | `NULL` | UTC, satır her güncellendiğinde otomatik dolar |

- Parola ve güvenlik kodu uygulamada bcrypt ile hash'lenir; DB düz metin görmez. bcrypt tek yönlüdür: doğrulamada
  girilen değer, hash'in içindeki salt ile yeniden hash'lenip karşılaştırılır. bcrypt girdinin yalnızca ilk
  **72 byte**'ını kullanır; uygulama parola uzunluğunu buna göre sınırlamalıdır.
- `CHECK` kısıtları: `username` biçimi, `email` biçimi, `password` / `security_code` bcrypt biçimi
  (düz metin yazılamaz), `is_active` yalnızca 0/1.
- `username`'e FK ile bağlanan kolon birebir şu tipte olmalıdır:
  `VARCHAR(50) CHARACTER SET ascii COLLATE ascii_general_ci`.

### `hyn_log`: olay kayıtları

Ayrı bir log veritabanı kullanıcının kararıdır (2026-12-24); adı ve tablo bölünmesi tasarım varsayımıdır. Eski
`srv1_log`'un satırları taşınmaz. Üç tabloda da geçerli kurallar:

- `event_date` UTC'dir ve olayın **olduğu** andır; kayıtlar toplu yazılabildiği için sunucu değeri kendisi verir.
- "Yok" her zaman `NULL`'dır; `0` ya da `''` yazılmaz (hesap / karakter numarasında `0` reddedilir).
- Başka şemaya yabancı anahtar yoktur: hesap ya da karakter silinince kaydı kalır. Adlar olay anındaki hâliyle durur.
- Tür kodlarının yalnız biçimi denetlenir (`A-Z`, `0-9`, `_`; harfle başlar). Yeni bir tür eklemek veritabanı
  değişikliği istemez; aşağıdaki listeye satır eklenir.

**`game_event`**: oyun olayları, olay başına bir satır

| Kolon | Tip | Boş? | Varsayılan | Açıklama |
|---|---|---|---|---|
| `id` | `BIGINT UNSIGNED` | hayır | `AUTO_INCREMENT` | PK |
| `event_date` | `DATETIME(3)` | hayır | `UTC_TIMESTAMP(3)` | Olayın anı (UTC) |
| `event_type` | `VARCHAR(32)` ascii_bin | hayır | | Olay kodu (aşağıda) |
| `operation_id` | `BIGINT UNSIGNED` | evet | `NULL` | Aynı işlemin satırlarını bağlar; tek satırlık olayda `NULL` |
| `account_id` | `BIGINT UNSIGNED` | evet | `NULL` | Hesap no |
| `character_id` | `BIGINT UNSIGNED` | evet | `NULL` | Karakter no |
| `character_name` | `VARCHAR(24)` | evet | `NULL` | O anki karakter adı |
| `character_level` | `SMALLINT UNSIGNED` | evet | `NULL` | O anki seviye |
| `channel` | `TINYINT UNSIGNED` | evet | `NULL` | Kanal |
| `core_name` | `VARCHAR(32)` ascii | evet | `NULL` | Çekirdek (`srv1-ch1-core1`) |
| `ip_address` | `VARCHAR(45)` ascii | evet | `NULL` | IPv4 / IPv6, metin |
| `map_index` | `INT` | evet | `NULL` | Harita |
| `position_x`, `position_y` | `INT` | evet | `NULL` | Dünya koordinatı |
| `item_id` | `BIGINT UNSIGNED` | evet | `NULL` | Eşya no |
| `item_vnum` | `INT UNSIGNED` | evet | `NULL` | Eşya türü |
| `item_count` | `INT UNSIGNED` | evet | `NULL` | Adet |
| `gold_change` | `BIGINT` | evet | `NULL` | Karakterin Yang değişimi (kazanç artı, harcama eksi) |
| `cheque_change` | `BIGINT` | evet | `NULL` | Karakterin Won değişimi (aynı kural) |
| `counterpart_character_id` | `BIGINT UNSIGNED` | evet | `NULL` | Karşı taraf karakterse numarası |
| `counterpart_name` | `VARCHAR(24)` | evet | `NULL` | Karşı taraf karakterse o anki adı |
| `counterpart_vnum` | `INT UNSIGNED` | evet | `NULL` | Karşı taraf NPC / canavarsa türü |
| `detail` | `VARCHAR(512)` | evet | `NULL` | Kısa ayrıntı |

| `event_type` | Ne zaman | Olaya özgü kolonlar |
|---|---|---|
| `LOGIN`, `LOGOUT` | Karakter oyuna girdi / çıktı | `detail`: çıkışta oturum süresi |
| `ITEM_PICKUP`, `ITEM_DROP` | Oyuncu yerden aldı / yere attı | eşya kolonları |
| `ITEM_LOOT` | Canavar ya da taş öldürülünce eşya düştü | eşya; `counterpart_vnum` = düşüren |
| `ITEM_USE` | Oyuncu eşyayı kullandı | eşya; sandık açılınca `detail` = içindekiler (ör. `-> 27001 x2, mob 101`) |
| `ITEM_DELETE` | Oyuncu eşyayı sildi | eşya |
| `ITEM_DESTROY` | Eşya oyuncu istemeden yok oldu (süresi doldu, yerde kaldı) | eşya; `detail` = neden |
| `SAFEBOX_PUT` | Oyuncu depoya eşya koydu | eşya |
| `SAFEBOX_GET` | Oyuncu depodan eşya aldı | eşya |
| `MALL_GET` | Oyuncu nesne market deposundan eşya aldı | eşya |
| `GOLD_CHANGE` | Başka bir olayın açıklamadığı para değişimi (yerden para, komut) | `gold_change`, `cheque_change`; `detail` = neden |
| `TRADE_GIVE`, `TRADE_RECEIVE` | Ticaret tamamlandı: verilen / alınan her eşya ve para için bir satır | eşya ya da para; `counterpart_*`; `operation_id` |
| `NPC_SHOP_BUY`, `NPC_SHOP_SELL` | NPC dükkânı | eşya, para; `counterpart_vnum` = NPC |
| `PLAYER_SHOP_BUY`, `PLAYER_SHOP_SELL` | Oyuncu dükkânı: alıcıya ve satıcıya birer satır | eşya, para; `counterpart_*`; `operation_id` |
| `REFINE_SUCCESS`, `REFINE_FAIL` | Yükseltme | `item_vnum` = denemeden önceki tür; `gold_change` = ücret; `detail` = sonuç |
| `ATTRIBUTE_ADD_SUCCESS`, `ATTRIBUTE_ADD_FAIL`, `ATTRIBUTE_CHANGE` | Efsun ekleme / değiştirme | eşya; `detail` = efsunlar |
| `LEVEL_UP` | Seviye atladı | `character_level` = yeni seviye |
| `QUEST_REWARD` | Görev ödülü | eşya ya da para; `detail` = görevin adı |
| `GM_COMMAND` | GM komutu (oyun içinden) | `detail` = komut metni; hedef varsa `counterpart_*` |

- Para, onu doğuran olayın satırında durur: dükkân ya da ticaret için ayrıca `GOLD_CHANGE` yazılmaz (iki kez sayılır).
- İki taraflı işlemde her tarafın kendi satırları vardır; hepsi aynı `operation_id` ve aynı `event_date`'i taşır.
- Gaya için kolon yoktur: takasta miktarı `detail` içinde durur (ör. `gem -5`).

**`chat_message`**: sohbet ve bağırma. `game_event`'ten ayrıdır: kişisel yazışmadır, daha kısa saklanır.

| Kolon | Tip | Boş? | Varsayılan | Açıklama |
|---|---|---|---|---|
| `id` | `BIGINT UNSIGNED` | hayır | `AUTO_INCREMENT` | PK |
| `event_date` | `DATETIME(3)` | hayır | `UTC_TIMESTAMP(3)` | Mesajın anı (UTC) |
| `chat_type` | `VARCHAR(16)` ascii_bin | hayır | | `TALK`, `SHOUT`, `PARTY`, `GUILD` |
| `account_id`, `character_id`, `character_name` | `game_event` ile aynı | evet | `NULL` | Yazan |
| `channel`, `core_name`, `ip_address`, `map_index` | `game_event` ile aynı | evet | `NULL` | Nereden yazıldığı |
| `receiver_character_id`, `receiver_name` | `BIGINT UNSIGNED`, `VARCHAR(24)` | evet | `NULL` | Kullanılmıyor, her zaman `NULL` (aşağıda) |
| `message` | `VARCHAR(512)` | hayır | | Mesajın metni |

- Fısıltılar (özel mesaj, `WHISPER`) **kaydedilmez** (karar: kullanıcı, 2026-12-28). Alıcı kolonları karardan önce
  kondu; kullanılmaz.

**`management_action`**: yönetim aracından yapılan işlemler (kim, ne yaptı). Oyun içi GM komutları buraya değil
`game_event`'e yazılır.

| Kolon | Tip | Boş? | Varsayılan | Açıklama |
|---|---|---|---|---|
| `id` | `BIGINT UNSIGNED` | hayır | `AUTO_INCREMENT` | PK |
| `event_date` | `DATETIME(3)` | hayır | `UTC_TIMESTAMP(3)` | İşlemin anı (UTC) |
| `operator_name` | `VARCHAR(64)` | hayır | | İşlemi yapan kişi (aracın bildirdiği ad); boş olamaz |
| `source` | `VARCHAR(32)` ascii_bin | hayır | | `TOOLKIT`, `TOOLS`, `SERVER` |
| `action_type` | `VARCHAR(32)` ascii_bin | hayır | | `GIVE_ITEM`, `REMOVE_ITEM`, `SET_MONEY`, `ACCOUNT_STATUS`, `KICK`, `ANNOUNCE`, `LIST_CHARACTERS` |
| `is_success` | `BOOLEAN` | hayır | `1` | Uygulandı (1) / reddedildi (0) |
| `ip_address` | `VARCHAR(45)` ascii | evet | `NULL` | Aracın IP'si |
| `target_account_id`, `target_character_id` | `BIGINT UNSIGNED` | evet | `NULL` | Etkilenen hesap / karakter |
| `target_character_name` | `VARCHAR(24)` | evet | `NULL` | Karakterin o anki adı |
| `item_id`, `item_vnum`, `item_count`, `gold_change`, `cheque_change` | `game_event` ile aynı | evet | `NULL` | Eşya / para |
| `detail` | `VARCHAR(512)` | evet | `NULL` | Eski ve yeni değer, duyuru metni, ret nedeni |

- `LIST_CHARACTERS`: araç oyundaki karakterlerin listesini istedi. Liste birkaç saniyede bir yenilenebildiği için
  bağlantı başına yalnız ilk istek yazılır; hedef, eşya ve para kolonları `NULL`'dır.
- Bir işlemi **tek taraf** yazar: aracın doğrudan veritabanında yaptığını araç, yönetim kanalından yapılanı sunucu.

**Yetkiler.** `hyn_read` yalnız okur. `hyn_game` üç tabloya yalnız `INSERT` yapar; okuyamaz, değiştiremez, silemez.
Yönetim aracı günlükleri `hyn_read` ile okur, kendi işlemini `hyn_super` ile ekler (gereken en az yetki:
`INSERT ON hyn_log.management_action`). `hyn_auth`'un yetkisi yoktur.

**Okuma.** En yeniler: `ORDER BY event_date DESC, id DESC LIMIT ...`. Karakter, tür ve zaman aralığı koşulları
index kullanır. Metin araması `LIKE '%...%'` ile yapılır ve satırları tarar: her zaman bir zaman aralığı, karakter ya
da türle birlikte ve `LIMIT` ile kullanılır.

**Saklama süresi** (karar: kullanıcı, 2026-12-28). Süresi dolan satırları `log/050_retention.sql`'in kurduğu
zamanlanmış işler (`EVENT`) siler:

| Tablo | Süre | İş | Ne zaman |
|---|---|---|---|
| `game_event` | 90 gün | `ev_game_event_delete_expired` | her saatin 10. dakikası |
| `chat_message` | 30 gün | `ev_chat_message_delete_expired` | her saatin 40. dakikası |
| `management_action` | süresiz | yok | hiç silinmez |

- Silme `event_date` index'iyle, en eskiden başlayarak, 5.000 satırlık parçalarla yapılır. Her parça kendi işlemidir ve
  aralarında yarım saniye beklenir. Bir çalışma en çok 100.000 satır siler (tablo başına günde 2,4 milyon); artan,
  sonraki saatlere kalır.
- Bir satır 5 saniyeden uzun kilitliyse o çalışma biter, hata sunucunun loguna düşer, sonraki saat yeniden denenir.
- Zamanlayıcı açık olmalıdır (`event_scheduler = ON`): bu sunucuda `conf/hyunasf.cnf`, çalışan yığında
  `src/docker-compose.yml`. Kapalıysa hiçbir şey silinmez.
- Süreyi değiştirmek için betikteki `INTERVAL` değiştirilir ve betik yeniden çalıştırılır (`CREATE OR REPLACE`).
- Silme veritabanı dosyasını küçültmez; boşalan yer yeni kayıtlar için kullanılır, dosyanın büyümesi durur.
- Tablolar bölümlenmedi: bölümleme her ay yeni bölüm açan bir iş ister ve zaman koşulu olmayan aramaları yavaşlatır.

**Uygulamadan beklenenler**

- Metinleri UTF-8'e çevirmek ve sınıra kırpmak (karakter olarak: ad 24, `detail` / `message` 512). Sunucu kipi sıkıdır:
  uzun değer kırpılmaz, `INSERT` reddedilir.
- Toplu `INSERT`'te tek bozuk satır bütün grubu düşürür; reddedilen grup satır satır yeniden denenmeli ve hata
  loglanmalıdır.
- Kayıt yazılamaması oyunu durdurmamalı ya da bekletmemelidir; kayıtlar oyun işleminden ayrı bir kuyruktan yazılır.
- Parola ve güvenlik kodu hiçbir kayda yazılmaz (`detail` ve komut metni dahil).

## 6.2 Henüz betiği olmayan tablolar için kesinleşmiş kolonlar

Bu bölümdeki tablolar **henüz kurulmuyor** (betikleri yok, `rebuild.sh` çıktısında görünmezler). Tablonun kendisi
tasarlanırken (kullanıcıyla) aşağıdaki kolonlar tasarıma olduğu gibi girer; burada durmalarının nedeni, oyun
tarafında bir sistem eklenirken verilmiş kararın tablo tasarlanana kadar kaybolmamasıdır.

### Eşya tablosu (oyuncu şeması; adı ve şeması tasarımda kesinleşecek): rastgele temel efsun

Kaynak: `docs/plans/apply-random.md` (kart AR3; kararlar kullanıcının, 2026-12-21). Yılan / Yohara eşyalarının
temel efsunları yaratılırken bir gruptan rastgele atılır; eşya her proto efsun satırı için atılan (tip, değer, yol)
üçlüsünü taşır. Satır sayısı sabittir (3 = proto'daki efsun satırı sayısı, `ITEM_APPLY_MAX_NUM`) ve eşya her zaman
bütün olarak okunup yazılır; bu yüzden ayrı tabloya ayrılmaz, eşya satırında kalır (normalizasyondan bilinçli sapma;
soket ve efsun kolonları için de aynı soru tasarımda sorulacak).

| Kolon | Tip | Boş? | Varsayılan | Açıklama |
|---|---|---|---|---|
| `random_apply_type_0..2` | `TINYINT UNSIGNED` | hayır | `0` | Atılan efsun tipi (`APPLY_*` numarası; yeni tipler 214..244, bir bayta sığar). `0` = `APPLY_NONE`, atılmamış |
| `random_apply_value_0..2` | `SMALLINT` (işaretli) | hayır | `0` | Eşyanın şimdiki yükseltme seviyesindeki değer. İşaretli: Yılan zırhının hareket hızı düşük seviyelerde eksidir (+0'da −15) |
| `random_apply_path_0..2` | `TINYINT UNSIGNED` | hayır | `0` | Atılan yol (1'den başlar; bir grupta 11 yola kadar). Yükseltmede taşınır, değer yeni seviyede bu yoldan okunur |

Önerilen kısıt (her satır için bir tane; tablo tasarımında onaylanacak):

```sql
CONSTRAINT ck_item_random_apply_0 CHECK (
    (random_apply_type_0 = 0 AND random_apply_value_0 = 0 AND random_apply_path_0 = 0)  -- atılmamış: üçü de boş
    OR (random_apply_type_0 NOT IN (0, 244) AND random_apply_path_0 >= 1)               -- atılmış: gerçek tip + yol
)
```

- "Atılmamış" için `NULL` yerine `0` kullanılır: `0` burada sihirli değer değil, oyunun kendi `APPLY_NONE`
  değeridir; paket de aynı değeri taşır ve eski eşyalar (karar: düzeltilmez) bu hâlde kalır.
- `244` (`APPLY_RANDOM`) yazılamaz: o tip proto'da "buradan at" demektir; eşyada kalması atışın yapılmadığı bir
  hatadır.
- Değer için kısıt konmaz: aralığı tablodaki veriye bağlıdır (eksi değerler var) ve tablo değişebilir.
- Kısıt MariaDB 12.3'te geçici bir sunucuda denendi: boş üçlü ve gerçek tipler kabul edildi; `(0, 5, 0)`,
  `(0, 0, 1)`, `(244, 5, 1)`, `(18, 5, 0)` reddedildi.
- Uygulamadan beklenen: eşya yaratılırken atış ve yükseltmede taşıma oyun çekirdeğinde yapılır; db servisi yalnız
  üç üçlüyü okuyup yazar.

## 7. Yeni script ekleme kuralları

- Dosyalar `NNN_aciklama.sql` şeklinde adlandırılır (`010_`, `020_` ...); klasör içinde bu sırayla çalışır.
  Araya script eklemek için numaralar 10'ar artırılır.
- Yeni bir klasör `rebuild.sh` içindeki `SCRIPT_DIRS` listesine, bağımlı olduğu klasörlerden **sonra** eklenir.
- Her script **idempotent** olmalıdır (`IF NOT EXISTS`, `CREATE OR REPLACE` ...): tek başına iki kez
  çalıştırıldığında hata vermemeli ve aynı sonucu üretmelidir.
- Her script `SET SESSION lock_wait_timeout = ...;` ile başlar; kilit beklerken sonsuza kadar asılı kalmaz.
- Parola gibi gizli bilgiler scripte yazılmaz; `rebuild.sh` bunları oturum değişkeni olarak verir.
- Script başında ne yaptığını anlatan bir açıklama bloğu bulunur.
- Her şema klasörü `010_database.sql` ile başlar ve `900_grants.sql` ile biter. Yetki betikleri `9xx`
  numarasında kalır; `log/` için nedeni 3.1'dedir.
- Zamanlanmış iş (`EVENT`) adları: `ev_<tablo>_<iş>`; tablolarından sonra numaralanır.
- Constraint adları: `uq_<tablo>_<kolon>`, `fk_<tablo>_<hedef>`, `ck_<tablo>_<kolon>`, `ix_<tablo>_<kolon>`.
  Primary key'e isim verilmez (MariaDB'de adı her zaman `PRIMARY`'dir).

## 8. Sorun giderme

| Belirti | Çözüm |
|---|---|
| `.env bulunamadi` | 2. adımı uygulayın |
| `... yalnizca A-Z a-z 0-9 . _ - icerebilir` | Parolada izin verilmeyen karakter var; değiştirin |
| `Sunucu hazir olmadi` | `docker logs hyunasf-db` |
| `port is already allocated` | `.env` içinde `HYUNASF_DB_HOST_PORT` değerini değiştirin |
| Eski günlük satırları silinmiyor | `SELECT @@event_scheduler` `ON` mu, işler kurulu mu (4. adım); hata için sunucunun logunda `Event Scheduler` satırları |
| `parola degiskenleri tanimli degil` | `_init/010_users.sql` doğrudan çalıştırılmış; `rebuild.sh` kullanın |
