# Faz 3: DB servisi portu — analiz ve dilim planı

> Bu belge **plan ve analizdir**. Gerçekleşen uygulamanın referansı: [docs/database/db-service.md](db-service.md). Genel durum: [docs/progress/progress.md](../progress/progress.md).

Kaynak: `extern/legacy/server/src/Server/db/src` (~24.4K satır C++, 95 `HEADER_GD_*` paket tipi).

## 1. Orijinal db nasıl çalışıyor

- **Rol**: game/auth süreçleri ile MariaDB arasında *tek yetkili* katman. Oyuncu verisini bellekte tutar (cache),
  periyodik olarak MariaDB'ye yazar (write-behind), login oturumlarını ve oyun-geneli durumu (lonca, parti, evlilik,
  monarş, ...) yönetir.
- **Ağ**: tek TCP portu (`BIND_PORT`, 30000). Çerçeve: `u8 header | u32 handle | u32 length | payload`
  (Faz 1'de `DbFrameCodec` olarak portlandı). `handle`, isteği yapan descriptor'ı eşler; yanıt aynı handle ile döner.
- **Eşzamanlılık**: tek iş parçacıklı olay döngüsü + asenkron SQL iş parçacıkları. SQL sonucu `QID_*` ile geri
  çağrılır, yani yanıtlar farklı handle'ler için **sırası değişebilir**.
- **Durum**: `m_map_kLogonAccount`, `CLoginData` (login anahtarı → hesap), oyuncu/eşya cache'leri
  (`CPlayerTableCache`, `CItemCache`, flush zamanlayıcıları), `CPeer` listesi (her bağlı game/auth çekirdeği).
- **Açılış**: tüm proto tabloları belleğe yüklenir (`ClientManagerBoot.cpp`), ardından game çekirdekleri bağlanıp
  `GD_SETUP` ve `GD_BOOT` gönderir.

### Bağlanan bir çekirdeğin yaşam döngüsü

1. `GD_SETUP` (kanal, public IP, portlar, harita listesi, `bAuthServer`): peer kaydedilir; db tüm peer'lara
   `DG_MAP_LOCATIONS` ve `DG_P2P` yayınlar (auth peer ise billing senkronu).
2. `GD_BOOT` (yalnızca kanal çekirdekleri): db tek dev `DG_BOOT` paketi döner: mob/item/shop/skill/refine/itemattr/
   rare/banword/land/object/monarch/biolog/admin tabloları + item ID aralığı (paket sürümü 6).
3. Giriş: auth çekirdeği `GD_AUTH_LOGIN` (login anahtarını db'ye kaydeder) → client kanala bağlanınca game çekirdeği
   `GD_LOGIN_BY_KEY` (anahtar+login+client key doğrular; `player_index` ve `player` tablolarından oyuncu listesini
   toplar; `DG_LOGIN_SUCCESS`/`DG_LOGIN_NOT_EXIST`/`DG_LOGIN_ALREADY`).
4. Oynarken: `PLAYER_LOAD` (oyuncu+eşya+affect+quest birleşik), `PLAYER_SAVE`, `ITEM_SAVE`, `SAFEBOX_*`, ...
5. Çıkış: `GD_LOGOUT`, `GD_VALID_LOGOUT`, `GD_DC`.

## 2. Rust hedef mimarisi (`hyunasf-db-service`)

| Katman | Sorumluluk | Desen |
|---|---|---|
| `peer` | Bağlantı başına görev: frame oku → dağıt; çıkış için `mpsc` kanalı (`PeerHandle`) | Actor |
| `dispatch` | `header → handler` tablosu; handler'lar `trait FrameHandler` | Command + Registry |
| `state` | `Arc<DbState>`: login oturumları, peer listesi, cache'ler (alt durumlar ayrı kilitler) | Aggregate / Repository |
| `repository` | Her agrega için SQL (`AccountRepository`, `PlayerRepository`, `ItemRepository`, ...) — `sqlx` | Repository |
| `cache` | Write-behind oyuncu/eşya cache'i, TTL + flush görevi (`tokio::time::interval`) | Write-behind cache |
| `handlers/*` | Dilim başına paket handler'ları | Strategy |

Paket yapıları ve başlık numaraları `hyunasf-protocol` içinde hazır (üretilmiş, C++ ile doğrulanmış).

**Sıralama modeli (karar gerekir)**: orijinal handle'ler arası sıra garantisi vermiyordu ama tek iş parçacığı
yüzünden *aynı peer'den gelen yazma → okuma sırası* korunuyordu (ör. `PLAYER_SAVE` sonra `PLAYER_LOAD`).
Öneri: peer başına **sıralı işleme** (her frame bir önceki bitmeden işlenmez) + yalnızca salt-okuma handler'ları
isteğe bağlı eşzamanlı (`spawn`). Basit, doğru ve orijinal davranışı korur.

## 3. Dilimler (dikey, her biri bağımsız test edilebilir)

**Durum**: S1 (altyapı + SETUP) ve S2 (giriş akışı) TAMAM. S2 notları:
- SQL enjeksiyonu kapatıldı: orijinal değerleri `snprintf` ile SQL'e gömüyordu; artık hepsi bind parametresi.
- Bağlantı karakter seti `LOCALE` (latin1); isimler ham bayt olarak taşınır (client'ın beklediği biçim).
- Oyuncu listesi şimdilik doğrudan tablodan okunur. S4'te cache eklenince önce cache'e bakılacak
  (cache kaydedilmemiş değişiklikleri tutar) - `handlers/login.rs` içinde TODO(S4) işareti var.
- Faturalama alanları (`bill_*`, `premium_*`) taşınmadı: bu sunucuda faturalama yok.
- Veritabanı testleri: `tools/test-db.sh` (geçici MariaDB konteyneri).


| Dilim | İçerik | Tablolar | Not |
|---|---|---|---|
| **S1 Altyapı + SETUP** | peer actor, dispatch, `DbState`, SQL katmanı, config (`BIND_PORT`, `TABLE_POSTFIX`, `PLAYER_ID_START`...), `GD_SETUP` → `DG_MAP_LOCATIONS`/`DG_P2P` | — | game'in bağlanıp kayıt olabildiği ilk nokta |
| **S2 Giriş** | `AUTH_LOGIN`, `LOGIN_BY_KEY`, `LOGOUT`, `PLAYER_COUNT`, `EMPIRE_SELECT`, `CHANGE_NAME`, `DC`, `VALID_LOGOUT`, `CLoginData` | `account`, `player_index`, `player` | client'ın giriş ekranına ulaşması |
| **S3 Boot verisi** | `GD_BOOT` (~20 tablo), `RELOAD_PROTO`, item ID aralığı, admin/host bilgisi | `shop`, `skill_proto`, `refine_proto`, `item_attr*`, `banword`, `land`, `object*`, `monarch`; item/mob proto *dosyadan* (`PROTO_FROM_DB=0`) | **ProtoReader gerekir** → birleşik araçlar programıyla ortak kütüphane |
| **S4 Oyuncu** | `PLAYER_LOAD/SAVE/CREATE/DELETE`, `ITEM_SAVE/DESTROY/FLUSH`, `ADD/REMOVE_AFFECT`, `QUEST_SAVE`, write-behind cache | `player`, `item`, `affect`, `quest`, `item_award`, `player_deleted` | en riskli dilim (veri bütünlüğü) |
| **S5 Yardımcılar** | `SAFEBOX_*`/`MALL_LOAD`, at ismi, myshop fiyat listesi, money log, event flag, priv (empire/guild/char), kanal durumu, item award, billing | `safebox`, `horse_name`, `myshop_pricelist`, `priv_settings`, `log` | |
| **S6 Sosyal sistemler** | Guild (`GuildManager`), Party, Marriage/Wedding, Monarch, Land/Object (building) | `guild*`, `marriage`, `monarch*`, `land`, `object` | |
| **S7 Nidavelir ekstra** | IkarusShop, Ranking, FatalFury, ArenaLeague, EventManager, ItemShop, CShield, Biolog | ekstra sistem tabloları | ~7K satır, en sona |

Boyutlar: ClientManager 5.5K, IkarusShop 3.7K, Boot 2K, GuildManager 1.6K, Player 1.6K, FatalFury 1.1K,
ArenaLeague 1.6K, RankManager 0.9K, ProtoReader 0.9K, geri kalanı < 600 satır.

## 4. Doğrulama stratejisi

1. **Paket seviyesi**: her handler için üretilmiş struct codec'leri ile istek/yanıt testleri (golden baytlar).
2. **Veri seviyesi**: gerçek MariaDB konteynerine karşı entegrasyon testleri (docker compose'taki seed veriyle).
3. **Fark testi (isteğe bağlı, **S0**)**: orijinal C++ `db`'yi Docker'da referans olarak ayağa kaldırıp aynı
   istekleri hem ona hem Rust'a göndermek ve yanıt baytlarını karşılaştırmak.

   S0 maliyeti: orijinal `db` FreeBSD/kqueue'ya bağlı (`libthecore/fdwatch.c`) ve 32-bit `libmysqlclient.a` ister.
   Linux'ta `libkqueue` + MariaDB Connector/C + 64-bit uyarlama gerekir; belirsiz süreli bir spike. Faydası:
   24K satırlık porta karşı bayt-bayt referans. Önerim: **S1-S2'yi S0 olmadan bitirip** (küçük, test edilebilir),
   S4 öncesi (veri bütünlüğü riski) S0'ı zaman kutulu denemek.

## 5. Kararlar (kullanıcı onayı)

1. **Sıralama**: peer başına sıralı işleme; salt-okuma handler'ları isteğe bağlı eşzamanlı. ONAYLANDI.
2. **S0 (referans C++ db)**: YAPILMAYACAK. Doğrulama paket golden testleri + MariaDB entegrasyon testleriyle.
3. **ProtoReader**: ayrı Rust crate (`hyunasf-proto`), birleşik araçlar programı da kullanacak. ONAYLANDI.
