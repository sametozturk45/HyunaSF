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
+--------------+------------+--------+--------------------+
| table_schema | table_name | engine | table_collation    |
+--------------+------------+--------+--------------------+
| hyn_account  | account    | InnoDB | utf8mb4_turkish_ci |
+--------------+------------+--------+--------------------+
==> Yetkiler
GRANT USAGE ON *.* TO `hyn_read`@`%`
GRANT SELECT ON `hyn_account`.* TO `hyn_read`@`%`
GRANT USAGE ON *.* TO `hyn_auth`@`%`
GRANT SELECT ON `hyn_account`.`account` TO `hyn_auth`@`%`
GRANT USAGE ON *.* TO `hyn_super`@`%`
GRANT ALL PRIVILEGES ON `hyn_account`.* TO `hyn_super`@`%`
GRANT USAGE ON *.* TO `hyn_game`@`%`
==> Tamamlandi
```

> `USAGE` "yalnızca bağlanabilir, hiçbir şeye erişemez" demektir. Her şemanın yetki scripti (`900_grants.sql`)
> bu listeye kendi satırlarını ekler.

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

## 5. Kullanıcılar

| Kullanıcı | Amaç | Yetki |
|---|---|---|
| `hyn_read` | Araçlar, analiz, raporlama | Sadece okuma |
| `hyn_auth` | Auth servisi (giriş) | Account üzerinde okuma + kısıtlı yazma |
| `hyn_super` | Yönetim | **Yalnızca uygulama şemalarında** tam yetki; `mysql` şeması ve sunucu yönetimi root'ta kalır |
| `hyn_game` | Oyun servisleri | Oyunun ihtiyacına göre tablo bazlı |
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
├── conf/hyunasf.cnf      sunucu ayarları (charset, collation, UTC, kilit zaman aşımları)
├── .env.example          parola şablonu (.env olarak kopyalanır)
├── rebuild.sh            sil + başlat + tüm scriptleri çalıştır + doğrula
├── _init/                sunucu seviyesi hazırlık (şemalardan önce çalışır)
│   └── 010_users.sql     uygulama kullanıcıları
└── account/              hyn_account şeması
    ├── 010_database.sql  şemanın kendisi
    ├── 020_account.sql   hyn_account.account (oyuncu hesapları)
    └── 900_grants.sql    şemanın yetkileri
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
- Her şema klasörü `010_database.sql` ile başlar ve `900_grants.sql` ile biter.
- Constraint adları: `uq_<tablo>_<kolon>`, `fk_<tablo>_<hedef>`, `ck_<tablo>_<kolon>`, `ix_<tablo>_<kolon>`.
  Primary key'e isim verilmez (MariaDB'de adı her zaman `PRIMARY`'dir).

## 8. Sorun giderme

| Belirti | Çözüm |
|---|---|
| `.env bulunamadi` | 2. adımı uygulayın |
| `... yalnizca A-Z a-z 0-9 . _ - icerebilir` | Parolada izin verilmeyen karakter var; değiştirin |
| `Sunucu hazir olmadi` | `docker logs hyunasf-db` |
| `port is already allocated` | `.env` içinde `HYUNASF_DB_HOST_PORT` değerini değiştirin |
| `parola degiskenleri tanimli degil` | `_init/010_users.sql` doğrudan çalıştırılmış; `rebuild.sh` kullanın |
