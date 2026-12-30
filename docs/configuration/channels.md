# Kanallar (channels) — bağımsız konteyner grupları

> Genel altyapı için [docs/setup/infrastructure.md](../setup/infrastructure.md), dizin için [README.md](../../README.md).

Her kanal, docker-compose içinde **kendi konteynerlerinden oluşan bağımsız bir grup**. Bir kanalı durdurmak,
yeniden başlatmak veya silmek diğer kanalları, auth'u ve db'yi etkilemez (canlı olarak doğrulandı).

## Günlük kullanım

```sh
cd src                                                 # compose dosyası src/ içinde
docker compose up -d                                   # altyapı + .env içindeki COMPOSE_PROFILES kanalları
docker compose --profile channel-2 up -d               # kanal 2'yi ekle
docker compose stop ch2-core1 ch2-core2 ch2-core3      # kanal 2'yi kapat, diğerleri çalışmaya devam eder
docker compose logs -f ch2-core1                       # tek çekirdeğin logu
```

Altyapı (`mariadb`, `db`, `auth`) profilsizdir ve her zaman çalışır. Kanallar profil arkasındadır
(`channel-1`, `channel-2`, `channel-99`). Varsayılan kanalları `.env` içindeki `COMPOSE_PROFILES` belirler.

## Yapı

| Dosya | Görev |
|---|---|
| `src/docker-compose.yml` | Altyapı + kanal dosyalarını `include` eder |
| `tools/docker/compose/templates.yml` | Ortak şablonlar: `rust-service`, `game-core`, harita setleri `core1`/`core2`/`core3`/`core99` |
| `tools/docker/compose/channel-N.yml` | Kanal N: çekirdekleri, portları, profili |
| `tools/docker/config/game.conf` | Tüm çekirdeklerin ortak ayarları (oran, seviye sınırı, DB adresi...) |
| `tools/docker/config/auth.conf` | Auth sunucusu |

Çekirdeğe özgü değerler (`HOSTNAME`, `CHANNEL`, `PORT`, `P2P_PORT`, `MAP_ALLOW`) config dosyasında değil,
`HYUNASF_<ANAHTAR>` ortam değişkenleriyle verilir; böylece çekirdek başına config dosyası çoğaltılmaz.
`PUBLIC_HOST` (`src/.env`) tüm çekirdeklerin duyurduğu adresi belirler (uzak oyuncular için dış IP).

## Port şeması

| Servis | Client portu | P2P portu | Not |
|---|---|---|---|
| auth | 30001 | 30002 | |
| ch1-core1/2/3 | 30003 / 30005 / 30007 | 30004 / 30006 / 30008 | orijinal portlar (mevcut client ile uyumlu) |
| ch99-core99 | 30009 | 30010 | özel kanal (savaş/etkinlik haritaları) |
| chN-core K (N ≥ 2) | `30000 + 100·N + K` | `30050 + 100·N + K` | ör. ch2: 30201-30203 / 30251-30253 |

Kanal 1 ve 99 orijinal portları korur çünkü client'ın `serverinfo.py` dosyası bu portlara bakar.

## Yeni kanal ekleme

1. `tools/docker/compose/channel-2.yml` dosyasını `tools/docker/compose/channel-3.yml` olarak kopyala; kanal numarasını, `profiles` değerini
   ve portları port şemasına göre değiştir.
2. `src/docker-compose.yml` içindeki `include:` listesine dosyayı ekle.
3. `docker compose --profile channel-3 up -d`.

Her normal kanal aynı harita setini (core1-3) çalıştırır: her kanal dünyanın tamamını barındırır.

## Client tarafı (sunucu/kanal bölme)

**Rust client:** `src/client/app/servers.conf` dosyasına `channel = <numara> <core1 portu> <ad>` satırı eklenir ve client yeniden derlenir; derlemeden denemek
için aynı biçimde bir `servers.conf`, client ayar dosyasının yanına (`~/.config/hyunasf/`) konur. Aşağısı özgün (Wine) client içindir.

Client kanal listesini kendi `serverinfo.py`'sinden alır (client paketinin içinde, `*.nid` arşivlerinde); her kanal
için `ip` ve `tcp_port` girer. Kanal girişi **core1'in portudur**; haritalar arası geçişte diğer çekirdeklerin
konumunu client'a game sunucusu verir (db'nin `DG_MAP_LOCATIONS` duyurusundan). Yeni bir kanalı oyuncuya
göstermek için `serverinfo.py` içindeki `SERVER1_CHANNEL_DICT` ve `MARKADDR_DICT` sözlüklerine yeni kanal
girişi eklenip paket yeniden oluşturulmalıdır:

```python
SERVER1_CHANNEL_DICT = {
    0: {"key": 10, "name": TextColor("CH-1", "FFffFF"), "ip": SRV1["host"], "tcp_port": 30003, "udp_port": 30003, "state": STATE_NONE},
    1: {"key": 20, "name": TextColor("CH-2", "FFffFF"), "ip": SRV1["host"], "tcp_port": 30201, "udp_port": 30201, "state": STATE_NONE},
}
```

(Paketin yeniden oluşturulması araçlar programı kapsamında ele alınacak.)

## Hata davranışı

Bir çekirdek db bağlantısını kaybederse süreç hata koduyla çıkar ve `restart: unless-stopped` onu yeniden
başlatır. db yeniden başlarsa tüm çekirdekler kendiliğinden yeniden kayıt olur.
Not: db, bir çekirdek ayrıldığında diğerlerine bildirim yayınlamaz (orijinal de yayınlamıyordu).
