# DB servisi (`hyunasf-db-service`) — uygulama referansı

Orijinal `db` daemon'unun (C++, `db/src`) Rust portu. Plan ve dilimler: [docs/database/phase3-db-service.md](phase3-db-service.md).
Bu belge **gerçekleşmiş** durumu anlatır.

## Modüller

| Modül | Sorumluluk |
|---|---|
| `config` | `DbServiceConfig`: `conf.txt` anahtarları (`BIND_PORT`, `SQL_*`, `TABLE_POSTFIX`, `PLAYER_ID_START`, `ITEM_ID_RANGE`, `LOCALE`, ...) |
| `database` | `DatabasePools`: account/common/player/log için ayrı havuz; `lazy()` test için gecikmeli bağlanır |
| `peer` | `PeerHandle`: bir çekirdek (id, adres, `PeerInfo`, giden kare kuyruğu, kullanıcı sayısı) |
| `dispatch` | `FrameHandler`, `HandlerRegistry`, `HandlerContext`, `ExecutionMode`, `HandlerError` |
| `state` | `DbState` (ayarlar, havuzlar, peer kaydı, login kaydı, repository), dinleyici arayüzleri |
| `login` | `LoginRegistry`: login oturumları (eski `CLoginData` + indeksleri) |
| `repository::account` | Hesap sorguları (`player_index`, `player`) |
| `handlers::{setup, login, account}` | Paket handler'ları |
| `game_log`, `repository::game_log` | `hyn_log` kuyruğu, yazıcısı ve SQL'i |
| `presence` | Oyundaki karakterler ve bulundukları çekirdek |
| `management` | [Yönetim kanalı](../architecture/management-channel.md) |
| `handlers::core_reports` | Çekirdeklerin bildirimleri: ad, olay kaydı, oyundakiler, emir yanıtları |
| `server` | Kabul döngüsü, peer oturumu (okuma döngüsü + yazma görevi) |

## Bir karenin yolu

```
TCP -> FramedRead<DbFrameCodec> -> HandlerRegistry::dispatch -> FrameHandler::handle -> PeerHandle::send_* -> kuyruk -> yazma görevi -> TCP
```

- Bilinmeyen header: uyarı loglanır, bağlantı açık kalır.
- Handler hatası: loglanır, bağlantı açık kalır (`HandlerError::{MalformedPacket, Database, Protocol}`).
- Peer koptuğunda: kayıttan düşer, dinleyiciler `on_peer_disconnected` ile haberdar edilir.

## Yeni handler ekleme

1. `handlers/<dilim>.rs` içinde `FrameHandler` uygula (`handle` → `Box::pin(async move { ... })`).
2. İstek paketini üretilmiş tiple çöz (`Tip::decode(&mut &frame.payload[..])?`), yanıtı `peer.send_packet(db_to_game::X, frame.handle, &yanıt)` ile gönder.
3. SQL gerekiyorsa `repository/` altına metot ekle (bind parametresi kullan, tablo adı için `table()` ile postfix ekle).
4. `handlers::register_all` içinde `registry.register(game_to_db::X, Handler)`.
5. Salt-okuma ise `execution_mode()` ile `Concurrent` seçilebilir; **yazma/okuma sırası önemliyse Sequential bırak**. `Immediate` hiçbir şey beklemeyen
   handler içindir (çekirdekler arası iletim): sıradaki kayıtların önüne geçer, kendi aralarında sıralıdır; SQL çalıştıran handler onu seçemez.
6. Test: sahte çekirdek (`tests/common`) ile uçtan uca; veritabanı gerekiyorsa `tests/login_flow.rs` örneği.

## Peer kaydı ve `GD_SETUP`

`PeerRegistry` bağlı peer'leri tutur; yayın iterasyonu **en yeni bağlanan önce** (orijinal `m_peerList.push_front`).

`GD_SETUP` (`ENABLE_MOVE_CHANNEL` açık, geçerli dal):

- **Auth çekirdeği** (`auth_server != 0`): yalnızca auth yuvasını alır; konum yayınına dahil edilmez, dinleyiciler çağrılmaz.
- **Kanal çekirdeği**: `PeerInfo` (kanal, public IP, portlar, 32'ye kadar harita) kaydedilir. Zaten kayıtlı (`channel != 0`)
  her diğer çekirdek için: yeni gelene o çekirdeğin konumu eklenir, o çekirdeğe yeni gelenin konumu
  (`DG_MAP_LOCATIONS`, tek elemanlı) gönderilir. Yeni gelen `[mevcutlar..., kendisi]` listesini alır; ardından tüm
  diğerleri yeni gelenin `DG_P2P` adresini alır. Sonunda dinleyicilerin `on_peer_setup` kancası çağrılır.
- `GD_SETUP` yükünde `Setup` struct'ının ardından `login_count` adet `LoginOnSetup` kaydı gelir; dinleyiciler bu "kuyruğu" ham alır.

## Login oturumları (`LoginRegistry`)

Bir **kayıt**, `AUTH_LOGIN` ile oluşur (auth çekirdeği login anahtarı dağıtır) ve `LOGIN_BY_KEY` ile sorgulanır.
Dört indekse bağlanabilir: anahtara göre, login adına göre, hesap numarasına göre (**kayıtlı** indeksler) ve
**logon** haritası (şu an bir çekirdek üzerinden bağlı hesaplar).

| İşlem | Davranış (orijinal ile aynı) |
|---|---|
| `register_auth_login` | Aynı login'in eski kaydını siler; anahtar başkasında ise `false`. Haritalar `emplace` gibi mevcut girdiyi **ezmez** |
| `insert_logon` | Zaten logon ise ya da kayıt yoksa başarısız; peer'e bağlar |
| `delete_logon` | Yalnızca logon'u yapan peer çıkarabilir; kayıt kayıtlı değilse serbest kalır |
| `delete_login_key` (`GD_DC`) | Yalnızca anahtar indeksini siler; login adıyla kayıt yaşar |
| `reset_last_player_id` (`GD_VALID_LOGOUT`) | Kaydı **hesap numarasına göre** arar (orijinal alan adı yanıltıcı olsa da) |
| `remove_peer_logons` | Peer koptuğunda tüm logon'larını düşürür; kayıtlar yaşar (client anahtarıyla dönebilir) |
| `restore_login` | `GD_SETUP` tekrarı: kaydı yeniden kurar ve oynuyor olarak logon'lar |

Kayıt ömrü: orijinaldeki `deleted` bayrağı + ham `delete` yerine, kayıt hiçbir kayıtlı indekste ve logon haritasında
kalmayınca arenadan silinir.

**Login normalizasyonu** (`trim_and_lower`): baştaki boşluklar atılır, ASCII küçük harf, 30 bayta kesilir
(karakter sınırında), sondaki boşluklar atılır.

## Handler tablosu (S1–S2)

| GD (değer) | Handler | Yanıt (DG, değer) | Etkilenen tablo |
|---|---|---|---|
| `SETUP` (255) | `SetupHandler` | `MAP_LOCATIONS` (254), `P2P` (255) | — |
| `AUTH_LOGIN` (100) | `AuthLoginHandler` | `AUTH_LOGIN` (122): `u8` 1=kabul 0=ret | — |
| `LOGIN_BY_KEY` (101) | `LoginByKeyHandler` | `LOGIN_SUCCESS` (30, `AccountTable`) / `LOGIN_NOT_EXIST` (31) / `LOGIN_ALREADY` (34) | `player_index`, `player` |
| `LOGOUT` (2) | `LogoutHandler` | — | — (`AccountSessionListener`) |
| `DC` (133) | `DisconnectHandler` | — | — |
| `VALID_LOGOUT` (134) | `ValidLogoutHandler` | — | — |
| `PLAYER_COUNT` (10) | `PlayerCountHandler` | — | — |
| `BOOT` (9) | `BootHandler` | `BOOT` (43): tüm tablolar, ~6,45 MB | `gmlist`, `gmhost` (common) |
| `RELOAD_PROTO` (43) | `ReloadProtoHandler` | tüm set-up çekirdeklere `RELOAD_PROTO` (120) | tüm boot tabloları |
| `REQ_SPARE_ITEM_ID_RANGE` (130) | `SpareItemIdRangeHandler` | `ACK_SPARE_ITEM_ID_RANGE` (174) | — |
| `EMPIRE_SELECT` (15) | `EmpireSelectHandler` | `EMPIRE_SELECT` (49, `u8`) | `player_index`, `player` |
| `CHANGE_NAME` (44) | `ChangeNameHandler` | `CHANGE_NAME` (121) / `PLAYER_CREATE_ALREADY` (38) / `PLAYER_CREATE_FAILED` (39) | `player` |
| `GAME_TO_DB_WARDROBE` (245, HyunaSF) | `WardrobeHandler` | `DB_TO_GAME_WARDROBE` (245); gardırop ayrıca `PLAYER_LOAD` yanıtında `ITEM_LOAD`'dan önce gider (F4.42) | `wardrobe_*`, `item` |

### `LOGIN_BY_KEY` adımları

1. Anahtar bulunamazsa → `LOGIN_NOT_EXIST`.
2. Hesap zaten logon ise → `LOGIN_ALREADY` (**login/client key karşılaştırmasından önce**, orijinal sıra).
3. Login adı uyuşmazsa veya client key farklıysa → `LOGIN_NOT_EXIST`.
4. `player_index` okunur (yoksa `INSERT IGNORE` ile oluşturulur), `player` satırları okunur. SQL hatası → `LOGIN_NOT_EXIST`.
5. `AccountTable` kurulur (`status="OK"`, `passwd="TEMP"`; `addr/port` sıfır, çekirdek doldurur).
6. `insert_logon` yarışı kaybedilirse → `LOGIN_ALREADY`; kazanılırsa hesap kayda yazılır ve `LOGIN_SUCCESS` gönderilir.

### `EMPIRE_SELECT`

`empire ∈ {1,2,3}` zorunlu (orijinal tabloyu ham değerle indeksliyordu, taşma = çöp okuma; geçersiz değer artık hata
loglar, DB'ye dokunmaz ve **yanıt vermez**). Başkentler: 1 → harita 1 (469300, 964200); 2 → harita 21 (55700, 157900);
3 → harita 41 (969600, 278400). Hesabın tüm karakterleri başkente taşınır.

## Dinleyiciler (Observer)

- `PeerLifecycleListener::{on_peer_setup, on_peer_disconnected}`. Şu an `LoginSessionListener` kayıtlı:
  `GD_SETUP`'taki oturumları geri yükler, peer kopunca logon'ları düşürür. Sonraki dilimler parti, lonca, priv,
  event flag, evlilik durumlarını kendi dinleyicileriyle yeniden oynatır.
- `AccountSessionListener::on_account_logout(player_ids)`: S4'te oyuncu cache'inin flush'ını tetikleyecek.

## Veri erişimi ve güvenlik

- **Bind parametreleri**: hiçbir değer SQL metnine gömülmez (orijinalde `snprintf` ile gömülüyordu → SQL enjeksiyonu).
  Yalnızca tablo adı postfix'i (`TABLE_POSTFIX`, güvenilir yapılandırma) metne eklenir.
- **Charset**: bağlantı `LOCALE` (varsayılan `latin1`) ile açılır; isim sütunları `Vec<u8>` olarak ham okunur/yazılır.
- **Sayısal sütunlar** `CAST(... AS SIGNED)` ile `i64` okunur; şema genişlik/işaret farklarından bağımsızdır. Çözme hatası
  **yayılır** (`unwrap_or(0)` gibi sessiz varsayılan yok).
- Havuz boyutu şema başına 8.

## Test matrisi

| Dosya | Tür | İçerik |
|---|---|---|
| `src/login.rs` (birim) | 9 | kayıt ömrü, logon/peer bağlama, DC, geri yükleme, normalizasyon |
| `src/config.rs`, `handlers/account.rs` (birim) | 2 | gerçek `tools/docker/config/db.conf`, empire başlangıç noktaları |
| `tests/setup_flow.rs` | 10 (TCP) | tek/çoklu çekirdek, en yeni önce sıra, P2P, auth yuvası, hatalı paket, ayrılma, dinleyiciler, sıralı/eşzamanlı yürütme |
| `tests/login_flow.rs` | 10 (**MariaDB**, atlanır) | tam giriş + karakter listesi, ret nedenleri, ikinci giriş, DC, çekirdek kopması, `SETUP` tekrarı, `player_index` oluşturma, empire, isim değişimi (latin1 + SQL enjeksiyonu), oyuncu sayısı |

`tests/common/mod.rs`: süreç içi sunucu (`start_server`, `start_server_with_database`) ve çerçeveli sahte çekirdek (`TestPeer`).
MariaDB testleri `tools/test-db.sh` ile çalışır (tohum veri ile geçici konteyner; her test farklı satırlara dokunur → paralel güvenli).

## Boot tabloları (S3b)

`BootRepository` (`repository/boot.rs`) ve `BootData::load` (`boot.rs`): `DG_BOOT`'un içeriği, orijinal `InitializeTables` sırasıyla
(biolog ×3, mob, item, shop, skill, refine, itemattr, rare, costume attr, banword, land, object_proto, object). Proto dosyaları
`PROTO_DIR` dizininden ([docs/architecture/proto-tables.md](../architecture/proto-tables.md)), diğerleri MariaDB'den okunur.

| Tablo | Not |
|---|---|
| `refine_proto` | Boş tablo kabul edilir; malzeme listesi ilk boş `vnum`'da biter (o yuvanın `count`'u da saklanır) |
| `shop` + `shop_item` | `LEFT JOIN`; ürünsüz dükkân tek satır (NULL ürün). Dükkân vnum sırasıyla; 40'tan fazla ürün **hata** (orijinal bellek taşırırdı) |
| `skill_proto` | `SET`/`ENUM` sütunları `+0` ile sayıya çevrilir; `NULL` bayrak = 0 (orijinal `str_to_number(NULL)` hedefi 0 bırakırdı) |
| `item_attr`, `item_attr_rare`, `item_attr_costumes` | Üç tablo tek genel yükleyici; sütun → `ATTRIBUTE_SET_*` eşlemesi (`pendant`, `glove` dahil). `apply+0` = ENUM sırası (1 tabanlı) |
| `banword` | Orijinal player şemasındaki kopyayı okur |
| `land` | `enable='YES'` |
| `object_proto` | `materials` metni (`vnum,adet/vnum,adet`) orijinal ayrıştırıcıyla; NPC konumu = `(0, max(reg_2, reg_4) + 300)` |
| `biolog_*` | `apply_type` ENUM sırası (`+0`) |

Boş olmaması gerekenler (`shop`, `skill_proto`, attr tabloları) boşsa `BootError::EmptyTable` (orijinal boot'u iptal ederdi).
Doğrulama: her yükleyici bağımsız `COUNT(*)` ve doğrudan SQL ile çapraz kontrol edilir (`tests/boot_tables.rs`, 7 test, MariaDB gerekir).
Monarch (`monarch` ⨝ `player`, çoklu satır = imparatorluk başına bir kayıt) da `BootData`'dadır; aday listesi orijinalde SQL'den
yüklenmez, bellekte boş başlar.

## `DG_BOOT` paketi (S3c)

`boot_packet::encode_boot_packet` (`boot_packet.rs`). Yük: `u32 toplam_boyut | u8 sürüm=6 | bölümler | u16 0xFFFF`; her bölüm
`u16 eleman_boyutu | u16 adet | elemanlar` (çekirdek, db ile struct boyutu uyuşmazlığını ayrıştırmadan önce görür). Sıra:
mob, item, shop, skill, refine, item attr, rare attr, costume attr, banword, land, object proto, object, **`i32` unix zamanı**,
item ID aralıkları (adet 1: çalışma + yedek), GM host'ları (16 baytlık metin), GM listesi, monarch (adet 1), aday listesi,
biolog ×3. Eleman/adet 65535'i aşarsa hata. Shipped veriyle paket **6,45 MB**; bu yüzden `DbFrameCodec` sınırı 64 MiB'a çıkarıldı.
`DG_RELOAD_PROTO` yükü ise yalnızca `u16 adet | elemanlar` (skill, banword, item, mob; boyut kelimesi yok).

GM tabloları her istekte okunur (liste istek yapan çekirdeğin IP'sine bağlıdır); okuma hatası boş liste verir (orijinal gibi).
Bilinmeyen yetki adları (`PLAYER`) atlanır, hesap adı küçük harfe çevrilir.

`unix zamanı` 4 bayttır (orijinal i386 `time_t`); 2038'den sonra sarmak yerine `i32::MAX`'a doyar.

## Item ID aralıkları (`item_id_range.rs`)

Her çekirdek kendi aralığından item id üretir. ID uzayı `10.000.000`'luk aralıklara bölünür; bir aralık yalnızca en az `10.000` boş id
kaldıysa sunulur (başlangıç `MAX(id)+1` ile `item` tablosundan hesaplanır). Db'nin kendi aralığı (`ITEM_ID_RANGE`) listeden çıkarılır
ve kurulamazsa **db başlamaz**. Her `GD_BOOT`'ta çekirdeğe iki aralık verilir (çalışma + yedek); `REQ_SPARE_ITEM_ID_RANGE` yedeği
çalışma aralığına yükseltip yenisini verir (kalmadıysa sıfırlanmış aralık döner). Çekirdek kopunca iki aralık da havuza döner
(`ItemRangeReturnListener`; orijinal yalnızca çalışma aralığını iade ediyordu, yedek db yeniden başlayana kadar kayboluyordu).
Shipped veride 417 aralık kurulur.

`4.280.000.001..=4.289.999.999` araçlara ayrılmıştır (`hyunasf_protocol::item_id_space::TOOL_ITEM_IDS`): bu numaralara değen aralık
kurulmaz, db'nin kendi `ITEM_ID_RANGE`'i değerse db başlamaz, çekirdek de böyle bir aralığı kabul etmez (2026-12-24).

## Olay kaydı (`hyn_log`, 2026-12-24)

Çekirdekler olayları bildirir (hangi olaylar: [phase4-game-service.md](../game/phase4-game-service.md) F4.27), db servisi yazar. Şema:
`src/db/scripts/mariadb/log/`, `KURULUM.md` 6.1. Eski `srv1_log`'a olay yazılmaz.

- **Oyun beklemez:** kayıt 20.000'lik bir kuyruğa girer; ayrı bir görev yarım saniyede bir, en çok 200'lük INSERT'lerle yazar.
- **Veritabanı yok ya da yavaşsa:** satırlar bekler, deneme aralığı 1 saniyeden 30 saniyeye uzar. Kuyruk dolunca yeniler atılır ve
  sayılır; `log rows were lost` uyarısı en çok dakikada bir, kayıp sayısıyla yazılır.
- **Satır reddedilirse** (biçim, kısıt) parti satır satır yazılır, yalnız o satır kaybolur.
- Kapanışta kuyruk en çok 5 saniye boşaltılır. Zaman aşımına uğrayan INSERT aslında yazılmışsa o parti iki kez görünebilir.
- `SQL_GAME_LOG` yoksa kayıt tümüyle kapalıdır. Kurulum: [infrastructure.md](../setup/infrastructure.md).

## Oyunda olmayan karakteri değiştirmek

`CacheService::edit_stored_characters` kilidi alınır: o sürede `PLAYER_LOAD` bekler, önbellek yazmaz. Kilit altında
`flush_*`, `put_item`, `destroy_item` ve `write_character` çağrılmaz (aynı kilidi beklerler). Karakterin gerçekten boşta olduğu
`presence` ve `LoginRegistry::is_playing` ile denetlenir.

`CacheService::write_character` (2026-12-25) bir karakterin bekleyen satırlarını hemen yazar; yönetim kanalı her değişiklikten sonra
çağırır. Kilidi tek başına alır: yolda olan eski bir satır yenisinin üstüne düşmez, silinen eşya geri gelmez. Yazılamayan satır
"değişti" olarak kalır ve yeniden denenir (özgün önbellek böyle satırı bırakır; öbür yazımlar hâlâ öyledir).

**Silinen eşya geri gelmez (2026-12-26):** olağan yazım eşyaları bir sıraya koyar (`outgoing_items`) ve her birini sırası gelince
alır. Eşyayı silen ya da önbelleği atlayarak yazan (depo) önce sıradaki eski hâli çeker, sonra yazılmakta olan tek satırı bekler.

**Çıkan oyuncunun önbelleği yazıldıktan sonra atılır (2026-12-27):** çıkıştan 10 dakika sonra satırlar önce veritabanına yazılır, ancak
ondan sonra önbellekten atılır (`drop_logged_out_player`). Yazım sürerken dönen oyuncu güncel hâlini önbellekten alır ve önbelleği
kalır; o arada değişen satır bir sonraki turda yazılır. Özgün sunucu tek iş parçacıklı olduğu için bu sırayı düşünmez.

## Henüz portlanmayanlar

S4: oyuncu/eşya/cache; S5–S7: bkz. [docs/database/phase3-db-service.md](phase3-db-service.md).
Faturalama (`BILLING_*`, `bill_*`, `premium_*`) **bilerek** taşınmadı: bu sunucuda faturalama sunucusu yok.
