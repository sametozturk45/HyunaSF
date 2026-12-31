# Altyapı: Docker, compose, config, veritabanı

## Yığın

`docker compose up -d --build` şunları başlatır:

| Servis | Görev | Port (host) |
|---|---|---|
| `mariadb` | MariaDB 10.6; şemalar ve tohum veri ilk açılışta içe aktarılır | yayınlanmaz (yalnızca compose ağı) |
| `db` | `hyunasf-db-service`; açılışta boot tablolarını ve item ID aralıklarını kurar (~birkaç sn) | 30000 yayınlanmaz (ağ içi); yönetim kanalı `127.0.0.1:30090` |
| `auth` | `hyunasf-game-service`, auth rolü | 30001 |
| `chN-coreK` | Kanal çekirdekleri (profil arkasında) | bkz. [docs/configuration/channels.md](../configuration/channels.md) |

Başlatma sırası: `mariadb` (healthy) → `db` (started) → `auth` / çekirdekler. Çekirdekler db'ye bağlanmayı yeniden dener
(2 sn arayla 30 deneme), db bağlantısı kopunca süreç çıkar ve `restart: unless-stopped` yeniden başlatır.

## Dockerfile (`src/Dockerfile`)

Çok aşamalı: `rust:1-bookworm` ile **yalnızca** `hyunasf-db-service` ve `hyunasf-game-service` derlenir (`--locked`,
cargo önbellek bağlamaları), `debian:bookworm-slim` üzerine tek küçük imaj (`hyunasf:local`) olarak iki ikili kopyalanır.
Çalışma zamanında root olmayan `hyunasf` (uid 10001) kullanıcısı. Araçlar (`tools/`) imaja girmez ama workspace
manifestinin çözülebilmesi için `COPY tools` yapılır. `.dockerignore`: `target`, `legacy`, `Source`, `.purekit`, `docker`.

## Compose dosyaları

| Dosya | İçerik |
|---|---|
| `src/docker-compose.yml` | Altyapı servisleri + `include:` ile kanal dosyaları |
| `tools/docker/compose/templates.yml` | `rust-service` (imaj/build/restart/RUST_LOG), `game-core` (komut, config bağlama, `PROXY_IP`, db bağımlılığı), harita setleri `core1/2/3/99` |
| `tools/docker/compose/channel-{1,2,99}.yml` | Kanalın çekirdekleri: profil, portlar, `HYUNASF_*` değerleri |

Şablonlar `extends` ile paylaşılır; `templates.yml` içindeki servisler doğrudan başlatılmaz. Ayrıntı: [docs/configuration/channels.md](../configuration/channels.md).

## Yapılandırma

### Dosyalar (`config/`, konteynerde `/config` salt-okunur)

| Dosya | Kullanan | Biçim |
|---|---|---|
| `db.conf` | db servisi | `ANAHTAR = "değer"` (orijinal `conf.txt`); SQL adresleri `mariadb` servis adına uyarlı |
| `auth.conf` | auth | `ANAHTAR: değer` (orijinal `CONFIG`); `AUTH_SERVER`, `PORT`, `DB_ADDR: db` ... |
| `game.conf` | tüm kanal çekirdekleri | ortak ayarlar; çekirdeğe özgü anahtarlar **yok** (env ile gelir) |

`ADMINPAGE_*` anahtarları (sızmış parola, bkz. [docs/reference/legacy-findings.md](../reference/legacy-findings.md)) yeni config'lere **taşınmadı**.

### Ortam override'ı

`LegacyConfig::with_env_overrides("HYUNASF_")`: `HYUNASF_<ANAHTAR>` değişkeni config'teki `<ANAHTAR>` değerinin yerine geçer
(çok satırlı anahtarlar tek değere iner). Çekirdeğe özgü: `HOSTNAME`, `CHANNEL`, `PORT`, `P2P_PORT`, `MAP_ALLOW`, `PROXY_IP`.
Game servisi birden çok dosya alabilir (`hyunasf-game-service a.conf b.conf`, sonraki dosya öncekini ezer), ardından env uygulanır.

### `src/.env` (örnek: `src/.env.example`)

| Değişken | Anlam |
|---|---|
| `MARIADB_ROOT_PASSWORD`, `MARIADB_USER`, `MARIADB_PASSWORD` | DB kimlik bilgileri (varsayılan kullanıcı `mt2/mt2`, legacy config'lerle uyumlu) |
| `COMPOSE_PROFILES` | Düz `docker compose up -d` ile başlayan kanallar (`channel-1,channel-99`) |
| `PUBLIC_HOST` | Çekirdeklerin duyurduğu adres (uzak oyuncular için dış IP; varsayılan `127.0.0.1`) |
| `MANAGEMENT_KEY`, `MANAGEMENT_HOST_PORT` | [Yönetim kanalı](../architecture/management-channel.md); anahtar boşsa kapalı |
| `RUST_LOG` | Log seviyesi (`info`) |

> Gerçek kullanımdan önce `mt2/mt2` ve root parolasını `.env` ile değiştirin. MariaDB portu host'a açılmaz.

## Proto dosyaları

db servisi `item_proto.txt`, `mob_proto.txt` ve `*_names.txt` dosyalarını `PROTO_DIR` (`tools/docker/config/db.conf`: `/data/proto`) dizininden okur.
Compose bunu `data/server/proto` dizininden salt-okunur bağlar. Dosyalar yoksa ya da bozuksa db **başlamaz**
(orijinal gibi). Proto değişikliği sonrası yeniden başlatma gerekmez: `GD_RELOAD_PROTO` tabloları yeniden yükler.

## MariaDB tohum verisi (`tools/docker/mariadb/init/`)

Orijinal MariaDB **veri dizini** (`extern/legacy/mysql`, 10.6.24) doğrudan bağlanmaz; SQL dökümü kullanılır:

1. Veri dizinin kopyası, `--skip-grant-tables` ile geçici bir `mariadb:10.6` konteynerinde açıldı.
2. `mariadb-dump --skip-lock-tables --routines --databases` ile `srv1_account`, `srv1_common`, `srv1_player`, `srv1_log` dökülüp
   `10_*.sql` yapıldı. (`srv1_hotbackup` boş oluşturulur.)
3. `05_grants.sql`: `srv1_hotbackup` veritabanını oluşturur ve `mt2` kullanıcısına ``srv1\_%`` şemalarında yetki verir
   (kullanıcının kendisi `MARIADB_USER/PASSWORD` ile image tarafından yaratılır).

İçerik: 116 tablo (account 7, common 7, log 24, player 78), 3 hesap (`admin`, `kaze`, `kaze1`), 6 karakter,
`item_proto` 11.005 ve `mob_proto` 2.864 satır. Tablolar çoğunlukla `latin1`; döküm dosyalarında UTF-8 olmayan baytlar vardır
(Python ile okurken `encoding="latin1"` kullanın).

Sıfırlamak: `docker compose down -v` (yığını ve `mariadb_data` hacmini siler; init betikleri yeniden çalışır).

> Not: orijinal veri dizininde `srv1_player.date_dungeon` ve `event_table` MyISAM tabloları "crashed" işaretliydi; dökümde
> yer alırlar ancak bu tablolara güvenmeden önce kontrol edilmelidir.

**Var olan hacim ve sonradan eklenen betikler:** init betikleri yalnız boş hacimde koşar. `20_`, `30_`, `50_` ve `60_` ile başlayan dosyalar var olan hacimde yeni db servisinden önce bir kez elle
çalıştırılır; komut her dosyanın başındadır. `50_safebox_password.sql` atlanırsa ve depoda okunur parola varsa db servisi açılmaz. `60_wardrobe.sql` atlanırsa oyuna girilir ama
gardırop hiç gelmez (istemci bekler, db servisi `loading the wardrobe failed` yazar). 2026-12-31'de ilk hâliyle (`account_id` sütunu) kurulmuş bir hacim bir kez şunu ister:
`ALTER TABLE srv1_player.wardrobe_collection DROP PRIMARY KEY, DROP COLUMN account_id, ADD PRIMARY KEY (player_id, vnum);` (her görünüm onu kıran karakterde kalır).

## Log veritabanı `hyn_log`

Oyun olayları ayrı bir veritabanına yazılır (`db.conf` `SQL_GAME_LOG`). Tabloları `src/db/scripts/mariadb/log/` içindeki betikler kurar;
`tools/docker/mariadb/init/40_hyn_log.sh` onları çalıştırır ve `MARIADB_USER` hesabına yalnız okuma ve ekleme hakkı verir.

- **Yeni hacim:** kendiliğinden kurulur.
- **Var olan hacim:** init betikleri koşmaz, bir kez elle çalıştırılır (yalnız ekler, yinelenebilir). İlk komut `mariadb`
  konteynerini yeni bağlamayla yeniden oluşturur; veri hacimde kalır, açık oyuncu bağlantıları kopar:

  ```sh
  cd src
  docker compose --profile channel-1 up -d --build
  docker compose exec mariadb bash /docker-entrypoint-initdb.d/40_hyn_log.sh
  docker compose logs --since 2m db | grep "log database"
  ```

Kurulmadan da oyun çalışır; db servisi uyarı yazar, kurulunca bekleyen satırlar yazılır. `KURULUM.md`'deki `hyn_*` kullanıcıları yeni
sunucu içindir, bu yol onları oluşturmaz. Başka bir hesap için db servisine `HYUNASF_SQL_GAME_LOG` verilir.

## Sık komutlar

```sh
cd src                                               # compose dosyası src/ içinde
docker compose up -d --build                         # her şey
docker compose --profile channel-2 up -d             # kanal ekle
docker compose logs -f db                            # db logu
docker compose --profile "*" ps -a                   # tüm servislerin durumu (durmuşlar dahil)
docker compose --profile "*" down                    # her şeyi indir (hacim kalır)
docker compose down -v                               # + veritabanını sıfırla
docker compose exec mariadb mariadb -umt2 -pmt2 srv1_player
```

## MariaDB from the host (2026-11-29)
MariaDB is published on **127.0.0.1:3306 only** (`MARIADB_HOST_PORT` in `.env` changes the host port), so tools that run on
the host (`hyunasf-tools`) can reach the database. Credentials and database names come from `tools/docker/config/db.conf`
(`SQL_PLAYER = "<host> <database> <user> <password> <port>"`, read with `LegacyConfig`); a tool replaces the host `mariadb`
with `127.0.0.1`. The game services keep using the compose network.
