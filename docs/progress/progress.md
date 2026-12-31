# İlerleme ve kararlar

Son güncelleme: 2026-12-31 (aşağıdaki "SON DURUM" başlıkları; faz tabloları 2026-11-28 tarihlidir).

## Faz durumu

| Faz | Kapsam | Durum |
|---|---|---|
| 0 | Referans C++ sunucuyu Docker'da çalıştırma | **İptal edildi** (kullanıcı kararı: doğrudan Rust) |
| 1 | Rust workspace, Docker/compose, MariaDB tohum verisi | **Tamam** |
| 2 | Protokol (üretilmiş paket tipleri), şifreleme | **Tamam** (ClientPackageCryptInfo ertelendi) |
| 3 | DB servisi portu (`db/src`, ~24K satır C++) | **Devam ediyor**: S1, S2, S3 (a-c) tamam |
| 4 | Auth + game çekirdeği (~188K satır C++) | Bekliyor |
| 5 | Rust client (Linux) | Bekliyor (en sona bırakıldı) |

### Faz 3 dilimleri

| Dilim | İçerik | Durum |
|---|---|---|
| S1 | Altyapı: peer actor, dispatch, `DbState`, SQL katmanı, `GD_SETUP` | Tamam |
| S2 | Giriş: `AUTH_LOGIN`, `LOGIN_BY_KEY`, `LOGOUT`, `DC`, `VALID_LOGOUT`, `PLAYER_COUNT`, `EMPIRE_SELECT`, `CHANGE_NAME`, oturum geri yükleme | Tamam |
| S3a | `hyunasf-proto` crate'i: item/mob proto + isim okuyucuları ([docs/architecture/proto-tables.md](../architecture/proto-tables.md)) | Tamam |
| S3b | Boot tabloları: shop, skill, refine, itemattr/rare/costume, banword, land, object, biolog (MariaDB'den) | Tamam |
| S3c | `DG_BOOT` paketi (sürüm 6, 6,45 MB) + monarch + admin/host + item ID aralığı + `RELOAD_PROTO` | Tamam |
| S4 | Oyuncu: load/save/create/delete, eşya, affect, quest, write-behind cache | **Sıradaki** |
| S5 | Yardımcılar: safebox, at ismi, myshop, priv, event flag, kanal durumu, item award | Tamam |
| S6 | Sosyal: lonca, parti, evlilik, monarş, arazi/bina | Tamam |
| S7 | Nidavelir ekstra sistemleri: Ikarus, Ranking, FatalFury, ArenaLeague, EventManager, ItemShop, CShield, Biolog | Bekliyor |

## Tamamlananların özeti

- **Workspace** (`src/`): `hyunasf-common`, `hyunasf-protocol`, `hyunasf-crypto`, `hyunasf-proto`, `hyunasf-db-service`,
  `hyunasf-game-service`; araçlar (`tools/`): `protocol-gen`, `crypto-oracle`, `proto-tables`, `test-db.sh`.
- **Protokol**: 427 paket/tablo struct'ı, ~2000 sabit ve başlık numarası C++ başlıklarından **üretilir**
  ve C++ derleyicisinin kendi çıktısıyla doğrulanır ([docs/architecture/protocol.md](../architecture/protocol.md)).
- **Şifreleme**: DH2 anahtar anlaşması + 13 CTR blok şifresi; orijinal C++ `Cipher` ile **canlı el sıkışma**
  testinden geçti ([docs/architecture/crypto.md](../architecture/crypto.md)).
- **DB servisi**: bağlantı yönetimi, handler kayıt tablosu, `GD_SETUP`, giriş akışı; gerçek MariaDB'ye karşı
  test edildi ([docs/database/db-service.md](../database/db-service.md)).
- **Altyapı**: tek komutla ayağa kalkan yığın; **her kanal bağımsız konteyner grubu** ([docs/configuration/channels.md](../configuration/channels.md)).

## Test envanteri

`cargo test --workspace`: **104 test geçiyor**; ayrıca varsayılan olarak atlanan **23 test** (MariaDB: 22, canlı interop: 1):

| Crate | Testler |
|---|---|
| `hyunasf-common` | 5 (config ayrıştırıcı, override'lar) |
| `hyunasf-protocol` | 11 (codec, db frame, 427 struct boyutu, C++ bellek görüntüsü eşleşmesi) |
| `hyunasf-crypto` | 14 (şifre vektörleri) + 5 (el sıkışma/DH) + 1 atlanan (canlı interop) |
| `hyunasf-db-service` | 19 birim + 10 uçtan uca TCP + 22 atlanan (MariaDB: `tools/test-db.sh`: giriş 10, boot tabloları 7, boot akışı 5) |
| `hyunasf-proto` | 25 birim + 6 gerçek veri/başlık tutarlılığı |
| `hyunasf-game-service` | 5 |
| `tools/protocol-gen` | 4 (isimlendirme) |

Kalite kapıları: `cargo clippy --workspace --all-targets` **sıfır uyarı**; `docker compose build` geçiyor.

## Karar günlüğü

| Karar | Gerekçe |
|---|---|
| Kaynak: Nidavelir2 "EXTRA SİSTEMLİ" sürümü | Kullanıcı seçimi; `.purekit` notlarında kayıtlı |
| Faz 0'ı (C++ referans sunucu) atla, doğrudan Rust | Kullanıcı kararı |
| Orijinal Windows client şimdilik kullanılır, Rust client en son | Client en riskli kısım (Granny2, Miles, D3D9, Python 2.7 UI) |
| Lua quest motoru kararı ertelendi | İleride güncellenecek |
| Kaynak arşivleri repo içinde açık durur (`extern/legacy/`) | Kullanıcı kararı |
| Protokol tipleri elle değil **üretilir** | 427 struct elle yazılırsa hata riski yüksek, DRY değil |
| Doğrulama referansı: `-m32` (i386) düzeni | Orijinal sunucu `-m32` derleniyor, client Win32 |
| Peer başına **sıralı** işleme; salt-okuma handler'ları isteğe bağlı eşzamanlı | Orijinal tek iş parçacıklıydı; yazma→okuma sırası korunmalı |
| Referans C++ db (S0) **yapılmayacak** | Kullanıcı kararı; doğrulama golden/MariaDB testleriyle |
| Proto okuyucusu ayrı crate (`hyunasf-proto`), Rust | Birleşik araçlar programı da kullanacak |
| Proto tablolarındaki başlık uyuşmazlıkları **olduğu gibi** korunur (sabitlenmiş test), karar kullanıcıya bırakıldı | Orijinal çıktıyı sessizce değiştirmemek |
| Item ID aralığı çakışma kontrolü orijinaldeki ters dönmüş mantık yerine **amaçlanan kuralla** uygulandı; yedek aralık da iade edilir | Orijinal, peer varken neredeyse her aralığı çöpe atıp çakışan id'lere yol açıyordu |
| `protocol-gen`: `#pragma pack` olmayan struct'larda hizalama dolgusu açıkça yazılır; yalnızca izin listesindeki ad alanlarına (`building`) inilir | `building::TLand` 36 bayt (33 değil), BOOT paketi bunları içeriyor |
| `protocol-gen`: Macar `c` önekli `char[N]` alanları sayısal (`[i8; N]`), diğerleri metin | `MobTable.enchants/resists` yanlışlıkla metin çıkmıştı |
| Kanallar ayrı konteyner grupları (profil + `extends` + env override) | Sunucu bölme ve kanal bağımsızlığı |
| SQL'e değer gömme yok, hepsi bind parametresi | Orijinaldeki SQL enjeksiyonunu kapatmak |
| Bağlantı charset'i `LOCALE` (latin1), isimler ham bayt | Client'ın beklediği bayt biçimi |
| Bozuk Türkçe metin dosyaları (client paketi, `locale/tr`) araç yazılmadan doğrudan düzeltilir, `hyunasf_ui` paketiyle gelir (2026-12-18) | Kullanıcı kararı; `docs/reference/turkish-locale.md` |
| Özel envanter `K` tuşuyla ve kendi düğmesiyle açılır; envanterdeki market deposu düğmesi kendi işine döner (2026-12-18) | Kullanıcı kararı, orijinalden bilinçli sapma (orijinalde `J` + market deposu düğmesi, `K` üretim); Client Geliştirici'nin işi |
| GM karakterde eşya ipucunun altına orijinaldeki üç satır gelir: `VNUM`, `TYPE / SUBTYPE`, soket varsa `SOCKET` (2026-12-20) | Kullanıcı kararı; orijinal `uitooltip.py` `AdditionalTips` (`chr.IsGameMaster(0)` = `AFFECT_YMIR`). Sunucu biti zaten yolluyor (`player_character.rs` `affect_flags`); Client Geliştirici'nin işi, `docs/client/ui.md` U8i |

## Açık konular ve riskler

0. **⚠ Proto tabloları başlıklarla uyuşmuyor (karar gerekiyor)**: `ProtoReader.cpp` item bayrakları (166 satır), `WEAR_SHIELD`/`WEAR_UNIQUE`
   (273 satır), mob AI bayrakları ve mob boyutu için `item_length.h`/`length.h` maskeleriyle hizalanmayan bitler üretiyor.
   Port orijinal çıktıyı **olduğu gibi** korur (testle sabitli). Seçenekler: (a) olduğu gibi bırak, (b) başlıklara göre düzelt.
   Ayrıntı ve tablo: [docs/architecture/proto-tables.md](../architecture/proto-tables.md#-başlıklarla-uyuşmayan-tablolar-orijinal-sunucuda-var-kasıtlı-olarak-korundu).

1. **`time_t` boyutu**: sunucu 4 bayt, Win32 client (VS2022) muhtemelen 8 bayt bekliyor
   (`GameToClient::Time`, `BiologManagerInfo`). Gerçek client bağlanınca doğrulanacak.
2. **Oyuncu listesi cache'i**: `LOGIN_BY_KEY` şimdilik tabloyu okuyor; S4'te önce cache'e bakılmalı
   (`handlers/login.rs` içinde `TODO(S4)`).
3. **Giden kuyruk sınırsız** (`mpsc::unbounded`): takılan bir peer bellek tüketebilir. Yük fazında sınırlı kuyruk +
   geri baskı eklenmeli.
4. **db yeniden bağlanma**: game çekirdeği db'yi kaybedince süreç çıkar, Docker yeniden başlatır (crash-only).
   Oyun fazında oturum kaybı etkisi gözden geçirilmeli.
5. **Pack anahtarları** (`ClientPackageCryptInfo`): `share/package` dizininde anahtar dosyası yok; F2.4e Faz 4'e ertelendi.
6. **Client'ta kanal listesi**: yeni kanalın oyuncuya görünmesi için `serverinfo.py` paketinin yeniden oluşturulması
   gerekir (araçlar programı kapsamı).
7. **num-bigint sabit zamanlı değil**: DH için kabul edilebilir (80-bit seviyesinde eski protokol), not edildi.

## Faz 3 (DB servisi) durumu — 2026-11-28

| Dilim | Durum | Belge |
|---|---|---|
| S1 altyapı, GD_SETUP | tamam | docs/database/db-service.md |
| S2 giriş akışı | tamam | docs/database/phase3-db-service.md |
| S3 boot verisi, proto okuyucuları | tamam | docs/architecture/proto-tables.md |
| S4 oyuncu verisi + write-behind cache (a-d) | tamam | docs/database/phase3-s4-player-cache.md |
| S5a küçük yardımcılar (at ismi, event flag, kanal durumu, money log, cash/mileage, chat engeli, myshop fiyat listesi, priv) | tamam | docs/database/phase3-s5-helpers.md |
| S5b safebox + mall | tamam | `docs/database/phase3-s5-helpers.md` |
| S5c item award | tamam | `docs/database/phase3-s5-helpers.md` |
| S6a parti | tamam | `docs/database/phase3-s6-social.md` |
| S6b-1 lonca temeli | tamam | `docs/database/phase3-s6-social.md` |
| S6b-2 lonca savaşı çekirdeği | tamam | `docs/database/phase3-s6-social.md` |
| S6b-3 rezerv savaş/bahis/ödül + `hyunasf-poly` | tamam | `docs/database/phase3-s6-social.md` |
| S6c evlilik/düğün | tamam | `docs/database/phase3-s6-social.md` |
| S6d monarş | tamam | `docs/database/phase3-s6-social.md` |
| S6e arazi/bina | tamam | `docs/database/phase3-s6-social.md` |
| S7a item shop | tamam | `docs/database/phase3-s7-extras.md` |
| S7b event manager | tamam | `docs/database/phase3-s7-extras.md` |
| S7c ranking, S7d Fatal Fury, S7e Arena League, S7f Ikarus mağaza (CShield kapalı, taşınmıyor) | **sırada** (S7c) | — |
| S7 Nidavelir ekleri (Ikarus, Ranking, FatalFury, ArenaLeague, EventManager, ItemShop, CShield, Biolog) | bekliyor | — |

Doğrulama: `cargo test --workspace` + `tools/test-db.sh` (gerçek MariaDB) yeşil; `cargo clippy --workspace --all-targets` sıfır uyarı.
Birim testi 61, gerçek-DB entegrasyon testi 45'in üzerinde (boot, login, item, player, character, helpers).

## Bu oturumda alınan kararlar ve yapılan şema düzeltmeleri

* Önbellek: trait arkasında yalnız RAM (Redis yok), tüm semantik orijinal (süreler 420/300/600/540 sn, hata = logla-at, kapanışta flush, çökme penceresi orijinal gibi).
* `player_deleted` tablosu `player` ile birebir eşlendi (10_srv1_player.sql). Eski hacimlerde elle düzeltme gerekir.
* `account.mileage` sütunu ayrı göç dosyasıyla eklendi (`tools/docker/mariadb/init/20_account_mileage.sql`); dump'taki konumsal INSERT'ler bozulmasın diye dump'a dokunulmadı.
* Billing paketleri (`GD_BILLING_EXPIRE/CHECK`) bilinçli olarak taşınmıyor (faturalama sunucusu yok).
* Orijinalde hiç bağlanmamış `QUERY_FLUSH_CACHE` taşınmadı (ölü kod).

## Açık kullanıcı kararları

* ProtoReader tablo uyuşmazlıkları: (a) olduğu gibi bırak (şu an) veya (b) header değerlerine düzelt (docs/architecture/proto-tables.md).
* Ertelenenler: Ikarus offline mağaza silme denetimi, Ranking temizliği (S7).

## SON DURUM — 2026-12-08 (en güncel not, yeni sohbete buradan devam)

Arayüz işlerinin tek kaynağı `docs/client/ui.md` ("Görevler" listesi); 2 Aralık'tan sonraki her şey orada.

**2026-12-07:** depo git'e alındı ve GitHub'a gönderildi (`main`, tek commit; commit'lerde Claude satırı yok,
kullanıcı kararı); hesap adları / şifreler `src/.env` içinde; sıkıştırılmış doku (DXT1/3/5) çözülmeden ekran
kartına gidiyor (c1'de doku belleği 1213 MB -> 273 MB, `docs/client/render.md`); `README.md` Türkçe ve dışarıdan
bakan biri için yeniden yazıldı.

**2026-12-08 (U8c-2a, `79ede5a`):** beceri ipucu seviyenin sayılarını gösteriyor (etki satırları, süre,
bekleme, bedel; şimdiki ve sonraki seviye), dinlenen beceri sayfada da kararıyor. Ayrıntı `docs/client/ui.md`
"İpucundaki sayılar ve bekleme örtüsü (U8c-2a)".

**2026-12-08 (U8h, commit'lenmedi):** özel envanter penceresi (`J`; kitap / taş / yükseltme / sandık / efsun
kategorileri, hücre 180-1079), iki eşya penceresinin ortak mantığı `screens/item_cells.rs`. Ayrıntı
`docs/client/ui.md` "Özel envanter (U8h)". Sunucu bulgusu: özel hücreler tür denetimi yapmıyor, yeni eşya oraya
kendiliğinden düşmüyor (karar bekliyor).

**2026-12-08 (U8h düzeltmeleri, commit'lenmedi):** (1) tıkla alınan eşya sayfa / kategori düğmesine basınca
artık imleçte kalıyor ve başka sayfaya bırakılıyor (arayüz: taşırken düğme tıklanır, slot parçası sayfalı:
`set_first_shown_cell`); (2) sunucu özel sayfalara yalnız kendi türünü alıyor (`game/src/special_inventory.rs`).
(3) yeni gelen eşya (yerden alma, satın alma, görev, GM) kendi özel sayfasına düşüyor
(`Inventory::first_free_cell_for`). Ayrıntı `docs/client/ui.md` "Özel envanter (U8h)". Daha önce yanlış kategoriye
konmuş eşyalar yerinde kalır, oradan çıkarılabilir. **Doğrulanmadı:** canlı oyunda (yalnız testlerde). **Not:**
kullanıcı `build/release/hyunasf-app` ve Docker yığınıyla dener; değişiklikten sonra ikisi de yeniden kurulmalı
(`cargo build --release -p hyunasf-app`, `docker compose --profile channel-1 up -d --build`; profilsiz `up`
kanal çekirdeklerini eski imajda bırakır).

**2026-12-11 (U8c-2b-1, commit'lenmedi):** açık beceri işareti: aç / kapa becerisi (63, 78, 79, 174) açıkken
ikonu beceri sayfasında ve hızlı erişim çubuğunda işaretli; yeniden kullanınca hareketsiz ve bedelsiz kapanır.
Veri karakterin görünür etki bitlerinden gelir (yeni paket yok). Başsız girdi betiğine `wait:saniye` adımı geldi.
Ayrıntı `docs/client/ui.md` "Açık beceri işareti (U8c-2b-1)". Canlıda Cabbar ile doğrulandı (63); gerçek pencerede
doğrulanmadı. Yalnız client değişti (`build/release/hyunasf-app` yeniden kuruldu; Docker yığınına dokunulmadı).
8 Aralık'taki U8h işleri `d7b0775` ile commit'lendi.

**2026-12-11 (U8d-1, commit'lenmedi):** duygu sayfası: 21 duygu iki ızgarada, sağ tıkla ya da hızlı erişim
slotundan istenir, hareket karakterde oynar (başkalarınınki de). Sunucuya duygu komutları eklendi (`/clap`,
`/dance1`..., `/kiss <ad>`, `/emotion_allow <vid>`; F4.19). Ayrıntı `docs/client/ui.md` "Duygu sayfası (U8d-1)",
`docs/game/phase4-game-service.md` "F4.19". Canlıda HyunaShaman ile doğrulandı (alkış, dans, hızlı erişim);
gerçek pencerede ve iki oyuncuyla doğrulanmadı. İkili duygular (öpücük, tokat) istenir ve sunucu yayar ama bu
client henüz oynatmaz. Release client ve Docker yığını (channel-1) yeniden kuruldu.

**2026-12-11 (`extern/` olmadan çalıştırma, commit'lenmedi):** sunucunun çalışma zamanı verisi depoya alındı
(`data/server/{proto,locale,game}`, 75 MB, 12 923 dosya); compose, testler ve araçlar oradan okuyor. Client
paketleri de depoda: `data/client/pack` (5 GB; 48 MiB'ı aşan veri dosyaları `*.nidx.partNNN` parçalarına bölündü,
okuyucu parçaları doğrudan okuyor: `client_pack/data_file.rs`, komut `hyunasf-tools pack split`). `extern/` artık yalnız üretici araçlar ve Wine client için gerekli. Doğrulama: `extern/` içermeyen
kopyada compose bağlamaları çözülüyor; yığın yeni yollarla kalktı (db: 2945 mob, 11 627 eşya; çekirdekler haritaları
ve hareketleri yükledi); testler yeşil. Ayrıntı `docs/setup/extern.md` "Oyun verisi (`data/`)".
Kullanıcı kararları: depo herkese açık kalır (topluluk projesi); paketler düz git'e girer (LFS / Release yok).

**2026-12-14 (U8d-1b, commit'lenmedi):** ikili duygular (öpücük, Fransız öpücüğü, tokat) oynuyor: isteyen hedefin
100 birim önüne koşar, ikisi birbirine döner, her biri ötekinin mesleğine göre hareketini oynar; buluşma sürerken
ikisi de kilitli. Hedef tahtasına duygu izni düğmesi geldi (yalnız oyuncu seçiliyken; `/emotion_allow <vid>`), üç
temada. Ayrıntı `docs/client/ui.md` "İkili duygular (U8d-1b)". Yalnız client değişti (release client yeniden
kuruldu). Aynı gün sunucuda `spawn_rules::MobGroups` tekrarlanan grup `Vnum`'unda orijinal gibi ilk tanımı tutar
oldu (araçların bulduğu fark; Docker yığını channel-1 yeniden kuruldu). **Doğrulanmadı:** ikili duygular canlıda
(iki oyuncu gerekiyor; düğme temalarda yalnız önizleme aracıyla görüldü). 13 Aralık'taki araç portları da hâlâ commit'lenmedi
(bkz. "Açık riskler ve backlog").

**2026-12-14 (U8d-2a, commit'lenmedi):** client `GC_QUEST_INFO` paketini okuyor ve görev listesini tutuyor
(`quest_notice.rs`, `game/quest_log.rs`); sayfa henüz göstermiyor. Ayrıntı `docs/client/ui.md` görev listesi
"U8d-2a". Yalnız client değişti.

**2026-12-14 (U8d-2b, commit'lenmedi):** kullanıcı kararı: arayüz kitine genel liste parçası (seçenek A).
`hyunasf-ui`'ye `list` türü geldi: temada satır şablonları, satırları ekran mantığı verir, kit dizer / kırpar /
kaydırır (tekerlek, kaydırma çubuğu); çizimde kırpma `PaintCommand::clip`. Görev sayfası bunun ilk kullanıcısı:
sekiz kategori, açık kategorinin görevleri (başlık, sayaç, saat). Klasik tema üretici tablosundan, modern tema
elle; `neo` teması Arayüz Tasarımcısı'na devredildi. Ayrıntı `docs/client/ui.md` "Listeler ve kaydırma" ve
"Görev sayfası (U8d-2)". Yalnız client ve araç tablosu değişti. **Doğrulanmadı:** canlıda / gerçek pencerede.

**2026-12-15 (U8d-2c, commit'lenmedi):** görev konuşma penceresi çalışıyor. Client `GC_SCRIPT` paketini okuyor
(`quest_script.rs`: paket + işaret dili ayrıştırıcısı), sayfayı saf bir modele çeviriyor (`game/quest_dialogue.rs`:
satırlar, renk, düğme, seçenekler, metin isteği, yanıtın sunucuya ne dediği) ve üç temada pencerede gösteriyor
(`screens/quest_dialog_screen.rs`, ekran `quest-dialog`). Yanıtlar sunucuya gidiyor (`CG_SCRIPT_ANSWER`,
`CG_QUEST_INPUT_STRING`), görev listesindeki satıra tıklamak görevi soruyor (`CG_SCRIPT_BUTTON` + bilgi biti),
**NPC'ye tıklamak karakteri yanına yürütüp konuşmayı başlatıyor** (`CG_ON_CLICK`; canlı deneme için gerekti).
Sunucunun numaralı metinleri (`[LC;]` görev metinleri, `[LS;]`, `[MN;]`, `[IN;]`) yazılıyor; görev listesinin
başlıkları da. Arayüz kitinde liste satırına kendi yazı rengi geldi (`ListRow::with_text_color`). Sunucuda
`CG_SCRIPT_BUTTON` bilgi biti görevin `info` olayını çalıştırıyor (`QuestRuntime::info`). Ayrıntı
`docs/client/ui.md` "Görev penceresi (U8d-2c)". Release client ve Docker yığını (channel-1) yeniden kuruldu.
Canlı (başsız): Yaşlı Kadın (9006) ile konuşma, seçenek, sonraki sayfa, `Esc`. **Doğrulanmadı:** gerçek pencerede;
`[INPUT]` ve görev listesinden `info` canlıda.

**2026-12-17 (F4.20a, commit'lenmedi):** sunucuda eşya yükseltme. Eşyayı demirciye vermek (20016, 20091, lonca ve
şeytan kulesi demircileri) ya da yükseltme parşömenini eşyanın üstüne koymak yükseltme penceresini açıyor
(`GC_REFINE_INFORMATION`), client'ın yanıtı (`CG_REFINE`) malzemeyi, altını ve zarı işletiyor: başarıda üst seviye aynı
hücreye gelir (taşlar ve efsunlar taşınır), demircide başarısızlıkta eşya yok olur, parşömende bir alt seviyeye iner
(büyülü metalde olduğu gibi kalır). Bütün parşömen türleri, şeytan kulesi (yalnız altın), bedava yükseltme hakkı,
yükseltme iksirleri ve otomatik devam var. Kural `src/game/src/refine.rs`, açılış tablolarına tarifler eklendi
(`BootTables::refines`, `refined_from`; canlıda 405 tarif). Ayrıntı `docs/game/phase4-game-service.md` "F4.20a".
Birim (24) ve uçtan uca (2) testler yeşil, clippy sıfır uyarı, `cargo test --workspace` yeşil. Docker yığını
(channel-1) yeniden kuruldu. **Doğrulanmadı:** canlıda, gerçek pencerede; Rust client'ta yükseltme penceresi yok
(Client Geliştirici: `GC_REFINE_INFORMATION` / `GC_REFINE_CLOSE` / `RefineSuceeded` satırı ve `CG_REFINE`), özgün
(Wine) client ile denenebilir. Araç isteği (`tools-requests.md`, `refine_proto.prob`) için kural artık
`refine.rs`'te; efsun kısmı F4.20c'yi bekliyor.

**2026-12-17 (F4.20b, commit'lenmedi):** taş sökme. Taş sökücü (25100) bir eşyanın üstüne konunca takılı taşlar
geri verilir, soketlerine kırık taş parçası yazılır (orijinaldeki gibi), sökücü biter; giyili eşyadan da sökülür.
Geri verilen taş envanterde yer yoksa oyuncunun ayağına düşer ve bir süre onundur: bunun için genel bir "otomatik
verme" yolu geldi (`PlayerCharacter::auto_give_item`, `ItemChange::to_ground`). Ayrıntı `phase4-game-service.md`
"F4.20b". Birim ve uçtan uca testler yeşil, clippy sıfır uyarı, `cargo test --workspace` yeşil; Docker yığını
(channel-1) yeniden kuruldu. **Doğrulanmadı:** canlıda; yere düşme yolu bağlantı üzerinden.
**Bulgu (karar kullanıcının):** seviye hediyesi iksirleri ve quest'in verdiği eşyalar (`pc.give_item2`) envanter
doluyken hiç verilmiyor; orijinal ikisini de `AutoGiveItem` ile yere bırakıyordu. Öneri: ikisi de yeni
`auto_give_item` yoluna geçsin.

**2026-12-18 (kullanıcı geri bildirimi, commit'lenmedi):** (1) silahlara taş takılamıyordu: yeni yaratılan eşyalar
soketsiz doğuyordu; artık tablolarındaki soket sayısıyla doğuyor (`inventory::new_item`; ayrıntı
`phase4-game-service.md` "Düzeltmeler — 2026-12-18"). Eski eşyalar soketsiz kalır. (2) Sunucu sohbeti UTF-8 sanıp
Türkçe harfleri bozuyordu; artık baytlar olduğu gibi iletiliyor. Ama client'ta görülen Türkçe bozukluğun asıl kaynağı
**veri**: client paketindeki `locale/tr/locale_string.txt`, `locale_game.txt`, `locale_quest.txt` hiç Türkçe harf
içermiyor, harfler dönüştürülmüş ("Bu ebya mevcut deoil" = "Bu eşya mevcut değil"; ş→b, ı→y, ğ→o); özgün client de
aynısını gösterir; dönüşüm geri alınamaz (b/y/o gerçek harf de olabilir). (3) Özel envanterin tuşu: orijinal client'ta
(`game.py`, `uikeychange.py`, `Locale_inc.h`) özel envanter `J` ve envanterdeki "market deposu" düğmesiyle açılır
(`ENABLE_INVENTORY_EXTEND`), `K` üretim penceresidir (`CRAFTING_SYSTEM`); Rust client orijinali izliyor. Testler yeşil
(1833), clippy sıfır uyarı; Docker yığını yeniden kuruldu. **Doğrulanmadı:** canlıda taş takma, sohbet.
**Kullanıcıdan bekleyenler:** client'ın sunucu metinlerini (sohbet, adlar) windows-1254 ile okuyup yazması (önceki
bulgu, Client Geliştirici). Türkçe metinler ve özel envanter tuşu 2026-12-18'de karara bağlandı (aşağıda).

**2026-12-18 (Türkçe metinler, commit'lenmedi):** client paketindeki Türkçe metinler onarıldı (kullanıcı kararı:
doğrudan düzelt). `locale_string.txt` ve `locale_quest.txt` neredeyse tamamen, `itemdesc.txt`, `locale_game.txt`,
`locale_interface.txt` birkaç yüz satır; düzeltilmiş dosyalar `tools/client-ui/pack/locale/tr/`, `hyunasf_ui` paketi
yeniden kuruldu (özgün client'ın paket klasörüne `tools/install-client-ui-pack.sh` ile ve `data/client/pack`'e
kopya). Yöntem, sınırlar ve sayılar `docs/reference/turkish-locale.md`. Doğrulama: otomatik bütünlük denetimi
(anahtar, işaretleme, harf dönüşümleri), `cargo test --workspace` yeşil, Rust client'ta canlı (sunucu mesajları
doğru Türkçe). **Doğrulanmadı:** özgün (Wine) client'ta; görev penceresi canlıda (NPC'ye yürüme başsız denemede
tamamlanmadı). Release client ve Docker yığını değişmedi (yalnız veri).
**Devir (Client Geliştirici):** kullanıcı kararı 2026-12-18, özel envanter `K` tuşuyla ve envanter penceresinde
kendi düğmesiyle açılacak; market deposu düğmesi (`mall-button`) özel envanteri açmayı bırakacak
(`src/client/app/src/game/game_client.rs` `SPECIAL_INVENTORY_KEY`, `screens/inventory_screen.rs`
`SPECIAL_INVENTORY_BUTTON_ID`, temalar). Neo / obsidian temaları Arayüz Tasarımcısı'nın. **Yapıldı (2026-12-18,
aşağıda); neo / obsidian düğmesi Arayüz Tasarımcısı'nda.**

**2026-12-18 (özel envanter K tuşu, commit'lenmedi):** özel envanter artık `K` tuşuyla ve envanter penceresindeki
kendi düğmesiyle (`special-inventory-button`, ipucu "Özel Envanter") açılıp kapanıyor; `J` boşa çıktı (başka işi
yok; başsız `key:j` adımı da kalktı, yerine `key:k`); market deposu düğmesi (`mall-button`) özel envanteri açmıyor ve
market deposu client'ta olmadığı için hiçbir şey yapmıyor (temalarda duruyor). `K` başka bir işe bağlı değildi
(orijinaldeki üretim penceresi client'ta yok). Klasik temada düğme pencerenin solunda, ekipman sekmelerinin altında
(oyunun kendi `storage_button_01..03.tga` resmi); üretilmiş dosyalar elle değil ad tablosundan
(`tools/client-ui/classic-theme-names.json`, `additional_parts` + `state_rules`) üretilip kopyalandı. Modern temada
başlık düğmelerinin başında. Oyuncu ipucu satırına `K: özel envanter` eklendi. Doğrulama: `cargo test --workspace`
1835 test (2 yeni: `K` tuşunun başka tuşla çakışmadığı, düğmenin iki temada olduğu ve `mall-button`'un açmadığı),
clippy sıfır uyarı, klasik tema üreticinin çıktısıyla aynı; başsız canlı (test hesabı): klasik ve modern temada
`key:k` ve düğmeye tıklama `özel envanter açık (Books, sayfa 1)`, `mall-button` tıklaması kapalı bıraktı; ekran
görüntülerinde düğme ve ipucu göründü. **Doğrulanmadı:** gerçek pencerede; neo / obsidian temada (düğme yok,
Arayüz Tasarımcısı'nın). Release client yeniden kuruldu.

**2026-12-18 (eski eşyaların soket onarımı, veri işlemi; kod değişmedi):** kullanıcı kararı (A): düzeltmeden önce
soketsiz yaratılmış silah ve zırhlara eksik boş soketler veritabanında açıldı; 4 karakterde 55 eşya, takılı taşlar ve
kırık parçalar korundu. Yöntem ve yedek tablo `phase4-game-service.md` "Düzeltmeler — 2026-12-18". Doğrulama: SQL ile
önce / sonra karşılaştırma (yalnız 55 satır değişti, eksik soketli eşya kalmadı), yığın yeniden kalktı, test hesabıyla
başsız girişte eşyalar yüklendi. **Doğrulanmadı:** kullanıcının karakterinde canlı taş takma. Yığın yeniden başlatıldı.
**`K` tuşu devri:** önceki paragraftaki devir yazıldı ama hiçbir ajana iletilmedi; Client Geliştirici başlamadı
(kullanıcı, 2026-12-18). İş hâlâ açık.

**2026-12-18 (sohbet geçmişi, commit'lenmedi):** sohbet satırı açıkken `↑` her basışta bir önceki gönderilen satırı
getiriyor, `↓` ileri geliyor, en yeniden sonra yazılmakta olan satır geri dönüyor (kullanıcı isteği). Geçmiş
ışınlanınca, karaktere yeniden girişte ve oturum bitince sıfırlanıyor (kullanıcı kararı); bellekte durduğu için
oyunu kapatınca da gidiyor. Saf modül `src/client/app/src/game/chat_history.rs` (en çok 50 satır, boş ve en yeniyi
tekrar eden satır eklenmez: varsayım), `game_client.rs` bağlıyor; başsız girdiye `key:up` / `key:down` eklendi.
Belge `docs/client/game.md` (tuş tablosu ve modül tablosu). Doğrulama: 8 yeni birim testi, `cargo test --workspace`
1843 test yeşil, clippy sıfır uyarı; başsız canlı (test hesabı): iki satır gönderilip `↑ ↑ Enter` ile ilki yeniden
gönderildi ve sohbette görüldü. **Doğrulanmadı:** gerçek pencerede; ışınlanma sonrası sıfırlanma yalnız kodla
(canlı ışınlanma denenmedi). **Bulgu:** sohbet satırları ve yazma satırı alt görev çubuğunun arkasında kalıyor (en
yeni satırlar ve giriş satırı görünmüyor); bu işten önce de böyleydi, Client Geliştirici'nin işi. Release client
yeniden kuruldu.

**2026-12-20 (F4.20c efsun ekleme / değiştirme):** efsun değiştirme (71084, 39028, 72346, 72351,
76014, başlangıç parşömenleri), efsun ekleme (71085, 39029, ...), kutsama küresi (70024, 72304, 76015) ve taş
parçası temizleme (39027, 71083, 76028) sunucuda çalışıyor; `item_attr` tablosu boot paketinden okunuyor. Saf kurallar
`src/game/src/item_attributes.rs`, temizleme `stone_setting.rs`; ayrıntı ve taşınmayanlar `phase4-game-service.md`
F4.20c, orijinal tuhaflıklar `legacy-findings.md`. Doğrulama: `cargo test --workspace` 1868 test yeşil (25 yeni),
clippy sıfır uyarı; canlı (Docker, test hesabı, geçici bot `build/tmp/attribute-bot`): ekleme / değiştirme / küre /
temizleme beklenen satırları ve efsunları verdi. **Doğrulanmadı:** gerçek pencerede ve özgün client'ta;
temizlemenin başarılı yolu canlıda. Docker yığını yeniden kuruldu; release client değişmedi (client kodu yok).
**Kararlar (kullanıcının):** (1) 72346 / 72351 / 76014 orijinalde iki kez değiştiriyor (önce kendi tablosu, sonra
düz tablo); özel tabloların etkisi yok ve 72346 / 72351 efsun düşürebiliyor; korunuyor, öneri: yalnız kendi
tablosuyla bir kez değiştirsin ve tablo toplamı 100'e tamamlansın (efsun düşmesin). (2) Yeni yaratılan eşyalar
efsunsuz doğuyor (orijinal `CreateItem` addon + `AlterToMagicItem` ile rastgele efsun veriyordu); kural hazır,
bağlanması önerilir (canavar düşürmesi, dükkân, GM `/item`, quest, seviye hediyesi). (3) Başlangıç parşömenleri ve
71097 için `[LS;396]` (varsayım). **Sıradaki (sunucu):** kararlara göre F4.20c-2 (yeni eşyalara efsun), aksesuar
soketleri (F4.20d: elmas, cevherler, kemer), sonra Q6.

**2026-12-20 (F4.20d-1 aksesuar soketleri):** elmas (50621) bilezik / kolye / küpe / kemere soket
açıyor, cevherler (50623-50639, kemer 18900) şansla takılıyor, takılı mücevherler aksesuarın kendi bonuslarını
%10 / %20 / %40 büyütüyor; aksesuar soketleri artık taş diye okunmuyor. Kod `src/game/src/accessory_sockets.rs`,
ayrıntı `phase4-game-service.md` F4.20d. Doğrulama: `cargo test --workspace` 1882 test yeşil (14 yeni), clippy sıfır
uyarı; canlı (Docker, test hesabı, geçici bot): elmas / cevher / ret satırları ve soketler beklendiği gibi.
**Doğrulanmadı:** gerçek pencerede; giyili aksesuarın puan artışı canlıda. Docker yığını yeniden kuruldu.
**Karar (kullanıcı, 2026-12-20):** mücevher aşınması her zaman tam süreyle (B); sunucuda test sunucusu kipi kalmasın.
**Bulgu (Client Geliştirici):**
Rust client'ın ipucu aksesuar soketlerini taş gibi gösteriyorsa (soket 2'de 86400 gibi saniye) yanlış görünür; denetlenmedi.

**2026-12-20 (F4.20d-2 mücevher aşınması + test sunucusu kipi kaldırıldı):** giyili aksesuarın
mücevherleri bağlantının dakikalık zamanlayıcısıyla aşınıyor (24 / 12 / 6 saat, her zaman tam süre; kullanıcı kararı),
süre bitince bir mücevher düşüyor (`[LS;471;ad]`), bonus ve puanlar yenileniyor. `TEST_SERVER` config'den kaldırıldı
(Rust zaten okumuyordu); quest `is_test_server()` hep `false`. Ayrıntı `phase4-game-service.md` F4.20d. Doğrulama:
`cargo test --workspace` 1885 test yeşil, clippy sıfır uyarı; canlı: giyilen bileziğin süresi bir dakikada 21600 →
21540. **Doğrulanmadı:** mücevherin düşmesi canlıda (birim testinde). Docker yığını yeniden kuruldu. Kullanıcı
2026-12-20: F4.20c / F4.20d testleri tamam.

**2026-12-20 (Q6a devriye başlangıç görevi, commit'lenmedi):** `patrol_townaround` canlıda baştan sona tamamlandı
(test hesabında yeni seviye 1 savaşçı "Devriye", geçici bot `build/tmp/quest-bot`: asker → devriye seçeneği → görev
düğmesi → beş hedef → ödül, 135 tecrübe). İki düzeltme: (1) quest kayıtları karakter oyuna girdikten sonra gelince
giriş betikleri ve görev listesi hiç çalışmıyordu (yeni karakter başlangıç hediyesini de alamıyordu); artık orijinal
gibi kayıtlar gelince `Login` çalışıyor. (2) `set_quest_state` / `get_quest_state` yazıldı (başka görevin durum
değişikliği betik bitince, `leave` / `enter` / letter ile). Ayrıntı `docs/game/quests-plan.md` Q6a. Doğrulama:
`cargo test --workspace` 1887 test yeşil (2 yeni), clippy sıfır uyarı; canlı bot. **Doğrulanmadı:** (1) için otomatik
test yok (test donanımında quest motoru yok), yalnız canlıda; gerçek pencerede. Docker yığını yeniden kuruldu.
**Bulgular (veri, karar kullanıcının):** `find_squareguard` hiçbir yoldan başlamıyor (`start` durumu boş); devriye
ödülü ağaçta olmayan `levelup` görevini anıyor (orijinal gibi yalnız loglanıyor); her girişte `suffering_souls_zone`
ve `guild_war_join` betikleri eksik fonksiyonla duruyor (zararsız).

**2026-12-20 (F4.20c-2 yeni eşyaların efsunları, commit'lenmedi):** kullanıcı kararı (ikisi de orijinal gibi):
72346 / 72351 / 76014 olduğu gibi kalır; yeni eşyalar orijinal `CreateItem` gibi addon hasar efsunlarıyla, canavar
düşürmesi ve GM `/item` ayrıca büyü şansıyla efsunlu doğar; %100 büyülü türden efsunsuz eşyalar yüklenirken
efsunlanır. Ayrıntı `phase4-game-service.md` F4.20c. Doğrulama: `cargo test --workspace` 1891 test yeşil, clippy sıfır
uyarı; canlı: 10 GM kılıcından 2'si efsunlu, addon'lu 180 hasar efsunlarıyla. **Doğrulanmadı:** canavar düşürmesinin
efsunu canlıda (yalnız kod yolu ve birim testi); yüklemede efsunlanma canlıda gözlenmedi. Docker yığını yeniden kuruldu.

**2026-12-20 (U8i GM eşya ipucu satırları, kart #78, commit'lenmedi):** ana karakter GM ise eşya ipucunun sonunda
orijinaldeki üç satır (`VNUM`, `TYPE ... SUBTYPE ...`, `SOCKET: ...`) orijinal renklerinde (`item_tooltip.rs`
`game_master_lines`, `TooltipViewer::game_master`, `game_scene.rs` `tooltip_viewer`; modern temaya `.ui` ipucu
çocukları + renkler). Karttaki "soketsiz eşyada SOCKET yok" ölçütü yerine orijinal izlendi: satır bütün soketler 0
olsa da çıkar. Ayrıntı `docs/client/ui.md` "Eşya ipucu" ve U8i. Doğrulama: birim testleri, clippy sıfır uyarı,
`cargo test --workspace` yeşil; başsız canlı koşuda test hesabının GM karakteriyle modern temada üç satır renkli,
klasikte gri görüldü. **Doğrulanmadı:** gerçek pencerede. Release client yeniden kuruldu; yığına dokunulmadı.
**İstek (Tool Developer):** klasik temanın `item-tooltip` kuralına (`tools/hyunasf-tools/src/classic_theme/rules.rs`)
`.game-master-vnum { text-color: #f863ff; }`, `.game-master-kind { text-color: #00cfb6; }`,
`.game-master-sockets { text-color: #00b6d6; }` ve ad tablosundaki ipucu ek parçalarına (`inventory`,
`special-inventory`, `task-bar`) `text.game-master-vnum`, `text.game-master-kind`, `text.game-master-sockets`.
**Arayüz Tasarımcısı'na:** `neo` ve `obsidian` temalarında aynı üç sınıf (isteğe bağlı; yoksa satırlar varsayılan renkte).

**2026-12-21 (rastgele temel efsun planı, commit'lenmedi):** Yılan silahları / zırhı / eldivenleri ile Yohara
eldiven, takı, tılsım, kalkan ve kemerinin temel efsunları proto'da `APPLY_RANDOM` + grup numarasıdır. Bizim
`item_proto.txt` dosyamızda tip sütunu `APPLY_NONE` olarak kalmış, özgün Nidavelir2 de bu grupları hiç okumuyordu; bu
yüzden bu eşyalar efsunsuz çıkıyor (279 satır). Sistemin tam uygulaması ve tablosu kullanıcının verdiği
"Owsap v6.2.6 Renewal" paketinde bulundu (2025; eski 2022 yaması ve Anka2 kaynağı da incelendi). Kararlar (kullanıcı,
2026-12-21): tablonun tam sürümü; eksik efsun tipleri (`ATTBONUS_STONE`, `HIT_PCT`, `SUNGMA_STR` / `HP` / `MOVE` /
`IMMUNE`, `RANDOM`) eklenecek; SungMa / Yohara sistemleri de gelecek; eski eşyalar düzeltilmez; paketler genişletilir
(Wine client uyumu bırakılır); değerler kendi biçimimizde yazılır. Değerler `data/server/locale/item_apply_random.txt`
dosyasına yazıldı (274 satır; proto'daki bütün gruplar: 1..29, 32, 34). Kurallar, proto düzeltmesi ve kart listesi
(AR1..AR7) `docs/plans/apply-random.md` içinde. Kod yok; henüz hiçbir şey bu dosyayı okumuyor. Yeni efsun
tiplerinin numaraları Owsap'tan alınır (karar: kullanıcı, 2026-12-21; 214 / 239..244; bizim 0..118 listemiz
Owsap'ınkiyle aynı). Karar bekleyen kalmadı. **Devredildi** (kullanıcının isteğiyle): PureKit tahtasında kartlar #79..#85; her sahibin başlangıç notu planın "Devir" bölümünde; sıradaki AR1 + AR2 (Files Geliştirici), paralel yürüyebilecekler AR3 şeması (DB Admin) ve AR4 üretici mekanizması (Tool Developer); AR5 (client) AR4'ü bekler. **Bulgular (karar kullanıcının):** Yılan silahının EXP grubunda
+8 = 17 / +9 = 13, büyük olasılıkla kaynakta yazım hatası; evcil hayvan 53308 ile binek 71260'ın sabit efsunları da
proto'da `APPLY_NONE` olmuş (plana alındı); 19 kostüm silahındaki `APPLY_NONE 5` belirsiz (planın dışında); element
efsunları (`ENCHANT_*`) listede var ama sunucuda etkisiz (AR7).

**2026-12-21 (AR3 şema kısmı, kart #81, DB Admin, commit'lenmedi):** rastgele temel efsun için eşyaya 3 × (tip,
değer, yol) kolonu tasarlandı. Eski şema (`srv1_player.item`): `random_apply_type0..2` / `random_apply_value0..2` /
`random_apply_path0..2` (`tinyint unsigned` / işaretli `smallint` / `tinyint unsigned`, varsayılan 0 = atılmamış,
`attrvalue6`'dan sonra); gereken `ALTER` ve db servisindeki değişiklik (yalnız `src/db/src/repository/item.rs`)
`docs/plans/apply-random.md` "Devir → DB Admin" içinde Files Geliştirici'ye yazıldı; init klasörüne ve canlı
veritabanına dokunulmadı. Yeni şema: eşya tablosu henüz yok (tasarımı kullanıcıyla yapılacak), bu yüzden betik
yazılmadı; kolonlar (`random_apply_type_0` biçimi) ve önerilen `CHECK` `src/db/scripts/mariadb/KURULUM.md` 6.2'de
"kesinleşmiş kolonlar" olarak duruyor. Doğrulama: `ALTER` geçici MariaDB 10.6 konteynerinde dökümdeki `item`
tanımına karşı (iki kez çalıştı, `INSTANT` geçiyor, eksi değer ve 244 yazılıp okundu); `CHECK` geçici MariaDB 12.3
konteynerinde (geçerli üçlüler kabul, dört geçersiz üçlü ret). Canlı eski tabloya yalnız `SELECT` ile bakıldı (534
satır, kolonlar yok). **Doğrulanmadı:** `ALTER` canlı veritabanında ve db servisinin yeni kolonlarla yükleme /
kaydetmesi (henüz kod yok, AR4'teki `PlayerItem` alanını bekliyor); `rebuild.sh` çalıştırılmadı (betik
değişmedi). **Bulgu:** başvuru paketindeki `player.item.sql` kullanılamaz (`BEFORE` sözdizimi yok, işaretli
`tinyint` 214..244'ü almaz); Owsap'ın sorguları 4 üçlü yazar, bizde proto efsun satırı 3 (`ITEM_APPLY_MAX_NUM`), 3 yeter.

**2026-12-21 (AR1 + AR2 rastgele temel efsun, kartlar #79 / #80, Files Geliştirici, commit'lenmedi):** yeni efsun
tipleri (214 `ATTBONUS_STONE`, 239..242 `SUNGMA_*`, 243 `HIT_PCT`, 244 `RANDOM`) `src/shared/protocol/src/apply_types.rs`
içinde, proto okuyucusu onları tanıyor; `item_proto.txt`'te 478 satır `APPLY_RANDOM <grup>` oldu (plan 279 diyordu),
53308 / 53317 / 71260'ın sabit efsunları geri geldi; değer taşıyan `APPLY_NONE` yalnız 19 kostüm silahında. Kanal
çekirdeği `item_apply_random.txt`'i açılışta okur (yoksa / bozuksa açılmaz, proto'da tabloda olmayan grup varsa durur);
yeni eşya (GM, dükkân, quest, canavar düşürmesi) atar, yükseltme tip ve yolu taşır, giyili eşyanın atılan efsunu
karaktere uygulanır, `ATTBONUS_STONE` metin taşına vuruşa eklenir; `SUNGMA_*` / `HIT_PCT` puanları (183..188) tutulur
ve gösterilir, `HIT_PCT`'nin ıskalama kuralı saf fonksiyon (haritalar AR6). **Atılan efsun yalnız bellekte**: kayıt
(AR3 sunucu kısmı) ve paket alanları (AR4) gelene kadar çıkışta kaybolur, client görmez (testte sabit). Ayrıntı
`docs/game/phase4-game-service.md` "AR1 / AR2" ve planın "Devir → Files Geliştirici" bölümü. Doğrulama: `cargo clippy
--workspace --all-targets` sıfır uyarı, `cargo test --workspace` 1914 geçti / 0 kırık (yeni: 19 birim testi, biri gerçek
tablo × gerçek proto; 1 gerçek veri testi; 1 uçtan uca). **Doğrulanmadı:** canlıda; **Docker yığını yenilenmedi, gerekiyor** (game + db
imajı: proto ve okuyucu değişti; kanal çekirdeği yeni dosyayı ister); release client'a dokunulmadı. **Varsayımlar:**
yol 1'den sayılır; yükseltmede değer yeni dereceden; fazla sütun hata; yeni puan numaraları 183..188; 53317 de
düzeltildi. **Bulgular (karar kullanıcının):** `APPLY_UNK117` (Owsap `RESIST_FIST`) adlandırılmadı (üretilmiş liste);
`data_check` aracı sayıyla yazılmış 214..244'ü geçersiz sayar (Tool Developer).

**2026-12-21 (AR4 üretici kısmı, kart #82, Tool Developer, commit'lenmedi):** `protocol-gen`'e ek tanım yolu geldi:
`tools/protocol-gen/extensions/*.txt` (`[declare after <yapı>]`, `[fields <yapı> after <alan>]`); üretici özgün
başlıkları değil kendi çalışma kopyasını değiştirir, eklenen alanlar clang yerleşimi / golden doğrulamasından geçer.
`item_apply_random.txt` ile yeni `tables::PlayerItemApplyRandom` (`kind u8`, `value i16`, `path u8`) ve 7 yapıya
`aAttr`'dan sonra `apply_random: [_; 3]` (+12 bayt: `PlayerItem` 80, `ItemSet` 80, `ItemUpdate` 67,
`ItemDelDeprecated` 71, `EquipmentItemSet` 62 → `ViewEquip` 1989, `IShopData` 91, `SwitchbotUpdateItem` 60).
`data-check` ek efsun tiplerini (214, 239..244) numarayla ve adla tanıyor. Ayrıntı `docs/architecture/protocol.md` "Ek
tanımlar", planın "Devir → Tool Developer" bölümü. Başkasının alanında mekanik dokunuşlar: `game/src/inventory.rs:278`,
`game/src/refine.rs:660`, `tests/unit/client/core/events.rs:51` (`apply_random: Default::default()`), client
çerçeveleme tablosu `client/core/src/server_packets.rs` başlık 20 / 21 / 25 / 99 boyları. Doğrulama: `cargo clippy
--workspace --all-targets` sıfır uyarı, `cargo test --workspace` 1922 geçti / 0 kırık (59 MariaDB testi yok sayıldı);
`protocol-gen`, `generate * --check`, `quest-compile check --compare` güncel; `data-check` sayıları değişmedi (1004 hata).
Release `hyunasf-tools` / `hyunasf-toolkit` yeniden kuruldu. **Doğrulanmadı:** canlıda; MariaDB testleri; Docker
yığını yenilenmedi (game / db imajı paket boyu değiştiği için yenilenmeli, Rust client'la birlikte; release client
yeniden kurulmadı). Sunucu üçlüyü bugün sıfır gönderir, db kaydetmez (Files Geliştirici), client okumaz (AR5).
**Bulgular (karar kullanıcının):** `packet_shop_item` ve `packet_exchange` da `aAttr` taşıyor ama listede yoktu,
eklenmedi (plan: sosyal sistemlerle); `IShopData` nesne market kataloğudur, DB Admin'e göre `ishop_data` tablosu kolon
almıyor, yani bu alan orada hep sıfır kalacak.

**2026-12-21 (AR5 ipucunda rastgele temel efsun, kart #83, Client Geliştirici, commit'lenmedi):** client eşya
paketlerindeki `apply_random`'ı okuyor (`events.rs` `ItemProperties::random_bonuses`) ve ipucunda kendi bonuslardan
sonra, eklenmiş efsunlardan önce `random-bonus` sınıfıyla (Owsap'ın rengi `#7af6d4`) yazıyor; `APPLY_RANDOM` tablo
satırı yazılmıyor; metin taşı / isabet / SungMa efsunlarının metinleri paketteki resmi anahtarlardan. Modern temaya
sınıf eklendi. Ayrıntı `docs/client/ui.md` Görevler → AR5. Doğrulama: birim testleri (kural bilerek bozulunca
kırmızı), `hyunasf-client` + `hyunasf-app` testleri ve clippy temiz. **Doğrulanmadı:** canlıda (sunucunun paketleri
doldurması sürüyor), gerçek pencerede; release client yeniden kurulmadı. **İstek (Tool Developer):** klasik temaya
`random-bonus` sınıfı; **Arayüz Tasarımcısı'na:** `neo` / `obsidian` (isteğe bağlı). Kalan: yükseltme penceresi
önizlemesi (pencere henüz yok). **Canlıya alındı (2026-12-21, kullanıcının onayıyla):** canlı `srv1_player.item`'a
`30_item_apply_random.sql` ile 9 kolon eklendi (534 satır korundu), ardından `docker compose --profile channel-1 up -d
--build` (bütün servisler `hyunasf:local`; çekirdek "random bonus table loaded groups=31"). Release client yeniden
kuruldu. Canlı deneme (başsız, test hesabının GM karakteri): `/item 360` ile Yılan Kılıcı+0 yaratıldı; yeniden girişte
ipucunda üç atılmış efsun görüldü ("Yarı insanlara karşı güçlü +%2", "5 SungMa iradesi (VIT)", "Çöl canavarına karşı
güçlü +3%"; klasik temada sınıf olmadığı ve karakter 120. seviyenin altında olduğu için kırmızı); tablo satırı
`17/2/2, 240/5/2, 107/3/2` olarak yazıldı (tablodaki +0 yol 2 değerleriyle aynı). Test karakterinin envanterinde
(II. sayfa, hücre 56) bu kılıç duruyor. **Hâlâ doğrulanmadı:** giyilince karaktere etkisi ve metin taşına vuruş canlıda,
yükseltmede taşıma canlıda, gerçek pencerede.

**2026-12-21 (AR3 / AR4 sunucu kısmı: atılan efsun eşyada, kaydı ve paketleri; kartlar #81, #82, Files Geliştirici, commit'lenmedi):**
atılan rastgele temel efsun artık `PlayerItem::apply_random`'da taşınıyor (`Inventory`'deki ayrı harita ve
`GroundItem`'daki alan kalktı; atış `give_new_item`, yükseltme `refine.rs` `new_item`); `ItemSet` üçlüyü yolluyor; db
servisi `item` tablosunun 9 yeni kolonunu (`random_apply_type0..2` / `value0..2` / `path0..2`) yazıp okuyor; kolonlar
`tools/docker/mariadb/init/30_item_apply_random.sql` ile geliyor. AR2'nin "yeniden yüklenince atılmamış" testi
bilerek "atıldığı gibi döner" oldu. Ayrıntı `phase4-game-service.md` "AR3 / AR4", plan `docs/plans/apply-random.md`.
Doğrulama: `cargo clippy --workspace --all-targets` sıfır uyarı, `cargo test --workspace` yeşil, `tools/test-db.sh`
yeşil (yeni `item_flow` testleri: eksi değer, 214..244 tip, yol 11 gidiş-dönüş; kolonsuz eski satır = atılmamış).
**Doğrulanmadı:** canlıda; canlı veritabanına `ALTER` çalıştırılmadı, Docker yığını yeniden kurulmadı (kullanıcının
kararı). **Kullanıcının yapacağı, bu sırayla:** (1) `src/` içinden `docker compose exec -T mariadb sh -c 'exec mariadb
-uroot -p"$MARIADB_ROOT_PASSWORD"' < ../tools/docker/mariadb/init/30_item_apply_random.sql`; (2) `docker compose
--profile channel-1 up -d --build` (ters sırada db servisi eşya yüklerken "Unknown column" ile düşer). **Bulgular
(karar kullanıcının):** (1) db servisinin `item_award` ile yarattığı eşyalar (nesne market / ödül deposu) atış yapmıyor;
öneri: db servisi de tabloyu okuyup atsın. (2) Sunucu `ItemUpdate`, `EquipmentItemSet` / `ViewEquip`, `IShopData`,
`SwitchbotUpdateItem` paketlerini hiç kurmuyor (o sistemler yok); yazıldıklarında üçlü eşyadan alınır.

**2026-12-22 (F4.21a binek kostümleri, Files Geliştirici, commit'lenmedi):** binek kostümü giyilince karakter biner,
çıkarınca iner; `/ride` (Ctrl+G) ve `/unmount`; görünüm paketleri, saldırı / tecrübe etkisi, beceri, duygu, harita ve
düğün kıyafeti retleri. Ayrıntı `phase4-game-service.md` "F4.21a". Doğrulama: clippy sıfır uyarı, `cargo test
--workspace` yeşil, canlıda başsız binme / yeniden giriş / inme. Docker yığını (`channel-1`) yeniden kuruldu; canlı
`item` tablosunda `random_apply_*` kolonları zaten vardı, yani APPLY_RANDOM kodu da artık canlıda (oyunda denenmedi).
Release client değişmedi. **Doğrulanmadı:** bineğin görünümü (Rust client çizmiyor), özgün client, canlıda ikinci
oyuncu. **Bulgular (karar kullanıcının):** (1) orijinal ilk girişte seçilen binek / evcil hayvan / kostümü hediye
ediyor, bizde yok; taşınırsa var olan karakterler de alır; (2) süreli eşyaların (137 binek dahil) süresi sunucuda
dolmuyor; (3) at taşınana kadar binekte beceri kullanılamaz (orijinal kural).

**2026-12-22 (binek görünümü ve Ctrl+G, F4.21a'nın client kısmı, Client Geliştirici, commit'lenmedi):** hayvan ve
üstünde binici çiziliyor (binekli bekleme / koşu / saldırı kümeleri, hayvanın hızı, binekli kombo); `Ctrl+G` → `/ride`;
binekteyken beceri başlamıyor, nedeni yazıyor; yeniden gelen `CHARACTER_ADD` süren hareketi, yönü ve hedefi bozmuyor.
Ayrıca en yeni sohbet satırı ile yazma satırı görev çubuğunun altında kalıyordu, düzeltildi. Ayrıntı `docs/client/game.md`
"Binekler". Doğrulama: clippy sıfır uyarı, `cargo test --workspace` 1957 geçti / 0 kaldı, canlıda başsız binme, koşu,
vuruş, inme, binekli yeniden giriş, beceri ve duygu reddi. Release client yeniden kuruldu; Docker yığınına dokunulmadı.
**Doğrulanmadı:** gerçek pencere, başka oyuncunun bineği, binekte ölüm, kalan ret metinlerinin canlısı.
**Bulgular (karar kullanıcının):** (1) 6 bineğin modeli paketlerde yok (20235, 20237, 20241, 20242, 20289, 20290),
binici yaya görünüyor; (2) çok yüksek binekte isim binicinin bacağına düşüyor (özgün hesap böyle; öneri: adı eyer
yüksekliğine göre koymak); (3) yaya koşu hızı bütün ırklarda 450 cm/sn alınıyor, `.gr2` verisinde kadın savaşçı 485,
kadın sura 468; (4) sunucu yürüyüş hızını denetlemiyor.

**2026-12-22 (U8j sohbet, U8k fare düğmeleri, binek düzeltmeleri, Client Geliştirici, commit'lenmedi):** sohbet artık
özgündeki gibi bir pencere (`Enter`; kipler, kaydırma, imleç ok tuşlarıyla taşınıyor); sol / sağ tuşun işi görev
çubuğundaki düğmelerden seçiliyor (yürü + saldır, otomatik saldırı, kamera; ayar dosyasında kalıyor), kamera dönerken imleç
gizlenip yerinde tutuluyor. Kararlar (kullanıcı): binekte isim eyer yüksekliğine göre; yaya koşu hızı her ırkta 450. **Düzeltme:**
yukarıdaki "6 bineğin modeli yok" yanlıştı: dört civciv çiziliyor, gerçekten eksik olan 20289 ve 20290. Ayrıntı
`docs/client/ui.md` "Sohbet", "Fare düğmeleri"; `docs/client/game.md` "Binekler", "Fare düğmeleri". Doğrulama: clippy sıfır
uyarı, `cargo test --workspace` 1987 geçti / 1 kaldı / 61 atlandı, başsız canlı koşu. **Kırmızı test:** `every_theme_of_the_repository_keeps_every_screen_contract`:
`neo` ve `obsidian` temalarında `chat` ve `mouse-buttons` yok (oyunda modern temadan ödünç alınıyor; Arayüz
Tasarımcısı'na devredildi). **Doğrulanmadı:** gerçek pencere, imleç kilidi, dönüş hızının hissi. Release client yeniden
kuruldu; Docker yığınına dokunulmadı. **Bulgular (karar kullanıcının):** (1) sunucu grup / lonca / bağırma sohbetini
işlemiyor; (2) 20289 / 20290 için model ya da geçici `easter_2021_rabbit` dokusu; (3) sağ tuşun "beceri kullan" işi yok.

**2026-12-22 (neo ve obsidian: `chat`, `mouse-buttons`, Arayüz Tasarımcısı, commit'lenmedi):** iki tema iki ekranın kendi
dosyalarını aldı, yukarıdaki kırmızı test yeşil. Ayrıntı `docs/client/ui.md` "Sohbet", "Fare düğmeleri". Doğrulama:
önizleme (1x, 1,5x, 2x), `cargo test -p hyunasf-app --lib` 405 geçti, başsız canlı koşu (0 uyarı). **Doğrulanmadı:** gerçek
pencerede fare, boy tutamağını sürükleme, seçenek seçme. Release client yeniden kuruldu.

**2026-12-22 (kostümlü binici havada duruyordu, Client Geliştirici, commit'lenmedi):** kendi modeli olan bazı kostümlerde
(ör. 49060) binici dururken eyerin 93 cm üstündeydi. Neden: Granny kimlik eğrisi kemiğin duruş pozu sayılıyordu; artık
gerçek kimlik değeridir, okunamayan eğri ve NaN duruş pozunda kalır. Ayrıntı `docs/client/formats.md`. Aynı hata
canavarlarda da vardı: `earth_elemental` baş aşağı çiziliyordu, `plechito_halloween2020_monster12` / `14` yerden 1 / 2 m
yukarıdaydı; düzeldiler. Doğrulama: clippy sıfır uyarı, `cargo test --workspace` 1999 geçti / 0 kaldı / 61 atlandı; paketlerdeki
animasyonlar klasörlerindeki modellerle eski / yeni kuralla karşılaştırıldı, en çok değişenlerden 20'ye yakın poz
görüntüleyicide önce / sonra incelendi, bozulan görülmedi; canlıda başsız binme / inme hatasız (32003). **Doğrulanmadı:**
kostümlü binicinin canlıda eyere oturuşu (test karakterinin 41003 kostümünde hata zaten yoktu, karelerde binici kadraja
girmedi), kullanıcının karakteri ve tilki (20279), gerçek pencere, özgün client ile yan
yana. Release client yeniden kuruldu; Docker yığınına dokunulmadı.

**2026-12-22 (kritik / delici gösterimi, Client Geliştirici, commit'lenmedi):** client `GC_SPECIAL_EFFECT`'i ve hasar
paketinin kritik bayrağını okuyor: vurulanın üstünde "CRITICAL!" yazısı, gövdesinde kritik / delici ışınları, içende iksir
parçacıkları. Ayrıntı `docs/client/game.md` "Bir kez oynayan efektler". Clippy uyarısız; `cargo test --workspace` 1997 geçti, 5 kaldı:
beşi de o sırada baştan yapılan `modern` temanın ekran testleri (büyük harita, mini harita x2, fare düğmeleri, görev çubuğu). Canlıda
iksir efekti görüldü; kritik ve delicinin çizimi geçici bir kopyayla görüldü. **Doğrulanmadı:** sunucunun kendi kritik / delici
paketi (sunucu dilimi bitince), gerçek pencere. Release client yeniden kuruldu, Docker yığınına dokunulmadı. **Bulgu:** hasar
bayrakları (`DAMAGE_FLAG_*`) sunucuda ve client'ta ayrı tanımlı; ortak yeri `hyunasf-protocol` olmalı.

**2026-12-22 (Yılan hançeri hasar denetimi, Client Geliştirici, kod değişmedi):** kullanıcı 1225'teki %40 ortalama ve %25
canavar bonusunu hissetmedi. İkisi de işliyor: gerçek eşyaları sunucunun kendi hasar koduna yüklenip 10 canavarda 100 000'er
vuruş hesaplandı; hançerin iki bonusu hasarı 1,72-1,82 katına çıkarıyor (ör. 2191: 2481 -> 4304). Eşya değerleri, efsun
tablosu ve bonusların formüldeki yeri özgün sunucu ve Owsap ile aynı. **Doğrulanmadı:** canlıda kullanıcının vuruşları.
**Bulgular (sunucu; karar (kullanıcı, 2026-12-22): dördü de özgüne uydurulacak, sunucu işi Files Geliştirici'ye devredildi):** (1) kritik ve delici vuruş hesaplanıyor ama `GC_DAMAGE_INFO` hep "normal" bayrağıyla
gidiyor; (2) kritik, savunma düşülmeden önce ikiye katlıyor, özgünde düşüldükten sonra (bizde kritik biraz fazla vuruyor);
(3) canavarların silah direnci (`RESIST_DAGGER` ...) uygulanmıyor, hasar bu canavarlarda özgünden yüksek; (4) can / mana
çalma, sersemletme, mana yakma, silah ve büyü direnci, eşya düşürme, sersemlemeye bağışıklık efsunları etkisiz.

**2026-12-22 (Q6b kıdemli asker ve beceri grubu görevleri, Files Geliştirici, commit'lenmedi):** `find_senior_soldier` ve
`skill_group` uçtan uca çalışıyor. Yeni: `find_pc_cond`, `affect.add`, oyuncuya hedef oku ve tıklama. Canlı deneme bir hata
buldu, düzeltildi: NPC'lerin krallığı hep 0'dı (orijinal haritadan verir); bu yüzden görev hiç teklif edilmiyor, dükkânlar
herkese üç kat fiyat gösteriyordu (tahsil edilen doğruydu). Can yenilenme bonusu artık işliyor. Ayrıntı
`docs/game/quests-plan.md` Q6b. Doğrulama: clippy sıfır uyarı, `cargo test --workspace` 1997 geçti / 0 kaldı / 61 atlandı;
canlıda test hesabıyla görev alındı ve kıdemli bulunamayınca doğru kapandı. Docker yığını (`channel-1`) yeniden kuruldu;
release client değişmedi. **Doğrulanmadı:** canlıda ikinci oyuncuyla kıdemliyi bulma ve bonus, `skill_group`, dükkân
fiyatları; gerçek pencere. **Bulgular (karar kullanıcının):** (1) doğal can yenilenmesi orijinalden basit (%2; orijinal 15 +
%1 / %5); (2) `pc.is_mount` binek geldiği hâlde hep "hayır" diyor (F4.21b ile düzeltilebilir);
(3) Rust client `GC_TARGET_CREATE / UPDATE / DELETE` paketlerini işlemiyor ve başka oyuncuya tıklamayı (`CG_ON_CLICK`) yollamıyor
(`game_scene.rs` `choose_actor` yalnız NPC): kıdemli görevi Rust client'ta bitirilemez (client işi).

**Bulgular ve kararlar (F4.20a, karar kullanıcının):** (1) Orijinal `CG_REFINE`'ı teklif olmadan da işliyordu
(demirciye gitmeden yükseltme); Rust yanıtı yalnız saklanan teklifle eşleşirse işliyor. (2) Yükseltme iksiri bonusu
orijinalde denemeler arasında quest bayrağında kalıyordu (iksir satılıp bonus kullanılabiliyordu); Rust'ta bonus tek
denemelik. (3) Bozuk Korece `LC_TEXT` satırları yerine `[LS;1077]` (varsayım). (4) Demircide yığın hâlindeki eşya
bütün yığınıyla gidiyor (orijinal korundu; bugünkü veride bu eşyaların tarifi yok). Ayrıntı ve öneriler
`phase4-game-service.md` F4.20a ve `legacy-findings.md`.

**Bulgular (karar kullanıcının):** (1) sunucudan gelen düz metinler (sohbet, görev başlığı, karakter adları)
client'ta hâlâ UTF-8 diye okunuyor (`String::from_utf8_lossy`); sunucunun `translate.lua` metinleri windows-1254,
yani numarasız Türkçe metinlerde harfler bozulur. Görev sayfası metni kod sayfasıyla çözülüyor; aynı çözümün tek
bir yerden bütün sunucu metinlerine uygulanması önerilir. (2) `locale/tr/locale_quest.txt` paketin içinde Türkçe
harfleri bozuk ("falcy", "syfyrla"): veri sorunu. (3) Paket parça bitleri gibi, `QUEST_NEXT_ANSWER` (254 / 250) ve
bilgi biti de sunucu ve client'ta ayrı ayrı tanımlı; ortak yeri `hyunasf-protocol` olabilir.

**2026-12-22 (U7b modern tema baştan, Arayüz Tasarımcısı, commit'lenmedi):** kullanıcı isteğiyle `modern` tema silinip
karanlık gotik havada sıfırdan yazıldı (15 ekran, özgün `assets/`); can ve enerji artık iki küre. Ayrıntı `docs/client/ui.md`
"Modern tema ve ayar dosyası (U7)". Doğrulama: sözleşme testi, önizleme ve başsız canlı koşu üç ölçekte, 0 uyarı. Göstergenin
yalnız enini ölçtüğü için kırmızıya dönen `the_gauges_are_as_full_as_the_characters_points` artık alanı ölçüyor (dolma yönü
temanın seçimi; Client Geliştirici, aynı gün): `hyunasf-app` 407 test yeşil, clippy sıfır uyarı. **Doğrulanmadı:** gerçek pencerede fare etkileşimi. Yeniden derleme gerekmez (tema dosyadan okunur).

**2026-12-22 (F4.22 hasar hesabı ve etkisiz efsunlar, Files Geliştirici, commit'lenmedi):** kullanıcı kararıyla dört fark özgüne
uyduruldu: kritik ve delici client'a bildiriliyor (bayrak + efekt), kritik savunma düşüldükten sonra katlıyor, canavarların silah
direnci işliyor, etkisiz efsunlar bağlandı; becerilerde iki kez düşülen savunma düzeldi (F4.17c). Kurallar, efsun tablosu ve
taşınmayanlar `docs/game/phase4-game-service.md` F4.22. Hasar bayrakları artık `hyunasf_protocol::battle_codes` içinde. Doğrulama:
clippy sıfır uyarı, `cargo test --workspace` 2028 geçti / 0 kaldı / 61 atlandı; canlıda kritik ve delici efektleri görüldü.
Docker yığını (`channel-1`) yeniden kuruldu; release client değişmedi. **Doğrulanmadı:** canlıda çalma, sersemletme, yansıtma,
dirençli canavar, beceri kritiği; gerçek pencere. **Bulgular (karar kullanıcının):** (1) canavarların kendi kritik / delici /
sersemletme / zehir / yavaşlatma şansları `mob_proto`'da var ama uygulanmıyor; bu yüzden sersemlemeye bağışıklık ve kritik / delici
direncinin bugün karşılığı yok; (2) `ITEM_DROP_BONUS` özgünde de etkisiz; (3) `MALL_DEFBONUS` onaylı kuralı özgünden farklı;
(4) client `GC_CREATE_FLY`'ı (çalınan canın uçan ışığı) çizmiyor görünüyor (client işi).

**2026-12-22 (ortak hasar bayrakları ve uçan ışık denetimi, Client Geliştirici, commit'lenmedi):** client'ın kendi `DAMAGE_FLAG_*`
tanımları kaldırıldı, `hyunasf_protocol::battle_codes` kullanılıyor (davranış aynı). `GC_CREATE_FLY` client'ta çizilmiyor ama
akışı bozmadan atlanıyor; bunu sabitleyen test eklendi (`tests/unit/client/core/packet_framer.rs`). Çizimi client
yapılacaklarına yazıldı (`docs/client/game.md` "Eksikler"); **önceliği kullanıcının kararı**. Doğrulama: clippy sıfır uyarı,
`cargo test --workspace` 2029 geçti / 0 kaldı / 61 atlandı; yeni ikili canlıda başsız girip oynadı (0 uyarı). **Doğrulanmadı:**
canlıda gerçek bir uçan ışık paketi, gerçek pencere. Release client yeniden kuruldu; Docker yığınına dokunulmadı.

**2026-12-22 (kare hızı incelemesi, Client Geliştirici, kod değişmedi):** kullanıcı 208 FPS'in nedenini sordu. Açık
client'ta ekran kartı %100, işlemci çekirdeği ~%54 dolu (RX 9070 XT, 5120x1440): sınır ekran kartında. Geçici bir kopyada
GPU zaman damgalarıyla ölçüldü (c1, test karakteri, ~120 varlık; kullanıcının client'ı da açıkken, yani mutlak süreler
şişkin, oranlar geçerli). Ana geçiş 12,2 ms, gölge haritaları 0,6 ms; zemin çizilmeyince ana geçiş 0,3 ms. Neden: her blok
kendi bütün doku katmanlarını (c1'de blok başına ~11) baştan sona çiziyor ve `terrain.wgsl` maskesi boş pikselde de 60
gölge okuması yapıyor. Özgün client boş katmanı atlıyor (`PatchTileCount == 0`). Denenen üç değişiklik: (1) katmanı yalnız
maskesinin dolu olduğu hücrelerde çizmek: 2,2 ms; (2) buna ek maske 0 ise gölge hesabını atlamak ve (3) iki gölge
haritasından yalnız ağırlığı 0 olmayanı okumak: 1,5 ms. `map_viewer` karesi, değişmemiş kodun iki koşusu arasındaki fark
(~127 piksel) düzeyinde aynı kaldı. **Doğrulanmadı:** gerçek pencerede FPS kazancı. Sonraki sınır işlemci olacak (kare
başına ~2,6 ms, kabaca 380 FPS). **Karar (kullanıcı, 12-23):** üç değişiklik koda alınsın.

**2026-12-23 (zemin çizimi hızlandırıldı, Client Geliştirici):** yukarıdaki üç değişiklik kodda
(`render/src/terrain.rs`, `shaders/terrain.wgsl`, `shaders/frame.wgsl`; ayrıntı `docs/client/game.md` "Gölge haritaları").
Doğrulama: clippy sıfır uyarı, `cargo test --workspace` 2033 geçti / 0 kaldı / 61 atlandı (yeni: 3 birim testi, 1 ekran dışı
çizim testi); `map_viewer` c1 karesi bilgi yazısı dışında eskisiyle piksel piksel aynı, a1'deki fark iki eski koşunun
kendi arasındaki farktan küçük; 5120x1440 c1 karesi (gönderimden bitişe, kullanıcının client'ı da açıkken) 20 ms -> 11 ms;
oyun başsız girip yürüdü (0 uyarı). **Doğrulanmadı:** gerçek pencerede FPS. Release client yeniden kuruldu; Docker
yığınına dokunulmadı. Sıradaki sınır büyük olasılıkla işlemci (kare başına ~2,6 ms).

**2026-12-23 (işlemci tarafı: görünmeyeni çizmemek, Client Geliştirici):** kullanıcı 208 -> 410 FPS gördü ve
"hâlâ yanlış" dedi. Açık client'ta tek çekirdek %98, ekran kartı %59: sınır işlemcide. Zamanlayıcılarla (c1, ~120 varlık):
kare başına 2,66 ms; yarısı `encoder.finish` (996 bina parçası + 213 ağaç grubu, görünmese de 3 geçişte), 0,34 ms
kapalı karakter penceresinin ve görev çubuğunun içeriği. Düzeltme: (1) görüş hacmi denetimi (`render/src/visibility.rs`,
`docs/client/render.md` "Görünürlük"); (2) bu içerikler saniyede en çok 60 kez, karakter penceresininki yalnız açıkken
hazırlanır (`GameClient::show_sheets`). Sonuç 1,27 ms. Doğrulama: clippy sıfır uyarı, `cargo test --workspace` 2039 geçti /
0 kaldı / 61 atlandı; rüzgâr ve su dondurulmuş üç `map_viewer` karesi eskisiyle piksel piksel aynı; canlıda başsız: karakter
penceresi aç / kapa / aç (0 uyarı). **Doğrulanmadı:** gerçek pencerede FPS. Release client yeniden kuruldu; Docker'a
dokunulmadı. Kalan en büyük parçalar: çizim komutları ~0,5 ms, gövde animasyonları ~0,3 ms (ekran dışındakiler de oynatılıyor).

**2026-12-23 (görünmeyen varlıklar, Client Geliştirici):** kullanıcı isteği: ekranda görünmeyen canavarların
gövdesi ve animasyonu hesaplanmıyor (`app/src/game/actor_sight.rs`, `docs/client/render.md` "Görünürlük"). c1'de 54 gövdeden
yöne göre 8-41'i işleniyor; işlemci süresi 1,28 -> 1,0 ms. Doğrulama: clippy sıfır uyarı, `cargo test --workspace` 2043 geçti /
0 kaldı / 61 atlandı; 8 kamera yönünde "hepsi" ile "elenmiş" kare FPS yazısı dışında piksel piksel aynı; canlıda başsız dövüş
(0 uyarı). **Doğrulanmadı:** gerçek pencere. Release client yeniden kuruldu; Docker'a dokunulmadı.
Haritanın tamamı zaten yüklenmiyor (c1'de karakterin çevresindeki 3 x 3 blok). **Bulgu:** yeni bloğa
geçerken yükleme oyun döngüsünde yapılıyor; ölçülen iki geçiş 99 ve 31 ms sürdü (kısa takılma). **Karar (kullanıcı, 12-23):**
bloklar arka planda yüklensin.

**2026-12-23 (harita blokları arka planda yükleniyor, Client Geliştirici):** yürürken yaklaşılan bloklar ayrı bir iş
parçacığında yükleniyor (`MapWorld::follow`, `background_loader.rs`; ayrıntı `docs/client/render.md`). Ölçüm (c1, `map_viewer`
kopyası, iki sınır geçişi, ikişer koşu): geçişteki en uzun işlemci karesi 24-46 ms -> 1,2-1,6 ms; blokların tamamlanma süresi aynı
(25-47 ms). Doğrulama: clippy sıfır uyarı, `cargo test --workspace` 2048 geçti / 0 kaldı / 61 atlandı; canlıda başsız koşuda
karakter blok sınırını yürüyerek iki yönde geçti (0 uyarı). **Gerçek pencerede (kullanıcı, 12-23):** yaklaşık 1080 FPS
(başlangıçta 208), yürürken takılma yok. Release client yeniden kuruldu; Docker'a dokunulmadı. Bu dört dilim (zemin, işlemci, varlıklar, bloklar) tek commit'tedir.

**2026-12-23 (kare hızı sınırı, Client Geliştirici, commit'lenmedi):** kullanıcı isteği: ayar dosyasında `frame-rate-limit`
(satır yoksa sınır yok); kullanıcının dosyasına 240 yazıldı. Kod: `app/src/frame_pacer.rs` (saf) ve `main.rs` `about_to_wait`;
bekleme sırasında gelen girdi hemen işlenir. Doğrulama: clippy sıfır uyarı, `cargo test --workspace` 2052 geçti / 0 kaldı / 61
atlandı; görünmez gamescope içinde giriş ekranı Wayland ve X11'de 240,0 FPS (sınırsız 1700-1860). **Doğrulanmadı:** kullanıcının
masaüstünde, oyun içinde. Release client yeniden kuruldu; Docker'a dokunulmadı. Oyun içinden değiştirmek için ayarlar penceresi
gerekir (henüz yok).

**2026-12-23 (görünüm denetimi ve uzak nesneler, Client Geliştirici, commit'lenmedi):** kullanıcı isteği: karakter shader'ları
bozuk, nesneler özgünden donuk duruyor; uzaktakiler düşük kalitede çizilsin. Çalışan özgün client'la yan yana bakılarak bulunan
ve düzeltilenler: yinelenen dosyalarda yanlış paketin seçilmesi, shader'ın dokudan türettiği kabartmanın olmaması, kuşağın
çizilmemesi, haritadaki efektlerin oynamaması, binaların uzakta basit modele geçmemesi. Ayrıntı `docs/client/game.md` ("Işık ve ton",
"Kuşak", "Uzaktaki nesneler", "Haritadaki efektler") ve `docs/client/formats.md` ("Aynı dosya birden çok pakette").
Karakter ve canavarlara basit model **eklenmedi**: ölçüldü, 100 kişilik kalabalıkta bile kazanç yok. Ölçüm (c1, 1920x1080, görünmez
gamescope): bütün bu eklerle 932 FPS; kabartmasız 938, haritadaki efektler olmadan 937. Doğrulama: clippy sıfır uyarı; `cargo test
--workspace` 2060 geçti / **1 kaldı** / 61 atlandı; başsız ekran görüntüleri. **Kırık test düzeltildi (Tool
Developer, 2026-12-23, commit'lenmedi):** `hyunasf-tools` `bitknit_and_64_bit_models_are_read`; örnek dosyası `item/weapon/07000.gr2`
artık özgündeki gibi `yw_etc`'den geliyor ve o kopya BitKnit değil. Yeni örnek `item/weapon/wicked snake/sword.gr2`: BitKnit2 bölümü
taşıyor ve tek pakette (`patch_season_1`) olduğu için paket sırasından etkilenmez. `docs/setup/tools.md` ile `pack list` / `pack info`
açıklamaları yeni sıraya göre düzeltildi. Clippy sıfır uyarı, `cargo test -p hyunasf-tools -p hyunasf-toolkit` 0 kaldı (bütün workspace testi
yeniden koşulmadı); release araç ikilileri yeniden kuruldu. **Doğrulanmadı:** gerçek pencerede görünüm ve FPS; c1 dışındaki
haritalarda görünüm. Release client yeniden kuruldu; Docker'a dokunulmadı. **Bulgular (karar kullanıcının):** ağaç geometrisi özgün DLL
çıktısı değil, yeniden kurulmuş (taçlar daha küçük); karakter kenarında özgünde de olan beyaz tırtık; çim, bulut ve su yansıması yok;
efektlerin mesh öğeleri yok; özgün (Wine) client bugünkü sunucuya bağlanınca "Unknown packet header: 240" ile kopuyor (eşya
paketinin boyu `apply_random` ile değişti).

**2026-12-23 (F4.23a durum etkileri, kart #20, Files Geliştirici, commit'lenmedi):** oyuncunun vuruşu ve becerileri canavarı artık
zehirliyor, kanatıyor, yakıyor, yavaşlatıyor ve (beceriyle de) sersemletiyor. Kurallar ve taşınmayanlar `docs/game/phase4-game-service.md`
F4.23a. Doğrulama: clippy sıfır uyarı, `cargo test --workspace` 2079 geçti / 0 kaldı / 61 atlandı; canlıda zehir ve yavaşlatma özgün sayılarla
görüldü. Docker yığını (`channel-1`) yeniden kuruldu; release client değişmedi. **Doğrulanmadı:** canlıda kanama, yanma, beceriyle verilen
etkiler, etkinin öldürmesi; özgün client. **Bulgular (karar kullanıcının):** (1) Rust client karakterlerin üstünde yalnız GM işaretini çiziyor
(`game_scene.rs` `AFFECT_EFFECTS`), zehir sayısını da ayırmıyor (`passing_effects.rs`): zehir bulutu, alev, yavaşlama ve sersemleme yıldızları
görünmüyor, efektler pakette hazır (client işi); (2) öldüren vuruşun fazlası Rust'ta tecrübe payına tam yazılıyor, özgün kalan
canla sınırlıyor (`population.rs` `hit`): birlikte kesilen canavarda son vuran fazla pay alabilir.

**2026-12-23 (F4.23b ok hasarı ve ok becerileri, kart #21, Files Geliştirici, commit'lenmedi):** sunucuda ninja yayla düz ok atabiliyor;
46 / 47 / 48 / 50 / 51 becerileri ok hasarı veriyor (50 ve 51 zehirliyor). Kurallar, bilinçli farklar ve taşınmayanlar
`docs/game/phase4-game-service.md` F4.23b. Doğrulama: clippy sıfır uyarı, `cargo test --workspace` 2097 geçti / 0 kaldı / 61 atlandı;
canlıda düz ok ve mesafeyle düşen hasar görüldü. Docker yığını (`channel-1`) yeniden kuruldu; release client değişmedi. Test hesabının 2
numaralı yuvasına ninja eklendi (`OkTesti`). **Doğrulanmadı:** canlıda ok becerileri, SP bedeli, sadak; özgün client. **Bulgular (karar
kullanıcının):** (1) Rust client düz ok atmıyor: yaylı ninja orada düz saldırıyla vuramaz. Karar
(kullanıcı, 2026-12-23): Client Geliştirici'ye devredildi; (2) özgünde savunma efsunu okçunun kendi hasarını düşürüyordu. Karar (kullanıcı,
2026-12-23): düzeltildi, kurbanın kendi efsunu sayılıyor.

**2026-12-23 (yay ve uçan oklar, F4.23b'nin client kısmı, Client Geliştirici, commit'lenmedi):** yaylı ninja Rust client'ta düz ok atıyor:
menzile (24 m) kadar yürür, durur, atar; ok yoksa, hedef yoksa ya da güvenli bölgedeyse neden sohbette yazar. Oklar (kendi ve çevredekilerin)
gövdesi, izi ve patlamasıyla çiziliyor; bunun için `.mde` okuyucusu, efekt mesh çizimi ve uçuş hareketi yazıldı. 46 / 47 / 48 / 50'nin yalnız
`CG_SHOOT`, 51'in yalnız `CG_ATTACK` ile bildirildiği paket verisiyle sınandı. Ayrıntı `docs/client/game.md` "Yay ve ok", "Uçan nesneler".
Doğrulama: clippy sıfır uyarı, `cargo test --workspace` 2130 geçti / 0 kaldı / 61 atlandı; yedi kural bilerek bozuldu, yedisinde de test kırmızıya döndü; canlıda (test hesabı, başsız) 24 m'den dört atışta
dört hasar, oksuz / hedefsiz / güvenli bölgede ret, `Boşluk` ile atış ve havadaki ok görüntüde görüldü. Release client yeniden kuruldu;
sunucuya dokunulmadı. **Doğrulanmadı:** gerçek pencere; başka oyuncunun okunun ekranda görünüşü (paketin ikinci client'a ulaştığı testte);
canlıda ok becerileri, sadak, binekte yay, erkek ninja, hançer grubunun SP bedeli; özgün client ile yan yana. **Bulgular (karar
kullanıcının):** (1) sunucu nişanın hedefini yalnız canavar / NPC'ler arasında arıyor (`Population::position_of`): oyuncuya atılan ok yere atılmış
sayılır, oyuncuya saldırı eklenirken düzelmeli; (2) 46 özgünde hareketini döndürüp birden çok ok atar, burada tek; (3) özgün, ok becerilerinin
menziline yay menzili puanını da ekler, client'ın beceri menzili eklemiyor; (4) mesh çizimi hazır: haritadaki efektlerin (su çarkı, ışınlanma
kapısı) ve uçan ışığın (`GC_CREATE_FLY`) önüne geçen büyük iş kalmadı.

**2026-12-23 (art arda ok, uçan ışık, efekt mesh'leri, Client Geliştirici, commit'lenmedi):** kullanıcının onayladığı üç iş. (1) 46 numaralı
beceri art arda ok atıyor (seviyeye göre 2'den başlar, seviye 20'de 5); hareketi döngülü öbür beceriler de artık özgündeki kadar sürüyor.
**Menzil yarısı yapılmadı:** yay menzili puanını sunucu beceride saymıyor, client'ta eklemek SP'yi boşa harcatırdı. (2) `GC_CREATE_FLY`: çalınan
can / mananın ışığı canavardan karaktere uçuyor. (3) efektlerin mesh parçaları çiziliyor (su çarkı, ışınlanma kapısı, fener). Ayrıntı
`docs/client/game.md` "Yay ve ok", "Uçan nesneler", "Haritadaki efektler". Doğrulama: clippy sıfır uyarı, `cargo test --workspace` 2144 geçti /
0 kaldı / 61 atlandı; dokuz kural bilerek bozuldu, dokuzunda da test kırmızıya döndü; harita görüntüleri eski / yeni yan yana; kare hızı
mesh'lerle değişmiyor (c1'de üç yer). Art arda ok ve ışık canlı sunucuda, ama 46'yı öğrenilmiş sayan ve her hasarda ışık uçuran
**geçici bir kopyayla** görüldü; gerçek `GC_CREATE_FLY` paketi entegrasyon testinde. Release client yeniden kuruldu; sunucuya dokunulmadı.
**Doğrulanmadı:** gerçek pencere; 46'yı gerçekten öğrenmiş karakter; başka oyuncunun art arda okları; canlıda gerçek can çalma; kameraya dönen
mesh türleri (yalnız birim test); özgün client ile yan yana. **Bulgular (karar kullanıcının):** (1) ok becerilerine yay menzili puanı:
önce sunucu (`connection.rs` `hit_with_skill`), sonra client; (2) efektlerin ışık öğeleri çizilmiyor; (3) `phase4-game-service.md` F4.23b'deki
"Rust client düz ok atmıyor" satırı eskidi (belge Files Geliştirici'nin). Yukarıdaki paragrafın 2, 3 ve 4 numaralı bulguları böylece kapandı ya da
buraya taşındı.

**2026-12-23 (U9 ejderha taşı ve arındırma, client kısmı, Client Geliştirici, commit'lenmedi):** kullanıcı isteği: simya baştan sona
taşınıyor. Client bitti: taş penceresi (`O`, `Ctrl + O`), takma / çıkarma sorusu, deste etkinleştirme, arındırma penceresi (sınıf, saflık,
seviye, otomatik), paketler 205 / 209 ve etki 126 / 127. Ayrıntı `docs/client/ui.md` "Ejderha taşı ve arındırma". **Sunucu tarafı yok**, Files
Geliştirici'ye devredildi; klasik ekranlar Tool Developer'a, `neo` / `obsidian` Arayüz Tasarımcısı'na. Doğrulama: clippy sıfır uyarı;
`cargo test --workspace` 2171 geçti / **1 kaldı** / 61 atlandı. Kalan test `every_theme_of_the_repository_keeps_every_screen_contract`: üç
temada iki ekran eksik, dosyalar gelince yeşile döner. Başsız canlı koşu: boş taş penceresi iki temada açıldı. Release client yeniden kuruldu;
yığına dokunulmadı. **Doğrulanmadı:** sunucuyla uçtan uca hiçbir simya işlemi, canlıda dolu pencere, gerçek pencere, özgün client ile yan
yana. **Bulgu:** özgünde ehliyet şartı kapalı derlenmiş (`ENABLE_NO_DSS_QUALIFICATION`), quest betikleri yine de `ds.is_qualified` soruyor.

**2026-12-23 (U9 `neo` ve `obsidian` ekranları, Arayüz Tasarımcısı, commit'lenmedi):** iki tema `dragon-soul` ve `dragon-soul-refine`
ekranlarının kendi dosyalarını aldı; `modern`de iki pencere, özel envanterin üstüne açılmasın diye sola alındı. Ayrıntı
`docs/client/ui.md` "Ejderha taşı ve arındırma". Yukarıdaki paragrafta kırmızı olan tema x ekran testi yeşile döndü (`classic` dosyaları
da gelmişti). Doğrulama: `cargo test -p hyunasf-app --lib screens` 112 geçti; önizleme 1x / 1,5x / 2x; başsız canlı koşuda boş taş
penceresi, 0 uyarı. Rust kodu değişmedi, ikili yeniden kurulmadı (temalar derlenmez). **Doğrulanmadı:** soluk taş görünümü (önizleme
aracında kelimesi yok), canlıda arındırma ve dolu pencere, gerçek pencerede fare. **Bulgu:** `neo` ve `obsidian`ın envanter, özel
envanter ve görev çubuğu ipuçlarında `random-bonus` ve `game-master-*` satır şablonları **yok** (`modern`de var; renkleri artık
`common.css`te hazır); eklenmesi ayrı bir küçük iş.

**2026-12-23 (U9 `classic` ekranları, Tool Developer, commit'lenmedi):** `dragon-soul` ve `dragon-soul-refine` klasik temaya üretildi
(`hyunasf-tools classic-theme`; dört dosya `themes/classic/` altında, elle düzenlenmez). Üretici aynı adlı iki betikten yanlışını
alıyordu; ad tablosuna `source` anahtarı geldi (`docs/setup/tools.md` "`classic-theme`"). Öbür ekranlar ve `common.css` bayt bayt aynı
kaldı. Klasiğe özgü seçimler: `docs/client/ui.md` "Ejderha taşı ve arındırma". Doğrulama: clippy sıfır uyarı; `cargo test --workspace`
2173 geçti / 0 kaldı / 61 atlandı (tema x ekran testi dahil); üretilen dosyalar `classic_theme_real_data` ile depodakilere eşit; önizleme
1x / 2x (seçili tür, sınıf, deste, etkin düğme, işaretli taş, kilitli hücreler), 0 uyarı. Release `hyunasf-tools` ve `hyunasf-toolkit`
yeniden kuruldu; client temayı klasörden okur. **Doğrulanmadı:** canlıda klasik temada açma, soluk taşın kırmızı örtüsü (önizlemenin
kelimesi yok), gerçek pencere, özgün client ile yan yana. **Açık:** klasik ipuçlarında `random-bonus` ve `game-master-*` satırları hâlâ
renksiz (AR5 / U8i istekleri, beş ekran birlikte yapılmalı).

**2026-12-23 (F4.24 ejderha taşı ve simya, sunucu kısmı, Files Geliştirici, commit'lenmedi):** taş takma, iki deste, süre, üç arındırma,
çıkarıcılar, süre doldurma, 71097, `ds.*` quest fonksiyonları ve `/ds_list`. Çalışan deste veritabanında saklanır. Ayrıntı
`docs/game/phase4-game-service.md` F4.24. Doğrulama: clippy sıfır uyarı; `cargo test --workspace` 2204 geçti / 0 kaldı / 61 atlandı;
canlıda geçici botla takma, deste, simyacı, üç arındırma, kalp çıkarma, süre düşmesi ve db yeniden başlayınca geri yükleme; başsız client'ta
pencere. Yığın yeniden kuruldu; release client'ı ilgilendiren kod değişmedi. **Doğrulanmadı:** canlıda süre doldurma / çıkarıcı / 71097,
süresi biten taş, simyacı dükkânı, pencereden fareyle arındırma, özgün client. **Bulgular (karar kullanıcının):** (1) taşlardaki
`MAX_HP_PCT` / `MAX_SP_PCT` sayılmıyor (F4.17b kararına bağlı), sınıfa karşı saldırı / direnç de (PvP yok); (2) arındırmada taşın süresi tama
döner (özgün, korundu); (3) `tests/in-game/archery.rs` test listesinde (`tests/Cargo.toml`) yoktu, liste yeniden üretilince eklendi.

**2026-12-23 (F4.17b azami can / SP yüzdesi, Files Geliştirici, commit'lenmedi):** kullanıcı kararı "orijinalde nasılsa öyle": eşya ve
ejderha taşlarındaki `MAX_HP_PCT` / `MAX_SP_PCT` artık sayılıyor, iksirlerle ortak sınır 3500 can / 800 SP; yüzde yalnız çıplak tabandan
hesaplanır (iksirler de düzeldi). Aynı kararla ejderha taşı ehliyeti istenmiyor (kod değişmedi). Ayrıntı
`docs/game/phase4-game-service.md` F4.17b. Doğrulama: clippy sıfır uyarı; `cargo test --workspace` 2205 geçti / 0 kaldı / 61 atlandı;
canlıda geçici botla 45146 saç kostümü: 985 -> 1083 can, 400 -> 440 SP, çıkarınca eski hâli. Docker yığını yeniden kuruldu; client kodu
değişmedi. **Doğrulanmadı:** canlıda yüzdeli ejderha taşı, iksir ve sınıra ulaşan karakter (sınır birim testinde), client penceresi.


**2026-12-23 (F4.17e can / SP oranı, Files Geliştirici, commit'lenmedi):** can / SP bonuslu eşya takınca o anki can ve SP de özgündeki
gibi aynı oranda büyür, çıkınca küçülür (kullanıcı onayı); girişte kayıtlı değer gelir. Eşya değiştirirken client'a gitmeyen puanlar da
düzeldi. Ayrıntı `docs/game/phase4-game-service.md` F4.17e. Doğrulama: clippy sıfır uyarı; `cargo test --workspace` 2210 geçti / 0 kaldı /
61 atlandı; altı kural bozulunca ilgili test kırmızıya döndü; canlıda geçici botla takma 985/985 -> 1083/1083 can, 400/400 -> 440/440 SP,
yeniden giriş aynı değerler, çıkarma 985/985. Docker yığını yeniden kuruldu; client kodu değişmedi. **Doğrulanmadı:** canlıda yaralı
karakterle takma, ejderha taşı destesi, client penceresi. **Bulgu (karar kullanıcının):** özgün her girişte can ve SP'yi tamamen
doldurur; bizde kayıtlı değer gelir.

**2026-12-23 (çimen, rüzgâr ve hareket geçişleri, Client Geliştirici, commit'lenmedi):** kullanıcı "animasyonlar ve çimen özgünden biraz
farklı duruyor" dedi. (1) Özgünün hiç taşınmamış çimen katmanı eklendi; (2) ağaç rüzgârı dağıtılan ayara çıkarıldı (0,4 -> 1,4); (3)
bekleme varyantları, yumuşak geçişler ve özgündeki geçiş süreleri geldi. Ayrıntı: `docs/client/game.md` "Çimen", "Ağaçlar", "Hareket
geçişleri". Doğrulama: clippy sıfır uyarı, `cargo test --workspace` yeşil (veritabanı testleri atlandı; SQL'e dokunulmadı), çimen
`map_viewer` ile `map_n_threeway` görüntüsünde, c1'de başsız oyun koşusu 0 uyarı. Release client yeniden kuruldu, yığına
dokunulmadı. **Doğrulanmadı:** gerçek pencerede hareketin akışı ve rüzgâr, özgün client ile yan yana karşılaştırma, oyun içinde
`map_n_threeway` / `wasteland`. **Bulgular (karar kullanıcının):** bugünkü harita paketinde a1 / b1 / c1'in çimen işaretleri yok, bu yüzden
köylerde çimen çıkmaz (özgünde de kaynak koda göre çıkmaz); çimen dokulu zemine kendimiz çimen ekleyelim mi. `GC_DAMAGE_INFO` vuranı
taşımadığı için arkadan vurulma ve yere düşme hareketleri yapılamadı.

**2026-12-23 (U10 wiki penceresi, Client Geliştirici, commit'lenmedi):** envanterdeki wiki düğmesi çalışıyor (modern temaya da
eklendi) ve "Kısayol Tuşları" sayfalı bir pencere açıyor; ayrıntı `docs/client/ui.md` "Wiki penceresi". Doğrulama: clippy sıfır
uyarı, `cargo test --workspace` 2228 geçti, 1 kırmızı: `every_theme_of_the_repository_keeps_every_screen_contract` (`neo` ve
`obsidian` temalarında `wiki` ekranı yok; Arayüz Tasarımcısı'na devredildi), iki temada başsız canlı koşu 0 uyarı. Release
client yeniden kuruldu, yığına dokunulmadı. **Doğrulanmadı:** gerçek pencerede. **Karar (kullanıcı, 2026-12-23):**
ekrandaki ipucu satırı kalktı (aşağıda). **Karar bekliyor:** listede olmayan tuşlar (`Q` / `E`, `Ctrl + G`, `Shift + 1-4`, `Shift` + tık, ölünce `R` / `T`) eklensin mi.

**2026-12-23 (U10 neo ve obsidian, Arayüz Tasarımcısı, commit'lenmedi):** iki temaya `wiki` ekranı ve envanterdeki wiki düğmesi
eklendi; yukarıdaki kırmızı sözleşme testi artık yeşil. Ayrıntı `docs/client/ui.md` "Wiki penceresi". Doğrulama:
`cargo test -p hyunasf-app --lib` 502 geçti (bütün workspace yeniden koşulmadı, Rust kodu değişmedi), önizleme 1x / 1,5x / 2x 0
uyarı, başsız canlı koşuda iki temada `wiki: açık` ve yeniden `kapalı`. Tema dosyaları derlenmediği için ikili yeniden
kurulmadı. **Doğrulanmadı:** gerçek pencerede; kaydırma çubuğunu fareyle sürüklemek.

**2026-12-23 (U10 liste kırpma ve ipucu satırı, Client Geliştirici, commit'lenmedi):** kullanıcı gerçek pencerede wiki penceresini
sürükleyince satırların kesildiğini bildirdi. Neden: `ScreenView::set_offset` parçaların dikdörtgenlerini kaydırıyor, liste
satırlarının kesildiği kutuları (`clips`) eski yerinde bırakıyordu; listesi olan her sürüklenebilir pencereyi, bütün temalarda
etkiliyordu. Kutular artık birlikte kayıyor; test: `rows_of_a_dragged_screen_are_cut_off_where_the_list_is_now` (düzeltmeden önce
kırmızıydı). Kullanıcı kararıyla sol üstteki kısayol ipucu satırı da kalktı (`hint_line`), öbür durum satırları duruyor.
Doğrulama: clippy sıfır uyarı, `cargo test --workspace` 2229 geçti, 0 kırmızı (61 atlandı); modern temada başsız canlı koşuda satır
yok, wiki penceresi `--input` ile sürüklenirken 15 satırın hepsi tam, 0 uyarı. Release client yeniden kuruldu, yığına dokunulmadı.
**Doğrulanmadı:** gerçek pencerede; öbür temalarda ve görev listesinde canlı sürükleme.

**2026-12-23 (F4.25 evcil hayvan ve kış setleri, Files Geliştirici, commit'lenmedi):** kullanıcının indirdiği Kutup Işığı / Kristal
Melek / Altın Yılbaşı setleri oyuna eklendi (33 eşya, 3 binek, 3 hayvan; iki yeni client paketi). **Karar (kullanıcı, 12-23):** setin
gerektirdiği ama bizde olmayan sistemler ilk sıraya alınır; eksik olan evcil hayvandı ve yazıldı (çağırma, takip, efsun, girişte
dönüş). Ayrıntı ve eşya numaraları `docs/game/phase4-game-service.md` F4.25. Doğrulama: clippy sıfır uyarı, `cargo test --workspace` 2243
geçti; başsız canlı koşuda üç tema da göründü, hayvan takip etti ve yeniden girişte geldi. `channel-1` yığını yeniden kuruldu.
**Doğrulanmadı:** öbür sınıflar ve silahlar canlıda, özgün (Wine) client. **Bulgular (karar kullanıcının):** set bir mağazadan alınma,
depo herkese açık: commit'ten önce yayınlama hakkı; eşyaların nereden elde edileceği (şimdi yalnız `/item`) ve efsunları; büyüyen
hayvan sistemi. Paketlerin kaynak klasörü yalnız `build/tmp/aurora-angel-set` altındadır, kalıcı üretici yok.

**2026-12-23 (kış setlerinin client görselleri, Client Geliştirici, commit'lenmedi):** silah kostümleri `shining.txt`'teki efektle
parlıyor (hançerde iki el), hayvan belirirken efekti oynuyor (`GC_SPECIFIC_EFFECT`), hayvan yavaş giderken koşmak yerine yürüyor
(`GC_WALK_MODE`). Ayrıntı `docs/client/game.md` "Silah kostümü parıltısı", "Bir kez oynayan efektler", "Hareket geçişleri".
Doğrulama: clippy sıfır uyarı, `cargo test --workspace` 2253 geçti, 0 kırmızı (61 atlandı); kurallar bilerek bozulunca testler kırıldı.
Canlıda (test hesabı, sura, kılıç) parıltı ve belirme efekti görüldü. Dört sınıfın iki cinsiyeti, her sınıfın kullandığı bütün silah
türleriyle ve üç hayvan, gerçek sahneye sunucu paketi biçiminde veri verilerek başsız çizildi: eksik model ya da doku yok. Release
client yeniden kuruldu, yığına dokunulmadı. **Doğrulanmadı:** gerçek pencere; öbür sınıflar gerçek sunucu bağlantısıyla (hesabın öbür
karakterleri GM değil, eşya alamıyor); hayvanın yürüyüşünün akıcılığı (yalnız tek kare ve testler). **Bulgular:** (1) sunucu, hayvanı
sonradan gören oyuncuya ve hayvan sahibinin yanında yeniden belirince yürüme modunu yollamıyor; o client hayvanı mod bir daha
değişene kadar koşar gösterir (özgünü `CHARACTER::EncodeInsertPacket`). **Düzeltildi (2026-12-23, bir sonraki paragraf).** (2) Binek ve hayvanların
kendi efektleri (`.msm` `AttachingData` tür 2: fener, kanat, pati, taç) client'ta hiçbir ırk için çizilmiyor; önerilen sonraki dilim.

**2026-12-23 (F4.25 eki, hayvanın yürüme modu, Files Geliştirici, commit'lenmedi):** yürüme modundaki hayvanın görünüş paketi artık
`GC_WALK_MODE` ile bitiyor; hayvanı sonradan gören oyuncu ve yeniden belirmeyi gören herkes modu hayvanla birlikte öğreniyor. Ayrıntı
`docs/game/phase4-game-service.md` "F4.25". Doğrulama: clippy sıfır uyarı, `cargo test --workspace` 2255 geçti, 0 kırmızı (61 atlandı);
iki yeni birim testi ve uçtan uca hayvan testine eklenen "sonradan giren oyuncu" adımı, kural bozulunca kırıldı. Yığın yeni
imajla yeniden başlatıldı (beş servis de aynı imaj kimliğinde), test hesabı başsız client ile oyuna girdi. **Doğrulanmadı:** hayvanın
yürüme modu canlı sunucuda (iki gerçek client ister), özgün (Wine) client.

**2026-12-23 (F4.21a-2, inince binek takılı kalır, Files Geliştirici, commit'lenmedi):** **karar (kullanıcı, 12-23):** binekten inince
kostüm hücreden çıkmıyor, hayvan oyuncunun etrafında dolaşıyor; `/ride` (Ctrl+G) ona yeniden bindiriyor. Orijinalde kostüm çantaya
döner, yanda yürüyen yalnız ahırdaki attır; dolaşma kuralları ondan alındı. Evcil hayvanın takip kodu `companions.rs`'e ayrıldı, ikisi de
onu kullanıyor. Ayrıntı `docs/game/phase4-game-service.md` "F4.21a-2". Doğrulama: clippy sıfır uyarı, `cargo test --workspace` 2265
geçti, 0 kırmızı (61 atlandı); canlıda başsız client ile binme, inme (eşya 21. hücrede kaldı), inmiş hâlde yeniden giriş, koşunca
takip, yeniden binme. `channel-1` yığını yeniden kuruldu; client kodu değişmedi. **Doğrulanmadı:** gerçek pencere (yürüyüşün akıcılığı),
canlıda ikinci oyuncunun gözünden ve ölümde, haritalar arası ışınlanma, özgün (Wine) client. **Bulgu:** çok büyük bineklerde
(gergedan 32003) hayvan iner inmez oyuncunun üstünde belirip kamerayı kapatabiliyor (orijinal atın belirme mesafesi, en çok 1 m).

**2026-12-24 (binek beklerken yere batıyor: inceleme, Files Geliştirici, kod değişmedi):** kullanıcı bildirdi (Kristal Melek bineği, mob 20601).
**Neden client'ta:** `src/shared/assets/src/formats/granny/animation.rs` `Curve::sample` 2. ve 3. derece eğrileri B-spline yerine
kontrol noktaları arasında düz çizgi sayıyor (`docs/client/formats.md` "Ara değer hesabı", bilinen varsayım). Eğrinin başındaki tekrarlı
düğümler (0, 0, 0, 1.77 ...) yüzünden hareket başlarken kemikler zıplıyor. 20601 `wait1.gr2`: gövde ilk anda 12 cm, 0,3 sn'de 24 cm
batıyor. Çizilebilen 135 bineğin 55'inde bekleme başlarken en az bir kemik 5 cm+ zıplıyor (B-spline ile 0); gövdesi 5 cm+ zıplayan 7,
10 cm+ yalnız 20601. **Denenen çözüm** (geçici programda, depoda değil): d. derece için i-d..i kontrolleri, uç düğümler tekrarlı,
quaternion'lar aynı işarete çevrilip sonuç normalize. Zıplama gidiyor; 20601'in `wait1`'inde yumuşak 16 cm'lik batma kalıyor (ayaklar
gövdeyle birlikte iniyor; dosyanın kendisinden görünüyor, `granny2.dll` ile karşılaştırılmadı). **Karar (kullanıcı, 12-24):** eğri
okuyucusu düzeltilsin (bütün karakter ve canavar hareketlerini etkiler); 20601'in `wait1`'i kapatılsın, hep `wait` oynasın. İkisi de
Client Geliştirici'ye devredildi.

**2026-12-24 (binek beklemesi: B-spline eğrileri ve 20601'in `wait1`'i, Client Geliştirici, commit'lenmedi):** yukarıdaki iki karar uygulandı.
`Curve::sample` derece 2 / 3 eğrileri B-spline olarak hesaplıyor; `hyunasf_costumes` paketinde 20601'in `motlist.txt`'i yalnız
`wait` (pay 100) içeriyor. Ayrıntı `docs/client/formats.md` "Ara değer hesabı", `docs/client/game.md` "Binekler". **Özgünle karşılaştırıldı:**
`granny2.dll` penceresiz Wine'da çalıştırıldı, 122 dosyada derece 2 / 3 aynı çıktı; `wait1`'in 16 cm'lik batması özgünde de var. İncelemedeki
"quaternion'lar aynı işarete çevrilir" adımı özgünde yok, uygulanmadı. **Paket:** kaynak depodakiyle aynıydı (367 dosya), yeniden
paketlenince yalnız `motlist.txt` değişti; eski paket `build/tmp/mount-wait-pack/backup/`. **Doğrulama:** clippy sıfır uyarı, `cargo test
--workspace` 2270 geçti, 0 kırmızı (61 atlandı); yeni testler eski hesapla kırılıyor. Poz hesabının süresi değişmedi (gövde başına
2,5-5 µs). Başsız: 20601 canlıda altı ayrı anda, eyer hep 169-170 cm'de; savaşçı koşu / kombo / beceri, kurt saldırısı, yaban domuzu
beklemesi görüntüleyicide. Release client yeniden kuruldu; yığına dokunulmadı. **Doğrulanmadı:** gerçek pencerede akıcılık; öbür
ırkların ve canavarların hareketleri gözle. Döngü dikişi ayrı iş oldu (aşağıda).

**2026-12-24 (döngü dikişi, Client Geliştirici, commit'lenmedi):** karar (kullanıcı, 12-24): özgün gibi olsun. Başa saran hareketlerde (bekleme,
yürüme, koşma) eğrinin iki ucu birbirini biçimlendiriyor; tek sefer oynayanlar (saldırı, beceri) değişmedi. Ayrıntı `docs/client/formats.md`
"Döngü dikişi"; kod `Animation::sample_looping_skeleton`, `AnimationPlayback::sample`. **Doğrulama:** özgün `granny2.dll` ile 12 hareketin iki turu
(145.888 kemik pozu) aynı; clippy sıfır uyarı, `cargo test --workspace` 2275 geçti, 0 kırmızı (61 atlandı); kurallar bilerek bozulunca testler kırıldı. İki eski testin yapay hareketi döngüye uygun değildi
(sonu başına dönmüyordu), kapalı hâle getirildi; beklenen değerler aynı. Poz hesabı gövde başına 2,7-5,2 µs. Release client yeniden
kuruldu; yığına dokunulmadı. **Doğrulanmadı:** gerçek pencerede akıcılık.

**2026-12-24 (F4.21a-3, yanda yürüyen binek askeri at gibi yürüyor, Files Geliştirici, commit'lenmedi):** **karar (kullanıcı, 12-24):** yürüyüş
evcil hayvandan değil attan alınsın. Binek yoldayken yön değiştirmiyor, varınca 1-3 saniye dinleniyor, yürüyen sahibinin gideceği yere
koşuyor, 7 m'nin altında kipini koruyor ve her seferinde sahibinin başka yanında duruyor. Evcil hayvan değişmedi. Ayrıntı
`docs/game/phase4-game-service.md` "F4.21a-3". Doğrulama: clippy sıfır uyarı, `cargo test --workspace` 2287 geçti, 0 kırmızı (61 atlandı);
18 kural bozulunca testler kırıldı; canlıda geçici botla paket kaydı ve başsız client ile binme, inme, koşu, durma. `channel-1` yığını
yeniden kuruldu; client kodu değişmedi. **Doğrulanmadı:** gerçek pencerede akıcılık, ikinci oyuncunun gözünden, haritalar arası ışınlanma,
özgün (Wine) client. **Bulgu:** dinlenme yüzünden uzun koşuda hayvan 20 m'den fazla geride kalabiliyor (canlıda 23,6 m); özgün kuralın sonucu.

**2026-12-24 (F4.21a-2 düzeltmesi, inince hayvanın yönü, Files Geliştirici, commit'lenmedi):** kullanıcı bildirdi: binip inerken yön
rastgele. Karakterin yönü denemelerde korunuyordu; rastgele bakan, inince yanda beliren hayvandı. Artık binicisinin baktığı yöne bakarak
beliriyor ve ilk gezintisine 5-12 saniye sonra çıkıyor (özgünde yarım saniye; o zaman hemen başka yöne dönüyordu). Ayrıntı
`docs/game/phase4-game-service.md` "F4.21a-2". Doğrulama: clippy sıfır uyarı, `cargo test --workspace` 2290 geçti, 0
kırmızı (61 atlandı); üç yeni test eski kuralla kırılıyor; canlıda başsız client ile üç yönde inildi, 1,5 sn sonra hayvan hâlâ karakterle aynı yöne bakıyordu. `channel-1` yığını yeniden kuruldu; client kodu değişmedi. Bineğin yerinde
solup karakterin altında belirmesi (özgün: 0,5 sn belirme, ~0,67 sn solma) Client Geliştirici'ye devredildi. **Doğrulanmadı:** gerçek
pencere, özgün (Wine) client.

**2026-12-24 (belirme ve kaybolma geçişi, Client Geliştirici, commit'lenmedi):** kullanıcı bildirdi: binince yandaki hayvan karakterin altına
ışınlanmış gibi duruyor. Artık bütün varlıklar özgündeki gibi 0,5 saniyede belirip ~0,67 saniyede soluyor; binerken yandaki hayvan yerinde
solar, binici ile binek birlikte belirir. Ayrıntı `docs/client/game.md` "Belirme ve kaybolma", `docs/client/render.md` "Saydamlaşan gövdeler".
Doğrulama: clippy sıfır uyarı, `cargo test --workspace` 2296 geçti, 0 kırmızı (61 atlandı); çizim kuralları bilerek bozulunca test kırıldı;
canlıda başsız client ile binme ve inmenin geçiş ortası karelerine bakıldı. Release client yeniden kuruldu; yığına dokunulmadı.
**Doğrulanmadı:** gerçek pencerede akıcılık, başka oyuncunun binmesi, aynı `vid` ile yeniden belirme, gelinlik, kare hızına etkisi (ölçülmedi).

**2026-12-24 (23-24 Aralık işleri commit'lendi, kış setlerinin verisi hariç):** yukarıda "commit'lenmedi" yazan F4.17b'den belirme geçişine kadar
bütün 23-24 Aralık işleri tek commit'tedir. **Commit'lenmeyen, yalnız yerelde duran:** satın alınmış kış setlerinin verisi, yayınlama hakkı kararı beklediği
için (F4.25): `data/client/pack/hyunasf_costume*`, `Index`, `data/server/proto/*` (39 satır), `data/server/game/monster/ivan_ch2026_*` ve
satır sayılarını sabitleyen `tests/modules/proto/real_data.rs`. Bunlar birlikte commit'lenir ya da birlikte bekler; silme, geri alma. Set
paketine bakan iki test, paket yoksa atlanıyor. Doğrulama: clippy sıfır uyarı; `cargo test --workspace` hem çalışma ağacında hem set verisi
olmayan ayrı bir kopyada yeşil (kopyada tek kırmızı, atlanması eklenen testti; düzeltince o crate yeniden koşuldu).

**2026-12-24 (kış setlerinin verisi commit'lendi):** **karar (kullanıcı, 12-24):** setlerin yayınlama hakkı var, depoya girdi. Yukarıdaki
paragrafın "yalnız yerelde duran" listesi böylece kapandı; setlerin elde edilişi ve efsunları hâlâ karar bekliyor.

**2026-12-24 (F4.26 etkilerin kaydı, SP bedeli ve ölüm, kart #22, Files Geliştirici, commit'lendi):** buff, iksir ve özüt etkileri artık
çıkışta kaybolmuyor: girişte kaldıkları süreyle dönüyor. 63, 79 ve 174 çalışırken saniyede bir SP alıyor, SP bitince kapanıyor. Ölünce
buff'lar gidiyor, iksirler kalıyor (üçü de özgündeki gibi). Ayrıntı `docs/game/phase4-game-service.md` F4.26. Doğrulama: clippy sıfır uyarı;
`cargo test --workspace` 2310 geçti / 0 kaldı / 61 atlandı, yalnız `hyunasf-tools` belge testi derlenmedi (Tool Developer aynı anda `management`
modüllerini yazıyordu); dokuz kural bozuldu, dokuzu yakalandı; canlıda geçici botla SP düşümü, SP bitince kapanma, yeniden girişte dönüş, elle
kaldırma. `channel-1` yığını yeniden kuruldu: imaj, o yarım iş yüzünden "son commit + bu dilim" kopyasından derlendi. Client kodu değişmedi.
**Doğrulanmadı:** canlıda ölüm, özüt ve ışınlanma (testte var), gerçek pencere, özgün (Wine) client. **Bulgu:** 63'ün ikinci bonusu SP
bitince de sürüyor (özgün, korundu).

**2026-12-24 (yeni log veritabanı `hyn_log`, DB Admin):** **karar (kullanıcı, 12-24):** sunucu olayları ayrı, yeni bir log
veritabanına. Şema kuruldu: `game_event` (oyun olayları), `chat_message` (sohbet), `management_action` (yönetim aracı); `hyn_game` yalnız
ekler, `hyn_read` yalnız okur. Betikler `src/db/scripts/mariadb/log/`; kolonlar, olay kodları ve uygulamadan beklenenler `KURULUM.md` 6.1,
çalışan sunucuya silmeden kurma 3.1. **Varsayım:** ad, tablo bölünmesi, kolonlar, olay kodları. Doğrulama: `hyunasf-db` (12.3) baştan
kuruldu, uyarı yok; ikinci çalıştırma, 17 kısıt ihlali, yetkiler ve sorgu planları (60 bin satır) geçici 10.6 ve 12.3 sunucularında;
3.1 komutu, eski dökümlerle açılmış geçici 10.6'da. **Doğrulanmadı:** gerçek yazma yükü, sunucu kodunun yazması. Çalışan yığına
uygulanmadı (kullanıcı onayı bekliyor). 2026-12-25: çalışan yığının kurulum yolu `tools/docker/mariadb/init/40_hyn_log.sh` oldu (3.1'e yazıldı),
`LIST_CHARACTERS` işlem kodu 6.1'e eklendi; yalnız belge.

**2026-12-24 (F4.27, sunucu olay kaydı ve yönetim kanalı):** sunucu oyun olaylarını, sohbeti ve yönetim işlemlerini
`hyn_log`'a yazıyor (kayıt oyunu bekletmez, kayıp sayılır); çalışan sunucuya anahtarlı, yalnız yerel yönetim kanalı eklendi (eşya, para,
atma, duyuru, liste; karakter oyunda değilken önbellekle birlikte); araçların eşya numarası aralığı ortak sabit oldu. Ayrıntı:
`docs/game/phase4-game-service.md` F4.27, `docs/architecture/management-channel.md`, kurulum `docs/setup/infrastructure.md`. Doğrulama: clippy
sıfır uyarı, workspace ve gerçek MariaDB testleri yeşil, gerçek ikililer ayrı geçici yığında başsız botla. `28f8a5c`'nin (kış setleri) kırdığı
iki MariaDB testinin satır sayıları güncellendi. **Doğrulanmadı:** kullanıcının yığını, gerçek pencere, yük. **Yığın yeniden kurulmadı,
canlıya `hyn_log` kurulmadı** (kullanıcı onayı bekliyor). Bulgular (karar kullanıcının / doğrulanmadı): `/phase_select` sonrası db kaydı
"oynuyor" kaldığı için aynı bağlantıda yeniden karakter seçmek reddedilebilir.

**2026-12-25 (F4.27 eki, `hyn_log` sözleşmesiyle karşılaştırma, Files Geliştirici):** yönetim kanalının satırlarında `source`
artık `SERVER` (araç adı db servisinin logunda); başka oyuncuyu hedefleyen GM komutu (`/warp`, `/resetalldata`) onu `counterpart_*`'e yazıyor.
Hesap `MARIADB_USER` olarak kaldı (`hyn_game` değil; `KURULUM.md` 3.1). Doğrulama: `game`, `db`, `shared` ve `hyunasf-tests` testleri ile gerçek
MariaDB testleri yeşil. **Doğrulanmadı:** bütün workspace (o sırada `hyunasf-tools` Tool Developer'ın süren düzenlemesi yüzünden derlenmiyordu),
kullanıcının yığını. Yığın yeniden kurulmadı, canlıya `hyn_log` kurulmadı (onay bekliyor).

**2026-12-25 (F4.27 eki 2, kanalda eşya düzenleme ve biyolog, Files Geliştirici):** yönetim kanalına `EditItem` (adet, efsun,
taş) ve `SetBiologist` eklendi; oyundaki karakterde hemen uygulanır (eşya paketi, puanlar), oyunda olmayanda tablo ve önbellek birlikte
değişir. Kanaldan yapılan her değişiklik (eşya verme, silme, para dahil) yanıttan önce veritabanına yazılır. Kurallar tek yerde:
`hyunasf_game_service::management::edited_item`, `hyunasf_protocol::management::BiologistChange`. Ayrıntı:
`docs/architecture/management-channel.md`. Doğrulama: clippy sıfır uyarı, workspace testleri (2497) ve gerçek MariaDB testleri (74) yeşil;
on bir kural bilerek bozuldu, hepsi yakalandı. **Doğrulanmadı:** gerçek client penceresi, aracın yeni
isteklerle çalışması. Kalan: araçların yeni isteklere bağlanması (Tool Geliştirici).

**2026-12-26 (önbellek yazım sırası ve canlı kurulum, Files Geliştirici):** **karar (kullanıcı, 12-26):** olağan yazım
sürerken silinen eşya artık tabloya geri gelmiyor; depoya konan eşya ve silinen karakterin eşyaları da korunuyor
(`docs/database/db-service.md`). Doğrulama: workspace (2502) ve gerçek MariaDB (74) testleri yeşil, clippy sıfır uyarı; dört kural bozuldu,
hepsi yakalandı. **Yığın kullanıcı onayıyla yeniden kuruldu** (oyunda kimse yokken; geri dönüş imajı `hyunasf:before-item-edit`). Canlıda
test hesabıyla, oyundayken ve çıkmışken: eşya verme, efsun ve taş değiştirme, silme, biyolog; her adımda tablo yanıt gelince güncel.
**Doğrulanmadı:** yük altında yazma. Bulgu: oyuncu çıkalı tam 10 dakika olup önbelleği boşaltılırken girerse eski satırları
okuyabilirdi (12-27'de düzeltildi, aşağıda).

**2026-12-27 (çıkan oyuncunun önbelleği, Files Geliştirici):** **karar (kullanıcı, 12-27):** çıkıştan 10 dakika sonra
satırlar önce yazılıyor, sonra önbellekten atılıyor; yazım sürerken dönen oyuncu güncel hâlini alıyor (`docs/database/db-service.md`).
Doğrulama: workspace (2505) ve gerçek MariaDB (74) testleri yeşil, clippy sıfır uyarı; dört kural bozuldu, hepsi yakalandı. Yığın
kullanıcı onayıyla yeniden kuruldu (oyunda kimse yokken), test hesabı başsız client'la oyuna girdi, 10 dakikadan sonra
yeniden girince eşya ve parası aynıydı. **Doğrulanmadı:** tam o anda giriş
canlıda (saniyenin altında bir aralık; yalnız testte).

**2026-12-27 (F4.28 element sistemi ve Owsap hasar hesabı, commit'lendi, Files Geliştirici):** **karar (kullanıcı, 12-27):**
Owsap'taki gibi. 1106 canavarın element gücü ve direnci `data/server/locale/mob_elements.txt`'te; oyuncunun element gücü ve
direnci Owsap formülüyle işliyor; sınıf saldırısı, beceri kritiği ve zırh hesabı da Owsap'a uyduruldu. Kurallar ve sayılar:
`docs/game/phase4-game-service.md` "F4.28". Doğrulama: workspace testleri (2515) yeşil, clippy sıfır uyarı; canlıda aynı
karakter elementsiz 301'e 162, rüzgâr canavarı 401'e 324 vurdu. **Doğrulanmadı:** element güçlü eşya / direnç, güçlü buz
canavarı, beceriler ve diğer sınıflar canlıda; gerçek pencere. Yığın (`channel-1`) yeniden kuruldu.
**Kararlar (kullanıcı, 12-27):** silaha element basma ayrı bir iş olarak yapılacak (`docs/plans/weapon-elements.md`, başlanmadı);
canavarın elementi hedef penceresinde görünecek (bitti, aşağıdaki iki paragraf). Buzun Owsap'taki farklı formülü
öbür elementlerle eşitlendi (karar: kullanıcı, 12-27; aşağıda "buz elementi eşitlendi").

**2026-12-27 (F4.28 hedefin elementleri: paket alanı ve sunucu, commit'lendi, Tool Developer):** `GC_TARGET` 14 bayttan 20 bayta
çıktı: sonda `elements: [u8; 6]` (`tools/protocol-gen/extensions/target_elements.txt`; ayrıntı `docs/architecture/protocol.md`
"Bugünkü ek tanımlar"). Sunucu `NonPlayer::target_packet` içinde canavarın güçleriyle doldurur (0..100'e sınırlı; elementsizde altı
sıfır). Üretilen kodda yalnız `Target` ve onun yerleşim / golden testleri değişti. Doğrulama: sunucu (534), protokol, araç (559) ve
entegrasyon (171; 64 atlandı) testleri yeşil, client'ın `hyunasf-app` ve `hyunasf-client` crate'leri dışında clippy sıfır uyarı; iki kural
bozuldu, ikisi de yakalandı. **Doğrulanmadı:** canlıda ve gerçek pencerede; bütün workspace (client çizimi o sırada sürüyordu).
Özgün Wine client bu paketi okuyamaz (kabul edilmiş bedel, karar 5, 12-21). **Yığın bilerek yeniden kurulmadı:** eski release client
canavar seçince bağlantısını kaybederdi; yığını ve release client'ı birlikte Client Geliştirici yeniler.

**2026-12-27 (U11 / F4.28 hedefin elementleri: client, commit'lendi, Client Geliştirici):** hedef penceresi seçili canavarın
elementlerini simgeyle gösteriyor (klasik, modern); ayrıntı `docs/client/ui.md` "Hedef tahtası". Doğrulama: `cargo test --workspace` 2522
geçti / 0 kaldı / 70 atlandı, clippy sıfır uyarı; başsız canlı koşuda 401 rüzgâr, 1101 buz simgesi, 301 simgesiz. **Doğrulanmadı:**
gerçek pencere; canlıda birden çok elementli canavar ve seçili oyuncu. **Yığın (`channel-1`) ve release client birlikte yenilendi**
(oyunda kimse yokken). ~~**Sıradaki:** `neo` ve `obsidian` temalarına element parçası~~ (bitti, aşağıdaki paragraf). **Bulgu (karar
kullanıcının):** klasik temada uzun canavar adı can göstergesinin altına giriyor (ör. "Siyah Rüzgar Askeri").

**2026-12-27 (U11 hedefin elementleri: `neo` ve `obsidian`, commit'lendi, Arayüz Tasarımcısı):** iki temanın hedef penceresi de
elementleri can yazılarının altında, ortalı bir yuvada gösteriyor (`themes/{neo,obsidian}/target.*`; ayrıntı `docs/client/ui.md`
"Hedef tahtası"). Doğrulama: önizleme 0 / 1 / 2 / 6 simgeyle 1x / 1,5x / 2x, 0 uyarı; `cargo test -p hyunasf-app` 519 yeşil; başsız
canlı koşuda 401 iki temada rüzgâr, 1101 `obsidian`da buz, 301 `obsidian`da simgesiz. **Doğrulanmadı:** gerçek pencere; canlıda
birden çok elementli canavar ve seçili oyuncu; `neo`da 1101 ve 301'in görüntüsü (tıklama binek atına geldi). Element birim testleri
yalnız klasik ve moderni sınıyor (istek: Client Geliştirici). Rust değişmedi; release client ve yığın yeniden kurulmadı, gerek yok.

**2026-12-27 (F4.29 özel envanterde kostüm sayfaları ve toplu aktarma: sunucu, commit'lendi, Files Geliştirici):** **karar
(kullanıcı, 12-27).** Kostümler envanterin 1170-1349 hücrelerine gidiyor; `/collect_special_items` çantadaki uygun eşyaların hepsini
özel sayfalarına taşıyor. Kurallar: `docs/game/phase4-game-service.md` "F4.29". Derleme kırılmasın diye araçlarda tek satır eklendi
(`management/items.rs`, `Costumes => "Kostümler"`). Doğrulama: workspace testleri 2531 geçti / 0 kaldı / 70 atlandı, clippy sıfır uyarı;
beş kural bozuldu, hepsi yakalandı. **Doğrulanmadı:** canlıda. **Yığın bilerek yeniden kurulmadı:** eski client 1170 ve sonrasını
giyili eşya sanıyor, kostüm oyuncunun gözünde kaybolurdu; yığını ve release client'ı birlikte Client Geliştirici yeniler.
**Sıradaki (client ve temalar, devredildi):** kostüm kategorisi, aktarma düğmesi, element simgelerine ipucu, modern temada C / I
düğmeleri. **Bulgu:** o iki düğme `#bar-body` kutusunun (588 genişlik) dışında, 596'da duruyor; `ScreenView::hit_test` üst
kutusundan taşan parçaya bilerek tıklatmaz. Canlıda doğrulandı: ikisi tıklamaya yanıt vermiyor, soldaki fare düğmesi veriyor.

**2026-12-27 (F4.29 temalar: `neo` ve `obsidian`, commit'lendi, Arayüz Tasarımcısı):** özel envantere `category-costumes` ve
`collect-button`, hedef penceresinin element simgelerine `element-tooltip-1..6` eklendi; ayrıntı `docs/client/ui.md` "Özel envanter" ve
"Hedef tahtası". Görev çubuğu: `obsidian`daki Karakter / Envanter düğmeleri üst kutularının içinde ve fareye yanıt veriyor (önizleme);
`neo`da ikisi de baştan beri gizli (`display: none`), taşan parça yok. Doğrulama: önizleme 1x / 1,5x / 2x, 0 uyarı; `cargo test -p hyunasf-app` 519 yeşil (Client Geliştirici'nin o anki ağacıyla).
**Doğrulanmadı:** canlıda ve gerçek pencerede (düğmelerin işi ve ipucu metni mantıkla gelir). Rust'a dokunulmadı; release client ve yığın
yeniden kurulmadı. **Karar kullanıcının:** `neo` görev çubuğunda Karakter / Envanter düğmeleri görünsün mü.

**2026-12-27 (U12 kostüm kategorisi, aktarma düğmesi, element ipucu, modern C / I düğmeleri: client, commit'lendi, Client
Geliştirici):** özel envantere altıncı kategori "Kostümler" (hücre 1170-1349) ve `/collect_special_items` gönderen aktarma düğmesi,
hedefin element simgelerine ad ipucu (`modern`, `classic`), `modern` görev çubuğunda tıklanmayan iki düğmenin düzeltmesi (`#menu` artık
kökün çocuğu, görünümü yerinde). "1080 ve sonrası giyilidir" varsayımı client'tan kalktı. Ayrıntı `docs/client/ui.md` "Özel envanter",
"Hedef tahtası", U12. Doğrulama: workspace testleri 2537 geçti / 0 kaldı / 70 atlandı (bozulan kuralları yakaladılar), clippy sıfır uyarı;
başsız canlı koşu: iki düğme, 18 kostümün aktarılması ve yeniden girişte yerinde kalması, giyme / çıkarma / sayfaya sürükleme / atma
sorusu, "Buz" ipucu. F4.29'un sunucu tarafı da böylece canlıda denendi. **Doğrulanmadı:** gerçek pencere; `[LS;1130]` satırı; canlıda
rüzgâr ipucu. **Yığın (`channel-1`) ve release client birlikte yenilendi** (oyunda kimse yokken). ~~Sıradaki: klasik temada
`category-costumes` ve `collect-button`~~ (aynı gün yapıldı, Tool Developer, commit'lendi: ad tablosu + yeniden üretilen `special-inventory`;
workspace testleri 2537 / 0 / 70, clippy sıfır uyarı, başsız canlı koşuda kostüm sayfası klasikte açıldı. **Doğrulanmadı:** gerçek pencere,
klasikte aktarma düğmesine tıklama. Temalar diskten okunduğu için release client ve yığın yeniden kurulmadı).

**2026-12-27 (F4.30 envanteri otomatik düzenleme: sunucu, commit'lendi, Files Geliştirici):** `/sort_extra_inventory 0 0` çantayı türe
göre diziyor; orijinalin sığmayan eşyayı kaybeden hatası taşınmadı. Kurallar: `docs/game/phase4-game-service.md` "F4.30". Doğrulama:
workspace testleri 2550 geçti / 0 kaldı / 70 atlandı, clippy sıfır uyarı; dört kural bozuldu, hepsi yakalandı. Canlıda (test hesabı) 46 eşya
kayıpsız dizildi, ikinci istek reddedildi, yeniden girişte düzen aynıydı. Yığın (`channel-1`) yeniden kuruldu (oyunda kimse yokken).
**Doğrulanmadı:** düğmeyle (client'a devredildi); canlıda evcil hayvan ve hızlı erişim.
**Teşhis (kullanıcı isteği, aynı gün; Client Geliştirici ile Arayüz Tasarımcısı'na devredildi):** (1) becerinin hareketi var, efekti yok: hareket
betiğindeki `Effect` / `EffectToTarget` olayları çizilmiyor. (2) Demircinin parlaması: aday `character_gloss` (güneş parıltısı, dokunun alfası
0-1 arasındaysa her karaktere eklenir); kesinleşmedi. (3) Satıcı: sunucu `GC_SHOP / START` yolluyor (canlıda 9003 için 24 kalem),
client'ta dükkân ekranı yok. (4) Temel ve eklenen efsun `modern`, `neo`, `obsidian`da aynı renk. (5) Düzenleme düğmesi bağlı değil.

**2026-12-27 (klasik tema: dükkân ekranı, efsun renkleri, düzenleme ipucu, commit'lendi, Tool Developer):** `shop` ekranı
`shopdialog` dökümünden üretildi (sözleşme: `docs/client/ui.md` "Kimlik sözleşmesi"); öbür dükkân kiplerinin düğmeleri gizli. Eklenen
efsun `#8fb8ff`, nadir `#d3a4ff` oldu (orijinalden bilinçli sapma, kullanıcı isteği; işareti üreticide ve `common.css`te). Düzenleme
düğmesinin ipucu "Otomatik düzenle"; bunun için ad tablosuna `tooltip_texts` alanı geldi (`docs/setup/tools.md`). Temada değişen: `common.css`,
`inventory.ui`, yeni `shop.ui` / `shop.css`. Doğrulama: üretici testi temayla bayt bayt aynı, workspace testleri 2551 geçti / 0 kaldı /
70 atlandı, clippy sıfır uyarı, `interface_viewer` önizlemeleri 0 uyarı. **Doğrulanmadı:** dükkân canlıda ve gerçek pencerede (ekran
mantığı Client Geliştirici'de, henüz yok); renkler gerçek bir eşyanın ipucunda. Yığın ve release client yeniden kurulmadı.

**2026-12-27 (`neo` ve `obsidian`: dükkân görünümü, efsun renkleri, düzenleme ipucu; commit'lendi, Arayüz Tasarımcısı):** `shop.ui` /
`shop.css` iki temada da yazıldı; ipucunda temel efsun yeşil, eklenen mavi, nadir mor; `sort-button` ipucu "Otomatik düzenle". Ayrıntı:
`docs/client/ui.md` "Dükkân penceresi: temalar" ve "Eşya ipucu". Doğrulama: önizleme 1x / 1,5x / 2x (dolu, seçili, basılı, devre dışı, uzun başlık; envanterle yan yana 1280 x 720), 0 uyarı; renkler ipucu
zemininde önizlendi; `cargo test -p hyunasf-app` 526 yeşil; başsız canlı koşuda envanter iki temada 0 uyarı, `neo`da temel efsun yeşil ve
GM satırları renkli. **Doğrulanmadı:** `shop` canlıda (ekran mantığı henüz yok, sözleşme testi de bu yüzden `shop`a bakmıyor);
mavi ve mor satır canlıda (bakılan eşyalarda eklenmiş efsun yoktu); gerçek pencerede fare. Temalar diskten okunur, yeniden derleme gerekmez.

**2026-12-27 (U13 dükkân, beceri efektleri, parıltı, düzenleme düğmesi, efsun ayrımı: client, commit'lendi, Client Geliştirici):** yukarıdaki
"Teşhis"in beş maddesi. (1) Saldırı ve beceri hareketlerinin efektleri kademesine göre çiziliyor, açık kalan becerilerin aurası da
(`docs/client/game.md` "Beceri efektleri"). (2) Güneş parıltısı artık yalnız oyuncularda. **Demircinin nedeni o değilmiş:** parlaklık, değiştirilmiş
dokusunun içine boyalı ("Ekipman parlaması"). (3) Dükkân penceresi: listeleme, satın alma, sorarak satma, ret metinleri (`docs/client/ui.md`
"Dükkân: mantık (U13)"). (4) `modern`de efsun renkleri, bütün temalarda eklenen efsundan önce boşluk. (5) `sort-button` bağlandı. Doğrulama:
workspace testleri 2573 geçti / 0 kaldı / 70 atlandı, clippy sıfır uyarı; altı kural bozuldu, hepsi yakalandı; başsız canlı koşu (test hesabı): beceri 61, 62, 63 ve
aura, alma / satma / kapanma / yeniden açılma, dizme, mavi efsun. **Doğrulanmadı:** gerçek pencere; başka oyuncunun becerisi; sürükleyerek satma ve
ret pencereleri canlıda. Release client yeniden kuruldu; yığına dokunulmadı.
**Bulgular (karar kullanıcının):** (a) sunucuda SP kendiliğinden yenilenmiyor (can yenileniyor); SP'si biten karakter beceri kullanamaz, "beceri çalışmıyor"
gibi görünür. (b) Demircinin dokusu değişsin mi. (c) Satıcının 50901 kalemi client'ın eşya listesinde yok, hücresi boş görünür. (d) `classic`
sorusunda uzun metin (yığın satın alma) çerçeveden taşıyor; genişlik özgündeki gibi sabit.

**2026-12-27 (gizlenme: client, commit'lendi, Client Geliştirici):** kullanıcı "kamuflaj hâlâ görünmez yapmıyor" dedi: önceki işte yalnız
efekti eklenmişti. Kamuflaj, canlanma koruması ve görünmezlik artık gövdeyi saydamlaştırıyor (kendisi ve yöneticiler %50, başkaları hiç
görmez); ad, efekt ve seçme de buna uyar. Ayrıntı `docs/client/game.md` "Gizlenme". Doğrulama: clippy sıfır uyarı, workspace testleri yeşil,
canlanma sonrası canlı kare. **Doğrulanmadı:** canlıda beceri 34, ikinci oyuncunun gözü, gerçek pencere. Release client yeniden kuruldu,
yığına dokunulmadı. Sunucu kalanı (canavarların görmemesi, saldırınca bozulma) Files Geliştirici'ye devredildi.

**2026-12-27 (F4.31 kamuflaj: sunucu, commit'lendi, Files Geliştirici):** yeni hedef arayan canavar kamuflajlıyı ve görünmezi görmez (zaten
kovalayan bırakmaz, orijinaldeki gibi); savurma, vuruş, ok, saldırı becerisinin vuruşu ve lanet türü beceri kamuflajı bitirir, çevre yeni görünüşü
alır; pusu (31) kamuflajdan daha sert vurur. Ayrıntı `docs/game/phase4-game-service.md` F4.31. Doğrulama: clippy sıfır uyarı, workspace testleri
yeşil (uçtan uca `tests/in-game/camouflage.rs`). Yığın `channel-1` ile yenilendi; test hesabı girip yürüdü.
**Doğrulanmadı:** kamuflajın kendisi canlıda (test hesabında beceri 34'ü bilen ninja yok), ikinci oyuncunun gözü.
**Bulgu (karar kullanıcının):** canlanma koruması orijinalde saldırınca ya da beceri kullanınca kalkar; burada 3 saniye dolana kadar sürer, korunan
oyuncu hasar almadan vurabilir. Öneri: orijinaldeki gibi kalksın.

**2026-12-27 (binekte saldırı: client, Client Geliştirici):** binekte savurma karakteri ilerletmiyor; saldırıdan sonra yola
çıkan binek hemen koşuyor, kaymıyor (koşarken vurulunca da). İki neden de client'taydı: binicinin betiğindeki adım bineğe uygulanıyordu ve binek
kendi saldırı klibinin (6 saniyeye kadar) bitmesini bekliyordu. Ayrıntı `docs/client/game.md` "Binekler". Doğrulama: clippy sıfır uyarı,
workspace testleri yeşil (2594), canlıda başsız: Sura ve binek 20601 ile eski ve yeni ikili karşılaştırıldı. **Doğrulanmadı:** gerçek pencere;
binekte ilerleyen ırkların (ninja, lycan) canlısı; başka oyuncunun bineği (aynı kod, ikinci hesap gerekir). Release client yenilendi; sunucuya
dokunulmadı.

**2026-12-27 (demircinin dokusu, commit'lendi, Client Geliştirici):** **kararlar (kullanıcı, 12-27):** SP kendiliğinden yenilensin; canlanma
koruması özgündeki gibi saldırınca / beceri kullanınca kalksın (ikisi Files Geliştirici'ye devredildi); demircinin dokusu değişsin. Doku hazır
(`docs/client/game.md` "Demirci"), geçici bir paketle görüntüleyicide dört açıdan ve başsız oyunda eski hâliyle yan yana bakıldı. Kalıcı pakete
konması Tool Developer'a devredildi; o bitene kadar oyunda eski doku görünür. **Doğrulanmadı:** gerçek pencere. **Karar (kullanıcı, 12-27):** buz elementinin
formülü öbür beş elementle eşitlensin (F4.28; Files Geliştirici'ye devredildi).

**2026-12-27 (demircinin dokusu pakette, commit'lendi, Tool Developer):** yeni doku `hyunasf_ui` paketinde; hem özgün client'ın klasörüne kuruldu
hem `data/client/pack` kopyası yenilendi. Kaynak `tools/client-ui/pack/ymir work/npc/blacksmith/`; yenileme adımları `docs/setup/tools.md`
"`hyunasf_ui` paketini yenilemek". Doğrulama: `pack extract` çıktısı hazır dosyayla bayt bayt aynı; pakette önceki 9 dosya duruyor, içerikleri aynı;
iki client'ın da paketlerinde okunan kopyası değişen tek yol bu doku; görüntüleyicide önce / sonra dört açı (tendeki turuncu ışık yok, demirin ucu
kızgın); clippy sıfır uyarı, workspace testleri yeşil (2594; 70 atlandı). **Doğrulanmadı:** çalışan oyun (Rust ve özgün client), gerçek pencere. Açık
client yeni dokuyu yeniden başlatılınca görür; ikili yeniden derlenmedi. **Bulgu (karar kullanıcının):** hesaplanan okuma sırasına göre
`hyunasf_ui` içindeki `uirestart.py` ve `uiaffectshower.py` okunmuyor, `root` paketindeki özgün kopyalar öncelikli. Bu değişiklikten önce de
böyleydi; yalnız özgün client'ı ilgilendirir (geri sayımlı ölüm penceresi, etki kaldırma) ve çalışan client'ta denenmedi.

**2026-12-27 (F4.32 SP yenilenmesi ve canlanma koruması, commit'lendi, Files Geliştirici):** SP 3 saniyede bir kendiliğinden dolar
(özgün miktarlar: saldırırken az, dururken çok; şaman ve ikinci grup Sura'da fazla); canlanma koruması saldırınca ya da beceri kullanınca
hemen biter, çevre yeni görünüşü alır. Ayrıntı `docs/game/phase4-game-service.md` F4.32. Doğrulama: clippy sıfır uyarı, workspace testleri
yeşil (2609); kurallar bilerek bozulunca testler kırmızıya döndü; `channel-1` yığını yeniden kuruldu (imaj doğrulandı), test hesabının
Sura'sında Enerji 50 → 76 → 141 görüldü (vuruş başına 13, formülün verdiği). **Doğrulanmadı:** canlanma korumasının bitmesi canlıda (ölüp
kalkmak gerekir), ikinci oyuncunun gözü, gerçek pencere. Client koduna dokunulmadı, release client yeniden kurulmadı.

**2026-12-27 (F4.32 eki can yenilenmesi, F4.33 canavar grupları, commit'lendi, Files Geliştirici):** **kararlar (kullanıcı, 12-27):** can da
özgündeki gibi yenilensin (dururken 15 + %5, hareket ederken 15 + %1; zehir ve kanama durdurur); tırnaklı adı olan gruplar da yüklensin.
`group.txt`'in 838 grubunun hepsi doğuyor (önce 589); kanal 1'in dünyası 21.045'ten 34.424 varlığa çıktı, köyler yaklaşık iki kat kalabalık.
Ayrıntı `docs/game/phase4-game-service.md` F4.32, F4.33. Doğrulama: clippy sıfır uyarı, workspace testleri yeşil (2614); `channel-1` yeniden
kuruldu (imaj doğrulandı), açılıştaki `vnums that do not exist` uyarıları kalktı; test hesabında can 1 → 67 → 199 (vuruş başına 66, formülün
verdiği). **Doğrulanmadı:** yeni yoğunluğun oyunda nasıl hissettirdiği ve çok oyunculu yükü; client'ın kare hızı.

**2026-12-27 (F4.28 eki: buz elementi eşitlendi, commit'lendi, Files Geliştirici):** **karar (kullanıcı, 12-27):** buz da öbür beş elementin
formülünü kullanır (`100 + fark / 2`); Owsap'tan bilinçli sapma. Buz gücü olmayan oyuncu 90 güçlü buz canavarına artık %90 az değil %55 fazla
saldırıyla vurur. Ayrıntı `docs/game/phase4-game-service.md` F4.28. Doğrulama: clippy sıfır uyarı, workspace testleri yeşil (2614; altı elementin
aynı sonucu verdiği sınanıyor); `channel-1` yeniden kuruldu (beş servis de yeni imajda). **Doğrulanmadı:** hasar farkı canlıda. Test hesabı
2656'ya (buz gücü 50) vurdu ama saldırısı savunmayı aşmıyor: eski sunucuda da yenisinde de vuruş 0..3; 4326'ya (güç 90) vurulamadı. Daha güçlü bir
karakter gerekir. Release client yenilenmedi (client kodu değişmedi).

**2026-12-28 (F4.34a fısıltı, aynı çekirdek, Files Geliştirici, commit'lendi):** **kararlar (kullanıcı, 12-28):** sıra fısıltı, takas, parti,
sandık / depo, zindan, lonca; fısıltılar kaydedilmez; depo, arkadaş listesi ve lonca eski şemaya yazılır. Aynı çekirdekteki oyuncuya fısıltı
ve engelleme seçimi (`/setblockmode`) sunucuda çalışıyor. Ayrıntı `docs/game/phase4-game-service.md` F4.34a. Doğrulama: clippy sıfır uyarı, workspace
testleri yeşil (2633; 70 atlandı); on bir kural bozuldu, hepsi yakalandı; `channel-1` yeniden kuruldu (imaj doğrulandı); canlıda test hesabı `/setblockmode 8` ile
seçimi kaydetti, `0` ile sildi. **Doğrulanmadı:** iki gerçek client arasında fısıltı, özgün client. Client'ın paket tablosu (`server_packets.rs`)
`GC_WHISPER`'ı sabit 34 bayt sanıyor: düzelene kadar fısıltı alan Rust client'ın akışı kayar. Bu düzeltme ve pencere Client Geliştirici'ye devredildi.
~~**Bekleyen (kullanıcı):** çekirdekler arası yol~~ (F4.34b, aşağıda). **Bulgu:** yasaklı kelime süzgeci ve sel koruması normal
sohbette yok (orijinalde var).

**2026-12-28 (U14 fısıltı, client, Client Geliştirici, commit'lendi):** Rust client fısıldıyor: kişi başına pencere, gelen fısıltının
mektubu ve haberi, ret satırları; `/w ad mesaj`, `Shift+Enter`, sohbet ve hedef tahtası düğmeleriyle açılır. `GC_WHISPER` artık değişken boylu
çerçeveleniyor (akış kayması düzeldi). Ayrıntı `docs/client/ui.md` "Fısıltı (U14)". Kite `text-wrap` geldi. Doğrulama: clippy sıfır uyarı;
workspace testlerinde tek kırmızı `every_theme_of_the_repository_keeps_every_screen_contract` (`neo` ve `obsidian`da `whisper`,
`whisper-letters` dosyaları yok; Arayüz Tasarımcısı'na devredildi, dosyalar gelince yeşile döner); başsız canlı koşuda pencere, "bağlı değil"
satırı, mektup ve art arda iki satır görüldü. **Doğrulanmadı:** iki gerçek oyuncu, gerçek pencerede fare, özgün client ile karşılıklı.
Release client yeniden kuruldu; yığın değişmedi. ~~**Bekleyen (devredildi):** klasik temanın `whisperdialog` ad tablosu girdisi (Tool Developer)~~ (yapıldı, aşağıda).

**2026-12-28 (klasik fısıltı penceresi üretiliyor, Tool Developer, commit'lendi):** ad tablosuna (`tools/client-ui/classic-theme-names.json`)
`whisperdialog` -> `whisper` girdisi eklendi; `src/client/app/themes/classic/whisper.ui` ve `whisper.css` artık `hyunasf-tools classic-theme`
çıktısıdır, elle düzenlenmez. `whisper-letters.*`, `chat.*`, `target.*` elle yazılmış kalır. Üretilmiş dosyaları üreticiyle karşılaştıran test
(`classic_theme_real_data.rs`) `whisper`i de kapsıyor. Doğrulama: konuşma (330 x 260, 1x; 400 x 300, 2x) ve ad sorma (280 x 200) görüntüleri
elle yazılmış hâliyle bayt bayt aynı; clippy sıfır uyarı; workspace testleri 2678 yeşil, 70 atlandı, tek kırmızı `neo` / `obsidian` fısıltı
dosyalarını bekleyen `every_theme_of_the_repository_keeps_every_screen_contract` (dosyalar aynı gün gelince tek başına yeniden koşuldu: yeşil).
**Doğrulanmadı:** canlı oyun ve gerçek pencere. İkililer yeniden
kurulmadı (Rust kodu değişmedi; tema ve ad tablosu çalışırken diskten okunur).

**2026-12-28 (U14 fısıltı: `neo` ve `obsidian`, Arayüz Tasarımcısı, commit'lendi):** iki temaya `whisper` ve `whisper-letters` ekranları,
`chat` içine `chat-whisper`, `target` içine `whisper-button` yazıldı; pencere artık `modern`den ödünç alınmıyor. Simgeler özgün, küçük PNG
(`assets/`). Ayrıntı `docs/client/ui.md` "Fısıltı (U14)". Doğrulama: `cargo test -p hyunasf-app` yeşil (579; sözleşme testi dahil), önizleme
1x / 1,5x / 2x ve 280x170, 280x200, 800x600 boylarında, başsız canlı koşuda iki temada pencere, "bağlı değil" satırı ve mektup (0 uyarı).
**Doğrulanmadı:** gerçek pencerede fare (taşıma, boyutlandırma, mektuba tıklama), canlıda okunmamış mektup ve GM görünümü (yalnız önizlemede).
İkili yeniden kurulmadı: tema dosyaları derlenmez. **Bulgu:** kit yazıyı kutusuna kırpmıyor, çok geniş adlar başlıktaki düğmelerin altına taşar.

**2026-12-28 (F4.34b çekirdekler arası fısıltı, Files Geliştirici, commit'lendi):** **kararlar (kullanıcı, 12-28):** çekirdekler arası mesajı db
servisi iletir ve hiçbirini yazmaz; `hyn_log` saklama süresi: oyun olayları 90 gün, sohbet 30 gün, yönetim işlemleri süresiz (silme işi DB Admin'e
devredildi; compose'da MariaDB zamanlayıcısı açıldı). Ayrıntı `docs/game/phase4-game-service.md` F4.34b. Doğrulama: clippy sıfır uyarı, workspace (2688)
ve gerçek MariaDB (79) testleri yeşil; beş kural bozuldu, hepsi yakalandı; canlıda test hesabı bağlı olmayan birine fısıldadı: "bağlı değil" yanıtı db servisinden dolaşıp geldi, `hyn_log` satır sayısı değişmedi, çekirdek ve db loglarında yeni hata yok. **Doğrulanmadı:** iki gerçek oyuncu farklı çekirdeklerde,
özgün client. ~~Sırada takas (F4.35).~~

**2026-12-28 (F4.35 takas, Files Geliştirici, commit'lendi):** iki oyuncu eşya, altın, won ve gaya değiştiriyor; ya iki taraf birden ya hiçbiri.
Kurallar, paketler ve orijinalden farklar `docs/game/phase4-game-service.md` F4.35. Doğrulama: clippy sıfır uyarı; workspace (2710) ve gerçek
MariaDB (79) testleri yeşil; 18 kural bozma denemesinin 17'si yakalandı. Yığın yeniden kuruldu, test hesabıyla giriş temiz (takasın kendisi canlıda denenmedi).
**Doğrulanmadı:** iki gerçek oyuncu (Rust client'ta takas penceresi yok), özgün client; kaydın client paketinden önce gittiğinin testi yok.
~~Sırada parti (F4.36)~~, sonra sandık ve depo, zindanlar, lonca (kullanıcı sırası, 12-28).

**2026-12-28 (`hyn_log` saklama süresi, DB Admin, commit'lendi):** `log/050_retention.sql` iki zamanlanmış iş kuruyor: `game_event` 90 gün
(her saatin 10. dakikası), `chat_message` 30 gün (40. dakikası); `management_action`'ı silen iş yok. Silme `event_date` index'iyle 5.000 satırlık
parçalarla, çalışma başına en çok 100.000 satır. Yeni sunucunun `hyunasf.cnf`'inde de zamanlayıcı açıldı; fısıltıların kaydedilmediği `KURULUM.md`
ve `030_chat_message.sql`'e yazıldı. Ayrıntı `KURULUM.md` 6.1 "Saklama süresi". Doğrulama: geçici MariaDB 10.6'da temiz kurulum (`40_hyn_log.sh`)
betiği kendiliğinden çalıştırdı; 230.001 süresi dolmuş olay zamanlayıcıyla üç turda silindi (ilk turda tam 100.000), 100.001 yeni olay, 20.001 yeni
sohbet satırı ve 2.000 yönetim satırı kaldı; tam 90 / 30 günlük satır kalıyor, 1 ms eskisi siliniyor; `EXPLAIN` iki silmede de `event_date`
index'ini gösterdi, 5.000 satır için 5.000 satır okundu; silme sırasında eklenen 4.000 satırın en yavaşı 0,5 ms; kilitli satırda iş 5 saniyede hatayla
bitti. Geçici 12.3'te baştan kurulum uyarısız, çıktısı rehberle aynı. Çalışan veritabanına silmeden kuruldu: süresi dolmuş satır 0'dı, satır sayıları
değişmedi. **Doğrulanmadı:** canlıda işin saatinde kendiliğinden çalışması, gerçek oyuncu yükü altında silme (deneme bellekteki diskte yapıldı).
`hyunasf-db` (yeni sunucu, 3307) yeniden kurulmadı; işler orada bir sonraki `rebuild.sh` ile gelir.

**2026-12-28 (U15 takas penceresi, Client Geliştirici, commit'lendi):** Rust client'ta iki oyuncu takas yapıyor: hedef tahtasındaki ticaret
düğmesi, 4 x 3 iki masa, yang / won / gaya, iki kabul ışığı. Ayrıntı ve özgünden farklar `docs/client/ui.md` "Takas penceresi (U15)". Doğrulama:
clippy sıfır uyarı; workspace testleri 2730 geçti, **1 kırmızı** (`every_theme_of_the_repository_keeps_every_screen_contract`: `classic`, `neo`,
`obsidian` içinde `trade.ui` yok; Tool Developer ve Arayüz Tasarımcısı'na devredildi, oyunda pencere o temalarda `modern`den ödünç alınır);
kural bozma denemeleri yakalandı. Ayrı geçici sunucuda (tohum verisi, kendi hesapları; sonra kaldırıldı) iki başsız client takası tamamladı,
veritabanında sahiplik, yang, won ve `TRADE_*` kayıtları doğru; uzaklaşınca ve taraf çıkınca takas bitti. Sunucuda hata bulunmadı.
**Doğrulanmadı:** gerçek pencerede fare, tamamlanan takasta gaya, kabulün düşmesi, ejderha taşı, `ALREADY` / `LESS_*` canlıda; özgün client ile
takas. `build/release/hyunasf-app` yeniden kuruldu; yığına dokunulmadı.

**2026-12-28 (U15 takas: `neo` ve `obsidian`, Arayüz Tasarımcısı, commit'lendi):** iki temaya `trade` ekranı ve hedef tahtasına `trade-button`
yazıldı; pencere bu temalarda artık `modern`den ödünç alınmıyor. Hedef tahtası uzun adla genişliyor (önceden düğmeler tahtanın dışına
taşıyordu). Simgeler özgün, küçük PNG. Ayrıntı `docs/client/ui.md` "Takas penceresi (U15)". Doğrulama: `every_theme_of_the_repository_keeps_every_screen_contract`
yeşil (`classic` dosyaları da ağaçta), önizleme 1x / 1,5x / 2x ve bütün durumlar, başsız oyunda iki tema 0 uyarı. **Doğrulanmadı:** oyun
içinde açık takas penceresi ve oyuncu seçiliyken tahta (iki oyuncu gerekir), gerçek pencerede fare. İkili yeniden kurulmadı: tema dosyaları derlenmez.

**2026-12-28 (klasik takas penceresi üretiliyor, Tool Developer, commit'lendi):** ad tablosuna `exchangedialog_new` -> `trade` girdisi eklendi;
`src/client/app/themes/classic/trade.ui` ve `trade.css` `hyunasf-tools classic-theme` çıktısıdır, elle düzenlenmez. Ad tablosuna `texts` alanı geldi
(betikteki düz yazının yerine metin anahtarı; `docs/setup/tools.md`). Pencere özgündeki gibi ekranın ortasında açılır. Ayrıntı ve sınır
`docs/client/ui.md` "Takas penceresi (U15)" klasik tema maddesi. Doğrulama: üreticiyle karşılaştıran test `trade`i de kapsıyor, öteki üretilmiş
klasik dosyalar değişmedi; `interface_viewer` 1x ve 2x, iki masada eşya, iki ışık ayrı ayrı (0 uyarı); clippy sıfır uyarı; workspace testleri 2732
yeşil, 70 atlandı (`neo` / `obsidian` dosyaları koşu sırasında geldi, sözleşme testi artık yeşil). **Doğrulanmadı:** canlı oyun ve gerçek pencere,
eşya ipucunun görünümü (satır sınıfları envanterinkiyle aynı). `build/release/hyunasf-tools` ve `hyunasf-toolkit` yeniden kuruldu.

**2026-12-28 (F4.36 parti, Files Geliştirici, commit'lendi):** sunucuda parti var: davet ve istek, ayrılma / atma, roller ve bonusları, tecrübe ve eşya
paylaşımı, parti sohbeti, üyeyi yanına çağırma, partiye işleyen buff'lar; üyeler kanalın farklı çekirdeklerinde olabilir. Paketler, kurallar ve
orijinalden farklar `docs/game/phase4-game-service.md` F4.36. Doğrulama: clippy sıfır uyarı; workspace (2772) ve gerçek MariaDB (80) testleri yeşil;
19 kural tek tek bozuldu, hepsi yakalanıyor (geç kabul için test eklendi). Yığın ve `build/release/hyunasf-app` yeniden kuruldu; test hesabıyla giriş temiz, yeni sunucu
uyarısı yok. **Doğrulanmadı:** iki gerçek oyuncuyla parti (Rust client'ta parti paneli yok), özgün client, üyeyi çağırmanın ve eşya sırasının uçtan uca akışı
(kuralları birim testinde). **Karar bekleyen (kullanıcı):** tecrübe paylaşımını yalnız lider mi değiştirsin (şimdi orijinaldeki gibi her üye); parti
sohbeti `hyn_log`'a yazılsın mı (şimdi yazılmıyor). Sırada: ~~F4.36c (quest'lerin `party.*` fonksiyonları ve `party_kill`)~~ (yapıldı, aşağıda), sonra sandık ve depo, zindanlar,
lonca. Client'ta parti paneli Client Geliştirici'ye devredildi.

**2026-12-28 (U16 parti paneli, Client Geliştirici, commit'lendi):** Rust client'ta grup var: solda üye paneli (rol, can, bonuslar; lidere rol verme,
çağırma, atma), hedef tahtasında davet / istek / ayrılma / atma, davet soruları, grup sohbeti, iki haritada üye işaretleri. Ayrıntı ve özgünden
farklar `docs/client/ui.md` "Parti (U16)". Doğrulama: clippy sıfır uyarı; workspace testleri 2800 geçti, 70 atlandı, **1 kırmızı**
(`every_theme_of_the_repository_keeps_every_screen_contract`: `neo` ve `obsidian` içinde `party.ui` yok; Arayüz Tasarımcısı'na devredildi, panel
orada `modern`den ödünç alınır); altı kural bozuldu, hepsi yakalandı; iki client'lı in-game testi; `interface_viewer`; başsız oyunda grupsuz giriş (modern, klasik).
**Doğrulanmadı:** canlıda iki oyuncuyla grup, gerçek pencerede fare, canlıda harita işaretleri, üyeyi çağırma ve çekirdekler arası grup sohbeti,
özgün client ile ortak grup. `build/release/hyunasf-app` yeniden kuruldu; yığına dokunulmadı. **Bulgular (karar kullanıcının):**
`PARTY_BONUS_SKILL_MASTER` metni SP yerine HP diyor; `TARGET_BUTTON_EXCLUDE` metni "Reddetmek". Tecrübe paylaşımı kararı (yukarıda) hâlâ bekliyor; client
yalnız liderin tıklamasını yollar.

**2026-12-28 (U16 `neo` ve `obsidian`, Arayüz Tasarımcısı, commit'lendi):** iki temaya `party` ekranı, hedef tahtasının dört grup düğmesi ve özgün
simgeleri eklendi; yukarıdaki kırmızı sözleşme testi artık yeşil. Ayrıntı `docs/client/ui.md` "Parti (U16)" ve "Görevler". Doğrulama:
`every_theme` testleri (6), önizleme üç ölçekte ve 1280 x 720'de öbür ekranlarla, oyunda grupsuz giriş (iki tema 0 uyarı). **Doğrulanmadı:** oyunda
gerçek grupla görünüm, gerçek pencerede fare; workspace testleri yeniden koşulmadı (Rust koduna dokunulmadı). İkili yeniden kurulmadı, gerekmez.

**2026-12-29 (F4.36c quest'lerde parti, Files Geliştirici, commit'lendi):** partideki birinin öldürdüğü canavar liderin görevlerine sayılıyor
(`party_kill`), betikler partiyi sorabiliyor (`party.*`, on bir fonksiyon). Ayrıntı `docs/game/phase4-game-service.md` F4.36c. Doğrulama: clippy sıfır
uyarı; workspace testleri 2811 yeşil, 70 atlandı (gerçek MariaDB testleri koşulmadı: db koduna dokunulmadı); sekiz kural bozuldu, hepsi yakalandı;
iki client'lı test gerçek quest ağacıyla. `channel-1` yeniden kuruldu (imaj doğrulandı); canlıda test hesabı partisizken
bir canavar öldürdü, sunucu loglarında yeni hata yok. Release client yenilenmedi (client kodu değişmedi). **Doğrulanmadı:** canlıda iki oyuncuyla; at
sınavları oyunda başlatılamıyor (`horse.*` yok). **Bulgu (karar kullanıcının):** özgünde oyuncu diyalogdayken hiçbir olay betiği başlamaz; bizde öldürme,
seviye, eşya ve çıkış olaylarının ilk betiği yine çalışıyor ve yanıt bekleyen bir betik açık diyaloğun yerine geçiyor. Öneri: özgündeki gibi yapmak.
**Sıradaki:** sandık ve depo (kullanıcı sırası, 12-28), sonra zindanlar, lonca.

**2026-12-29 (F4.37 depo ve nesne market deposu, sunucu; Files Geliştirici, commit'lendi):** iki depo sunucuda çalışıyor: açma, parola, koyma, alma, depo içinde
taşıma, depocu görevi. Paket tablosu ve kurallar `docs/game/phase4-game-service.md` F4.37. Doğrulama: clippy sıfır uyarı; workspace testleri 2841 yeşil, 70 atlandı
(gerçek MariaDB testleri koşulmadı: db koduna dokunulmadı); on bir kural bozuldu, hepsi yakalandı. `channel-1` yeniden kuruldu (imaj doğrulandı). Canlıda test hesabıyla,
geçici bir denemeyle: eşya depoya kondu, veritabanında `SAFEBOX` satırı görüldü, ikinci girişte geri alındı. Release client yenilenmedi.
**Doğrulanmadı:** canlıda nesne market, parola değiştirme, depocuyla konuşma, takas / dükkân kilidi, ölünce kapanma (hepsi testlerde geçti); gerçek pencere (client'ta yok).
**Bulgu:** Rust client'ın çerçeve tablosunda 85 ve 128 numaralı paketler 59 bayt, sunucu 80 yolluyor: içinde eşya olan depo açılırsa client'ın bağlantısı bozulur.
Düzeltme ve depo penceresi Client Geliştirici'ye devredildi. **Eksik:** depo hareketleri `hyn_log`'a yazılmıyor; önce araçlara etiket eklenir (`SAFEBOX_PUT`, `SAFEBOX_GET`,
`MALL_GET`; Tool Developer'a devredildi), sonra sunucuda `GameEventKind`'a üç tür ve `connection/storage.rs`'e kayıt, `KURULUM.md` listesine satır (DB Admin).
**Kullanıcıdan bekleyenler:** depo parolası hash'lensin mi (öneri: evet).
**Sıradaki:** sandık (kapsamı kullanıcıyla netleşecek), sonra zindanlar, lonca.

**2026-12-29 (U17 depo ve nesne market penceresi, Client Geliştirici, commit'lendi):** Rust client'ta iki depo var: açma, şifre sorusu, eşya koyma / taşıma / alma, şifre
değiştirme, envanterdeki market düğmesi. Çerçeve tablosunda 85 ve 128 numaralı paketler 59 yerine 80 bayt (yukarıdaki bulgu kapandı; F4.37'nin "Client:" notu
artık eski). Ayrıntı ve özgünden farklar `docs/client/ui.md` "Depo ve nesne market deposu (U17)". Doğrulama: clippy sıfır uyarı; workspace testleri 2864 geçti,
70 atlandı (gerçek MariaDB testleri koşulmadı: db koduna dokunulmadı), **1 kırmızı** (`every_theme_of_the_repository_keeps_every_screen_contract`: üç yeni ekran `classic`,
`neo` ve `obsidian`da yok; Tool Developer'a ve Arayüz Tasarımcısı'na devredildi, o zamana kadar `modern`den ödünç alınır); on iki kural bozuldu, hepsi yakalandı.
Canlıda test hesabıyla, başsız: Depocu'dan satın alma, şifre sorusu, yanlış şifre, değiştirme ve geri alma, eşya koyma / taşıma / alma, market düğmesi, uzaklaşınca kapanma.
**Doğrulanmadı:** gerçek pencerede fare; içinde eşya olan market ve marketten alma; üç sayfalık depo; ölünce kapanma. `build/release/hyunasf-app` yeniden kuruldu; yığına
dokunulmadı. **Bulgu (karar kullanıcının):** Depocu'dan depo almamış hesaba `/safebox_open` depoyu yine açıyor; o hesapta şifre değiştirme hep "Yanlış şifre" der.

**2026-12-29 (U17 temaları, Arayüz Tasarımcısı, commit'lendi):** `neo` ve `obsidian` temalarına `storage`, `storage-password`, `storage-password-change` ekranları
yazıldı; yeni resim yok, Rust koduna dokunulmadı. Yerleşim `docs/client/ui.md` "Depo ve nesne market deposu (U17)" tema satırında. Doğrulama: `cargo test -p hyunasf-app --lib
every_theme` 7 yeşil (`classic` dosyaları da yerindeydi); önizleme 1x, 1,5x, 2x, 0 uyarı; test hesabıyla başsız 1280 x 720'de iki temada depo + market + envanter üst üste
binmiyor, şifre değiştirme kutusu `*` gösteriyor. **Doğrulanmadı:** şifre sorusu oyunda (hesap sorusuz açıldı; yalnız önizleme), gerçek pencerede fare, içinde eşya olan depo
oyunda. İkili ve yığın yeniden kurulmadı (tema dosyaları derlenmez). **Bulgu (karar kullanıcının):** `obsidian` envanteri 1280 x 720'de ekrandan uzun, başlığının üst
kenarı dışarıda kalıyor (bu işten önce de böyleydi).

**2026-12-29 (U17 klasik tema, Tool Developer, commit'lendi):** `storage`, `storage-password` ve `storage-password-change` ekranları klasik tema için üretildi
(`tools/client-ui/classic-theme-names.json`: üç yeni girdi) ve `src/client/app/themes/classic/` altına kopyalandı; öbür üretilmiş ekranlar değişmedi. Ayrıntı
`docs/client/ui.md` "Depo ve nesne market deposu (U17)", "Klasik tema". Doğrulama: clippy sıfır uyarı; workspace testleri 2865 geçti, 70 atlandı, kırmızı yok (sözleşme testi
ve depodaki klasik temayı üretici çıktısıyla karşılaştıran test dahil; ona üç ekranın denetimi eklendi); `interface_viewer` ile üç ekran ve `mall` sınıfıyla `storage`
0 uyarı, çizimlere bakıldı. **Doğrulanmadı:** klasik temayla depo oyunda ve gerçek pencerede. İkili ve yığın yeniden kurulmadı (yalnız veri ve test değişti).
**Bulgu (Client Geliştirici'nin):** şifre sorusunun başlığını mantık yazmıyor; market için de "Depo Şifresi" görünür (özgünde "Şifre").

**2026-12-29 (F4.37b depo kayıtları ve F4.38a sandık açma, Files Geliştirici, commit'lendi):** depoya konan, depodan ve nesne marketten alınan eşya `hyn_log`'a yazılıyor;
sandıklar açılıyor, içindekiler (eşya ya da canavar) `special_item_group.txt`'ten geliyor. Kurallar, farklar ve taşınmayanlar `docs/game/phase4-game-service.md` F4.37 "Log" ve
F4.38a. Doğrulama: clippy sıfır uyarı; workspace testleri 2876 yeşil, 70 atlandı (gerçek MariaDB testleri koşulmadı: db servisinin SQL'ine dokunulmadı), **1 kırmızı**
(`every_code_is_described_in_the_document_of_the_database`: `KURULUM.md`'de üç yeni olay kodunun satırı yok; DB Admin'e devredildi; **kapandı, 2026-12-29:** satırlar eklendi, `cargo test -p hyunasf-protocol` 38 yeşil, kırmızı yok); on bir kural
bozuldu, hepsi yakalandı. `channel-1` yeniden kuruldu (imaj doğrulandı). Canlıda test hesabıyla: 50187 açıldı (altı ödül, sohbet satırları, iç içe sandık), 71057'den çağrılan nesne belirdi,
27001 depoya konup geri alındı (geçici bir ağ denemesiyle); hepsinin satırı veritabanında. Release client yenilenmedi (client kodu değişmedi). **Doğrulanmadı:** canlıda nesne marketten
alma kaydı, saldıran canavar çıkaran sandık, dolu çantayla açma, özgün client. **Bulgular:** başsız client'ta (`modern`) depoya tıklayarak koyma bu oturumda tutmadı, istek sunucuya ulaşmadı; nedeni
araştırılmadı (deneme girdisi de olabilir, Client Geliştirici'nin alanı). Eşya tablosundaki 499 sandık satırının yaklaşık yarısının içeriği tanımlı değil (veri, karar kullanıcının).
**Kullanıcıdan bekleyenler:** ~~sandığın kalanı, depo parolası~~ (karar verildi, 2026-12-29; aşağıdaki paragraf).
**Sıradaki:** F4.38b (onaylanırsa), sonra zindanlar (önce ayrı harita örnekleri tasarımı, `docs/plans/remaining-systems.md`), lonca.

**2026-12-29 (F4.38b sandıkları toplu açma ve içeriğe bakma, F4.37c depo parolası hash'i, Files Geliştirici, commit'lendi):** kararlar (kullanıcı, 29-12): toplu açma ve içerik penceresi
yapılsın; anahtarlı kutular ve özel gün eşyaları (F4.38c) sonra; depo parolası hash'lensin. Sunucu artık CG 172 `OPEN_CHEST` ve CG / GC 222 `CHEST_DROP_INFO` paketlerini işliyor; `safebox.password`
PBKDF2-HMAC-SHA-256 hash'i tutuyor (yeni bağımlılık yok). Kurallar ve orijinalden farklar: `docs/game/phase4-game-service.md` F4.38b, `docs/database/phase3-s5-helpers.md` S5b.
**Göç:** `tools/docker/mariadb/init/50_safebox_password.sql`; çalışan veritabanına uygulandı, db servisi açılışta okunur 1 parolayı hash'ledi. Başka bir kurulumda yeni db servisinden önce elle çalıştırılmalı.
Doğrulama: clippy sıfır uyarı; workspace testleri 2907 yeşil, 70 atlandı; `tools/test-db.sh` 80 yeşil; 11 kural bilerek bozuldu, hepsi yakalandı. `channel-1` yeniden kuruldu (imaj doğrulandı). Canlıda test
hesabıyla (ağdan, penceresiz): iki sandığın içeriği geldi, 2 sandık birden açıldı ve loga tek satır yazıldı, fazla adet ve depo açıkken açma reddedildi; hash'lenen eski parola depoyu açtı, parola değiştirildi, yanlış
harf büyüklüğü reddedildi, eski hâline döndürüldü. **Doğrulanmadı:** client'ın penceresi (henüz yok), özgün client, canavar çıkaran ve yüzlerce sandığın canlıda toplu açılması.
**Sıradaki:** ~~client'ta sandık penceresi~~ (yapıldı, aşağıda); sunucuda zindanlar (önce ayrı harita örnekleri tasarımı, `docs/plans/remaining-systems.md`), sonra lonca.

**2026-12-30 (U18 sandık penceresi, Client Geliştirici, commit'lendi):** Rust client'ta sandığa Ctrl + sağ tık içeriğini gösteriyor, sürgüyle seçilen adet birden açılıyor; düz sağ tık eskisi gibi bir
sandık açar. Kite sürgü (`slider`) geldi. Ayrıntı ve özgünden farklar `docs/client/ui.md` "Sandık penceresi (U18)". Doğrulama: clippy sıfır uyarı; workspace testleri 2930 geçti, 70 atlandı (gerçek MariaDB
testleri koşulmadı: db koduna dokunulmadı), **1 kırmızı** (`every_theme_of_the_repository_keeps_every_screen_contract`: `classic`, `neo`, `obsidian` içinde `chest.ui` yok; Tool Developer'a ve
Arayüz Tasarımcısı'na devredildi, o zamana kadar `modern`den ödünç alınır); on bir kural bozuldu, hepsi yakalandı. Canlıda test hesabıyla, başsız: iki sandığın içeriği ve ipucu, 4 sandıktan 2'sini açma,
tek açma, içeriği tanımsız sandık, tema değişimi. **Doğrulanmadı:** gerçek pencerede fare; canlıda çok sayfalı sandık, seviye / dükkân / takas retleri, yüzlerce sandık. `build/release/hyunasf-app` yeniden
kuruldu; yığına dokunulmadı. **Kullanıcıdan bekleyenler:** pencereyi açan hareket (şimdi Ctrl + sağ tık, varsayım); istiflenmeyen sandıklarda (50187, 50188) sürgü hep 1'de kalır, çünkü yalnız o
hücredeki yığını sayar; sunucu ise bütün yığınları sayıyor: üst sınır çantadaki toplam olsun mu (öneri: evet).

**2026-12-30 (U18 sandık penceresi, `neo` ve `obsidian` temaları, Arayüz Tasarımcısı, commit'lendi):** iki temaya `chest.ui` + `chest.css` yazıldı; pencere artık `modern`den ödünç alınmıyor. Pencere
çantaların solunda açılır, 1280 x 720'de envanter ve özel envanterle üst üste binmez. Ayrıntı `docs/client/ui.md` "Sandık penceresi (U18)". Doğrulama: önizleme 1x / 1,5x / 2x, 0 uyarı; oyunda başsız,
test hesabıyla: içerik, ipucu ve sürgü iki temada, 2 sandık birden açma `neo`da; sözleşme testi yeşil. **Doğrulanmadı:** gerçek pencerede fareyle sürükleme; çok sayfalı sandık oyunda. ~~Kırmızı test~~
(düzeltildi, Client Geliştirici, 2026-12-30): `every_theme_shows_the_chest_and_keeps_it_over_a_change_of_theme` `classic`te kırmızıydı, çünkü testin sahte ölçücüsü her resmi 32 x 32 sayıyordu ve `classic`in
sürgüsü boyunu resimden aldığı için tutamağa yol kalmıyordu. Ölçücü artık sürgünün iki resmine paketteki boylarını veriyor (yol 175 x 12, tutamak 53 x 12); test dört temada yeşil, beklenen değerler aynı. İkili ve yığın yeniden kurulmadı (tema dosyaları derlenmez).

**2026-12-30 (U18 klasik tema, Tool Developer, commit'lendi):** `chest` ekranı klasik tema için üretildi (`tools/client-ui/classic-theme-names.json`: `chestdropwindow` girdisi) ve
`src/client/app/themes/classic/` altına kopyalandı. Üretici sürgüyü artık "biçimin karşılayamadığı tür" saymıyor (kitte var; rapordaki sayı 95 -> 81); bu yüzden `common.css`te bir yorum
satırı değişti, öbür üretilmiş ekranlar aynı. Ayrıntı `docs/client/ui.md` "Sandık penceresi (U18)". Doğrulama: clippy sıfır uyarı; bütün workspace'te 2930 geçti, 70 atlandı, 1 kırmızı
(yukarıdaki sahte ölçücü; düzeltildikten sonra app, ui ve araç testleri yeniden koşuldu: 1309 geçti, kırmızı yok); depodaki klasik temayı üretici çıktısıyla karşılaştıran teste `chest`
denetimi eklendi; `interface_viewer` 1x ve 2x, tek ve çok sayfa, sürgü başta / ortada / sonda, 0 uyarı, çizimlere bakıldı. Release `hyunasf-tools` ve `hyunasf-toolkit` yenilendi.
**Doğrulanmadı:** klasik temayla sandık oyunda ve gerçek pencerede; ortada açılan pencerenin 1280 x 720'de özel envanterle üst üste binmesi (özgündeki yer korundu).

**2026-12-30 (zindanların tasarımı ve düşürme tablolarına okuma erişimi, Files Geliştirici, commit'lendi):** ayrı harita örneklerinin tasarımı yazıldı: `docs/plans/dungeons.md`
(orijinalin incelemesi, altı maddelik tasarım, dilimler F4.39a-f). Bu paragrafın işinde zindan kodu yazılmadı. Taşınacak içerik `dungeon_info.json`'daki yedi zindandır; client'ta ve protokolde değişiklik
gerektirmez (pencere hariç). Ayrıca araçların isteği yapıldı: `DropTables::groups_of`, `monsters_with_groups`, `table_item_chance` (davranış aynı; `docs/progress/tools-requests.md`). Doğrulama: clippy sıfır uyarı;
workspace testleri 2933 yeşil, 70 atlandı (gerçek MariaDB testleri koşulmadı: db koduna dokunulmadı); dört kural bozuldu, hepsi yakalandı. Yığın ve release client yeniden kurulmadı (oyunda değişen bir şey yok).
**Bulgular (karar kullanıcının):** `SufferingSouls` zindanının betiği orijinalde de bitirilemez (üç hata, plan belgesinde); yedi zindanın seviye üst sınırı 99, sunucununki 120.
**Kararlar (kullanıcı, 12-30):** tasarım onaylandı, ilk zindan Nemere; `SufferingSouls` sonraya; dört fark yapılacak; zindanlarda üst seviye sınırı yok, yalnız alt sınır. **Sıradaki:** ~~F4.39a~~ (aşağıda).

**2026-12-30 (F4.39a haritaların özel kopyaları, Files Geliştirici, commit'lendi):** bir haritanın ayrı kopyaları açılabiliyor; oyuncu, canavar, yerdeki eşya ve sohbet kopyalar arasında ayrı. GM komutu
`/private <harita no>`; boşalan kopya 5 dakikada siliniyor; içeride oyundan çıkan, girmeden önceki yerinde uyanıyor. Karakter artık haritasını kendisi taşıyor. Ayrıntı ve orijinalden üç fark:
`docs/game/phase4-game-service.md` F4.39a. Doğrulama: clippy sıfır uyarı, workspace testleri yeşil (70 atlandı: gerçek MariaDB testleri; db koduna dokunulmadı), sekiz kural bozuldu, hepsi yakalandı.
Yığın yeniden kuruldu; canlıda test hesabıyla `/private 1`: kopya açıldı, NPC'siz köye girildi, çıkıp girince eski yerde uyandı, boş kopya 300 saniye sonra silindi. Release client değişmedi.
**Doğrulanmadı:** iki gerçek client'ın aynı anda kopyalarda oynaması (testte var), özgün (Wine) client, `/private` 351 (çekirdek 2'nin haritası; köyden açılamaz, F4.39c).
**Sıradaki:** ~~F4.39b~~ (aşağıda).

**2026-12-30 (F4.39b zindana giriş, patron, süre ve çıkış, Files Geliştirici, commit'lendi):** `/dungeon_info create 6191 0` Nemere'yi açıyor: koşullar (yalnız alt seviye sınırı), zindan açıldıktan sonra alınan bedel,
patron, süre, çıkış, bekleme süresi ve kayıtlar; deneme girişi yalnız GM'ye açık. Ayrıntı `docs/game/phase4-game-service.md` F4.39b. Doğrulama: clippy sıfır uyarı; workspace testleri 2985 geçti, 0 kırmızı, 70 atlandı
(gerçek MariaDB testleri; db koduna dokunulmadı); on bir kural bozuldu, dokuzu hemen, ikisi eklenen testlerle yakalandı. Yığın yeniden kuruldu; canlıda test hesabıyla: seviye reddi, giriş, 250.000 altının alınması, patronla
dövüş, hasar kaydının veritabanına yazılması, içeride çıkınca zindanın çıkış yerinde uyanma, boş zindanın 5 dakikada silinmesi. Release client değişmedi. **Doğrulanmadı:** patronun canlıda öldürülmesi, sürenin canlıda dolması, biletli zindanlar (üçü de testte var), öbür
zindanların canlıda açılması, özgün (Wine) client.
**Bulgular (karar kullanıcının):** (1) Rust client karakter listesindeki çekirdek adresini kullanmıyor, girişte hep core1'e bağlanıyor: başka çekirdeğin haritasında kalan karakter boş haritada uyanıyor (Nemere'nin çıkışı
da böyle bir yer olabilir). Orijinal sunucu böyle karakteri kabul etmez ve bağlantıyı kapatırdı; bizimki kabul ediyor. (2) Zindanda "şehirde diril" orijinaldeki gibi oyuncuyu asıl Nemere haritasına götürür; orası boştur.
**Sıradaki:** F4.39c (başka çekirdekten giriş, parti zindanı).

**2026-12-30 (takılı ejderha taşları "Buffi" sekmesinde görünüyordu, Client Geliştirici, commit'lendi):** kullanıcı bildirdi. Envanter penceresi 1112..1123 hücrelerini artık göstermiyor ve
`buffi-*` yuvalarından ya da onlara yapılan hiçbir şeyi isteğe çevirmiyor (taş oradan sorusuz sökülebiliyordu); sekme boş duruyor, tema sözleşmesi aynı. Neden ve ayrıntı: `docs/client/ui.md` "Ejderha taşı ve
arındırma". Doğrulama: clippy sıfır uyarı; workspace testleri 2987 geçti, 0 kırmızı, 70 atlandı (gerçek MariaDB testleri; db koduna dokunulmadı); yeni testler dört temada gerçek imleç olaylarıyla, beş kural
bozuldu, hepsi yakalandı. Canlıda test hesabıyla, başsız, `modern`: 1113'e takılan yakut taş penceresinde göründü, Buffi sekmesi boştu, oradaki sağ tık ve sürükleme taşı yerinden oynatmadı, taş penceresi sökmeden
önce sordu. **Doğrulanmadı:** gerçek pencerede fare; altı taşın birden canlıda görünmesi (testte var; kullanıcının karakteri açılmadı). Release client yeniden kuruldu; yığına dokunulmadı.

**2026-12-30 (U19 giriş ekranı, Client Geliştirici, commit'lendi):** Rust client'ın giriş ekranı artık temalı: hesap / şifre, açık ya da kapalı olduğu görünen kanallar, altı kayıtlı hesap (`F1`-`F4`), vazgeçme, çıkış;
karakter listesinde `Esc` giriş ekranına döner. Ayrıntı: `docs/client/ui.md` "Giriş ekranı (U19)". Doğrulama: clippy sıfır uyarı; workspace testleri 3007 geçti, 70 atlandı, **1 kırmızı:** her tema x her ekran sözleşme
testi, çünkü `neo` ve `obsidian` temalarının `login` dosyaları yok (Arayüz Tasarımcısı'na devredildi; oyunda ekranı `modern`den ödünç alırlar). Canlıda test hesabıyla, başsız: akışın tamamı `ui.md` "Görevler" U19'da.
**Doğrulanmadı:** gerçek pencerede fare ve klavye; ikinci kanala giriş (kapalıydı). Release client yeniden kuruldu; yığına dokunulmadı.
**Sıradaki (öneri):** ~~U20 karakter seçme / silme~~ (aynı gün, aşağıda), karakter oluşturma ve krallık seçme ekranları. **Kullanıcıdan bekleyenler:** kayıtlı şifreler düz metin dosyada (0600) kalsın mı, sistemin anahtarlığına mı geçsin
(yeni bağımlılık ister).

**2026-12-30 (U19 tema: `neo` ve `obsidian` giriş ekranı, giriş görselleri, Arayüz Tasarımcısı, commit'lendi):** iki tasarım temasının `login` dosyaları yazıldı, `neo`, `obsidian` ve `modern` için yerel ComfyUI ile
giriş arka planı üretildi; `modern/login.css` içinde yalnız arka planın yolu ve karartması değişti. Ayrıntı: `docs/client/ui.md` "Giriş ekranı (U19)". Doğrulama: `cargo test -p hyunasf-app --lib` 667 test yeşil (yukarıdaki
1 kırmızı kapandı); başsız, canlı kanal durumuyla 1280x720, 1600x1080 ve 2x. **Doğrulanmadı:** gerçek pencerede fare; clippy ve workspace testleri yeniden koşulmadı (Rust koduna dokunulmadı). Release client yeniden
kuruldu. **Bulgular:** `modern`de altıncı kanal kesiliyor ve yeni arka planda logo yok (Client Geliştirici). **Kullanıcıdan bekleyenler:** üç görselin ve iki yerleşimin onayı.

**2026-12-30 (Hyuna logosu, Arayüz Tasarımcısı, commit'lendi):** karar (kullanıcı, 12-30): Nidavelir logosu kalkıyor, tamamen Hyuna'ya dönülüyor. Elektrikli HYUNA logosu çizildi, `neo`, `obsidian` ve `modern` giriş ekranına
kondu (`modern/login.css` içinde yalnız logo satırı değişti). Doğrulama: `cargo test -p hyunasf-app --lib`; başsız 1280x720 üç tema, `obsidian` 2x ve 800x600. **Doğrulanmadı:** gerçek pencere. **Kalan (Client Geliştirici):**
yok; ikisi de aynı gün kapandı: `servers.conf` adı `Hyuna`, `classic` logosuz arka plan + Hyuna logosu (ayrıntı `docs/client/ui.md` "Giriş ekranı (U19)" "Logo"). Doğrulama: clippy sıfır uyarı; workspace testleri 3008 yeşil,
70 atlandı (biri yarıda kırmızıydı, düzeltilip araç ve client testleri yeniden koşuldu); `classic` başsız 1280x720, 800x600 ve 2x. **Doğrulanmadı:** gerçek pencere. Release client yeniden kuruldu; yığına dokunulmadı.
**Bulgular (karar kullanıcının):** eski ad paketlerde iki yerde daha duruyor: `locale/tr/locale_quest.txt` 26705 ve 26802 ("... Nidavelir boyunca ortaya çıktı"; sunucunun `locale` verisinde bu numaralar aranınca çıkmadı) ve 9543 numaralı
NPC'nin (`nidavelir2_npc_001`, "Oven") dokusundaki "N" amblemi. Resimlerin hepsine bakılmadı.
**Yenilendi (kullanıcı isteği, aynı gün):** logo turuncu, yıldırım yazıdan arkadaki plakaya geçti, harfler baştan çizildi. Aynı dosya adı ve boy; `neo`, `obsidian`, `modern` güncel, `classic` aynı dosyayı `modern`den okur. 667 test yeşil; başsız bakıldı, gerçek pencerede denenmedi.
`classic` yeni logoyla ayrıca denetlendi (Client Geliştirici): 1280x720, 800x600 ve 2x önizlemede logo ortada, tahtaya ve çıkış düğmesine değmiyor; `#logo` konumu değişmedi.
**Son hâli (karar, kullanıcı, 12-30):** yerel modelin ürettiği dövme plakalı logo seçildi; `neo`, `obsidian`, `modern` dosyaları yenilendi, `classic` `modern`inkini kullanır. Dört temada başsız bakıldı, gerçek pencerede denenmedi; öncekilerin hiçbiri kullanılmıyor.

**2026-12-30 (U19 `modern` kalanları, Client Geliştirici, commit'lendi):** yukarıdaki iki bulgu kapandı: `modern` giriş ekranında altı kanal ve altı kayıtlı hesap kesilmeden, aynı hizada görünür; oyunun logosu ayın
altında ayrı parçadır. Yalnız `themes/modern/login.{ui,css}` değişti. Doğrulama: `cargo test -p hyunasf-app --lib` 667 test yeşil; önizleme üç boyda, oyun başsız ve canlı kanal durumuyla. **Doğrulanmadı:** gerçek
pencerede fare; clippy ve workspace testleri koşulmadı (Rust koduna dokunulmadı). Temalar diskten okunur, release client'ı yeniden kurmak gerekmedi.

**2026-12-30 (U20 karakter seçme ve yükleme ekranları, Client Geliştirici, commit'lendi):** düz metin karakter listesinin yerine temalı ekran geldi: dört yer, seçili karakterin 3B hâli, bilgileri, silme; oyuna girerken ve
ışınlanırken yükleme ekranı, çubuğu gerçekten yüklenen haritayı gösteriyor ve pencere donmuyor. Ayrıntı: `docs/client/ui.md` "Karakter seçme ve yükleme ekranları (U20)". Doğrulama: clippy sıfır uyarı; workspace testleri 3031 yeşil, 70 atlandı, 1 kırmızı (tema sözleşmesi, `neo` / `obsidian` dosyaları gelince yeşile döner); kurallar bozuldu, testler yakaladı; canlıda test
hesabıyla, başsız. **1 kırmızı test bekleniyor:** her tema x her ekran sözleşme testi, çünkü `neo` ve `obsidian` dosyaları yok (Arayüz Tasarımcısı'na devredildi; oyunda `modern`den ödünç alınır). **Doğrulanmadı:** gerçek
pencerede fare ve klavye; canlıda karakter silme; karaktersiz hesap. Release client yeniden kuruldu; yığına dokunulmadı.
**Bulgu:** oyunda giyilen kostüm karakter listesine yansımıyor (sunucu eksiği, Files Geliştirici'ye devredildi). **Sıradaki (öneri):** U21 karakter oluşturma ve krallık seçme ekranları (sunucu tarafı hazır).

**2026-12-30 (F4.40 giyilen kostüm karakter listesinde, Files Geliştirici, commit'lendi):** giyilen gövde, saç ve silah kostümü artık kayda ve bir sonraki girişte karakter listesine geçiyor; ayrıntı:
`docs/game/phase4-game-service.md` F4.40. Yukarıdaki U20 bulgusunu kapatır. Doğrulama: clippy sıfır uyarı; workspace testleri 3033 yeşil, 70 atlandı, 1 kırmızı (beklenen tema sözleşmesi); `test-db.sh` 80 yeşil; kural bozuldu, testler yakaladı;
canlıda test hesabıyla, başsız: oyuna girip çıkınca seçme ekranı giyili kostümü gösterdi. **Doğrulanmadı:** canlıda kostümü elle giyip çıkmak (kostüm zaten takılıydı); özgün Wine client. Yığın yeniden kuruldu (channel-1).
**Bulgu:** `mount_vnum` ve `pet_vnum` da aynı şekilde yaratılıştaki değerde kalıyor (yapılmadı). **Kullanıcıdan bekleyenler:** kostüm çıkarılınca listedeki alan 0 olsun mu (öneri: evet; şimdi özgündeki gibi kalıyor).

**2026-12-30 (U20 tema: `neo` ve `obsidian` karakter seçme ve yükleme ekranı, üç temanın görselleri, Arayüz Tasarımcısı, commit'lendi):** iki tasarım temasının `character-select` ve `loading` dosyaları yazıldı;
`neo`, `obsidian` ve `modern` için yerel ComfyUI ile birer seçme arka planı ve dörder yükleme görseli üretildi; `modern`de yalnız resim yolları, karartma ve `picture-2..4` kuralları değişti. Ayrıntı: `docs/client/ui.md`
"Karakter seçme ve yükleme ekranları (U20)". Doğrulama: `cargo test -p hyunasf-app --lib` 689 test yeşil (yukarıdaki 1 kırmızı kapandı); önizleme dört boyda, oyun başsız ve canlı. **Doğrulanmadı:** gerçek pencerede
fare; canlıda silme; clippy ve workspace testleri koşulmadı (Rust koduna dokunulmadı). Temalar diskten okunur, release client yeniden kurulmadı. **Bulgu:** ComfyUI varsayılan ayarla Flux yüklerken makinenin belleğini
tüketti (18:06'da çekirdek ComfyUI'yi ve bir tarayıcı sürecini kapattı). Çalışan yol: bellek sınırı (`systemd-run --user -p MemoryMax=16G -p MemorySwapMax=3G`), `start-rocm.sh --fp8_e4m3fn-text-enc
--disable-pinned-memory --fast-disk` ve `VAEDecodeTiled`; resim başına yaklaşık 18 saniye. **Kullanıcıdan bekleyenler:** on beş görselin ve iki yerleşimin onayı.

**2026-12-31 (F4.41 gardırop, Client Geliştirici, commit'lenmedi):** kullanıcının indirdiği kostüm arşivlerindeki her yeni görünüm oyunda: 1877 eşya (kıyafet, saç, silah, kanat, binek, hayvan) ve 146 mob. Rust client artık
kıyafetin ve kanadın parıltısını, yalnız efektten oluşan kanat ve silahları da çiziyor. Ayrıntı ve eklenemeyenler: `docs/game/phase4-game-service.md` F4.41; numaralar: `docs/game/wardrobe.md`; parıltı: `docs/client/game.md` "Ekipman parıltısı".
Doğrulama: clippy sıfır uyarı, workspace testleri 3036 yeşil, 70 atlandı; `test-db.sh` yeşil; iki kural bozuldu, testler yakaladı; canlıda erkek surada iki set, iki binek, bir hayvan. **Doğrulanmadı:** öbür sınıflar ve kadın
karakterler canlıda, kalan setler tek tek, gerçek pencere, kare hızı ve bellek. Release client ve yığın (channel-1) yeniden kuruldu. **Bulgu:** yeni silah modellerinin bir kısmında normali sıfır köşeler var (çizim düzgün);
`tools/hyunasf-tools/tests/granny_real_data.rs` örneklemesi bunlara denk gelirse kırılır (şimdi yeşil). **Kullanıcıdan bekleyenler:** arşivin izin notu yüzünden paketlerin herkese açık depoya girip girmeyeceği; eşyaların nasıl elde edileceği ve efsunları.

**2026-12-31 (Araçlar: normali eksik modeller, commit'lenmedi):** F4.41'deki bulgu kapandı: `granny_real_data.rs` normal denetimi tam sıfır normalleri "normali yok" sayar, sıfır olmayanların en az %90'ının birim uzunlukta
olmasını ister; köşesi olup hiç normali olmayan mesh hatadır. Doğrulama: bütün eşya ve mob modelleri tarandı (2619 model, 6396 mesh): eski kurala 63 mesh takılıyordu, yeni kurala takılan yok, normallerinin hepsi sıfır olan mesh yok;
`granny_real_data` 7 test yeşil, clippy sıfır uyarı. **Doğrulanmadı:** workspace testlerinin tamamı koşulmadı (yalnız bu test dosyası değişti).

**2026-12-31 (U22 gardırop sistemi, istemci, commit'lenmedi):** kullanıcı isteği: kostüm kırılıp görünümü kalıcı saklanır, saklanan görünüm bonus vermeden kuşanılır, şablon olarak kaydedilir. İstemci yazıldı (`U`, envanter düğmesi, kerpeten imleci,
kırma sorusu, `modern` ve `classic` temalar; arayüz kitine `pointer-image` / `pointer-hotspot`). **Sunucu dilimi (F4.42) yok: şimdi hiçbir kostüm kırılmaz**, pencere sunucuyu bekler. Tasarım, sözleşme, varsayımlar: `docs/plans/wardrobe-system.md`; ekran: `docs/client/ui.md` "Gardırop (U22)".
Doğrulama: clippy sıfır uyarı; workspace testleri 3059 yeşil, 70 atlandı, 1 kırmızı (tema sözleşmesi: `neo` / `obsidian` `wardrobe` dosyaları bekleniyor; oyunda `modern`den ödünç alınır); canlıda başsız pencere, kerpeten, soru, iki ret, vazgeçme. **Doğrulanmadı:** kırma / kuşanma / şablon gerçek
sunucuyla, gerçek pencerede fare. Release client yeniden kuruldu, yığına dokunulmadı. **Kullanıcıdan bekleyenler:** plandaki varsayımlar (hesaba mı karaktere mi, süreli kostüm, kanat, hayvansız görünüm).

**2026-12-31 (Araçlar: klasik envanterde gardırop düğmesi, commit'lenmedi):** U22'nin açık maddesi kapandı: `wardrobe-button` klasik envanterde özel envanter düğmesinin hemen altında (0, 160; resimler `ui/game/taskbar/costume_button_01..03.tga`), ad tablosundan
(`classic-theme-names.json`, `additional_parts` + `state_rules`) üretildi. Doğrulama: üretimin önceki ve sonraki çıktısında 136 ekrandan yalnız `inventory` değişti; önizleme 2x (temel ve kostüm sayfası, ipucu), 0 uyarı; başsız oyunda (`classic`, test hesabı) tıklama pencereyi açtı (`gardırop: açık`);
clippy sıfır uyarı; workspace testleri 3059 yeşil, 70 atlandı, 1 kırmızı (`neo` / `obsidian` `wardrobe` dosyaları bekleniyor). `themes/classic/wardrobe.{ui,css}` elle yazılmıştır, üretici karşılaştırması onu atlar. **Doğrulanmadı:** gerçek pencerede fare. Release client'ın yeniden kurulması gerekmedi (temayı klasörden okur).

**2026-12-31 (U22 tema: `neo` ve `obsidian` gardırop, Arayüz Tasarımcısı, commit'lenmedi):** iki temanın `wardrobe` dosyaları, kerpeten imleçleri, envanterde gardırop düğmesi; `question` metni satır satır ortalanıyor. Ayrıntı: `docs/client/ui.md` "Gardırop (U22)".
Doğrulama: `cargo test -p hyunasf-app --lib` 711 yeşil (tema sözleşmesi kapandı); önizleme üç ölçekte; canlıda başsız iki temada pencere ve kerpeten. **Doğrulanmadı:** dolu gardırop gerçek sunucuyla (F4.42), gerçek pencerede fare; clippy ve workspace testleri koşulmadı
(Rust koduna dokunulmadı). Temalar diskten okunur, release client yeniden kurulmadı. **Bulgu (Client Geliştirici):** resim olan `item-mark` yüksek eşyada yalnız üst hücreye çizilir (`ui/src/paint.rs`). **Kullanıcıdan bekleyenler:** iki yerleşimin ve kerpetenin onayı.

**2026-12-31 (F4.42 gardırop, sunucu, Files Geliştirici, commit'lenmedi):** gardırop çalışıyor: kostüm kırılıp görünümü hesaba geçiyor, seçilen görünüm bonus vermeden kuşanılıyor (kıyafet, saç, kanat, her silah türü, binek, hayvan), en çok 10 şablon saklanıyor.
Kırma tek SQL işlemidir; kopmada ya eşya ya görünüm kalır. Ayrıntı: `docs/game/phase4-game-service.md` F4.42; varsayımlar: `docs/plans/wardrobe-system.md`. Yeni betik `60_wardrobe.sql` çalışan hacme uygulandı. Doğrulama: clippy sıfır uyarı; workspace testleri 3082
yeşil, 73 atlandı; `tools/test-db.sh` yeşil; canlıda test hesabıyla başsız: kıyafet, saç ve binek kostümü kırıldı, görünümler ve `Kış şöleni` şablonu yeniden girişte geri geldi, saldırı ve savunma değişmedi, veritabanında kırılan eşya kalmadı. Yığın (`channel-1`) ve release client
yenilendi. **Doğrulanmadı:** canlıda silah, binek ve hayvan görünümünün çizimi, karakter seçme ekranı ve ikinci bir oyuncunun gözünden görünüm (testlerde geçti); gerçek pencerede kerpeten; Wine client'ı. **Not:** kurallar
aşağıdaki paragrafta kesinleşti.

**2026-12-31 (F4.42 gardırop kararları, sunucu, Files Geliştirici, commit'lenmedi):** kullanıcı kararları uygulandı: koleksiyon karakterindir ve karakterle silinir; başka cinsiyetin kostümü kırılamaz (başka sınıfınki kırılır); en çok 20 şablon; cinsiyet değişince
gardırop boşalır ve bu önceden söylenir. Cinsiyet değişimi (71048, `pc.change_sex`) bunun için taşındı; quest'e ve `translate.lua`'ya uyarı satırı eklendi, quest ağacı yeniden derlendi. Ayrıntı: `docs/game/phase4-game-service.md` F4.42; kurallar: `docs/plans/wardrobe-system.md`.
Doğrulama: clippy sıfır uyarı; workspace testleri 3086 yeşil, 74 atlandı; `tools/test-db.sh` yeşil; canlıda test hesabıyla başsız uyarı, değişim, boş gardırop ve yeniden giriş. Çalışan hacmin tablosu taşındı (görünümler onları kıran karakterde kaldı), yığın (`channel-1`)
ve release client yenilendi. **Doğrulanmadı:** canlıda başka cinsiyetten kostümün reddi, karakter silme ve 20 şablon (testlerde geçti); gerçek pencere; Wine client'ı. **Kullanıcıdan bekleyenler:** cinsiyet değişince takılı gerçek kostüm ne olsun (şimdi orijinaldeki gibi
takılı kalıyor; saç kostümü öteki cinsiyette çizilemeyebiliyor).

**2026-12-31 (U22 kesinleşen kurallar, istemci, commit'lenmedi):** başka cinsiyetin kostümü için kırma sorusu artık açılmaz, "Başka cinsiyetin kostümü kırılamaz." denir; başka sınıfınki kırılabilir. Kırmama nedenleri tek saf fonksiyonda (`Wardrobe::reason_not_to_break`). Ayrıntı: `docs/client/ui.md` "Gardırop (U22)".
Doğrulama: clippy sıfır uyarı; workspace testleri 3089 yeşil, 74 atlandı; 20 şablon dört temada testte tekerlekle ve önizlemede sonuna kadar kaydırıldı; canlıda test hesabıyla başsız: kadın karakterde erkek kıyafetinin reddi, iki cinsiyete uygun kıyafette soru. **Doğrulanmadı:** 20 şablon gerçek sunucuyla,
başka sınıfın kostümü canlıda, gerçek pencerede fare. Release client yenilendi, yığına dokunulmadı. **Bulgu:** `modern` özel envanterde iki hücrelik eşyanın hücre çizgisine denk gelen tıklama eşyaya ulaşmıyor gibi (bir noktada görüldü, incelenmedi).

**2026-12-31 (U22 hayvanlar, istemci, commit'lenmedi):** hiçbir hayvan (254 eşya) kırılamıyor ve gardıropta görünemiyordu: client'ın `item_proto`sunda 34'ten büyük eşya türleri sunucudakinden bir eksik (hayvan 35 / 36). Düzeltildi (`item_catalog::item_type`); aynı nedenle hayvan ve parlatma
eşyalarının ipucu da eksikti. Doğrulama: clippy sıfır uyarı; workspace testleri 3091 yeşil, 74 atlandı; gerçek tablolar testte. Release client yenilendi, yığına dokunulmadı. **Doğrulanmadı:** hayvanı sonuna kadar kırma canlıda, gerçek pencere.
**Karar (kullanıcı):** GM karakterin gardırobunda bütün kostümler kendiliğinden olacak, sonradan eklenenler dahil; sunucu işi, Files Geliştirici'ye devredildi. Client hazır: gerçek tablolardaki 4384 numara tek seferde yaklaşık 2 ms'de alındı (ölçüm, hayvan düzeltmesinden önce).

**2026-12-31 (F4.42 GM gardırobu, sunucu, Files Geliştirici, commit'lenmedi):** GM karakterin gardırobunda eşya tablosundaki her kostüm, binek ve hayvan kendiliğinden var; kaydedilmez, sonradan eklenen de gelir. GM'liği kalkan karakterde yalnız kırılmış olanlar kalır.
Ayrıntı: `docs/game/phase4-game-service.md` F4.42 "GM karakterin gardırobu"; varsayımlar: `docs/plans/wardrobe-system.md`. Doğrulama: clippy sıfır uyarı; workspace testleri 3096 yeşil, 74 atlandı; canlıda test hesabının GM karakteriyle başsız: 4374 görünüm, kuşanma, yeniden giriş, çıkarma.
Yığın (`channel-1`) yenilendi; release client değişmedi. **Doğrulanmadı:** canlıda GM'liği kalkan karakter, GM'de cinsiyet değişimi, kırmanın reddi ve tabloya yeni kostüm ekleme (testlerde geçti); gerçek pencere; Wine client'ı. **Bulgu (Client Geliştirici, karar kullanıcının):** simgesi olmayan 53233, 53234, 71224,
71225 her GM girişinde ekrana uyarı yazar.

**2027-01-01 (F4.42 GM gardırobunda cinsiyet süzgeci, sunucu, Files Geliştirici, commit'lenmedi):** karar (kullanıcı, 2026-12-31): GM'in gardırobuna yalnız karakterin cinsiyetine uyan görünümler gelir; başka sınıfınkiler listede kalır (`Wardrobe::has_unbroken`).
Ayrıntı: `docs/game/phase4-game-service.md` F4.42. Doğrulama: clippy sıfır uyarı; workspace testleri 3096 yeşil, 74 atlandı; canlıda test hesabının kadın GM karakteriyle başsız: 4374 yerine 3332 görünüm (yalnız erkeğe özel 1042 eşya gitti). Yığın (`channel-1`) yenilendi; release client değişmedi.
**Doğrulanmadı:** erkek GM karakter canlıda (testlerde geçti); gerçek pencere.
**Bulgu:** gardıropta gösterilemeyen 53233, 53234, 71224, 71225'in simge resimleri ve modelleri paketlerde var; yalnız client'ın `item_list.txt`inde satırları eksik. Karar (kullanıcı, 2027-01-01): simgeleri olsun; Client Geliştirici'ye devredildi. (Yapıldı, aşağıda.)

**2027-01-01 (gardıropta gösterilemeyen dört eşya, client verisi, commit'lenmedi):** `hyunasf_costume_tables` paketindeki `item_list.txt`e 53233, 53234, 71224 ve 71225'in simge satırları eklendi; yeni resim çizilmedi. Paketteki öteki 13 dosya ve `Index` bayt bayt aynı.
Eski paket `build/backup/costume-tables-20270101/` altında; `build/nugano/` içindeki kaynak tablolara da işlendi, yeniden üretince kaybolmaz. Doğrulama: gerçek veri testi (eski pakette kırmızıydı); clippy sıfır uyarı; workspace testleri 3097 yeşil, 74 atlandı; canlıda test hesabının
kadın GM karakteriyle başsız: 3336 görünüm, dört uyarı yok, dördü de gardıropta göründü, kuşanıldı, çizildi ve geri alındı. Rust kodu değişmedi: release client yeniden kurulmadı, yığına dokunulmadı. **Doğrulanmadı:** bineklere binmek; erkek GM karakter; gerçek pencere; Wine client'ı.
**Bulgu (client, karar kullanıcının):** Wayne (53234) Bruce'un, Ellie (71225, oyunda "Manu") Manny'nin renkleriyle çiziliyor. `.msm` dosyaları ayrı doku istiyor (`ShapeData` `SourceSkin` / `TargetSkin`); özgün client bunu uygular (`CActorInstance::SetShape`), Rust client canavar, NPC, binek ve hayvanda
yalnız modeli alır (`actor_catalog::model_file_of`, `game_scene.rs` `AnimatedModel::load`). Aynı yolla renk değiştiren öteki yaratıklar da etkilenir. Öneri: ilk şeklin `skins` listesini `ActorAssets`e ekleyip `load_with_skins`e vermek. (Yapıldı, aşağıda.)

**2027-01-01 (yaratıkların kendi renkleri, client, commit'lenmedi):** karar (kullanıcı, 2027-01-01): düzeltilsin. Canavar, NPC, binek ve hayvan modelleri `.msm`deki doku değişimiyle çiziliyor (`actor_catalog::skins_of`, `ActorAssets::skins`); 622 numara etkilenir. Ayrıntı: `docs/client/game.md`.
Doğrulama: birim testi + gerçek veri testi; clippy sıfır uyarı; workspace testleri 3099 yeşil, 74 atlandı; canlıda başsız: Wayne ve Ellie ("Manu") kendi renklerinde, Ellie'ye binilince de; görünümler geri alındı. Release client yenilendi, yığına dokunulmadı.
**Doğrulanmadı:** öteki numaralar tek tek; kare hızı ve doku belleği ölçülmedi (artık yüklenen ek dokular var); gerçek pencere. **Bulgu:** 20364'ün (`npc2/naoki/chick/naoki.dds`) dokusu hiçbir pakette yok, modelin kendi dokusuyla çizilir;
20419 ve 21022'nin `SourceSkin`i modelin kullandığı dokulardan biri değil, değişim bu yüzden etkisiz (yalnız dosya adları karşılaştırıldı).

**2027-01-01 (31 Aralık - 1 Ocak işleri commit'lendi, indirilen kostümlerin verisi hariç):** yukarıda F4.41'den buraya kadar "commit'lenmedi" yazan bütün işlerin kodu, testleri ve belgeleri commit'tedir. **Commit'lenmeyen, yalnız yerelde duran:** indirilen kostüm arşivinin verisi; arşivin notu
"kişisel kullanım içindir, paylaşmadan önce tasarımcısından izin al" diyor ve depo herkese açık: `data/client/pack/hyunasf_wardrobe_*`, `hyunasf_costume_tables.*`, `Index`, `data/server/proto/*`, `data/server/game/monster/*` (146 yeni klasör) ve satır sayılarını sabitleyen `tests/modules/proto/real_data.rs`,
`tests/database/boot_flow.rs`, `tests/database/boot_tables.rs`. Bunlar birlikte commit'lenir ya da birlikte bekler; silme, geri alma. Dört eşyanın simge satırları da bu pakettedir. Pakete bakan iki gardırop testi, paket yoksa atlanır. **Kullanıcıdan bekleyen:** verinin yayınlanıp yayınlanmayacağı.

**Sıradaki (sunucu, kullanıcı sırası 2026-12-17):** ~~F4.20c~~, ~~F4.20d~~ (2026-12-20 yapıldı, F4.20c-2 dahil), ~~AR1 / AR2~~, ~~AR3 / AR4 sunucu kısmı~~, ~~F4.21a binek kostümleri~~ (2026-12-22; ardından öneri F4.21b at) (2026-12-21; canlıya geçti, 2026-12-22; sırada `item_award` atışı kararı; ~~AR7~~ F4.28, 2026-12-27), ~~Q6 köy başlangıç görevleri~~ (Q6a 2026-12-20, Q6b 2026-12-22), F4.12b kalanları (~~durum etkileri~~ F4.23a, 2026-12-23; ~~ok becerileri ve ok hasarı~~ F4.23b, 2026-12-23; ~~buff kaydı ve SP düşümü~~ F4.26, 2026-12-24), araç istekleri (sandık, cube, karışım, balık), sosyal sistemler. **Sıradaki (client, öneri sırası):** U8d-2d (görev penceresinin kalanları: resimler, eşya seçimi, mektup simgeleri; öncelik
kararı kullanıcının), U8g-3b (haritaların kalanı), sunucuda eşya üstüne eşya (yükseltme, taş sökme, efsun), U8c-2b-2
(at / buffi sayfaları; önce karar: binek ve yardımcı client'ta / sunucuda yokken bu sayfalar yalnız gösterim olur).

**Kullanıcıdan bekleyenler:** `hyn_log` (2026-12-24): ~~çalışan veritabanı sunucusuna kurulsun mu~~ (kuruldu, 2026-12-25), ~~kayıtlar ne kadar saklansın~~ (90 / 30 gün / süresiz, 2026-12-28), ~~özel mesajlar kaydedilsin mi~~ (hayır, 2026-12-28); yürüyen binek ve evcil hayvanın yol süresi yürüme hızından mı (şimdiki, öneri) özgündeki gibi koşu hızından mı hesaplansın (F4.21a-3, 2026-12-24); kış setlerinin elde edilişi ve efsunları (F4.25, 2026-12-23); köylerde çimen işareti olmayan zemine çimen eklensin mi (2026-12-23); girişte can / SP özgündeki gibi tamamen dolsun mu (şimdi kayıtlı değer gelir); canavarların kendi kritik / zehir / sersemletme / yavaşlatma şansları (F4.22, F4.23a); durum etkilerinin client'ta çizilmesinin önceliği (F4.23a); ok becerilerinin menziline yay menzili puanı eklensin mi (önce sunucu, sonra client; 2026-12-23); inmiş bineğin efsunları yayayken de sayılsın mı (F4.21a-2, 2026-12-23; şimdi yalnız binekteyken); F4.21b (at) onayı ve ilk giriş hediyeleri kararı (F4.21a); `item_award` eşyalarının atışı kararı; 6-8 Aralık işlerinin gerçek pencerede denenmesi; F4.17a hasar testi;
mip zinciri eksik 39 dokunun yeniden sıkıştırılması kararı.

## SON DURUM — 2026-12-01 gece yarısı (Rust client: gökyüzü kutusu)

**Biten (dilim 4):** gökyüzü kutusu orijinaldeki iki moduyla çiziliyor: renk geçişi bantları (tam; önceki iki renkli
yaklaşım kaldırıldı) ve yüz resimleri; kutu oranı (`Scale`) ve "dosyası olmayan yüz köşe renklerini gösterir" kuralı
dahil. Ayrıntı: `docs/client/game.md` "Gökyüzü kutusu". Kod: `render/src/sky_box.rs`, `shaders/sky.wgsl`,
`app/src/sky_box.rs`, `MapWorld::open` (artık `renderer` de alıyor). `FrameView::sky` / `SkyGradient` ve kare
uniform'undaki iki gökyüzü rengi kaldırıldı; gökyüzü `DrawList::draw_sky_box` ile gelir.

**Doğrulama:** `cargo test -p hyunasf-app -p hyunasf-render` yeşil (yeni: plan testleri 4, offscreen gökyüzü testi 1),
clippy temiz. `map_viewer` başsız ekran görüntüleri: c1 (Wine'daki mavi), capedragonhead (resimli, dört yön + köşeler +
tepe), a3 (renk geçişi). Oyun `$HYUNASF_TEST_LOGIN` ile başsız açıldı (gökyüzü kadrajda değildi; yalnız yolun çalıştığı görüldü).
**Doğrulanmayan:** gerçek pencerede görünüm; Wine ile yan yana resimli bir harita.

**c1 / a1 / b1 gökyüzü (kullanıcı kararı, yapıldı):** `Epic Sunset B_*.dds` resimleri paketlerde yoktu (Wine'daki düz
mavi bu yüzdendi). `hyunasf_fix` paketindeki `cerapus4.msenv` artık `CapeDragonHead_*.dds` mavi bulutlu gökyüzü resimlerini + küp ölçeği (önce denenen `Thunder_*` gün batımını kullanıcı beğenmedi)
kullanıyor, ışık ve sis aynı (`tools/install-client-fix-pack.sh`; paket yeniden kuruldu, c1'de `map_viewer` ile dört
yönden bakıldı). Kullanıcı gerçek pencerede / Wine'da beğenip beğenmediğine bakacak.

**Sıradaki:** bulut katmanı (dilim 4'ün kalanı; `CSkyBox::RenderCloud`: göz üstünde kayan doku, kendi izdüşümü, ONE /
INVSRCCOLOR karışımı), sonra (5) canavar adlarında seviye + renk ve hedef çubuğu, (6) su ve çim shader'ları, envanter.

## SON DURUM — 2026-12-01 gece geç (Rust client: ağaçlar)

**Biten (dilim 3, `map_viewer` başsız ekran görüntüsüyle c1'de doğrulandı):** ağaçlar çiziliyor: gövde + frond +
kameraya dönük yaprak kartları, rüzgâr, ağaç gölgesi (alfa testli), gövdede gölge alma. c1 ortasında 9 blokta 795 ağaç.
Ayrıntı ve bilinçli farklar: `docs/client/game.md` "Ağaçlar" + "Işık ve ton" tablosu. Kod: `render/src/tree.rs`,
`shaders/tree_common.wgsl` / `tree.wgsl` / `shadow_tree.wgsl`, `app/src/tree_loading.rs`, `map_objects.rs`
(`PlacedTrees`), `map_loading.rs` (`bark_light`, `foliage_light`), `map_world.rs` (`TreeView`, rüzgâr),
`ResourceManager::loaded_tree`. Yan düzeltme: sıkıştırılmamış DDS (16 bit A4R4G4B4 yaprak atlasları) artık okunuyor
(`decoded_image.rs`); `DepthPipelineDescription` birden çok köşe tamponu + isteğe bağlı fragment shader alıyor.

**Soluk pencere düzeltildi (2026-12-01, kullanıcının Wine / Rust karşılaştırmasından):** pencere yüzeyi "sRGB
olmayan ilk biçim" diye `Rgba16Float` seçiyordu; masaüstü bunu doğrusal ışık sayıp bütün resmi soluk gösteriyordu.
Başsız ekran görüntüleri (`Rgba8Unorm`) doğru olduğu için fark edilmemişti; önceki "soluk / pembemsi" şikâyetinin de
asıl nedeni buydu. Artık `Bgra8Unorm` / `Rgba8Unorm` seçiliyor (`GpuContext::preferred_color_format`), seçilen biçim
açılışta `ekran kartı:` satırında yazıyor. Ayrıca "reserved" ortamların sis mesafesi client'taki gibi 128–179 m
(c1'in ortamı reserved değil, etkilenmedi). Kullanıcının ölçümü: aynı yerde Rust 184 FPS, Wine 67 FPS.

**2026-12-01 gece, iki düzeltme + deneme hesabı:**
* Sunucu: yürüyen oyuncunun dünyadaki "görünüş" kaydı güncellenmiyordu; sonradan oyuna giren, duran oyuncuyu ilk
  girdiği konumda sanıyordu (o oyuncu bir paket gönderene kadar yerinde görünmüyordu). `WorldMember::moved` artık
  güncel görünüşü de alıyor (`game/src/world.rs`, `connection.rs`). Yayında; kullanıcının karakterleriyle canlı
  doğrulanmadı.
* Sunucu: hızlı yüklenen client (Rust) eşyalar db'den gelmeden oyuna giriyordu; karakter dünyaya zırhsız kaydoluyor
  ve kimseye (kendi client'ına da) güncel görünüş gitmiyordu. `on_items_loaded` artık karakter dünyadaysa görünüş
  güncellemesi yolluyor. Yayında; canlı doğrulanmadı.
* Yayına alma: `cd src && docker compose build && docker compose --profile channel-1 up -d`. Düz `up -d` yalnız
  db / auth'u yeniden kurar; çekirdekler **eski imajla** yeniden başlar (imaj kimliğini `docker inspect` ile doğrula).
* Client: ekipman parlaması (`docs/client/game.md` "Ekipman parlaması"); offscreen testle ve model görüntüleyicide
  kılıçla doğrulandı, oyunda cilalı zırhla doğrulanmadı.
* Deneme hesabı `$HYUNASF_TEST_LOGIN` / `$HYUNASF_TEST_PASSWORD` (`src/.env`), karakter `Cabbar` (erkek sura, imparatorluk 3). Karakter
  `build/release/create_character` ile sunucunun kendi paketleriyle açıldı (yeni araç: `client/src/bin/create_character.rs`;
  `ServerConnection::choose_empire` / `create_character`). Not: Cabbar'ın başlangıç konumu (957300, 255021) bu c1
  haritasında suyun içinde.

**Doğrulanmayan:** düzeltmeden sonra gerçek penceredeki ton (kullanıcı bakacak); oyun içinde ağaçlar benim tarafımdan (deneme sırasında `$HYUNASF_PLAYER_LOGIN` başka yerde oyundaydı: `ALREADY`); gerçek pencerede kare
hızı (ağaçlar hep en ayrıntılı düzeyde ve üç geçişte çiziliyor); rüzgârın hareketli görünümü (tek kare bakıldı).

**Açık kararlar (kullanıcı):** ağaç gövdeleri taçlara göre ince duruyor mu (yeniden kurulum vs. orijinal DLL çıktısını
önbelleğe alma kararı hâlâ açık); sıkıştırılmış doku (c1'de 125 doku 1254 MB, bütçe 1 GB).

**Sıradaki dilimler:** (4) gökyüzü kutusu dokuları; (5) canavar adlarında seviye + renk, hedef çubuğu; (6) su ve çim
shader'ları; sonra envanter.

## SON DURUM — 2026-12-01 gece (Rust client: renk / ton)

**Kullanıcı kararı:** envanterden önce renk, ton ve görünüm; karşılaştırma için Wine ve Rust ekran görüntüsü verdi.

**Bulgu:** orijinal client sabit işlevli ışığı değil kendi shader yolunu çiziyor (`Client/GameShaders/*.hlsl`,
sabitler `MapOutdoorRenderHTP.cpp`, `MapOutdoorRender.cpp`, `ActorInstanceRender.cpp`, `MapOutdoorCharacterShadow.cpp`).
Rust client eski sabit işlevli formülü kullandığı için soluk / pembemsi ve bulanıktı.

**Biten (dilim 1, başsız ekran görüntüsüyle doğrulandı):** arazi, bina ve karakter ışık formülleri shader'lardan
taşındı; arazi normal haritaları (101 kural) + ayrıntı haritası; doku döşemesi ve katman kenarı. Ayrıntı:
`docs/client/game.md` "Işık ve ton". Kod: `render/src/shaders/{frame,terrain,skinned_mesh}.wgsl`, `render/src/terrain.rs`
(katman bağlama grubu: doku + normal haritası), `TerrainLight`, `app/src/map_loading.rs` (`EnvironmentView`),
`app/src/terrain_normal_maps.rs`, `terrain_geometry::texture_transform`.

**Biten (dilim 2, 2026-12-01 gece):** gölge haritaları (geniş 350 m + yakın 60 m, 2048 px; arazi, bina, karakter hem
düşürür hem alır; pişmiş gölge kaldırıldı). Kod: `render/src/shadow.rs` (bakış matrisleri, saf), `shadow_maps.rs`
(derinlik resimleri + derinlik hatları), `shaders/shadow_*.wgsl`, `frame.wgsl` (`terrain_shadow`, `object_shadow`,
`character_shadow`), geçişlerde `draw_shadow`, `FrameView::shadows`, `EnvironmentView::light_travel`. `map_viewer` ile
c1'de (kapı ve çit gölgeleri, tepe gölgeleri) ve oyunda başsız ekran görüntüsüyle (karakter gölgeleri) doğrulandı.
**Doğrulanmayan:** gerçek pencerede kare hızı (arazi pikseli katman başına 60 derinlik okuması yapıyor).

**Sıradaki dilimler (öneri sırası):** (3) ağaçlar (R5b; görüntüdeki en büyük eksik); (4) gökyüzü kutusu dokuları; (5) canavar adlarında seviye +
renk (`Lv 1` yeşil, saldırgan kırmızı), hedef çubuğu; (6) su ve çim shader'ları.

**Dikkat:** normal haritalarıyla doku belleği c1'de 97 doku 1195 MB oldu (bütçe 1 GB, önce ~850 MB); sıkıştırılmış doku
kararı artık acil.

## SON DURUM — 2026-12-01 akşam (Rust client: canavar adları + yerdeki eşyalar)

**Biten (canlı doğrulandı, aşağıda):**
* Canavar / metin taşı adları client tablosundan (`locale/tr/mob_proto` → `hyunasf_assets::formats::monster_names`);
  gerçek veride 101 = "Yabani Köpek", 102 = "Kurt", 8001 = "Üzüntü Metini". Hedef satırı artık `ırk N` yazmaz.
* Eşya adları `ItemEntry::name` (item_proto, Windows-1254), yere düşme modeli `ItemEntry::drop_model_path`
  (kendi modeli ya da kese); 11 616 eşyanın hepsinin adı var, düşme modellerinin hepsi paketlerde.
* Yerdeki eşyalar: paketler (`GroundItemAdded / Removed / Owned`), `WorldState` (eşyalar, sahiplik), düşme
  animasyonu (`ground_item_pose.rs`), çizim + ad etiketi, tıklayınca yürüyüp alma, `Z` ile alma, `--pickup`.
  Ayrıntı: `docs/client/game.md` "Yerdeki eşyalar".
* Kod sayfası çözücüsü `tools/.../formats/code_page.rs` → `src/shared/assets/src/formats/code_page.rs` taşındı
  (araçlar `pub use` ile aynı yoldan kullanıyor; assets crate'ine `encoding_rs` eklendi).

**Canlı doğrulama (2026-12-01, `$HYUNASF_PLAYER_LOGIN`, pencere açmadan):** `--attack --pickup` ile 16 sn: 15 eşya yerde görüldü,
15 alma isteği, 15'i yerden kalktı, yang 44 701 → 67 563, sunucuda envanter 24 → 25 eşya. `--pickup` olmadan: yerde
2 "Yang" kaldı, görüntüde para modeli ve adı çizildi; canavar adları ("Kurt", "Çöl Tilkisi") ve "Hedef: Kurt" satırı
doğru; `eşya seçimi:` tıklama ışını eşyayı buldu.
**Canlı doğrulanmayanlar:** gerçek pencerede eşyaya tıklayıp yürüyerek alma ve `Z` tuşu (başsız koşu otomatik alma
yolunu kullandı), `Sahibi:` satırı (görülen eşyalarda sahip yoktu), yang dışındaki eşyaların yerdeki görünümü.

**Biçim kazası (2026-12-01):** `cargo fmt` yanlışlıkla `hyunasf-app`, `hyunasf-client`, `hyunasf-assets` crate'lerinde
çalıştırıldı; depoda `rustfmt.toml` olmadığı için ~105 dosya 100 sütuna kırıldı. Git / yedek yok, birebir geri alınamadı;
dosyalar `rustfmt --config max_width=1000` ile eski stile en yakın hâle döndürüldü (ölçüm: dokunulmamış crate'lerde
varsayılan ayar 30 117, `max_width=1000` 2 487 satır fark veriyor). Yalnız satır kırılımı / `use` sırası değişti, kod
aynı; testler ve clippy yeşil. **Karar bekliyor:** depoya `max_width = 1000` içeren `src/rustfmt.toml` eklensin mi
(eklenmezse `cargo fmt` ÇALIŞTIRILMAZ), ve depo git'e alınsın mı.

**Testler:** assets 208 (+6 atlanan), render 39, app 92, client 13 yeşil; clippy 0 uyarı (assets, render, app, client, tools).

**2026-12-11 (`extern/` olmadan çalıştırma, commit'lenmedi):** sunucunun çalışma zamanı verisi depoya alındı
(`data/server/{proto,locale,game}`, 75 MB, 12 923 dosya); compose, testler ve araçlar oradan okuyor. Client
paketleri de depoda: `data/client/pack` (5 GB; 48 MiB'ı aşan veri dosyaları `*.nidx.partNNN` parçalarına bölündü,
okuyucu parçaları doğrudan okuyor: `client_pack/data_file.rs`, komut `hyunasf-tools pack split`). `extern/` artık yalnız üretici araçlar ve Wine client için gerekli. Doğrulama: `extern/` içermeyen
kopyada compose bağlamaları çözülüyor; yığın yeni yollarla kalktı (db: 2945 mob, 11 627 eşya; çekirdekler haritaları
ve hareketleri yükledi); testler yeşil. Ayrıntı `docs/setup/extern.md` "Oyun verisi (`data/`)".
Kullanıcı kararları: depo herkese açık kalır (topluluk projesi); paketler düz git'e girer (LFS / Release yok).

**Sıradaki (öneri sırası):** (1) R7 arayüzün ilk parçası: envanter (alınan eşyayı
görmek için `GC_ITEM_SET` paketleri + pencere), hedef çubuğu, ölüm penceresi; (2) R5b ağaçlar; (3) beceriler.

## SON DURUM — 2026-11-30 (Rust client: dövüş)

**Biten (yerel sunucuda `$HYUNASF_PLAYER_LOGIN` ile canlı doğrulandı, pencere açmadan):** dövüş. Canavara tıklayınca hedef seçme,
yanına yürüme, kombo (silahın hareket kümesinden; şaman çanıyla 4 adım), vuruş anında sunucuya bildirme, uçan hasar
sayıları, hedefin can yüzdesi, canavarların saldırı / irkilme / ölüm hareketleri, hareket geçişlerinde 0,1 sn
karıştırma. `Boşluk` yerinde saldırır. Ayrıntı ve bilinçli sadeleştirmeler: `docs/client/game.md` "Dövüş".
Kod: `src/client/app/src/game/player_combat.rs`, `actor_animation.rs`, `game_scene.rs` (`advance_combat`, `report_hits`,
`pick_actor`), `world_state.rs` (saldırı işareti, hasar sayıları, hedef), `actor_catalog.rs` (saldırı / hasar / ölüm
hareketleri), `src/client/core` (`ServerEvent::Damaged`, `send_target`).

**Doğrulama:** `--attack` ile 12 sn: 9 savurma, 14 vuruş, 14 hasar sayısı, 14 ölüm, tecrübe arttı; `seçim:` satırı
tıklama ışınının doğru varlığı bulduğunu gösterdi. Testler: assets 198, render 39, app 86, client 12 yeşil; clippy 0.

**Canlı doğrulanmayanlar:** karakterin ölümü ve `R` / `T` ile canlanma (kurtlar 2 hasar veriyor, ölünemedi),
gerçek pencerede fare ile tıklama (ışın hesabı doğrulandı, basılı tutma akışı doğrulanmadı), başka bir oyuncunun
savurmasını izlemek, metin taşına saldırı.

**2026-12-11 (`extern/` olmadan çalıştırma, commit'lenmedi):** sunucunun çalışma zamanı verisi depoya alındı
(`data/server/{proto,locale,game}`, 75 MB, 12 923 dosya); compose, testler ve araçlar oradan okuyor. Client
paketleri de depoda: `data/client/pack` (5 GB; 48 MiB'ı aşan veri dosyaları `*.nidx.partNNN` parçalarına bölündü,
okuyucu parçaları doğrudan okuyor: `client_pack/data_file.rs`, komut `hyunasf-tools pack split`). `extern/` artık yalnız üretici araçlar ve Wine client için gerekli. Doğrulama: `extern/` içermeyen
kopyada compose bağlamaları çözülüyor; yığın yeni yollarla kalktı (db: 2945 mob, 11 627 eşya; çekirdekler haritaları
ve hareketleri yükledi); testler yeşil. Ayrıntı `docs/setup/extern.md` "Oyun verisi (`data/`)".
Kullanıcı kararları: depo herkese açık kalır (topluluk projesi); paketler düz git'e girer (LFS / Release yok).

**Sıradaki (öneri sırası):** (1) canavar adları (client tarafı ad tablosu) + yerdeki eşyalar ve toplama; (2) R5b
ağaçlar; (3) R7 gerçek arayüz (envanter, ölüm penceresi, hedef çubuğu); (4) beceriler.

## SON DURUM — 2026-12-01 (Rust client; yeni sohbete devam notu)

**Öncelik (kullanıcı kararı):** oynanabilir Rust client, Wine client'ın yerini alana kadar en öncelikli iş; sunucu işleri
(Q6 #79, Faz 6 #78) ikinci planda. Yol haritası `docs/client/roadmap.md`, oyun istemcisi `docs/client/game.md`.

**Çalışan (yerel sunucuda `$HYUNASF_PLAYER_LOGIN` ile canlı doğrulandı, pencere açmadan):**
* Giriş → karakter listesi → dünyaya giriş; arazi, pişmiş gölge, sis, su, binalar (`MapWorld`).
* Karakter: iskelet animasyonu (bekleme / koşma), ekipman görünümü (zırh gövdesi + doku değişimi, saç, silah; hareket
  kümesi silaha göre), karakter ışığı, adlar. Çevredeki canavar/NPC'ler kendi model ve hareketleriyle.
* Yürüme (W/A/S/D ya da zemine tık; sunucu konumu kaydediyor), yörünge kamerası, sohbet, puanlar (can, enerji, tecrübe, yang).
* Menü girdisi **HyunaSF Client (Rust)** → `build/release/hyunasf-app` (kaynak değişince `cd src && cargo build --release -p hyunasf-app`).

**Doğrulanmayanlar:** gerçek pencerede fare/klavye (yalnız başsız bileşimcide 12 sn duman testi), giriş ve karakter seçim
ekranları (denemeler `--login/--slot` ile atladı), ışınlanma (`$HYUNASF_PLAYER_LOGIN` GM değil), başka bir oyuncunun görünümü.

**2026-12-11 (`extern/` olmadan çalıştırma, commit'lenmedi):** sunucunun çalışma zamanı verisi depoya alındı
(`data/server/{proto,locale,game}`, 75 MB, 12 923 dosya); compose, testler ve araçlar oradan okuyor. Client
paketleri de depoda: `data/client/pack` (5 GB; 48 MiB'ı aşan veri dosyaları `*.nidx.partNNN` parçalarına bölündü,
okuyucu parçaları doğrudan okuyor: `client_pack/data_file.rs`, komut `hyunasf-tools pack split`). `extern/` artık yalnız üretici araçlar ve Wine client için gerekli. Doğrulama: `extern/` içermeyen
kopyada compose bağlamaları çözülüyor; yığın yeni yollarla kalktı (db: 2945 mob, 11 627 eşya; çekirdekler haritaları
ve hareketleri yükledi); testler yeşil. Ayrıntı `docs/setup/extern.md` "Oyun verisi (`data/`)".
Kullanıcı kararları: depo herkese açık kalır (topluluk projesi); paketler düz git'e girer (LFS / Release yok).

**Sıradaki (öneri sırası):** (1) dövüş: hedef seçme, saldırı paketi, saldırı/hasar/ölüm hareketleri, hareket geçişleri;
(2) R5b ağaçlar (geometri hazır: `formats/object/speed_tree_geometry`, çizimde yaprak geçişi gerekiyor) ve efekt nesneleri;
(3) R7 gerçek arayüz (şu an düz metin); (4) R3 kalanları: dokulu gökyüzü kutusu, bulut.

**Kullanıcıdan bekleyen kararlar:**
* Doku belleği: dokular ham RGBA yükleniyor (c1'de ~850 MB, bütçe 1 GB); sıkıştırılmış (BC/DXT) yükleme önerildi.
* Kuşak ölçeği olmayan kuşaklar: orijinal gibi sıfır (görünmez) mi, 1,0 mı? Öneri: orijinale uy.
* SpeedTree: yeniden kurulum (dal dizilimi birebir değil) yeterli mi, yoksa orijinal DLL çıktısı önbelleğe mi alınsın?
* Işınlanmayı denemek için GM hesap (ya da `$HYUNASF_PLAYER_LOGIN` hesabını DB'den GM yapma izni).
* Wine client'la yan yana ton/parlaklık karşılaştırması için aynı noktadan bir Wine ekran görüntüsü.

**Bilinen eksikler:** kuşak, binek, dönüşüm, parıltı/yükseltme efektleri; saldırı, eşya, envanter, NPC konuşması, karakter
oluşturma ekranı; bina çarpışması (`.mdatr`); bina LOD'u, gerçek alfa karışımı, görüş konisi ayıklaması; referans client'ın
gelişmiş grafik yolu (gölge haritası, 0,4 sabit ortam ışığı) taşınmadı, karakterler Wine'dakinden koyu görünebilir.

**Çalışma notları:**
* Doğrulama: `cd src && cargo test -p hyunasf-assets -p hyunasf-render -p hyunasf-app -p hyunasf-client` (198 / 39 / 66 / 12 yeşil),
  `cargo clippy -p hyunasf-assets -p hyunasf-render -p hyunasf-app -p hyunasf-client -p hyunasf-tools --all-targets` (0 uyarı).
* Canlı deneme (pencere açmaz): `env -u WAYLAND_DISPLAY -u DISPLAY ../build/release/hyunasf-app --login "$HYUNASF_PLAYER_LOGIN" --password "$HYUNASF_PLAYER_PASSWORD" --slot 0 --screenshot /tmp/game.png --seconds 2 [--walk dx,dy] [--say metin] [--zoom 8]`.
  Çıktıyı süzerken "uyarı" kelimesini eleme (özet satırında da geçiyor).
* Pencere kipi duman testi (masaüstünde görünmez): `WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 labwc -C <boş klasör> -s <betik>` (pixman değil, GPU çizimi).
* Masaüstünde izinsiz pencere açılmaz. Depo git deposu değil; ajanlar ayrı `CARGO_TARGET_DIR` (`build/agent-*`) kullanır.
* Client çizimi için referans `extern/Source/.../Client Src/` (client C++); `extern/legacy` (sunucu) okunmaz.
* Ajan notları: `docs/progress/agent-notes/` (`r3-terrain.md`, `r4-animation.md`, `assets-formats.md`).

## SON DURUM — 2026-11-29 (sunucu tarafı; Rust client önceliğinden önceki not)

**Biten (kod + testler + clippy yeşil, deploy edildi; Wine doğrulaması kullanıcıda):**
* Quest motoru Q1–Q5c, NPC dükkânları (F4.15), `/resetalldata`, hotbar (quickslots), `/level` artık stat/skill puanı verir.
* **Skill sistemi (F4.12b-1/2/3):** `skill_casting.rs` (güç tablosu, poly formülleri, SP/bekleme, hasar, splash, buff `support_effects`),
  `CG_USE_SKILL`, `CG_ATTACK kind>0`, **fly-targeting + `CG_SHOOT`** (Uçan Tılsım / Ejderha Kükremesi), affect listesi + bayrak efektleri,
  karakter penceresi noktaları (`point_value`), savaşta direnç/kaçınma/kritik. Ayrıntı: `docs/game/phase4-game-service.md` (F4.12b…).
* **F4.10c:** hız iksiri bayrakları (sol üst simge), etki simgesine tıklayınca kaldırma onayı (`tools/client-ui/pack/uiaffectshower.py` +
  `/remove_affect`; kurulum `tools/install-client-ui-pack.sh`), benzersiz eşya giyme (72702 vb.), giyilen eşya bonusları,
  güneş/ay özütleri (`auto_recovery.rs`).

**Kullanıcının son testinde doğrulanacaklar:** iksir simgesi, etki kaldırma penceresi ("ı" harfi cp1254), 72702 hızı, özütler,
Uçan Tılsım/Ejderha Kükremesi hasarı.

**Bilinen eksikler (backlog):** ok becerileri/`CG_SHOOT` ok hasarı (`USE_ARROW_DAMAGE`), yavaşlatma/sersemletme/zehir/yanma/kanama,
parti buff'ları, buff + özüt etkilerinin DB'ye kaydı, süre başına SP düşümü, blok/yansıtma/mana kalkanı formülleri, unique eşya süresi,
statü (STR/DEX) ve direnç applyları, `AMSEOP` arkadan vuruş çarpanı.

**Karar (kullanıcı, bu oturumun sonu):** Rust client'a geçiş **kademeli**: (1) başsız Rust protokol client'ı (giriş→oyun→hareket/sohbet/saldırı,
otomatik testler için), (2) sunucuda Q6 + Faz 6 DB refactor'ü, (3) çizim prototipi (arazi → model → karakter → arayüz en son).
Wine client şimdilik test aracı olarak kalır. Sıradaki adım: başsız client için plan + task'lar (task #6 Faz 5 altına) ve Q6'yı paralel sürdürmek.

**Çalışma notları:** kanalları yeniden deploy: `cd src && docker compose --profile channel-1 up -d --build --force-recreate ch1-core1 ch1-core2 ch1-core3`;
client arayüz paketi değişince `tools/install-client-ui-pack.sh` ve client'ı yeniden aç. Python UI betiğini incelemek:
`build/release/hyunasf-tools pack extract <dosya>.py -o build/tmp/...`. Task listesi: #78 (Faz 6 DB), #79 (Q6), #6 (Faz 5 client).
Hafıza notu: eski C++ kaynağını (`extern/legacy`) okumak yerine port edilmiş Rust + DB tek kaynaktır (`hyunasf_source_of_truth`).

## Devam etmek için

1. `docs/database/phase3-s5-helpers.md` ve bu dosyayı oku.
2. **Faz 4'e geçildi** (kullanıcı kararı: client Wine ile denenecek): `docs/game/phase4-game-service.md`. F4.0 tamam (`docs/client/phase4-wine-client.md`). F4.1 tamam (el sıkışma + şifreli akış). Sıra F4.2 (giriş) → F4.2 giriş (ilk client bağlantısı) → F4.3 karakter → F4.4 haritaya giriş. S7c–S7f (ranking, Fatal Fury, Arena League, Ikarus) ertelendi, client oyuna girdikten sonra. Kurulum dinleyicileri orijinal sırayla eklenmeli (bkz. `docs/database/phase3-s7-extras.md`).
3. **Repo düzeni yeniden yapıldı: kökte `docs tests src extern tools build` (bkz. `docs/setup/development.md`, `docs/setup/testing.md`, `docs/setup/extern.md`).** **F4.5 (çok oyunculu dünya kaydı, ışınlanma) ve F4.7 (GM) tamam, Wine ile iki client'la doğrulandı. F4.8 canavar/NPC kodu tamam (Wine ile doğrulanacak). F4.9a (saldırı/hasar/ölüm/respawn) kodu tamam. F4.9d (mob AI, oyuncu canı/ölümü, metin taşı çağrısı) kodu tamam. Sıradaki: F4.9b exp+seviye, F4.9c eşya düşürme.** **F4.6 tamam (Wine ile doğrulandı): kayıt, boot tabloları, eşya yükleme, giyme/çıkarma/taşıma, envanter ızgarası.** Sıradaki: F4.5 dünya kaydı (çok oyunculu), F4.7 GM + komutlar. **Oyuna giriş kilometre taşı geçildi (Wine client): giriş → karakter oluştur/seç → haritaya gir → yürü → sohbet → /logout /quit /phase_select.** Sıradaki: F4.5 dünya kaydı (çok oyunculu), F4.6 kayıt + envanter, F4.7 GM + komutlar. (Eski not: F4.2 kodu tamam (testler + clippy yeşil, compose harita bağlaması eklendi); gerçek Wine denemesi bekliyor. Görev listesi: #47 (F4.2) … #49 (F4.4) açık; #41–#44 (S7c–f) ertelendi.
4. Konfigürasyon kararı: `POLY_POWER` / `POLY_HANDICAP` eklenmeyecek (kullanıcı: hayır); boşsa güç/handikap 0.
4. Karar bekleyen: `CHANGE_SIZE` yanıtı (orijinalde hiç gitmiyordu, Rust'ta gönderiliyor).

## Açık riskler ve backlog

- Birleşik araçlar programı: proto okuyucuları, `protocol-gen`, `crypto-oracle`, `serverinfo` paketleme (görev #16).
- **Araçlar: `quest-compile` (2026-12-13):** qc + pre_qc.py'nin Rust portu (`hyunasf-tools quest-compile build|check|diff`).
  `quest_list`'in 71 kaynağından üretilen 2959 dosya depodaki `object/` ile bayt bayt aynı (entegrasyon testi). Quest kaynağı
  değişince: `quest-compile check --compare`, sonra `quest-compile build -o data/server/locale/quest/object --clean`. Ayrıntı: `docs/setup/tools.md`.
- **Araçlar: `data-check` + `map-info` (2026-12-13):** locale veri dosyalarının satır numaralı denetimi (drop, grup, sandık, dükkan,
  cube/blend, balık, sunucu metinleri, translate.lua anahtarları, haritalar) + harita özeti; ToolKit Denetimler sayfasında da var.
  Gerçek veride 1004 hata (≈990'ı `metin2_map_sungzi_desert_01`: grupları / canavarları eksik). Rust ile orijinal arasında
  grup tekrarı farkı bulundu → `docs/progress/tools-requests.md`. **2026-12-14: fark giderildi** (`spawn_rules::MobGroups`
  artık orijinal gibi tekrarlanan `Vnum`'un ilk tanımını tutuyor; gerçek veride 4 grup + 1 grup grubu etkilenir).
- **Araçlar: `packet-table` + `packet-dump` + `generate` (2026-12-13):** paket başlık tablosu (CG 86 / GC 133 başlık) ve
  şifresiz paket baytlarını alan alan çözen döküm (CG 84, GC 110 başlık üretilmiş tiplerle; boyutlar testle doğrulanır).
  `generate experience-table|client-packet-table|tests-manifest`: üç `tools/gen-*.py` betiğinin Rust karşılığı, depodaki
  dosyalarla bayt bayt aynı. Python betikleri kullanıcı onayıyla silindi; üretilen dosyaların başlığı artık komutu gösteriyor.
- **Araçlar: `protocol-gen` alt komutu + şifreli `packet-dump` (2026-12-13):** `hyunasf-tools protocol-gen [--write]`
  `tools/protocol-gen`'i kütüphane olarak kullanır (bellekte üretir, depodakiyle karşılaştırır; 12 dosya güncel, testle
  denetleniyor). `packet-dump --shared-secret-file` bir bağlantı yönünün yakalamasını çözer (açık el sıkışmadan sonrası
  kendiliğinden bulunur). Anahtarı sunucu/client vermiyor → istek notu `docs/progress/tools-requests.md`.
- **Araçlar: `classic-theme` (2026-12-13):** `tools/client-ui/generate-classic-theme.py`'nin Rust portu
  (`hyunasf-tools classic-theme`, `tools/hyunasf-tools/src/classic_theme/`). 136 ekran + `common.css` + `_report.md`
  (`--verify` dahil) betikle bayt bayt aynı (yalnız başlıktaki üretici adı farklı); depodaki üretilmiş tema dosyaları
  (`src/client/app/themes/classic/`) entegrasyon testinde karşılaştırılıyor. Resim boyları paketlerden doğrudan okunur
  (önbelleksiz koşu ~10 sn -> <1 sn). Python betiği ve testi kullanıcı onayıyla silindi.
- **Araçlar: `uiscript-dump` (2026-12-13):** `tools/client-ui/dump-uiscript.py`'nin Rust portu
  (`hyunasf-tools uiscript-dump`, `tools/hyunasf-tools/src/uiscript_dump/`); betikler aracın içindeki küçük bir Python
  alt kümesi yorumlayıcısıyla sembolik değerlerle çalışır (Python kurulumu gerekmez). 165 betiğin dökümü, `_index.json`
  ve `_report.md` betikle bayt bayt aynı (yalnız rapor başlığındaki üretici adı farklı); seçenek ve dil varyantları da
  karşılaştırıldı. Classic-theme gerçek veri testi artık paket -> döküm -> tema zincirini baştan sona Rust'la çalıştırıp
  depodaki tema dosyalarıyla karşılaştırıyor. Python betiği ve testi kullanıcı onayıyla silindi; `tools/client-ui/`
  altında yalnız ad tablosu ve `pack/` kaldı.
- **Araçlar: ToolKit'in yeni arayüzü + `manage` (2026-12-24, commit'lendi):** ToolKit baştan aşağı oyunun `modern` temasıyla
  yeniden çizildi (renkler `common.css`'ten, süsler temanın resimlerinden; üst gezinme çubuğu, açık tema parşömen). Yeni
  sayfalar: Sunucu, Oyuncular (envanter, eşya verme, para, hesap engeli), Günlükler (kayıt tabloları + canlı günlük). Aynı
  işler komut satırında: `hyunasf-tools manage`. Kurallar ve sınırlar `docs/setup/tools.md` "`manage`". Doğrulama: birim
  testleri, yazma işleri geçici MariaDB'de, sayfalar başsız ekran görüntüsüyle (koyu / açık, 1280×720 ve 900×560).
  **Doğrulanmadı:** canlı veritabanına yazma ve verilen eşyanın oyunda görünmesi, düğmelere fareyle basma, 1280'den geniş
  pencere. Bulgular: Rust sunucusu kayıt tablolarına yazmıyor; oyundaki karaktere anında eşya için
  yönetim kanalı gerekir. **Kararlar (kullanıcı, 2026-12-24):** sunucu olayları **ayrı, yeni bir log veritabanına** yazacak
  (ad varsayımı `hyn_log`, var olan `hyn_account` düzenine göre; şema DB Admin, yazma Files Geliştirici); yönetim kanalı
  eklenecek (Files Geliştirici). İkisi bitince ToolKit'in bağlanması Tool Geliştirici'de → `docs/progress/tools-requests.md`.
- **Araçlar: yönetim kanalı ve `hyn_log` bağlandı (2026-12-25, commit'lendi):** ToolKit ve `hyunasf-tools manage` değişiklikleri
  kanal açıksa çalışan sunucuya yaptırıyor, kapalıysa eskisi gibi korumayla veritabanına yazıyor; kanal var ama konuşulamıyorsa
  hiçbir şey yazmıyor. Yeni: `online`, `kick`, `announce`, `logs --type / --days`; ToolKit'te Oyundan at, Duyuru yap, oyundaki
  karakterler, günlüklerde tür ve dönem süzgeci. Günlükler `hyn_log`'dan okunuyor, kurulu değilse açıkça söylüyor. Araçlar
  veritabanı portunu artık `src/.env` içindeki `MARIADB_HOST_PORT`'tan alıyor. Kurallar: `docs/setup/tools.md` "`manage`".
  Doğrulama: geçici MariaDB + geçici db / auth / çekirdek ve oyundaki başsız istemciyle verme, silme, para, atma, duyuru ve ret
  durumları; bütün workspace testleri; ToolKit sayfaları başsız ekran görüntüsüyle (koyu / açık, 1280 ve 800 genişlik).
  **Canlıya kuruldu (kullanıcı onayı, 2026-12-25 23:23):** yığın yeni kodla yeniden kuruldu, `hyn_log` oluşturuldu, `src/.env`'e
  `MANAGEMENT_KEY` eklendi. Üç çekirdekli canlı yığında test hesabıyla verme, silme, duyuru, atma ve kayıtları denendi. Geri dönüş:
  imaj `hyunasf:before-hyn-log`, veritabanı yedeği `build/backup/before-hyn-log-20261225-2322.sql.gz`. Release ikilileri kuruldu.
  **Doğrulanmadı:** ToolKit düğmelerine fareyle basma, gerçek client penceresinde görünüm. Bekleyen (kullanıcı): kayıtların saklama süresi.
- **Araçlar: oyuncu düzenleme (2026-12-25, commit'lendi):** ToolKit'te eşya düzenleme (adet, efsun, taş), EP verme ve Biyolog sekmesi;
  komutlar `manage edit-item`, `change-cash`, `set-biologist`. Zemindeki taş dokusu kaldırıldı, değişiklik mesajları kısaldı
  (kullanıcı isteği); para ve silme değişikliği sayfada hemen görünür. Kurallar: `docs/setup/tools.md` "`manage`".
  Doğrulama: birim testleri, yazma işleri geçici MariaDB'de, sayfalar ve pencereler başsız ekran görüntüsüyle (koyu; açık temada
  Biyolog), komutlar canlı veride yalnız önizlemeyle. **Doğrulanmadı:** düğmelere fareyle basma, canlı veritabanına yazma.
  **Sınır:** eşya ve biyolog düzenleme oyuncu oyundayken kapalı; sunucu isteği `docs/progress/tools-requests.md`'de.
  **Bulgular (karar kullanıcının):** biyolog ve nesne market oyun çekirdeğinde yok, bu yüzden biyolog ilerlemesi ve EP şimdilik oyunda
  etkisiz; `biolog_rewards.apply_type` sütunu `POINT_*` adları taşıyor ama orijinal kod sırasını `APPLY_*` numarası olarak
  kullanıyor (ilk görevin "POINT_MAX_HP 60" ödülü büyük olasılıkla başka bir özelliğe gidiyor).
- **Araçlar: ToolKit menüsü solda (2026-12-28, commit'lendi):** sayfa sekmeleri üst çubuktan sola indi; üst çubuğun solundaki ☰
  (ya da `Ctrl+B`) menüyü genişletir / simgelere daraltır, seçim saklanır (kullanıcı isteği). Ayrıntı `docs/setup/tools.md` "Görünüm".
  ToolKit testleri, workspace clippy ve başsız ekran görüntüleriyle (1280x720, koyu / açık) doğrulandı; release ikilisi yenilendi.
  **Doğrulanmadı:** düğmeye canlı tıklama, `Ctrl+B` ve 1100 pikselden dar pencere.
- **Araçlar: sandık şansları (2026-12-29, commit'lendi):** ToolKit'in eşya sayfası ve `game-data item` sandık içeriğini "dosyadaki değer"
  yerine açılış başına yüzdeyle gösteriyor; satırlar sunucunun okuyucusundan (`treasure_chests`, F4.38a) geliyor
  (`game_data/chests.rs`). Türü sandık olmayan eşyalar artık sandık görünmüyor (10000-10030 arasındaki zırhların numarası eski gruplarla
  çakışıyordu); anahtarlı kutu 50012 "sunucu henüz açmıyor" notuyla duruyor. JSON'a `chest` ve `in_chests` eklendi, eski alanlar aynı.
  `EVENT_KINDS` yorumu düzeltildi. Ayrıntı `docs/setup/tools.md` "`game-data`". Doğrulama: araç testleri (sunucunun `roll` zarıyla
  200 000 atışlık karşılaştırma ve gerçek dosya dahil), workspace clippy sıfır uyarı, gerçek veride koşu, başsız ekran görüntüleri
  (koyu tema); release `hyunasf-tools` ve `hyunasf-toolkit` yenilendi. **Doğrulanmadı:** kutulara tıklama ve ipuçları, açık tema.
  **Bulgu (karar kullanıcının):** `special_item_group.txt` 51548 numaralı sandıkta 1-6 sıraları iki kez yazılı; ikinci altı satır
  (111000-161000, değer 70) ne orijinalde ne Rust'ta sayılıyor (dosya satırı 1964-1969, `data-check` uyarıyor).
- **Araçlar: görevin içi ve karakter arama (2026-12-29, commit'lenmedi):** ToolKit'te Görevler sayfasındaki kart görevin sayfasını
  açıyor (*Adımlar*: konuşmalar, seçenekler, koşullar, alınan / verilen eşyalar; *Betik*: `.quest` dosyası), arama görevin oyundaki
  yazılarına da bakıyor. Aynı okuyucu komut satırında `quest-inspect show <QUEST>` (`quest/contents.rs`, `quest/texts.rs`). "Eşya ver"
  penceresindeki karakter listesi aranabiliyor (ad, hesap, lonca). Ayrıntı `docs/setup/tools.md`. Doğrulama: araç testleri (68 görevin
  hepsi gerçek veride sorunsuz okunuyor; liste ve kart yapay fare / klavye girdisiyle sınandı), workspace clippy sıfır uyarı, başsız
  ekran görüntüleri (koyu tema); release `hyunasf-tools` ve `hyunasf-toolkit` yenilendi. **Doğrulanmadı:** gerçek pencerede elle
  kullanım, açık tema.
- `ClientPackageCryptInfo` portu (görev #15, düşük öncelik).
- Faz 4: oyun çekirdeği; Lua quest motoru kararı o aşamada.
- **R1 Granny BitKnit + animasyon (2026-11-29):** `formats/granny/bitknit.rs` (BitKnit 2, pybg3 portu; sıkıştırılmış
  işaretçi tabloları dahil), 64 bit `.gr2` desteği, `model.rs`'te `Skeleton` / `BoneTransform`, `animation.rs` (18 eğri
  biçimi, `Animation::sample_skeleton` ile t anında kemik başına yerel dönüşüm). Paketlerdeki 17 664 `.gr2` dosyasından
  17 415'i okunuyor (önce 193 BitKnit + 139 64 bit dosya okunamıyordu); kalan 249'u bozuk veri. 8 438 animasyon dosyası,
  okunamayan eğri 0. Ayrıntı: `docs/client/formats.md`; tarama: `cargo run --release -p hyunasf-tools --example granny_scan`.
- **R1 Arazi/harita okuyucuları (2026-11-30):** `hyunasf-assets` `formats/terrain/`: `setting.txt`, `mapproperty.txt`,
  doku seti, `height.raw`, `tile.raw` (+ client'ın splat alfa maskesi), `attr.atr`, `water.wtr`, `shadowmap.raw`,
  `areadata.txt`, `areaambiencedata.txt`, `areaproperty.txt`, `.msenv` (ışık/sis/gökyüzü), `property/*.pr?`; üst düzeyde
  `TerrainMap::load` (G/Ç çağırandan) ve harita konumundan `height_at` / `attribute_at` / `water_height_at`. Paketlerdeki
  205 haritanın hepsi, 2492 blok okunuyor. Ayrıntı: `docs/client/formats.md` "Arazi/harita"; tarama:
  `cargo test --release -p hyunasf-assets every_map_in_the_packs -- --ignored --nocapture`.
- **R1b Kalan varlık okuyucuları (2026-11-30):** `hyunasf-assets`'te dört yeni alan, hepsi saf okuyucu + gerçek veri
  taraması. **Hareketler** (`formats/motion/`): `.msa` 10 312 / 10 313, `.mss`, `.msm` 3 825 / 3 825, `motlist.txt`,
  `npclist.txt` (araçlardan taşındı), oyuncu ırklarının client koduna gömülü hareket / kombo tabloları (1 880 dosyanın
  hepsi paketlerde). **Nesneler** (`formats/object/`): `.mdatr` 2 857 / 2 888 (31 bozuk veri), SpeedTree `.spt`
  1 074 / 1 076 (dokular, boyut, atlas; geometri üretilmiyor, 47 dosyada uzantı bloğu atlanıyor). **Efektler**
  (`formats/effect/`): `.mse` 3 120 / 3 120, `.msf` 182 / 182, client'ın sabit efekt tabloları, efekt kullanım dizini.
  **Harita kalanları**: `regen.txt` / `npc.txt` (38 502 satır, hatasız), `town.txt`. Ortak: `TokenGroup` artık client'ın
  `LoadGroup`'unu birebir izliyor. Ayrıntı: `docs/client/formats.md`; doğrulama: `cd src && cargo test -p hyunasf-assets`
  (149 yeşil) ve `cargo test --release -p hyunasf-assets -- --ignored --nocapture every_`.
