# Orijinal kaynakta bulgular

Kaynak: Nidavelir2 "EXTRA SİSTEMLİ" sürümü (TurkMMO forum paylaşımı; `.purekit` notlarında kayıtlı). Aşağıdakiler port
sırasında tespit edilen gerçekler, tuhaflıklar ve riskler; Rust portu bunlara nasıl yaklaştığıyla birlikte.

## Kaynağın yapısı

| Parça | Konum | Not |
|---|---|---|
| Sunucu kaynağı | `extern/Source/.../Backup/Backup/home.tar.gz` → `extern/legacy/server/` | Uzantı `.gz` ama **bzip2**. `src/Server` (game, db, lib'ler), `main/` (çalışma ağacı) |
| Veritabanı | `mysql.tar.gz` → `extern/legacy/mysql/` | MariaDB 10.6.24 veri dizini |
| Client (derlenmiş) | `extern/Source/.../Client/Client` (5.3 GB) | Windows `.exe`/`.dll`, `pack/`, Python 2.7 |
| Client kaynağı | `extern/Source/.../Client Src` (6.4 GB) | Visual Studio 2022 (v17), Win32 |
| Araçlar | `extern/Source/.../Tools` | DumpProto, Mysql2Proto, PackMaker, DBManager, ... (C#/C++/shell) |

Sunucu **hazır ikili içermez** (`srv1-db` kırık symlink); yalnızca kaynak vardır.

## Derleme ortamı

- Sunucu **FreeBSD i386** için derlenir: `Makefile` `-m32`, `clang`, `libmd`, `kqueue` (`libthecore/fdwatch.c`),
  32-bit `libmysqlclient.a`. Bu yüzden `long` ve `time_t` 4 bayttır ve client paketleri bunu varsayar.
- `fdwatch.c` yalnızca kqueue'ya bağlıdır; orijinal db/game'in Linux'ta çalıştırılması `libkqueue`, MariaDB Connector/C
  ve 64-bit uyarlama ister. **Referans sunucu (Faz 0 / S0) bu yüzden yapılmadı** (kullanıcı kararı).
- Client `Win32`, Python 2.7, Granny2 (kapalı kaynak), Miles ses, DevIL, DirectX 9, CShield (anti-cheat, Windows'a özel).
- Crypto++: client 8.2.0, sunucu 7.0.0 — iki sürüm üretimde birbiriyle konuştuğundan algoritmalar kararlıdır.

## Aktif özellikler

`CommonDefines.h` ~100 özellik anahtarı tanımlar (ör. `ENABLE_MOVE_CHANNEL`, `ENABLE_PLAYER_PER_ACCOUNT5`,
`ENABLE_ACCE_COSTUME_SYSTEM`, `ENABLE_PETMOUNT_CREATE`, `__RANKING_SYSTEM__`, `ENABLE_IKASHOP_RENEWAL`, `__ARENA_LEAGUE__`,
`__WORLDBOSS__`, `ENABLE_BATTLE_PASS`, ...). Paket düzenleri ve SQL sütunları bunlara bağlıdır; `protocol-gen` önişlemci
ile çözdüğü için doğru küme otomatik yakalanır, elle port edilen kodda **hangi `#ifdef` dalının aktif olduğu**
her seferinde kontrol edilmelidir (bkz. `GD_SETUP`'taki `ENABLE_MOVE_CHANNEL` dalı).

## Mimari gerçekler

- **db tek yetkilidir**: oyuncu verisi bellekte cache'lenir ve gecikmeli yazılır (`CPlayerTableCache`, `CItemCache`);
  tablo satırı güncel olmayabilir. Giriş listesi cache'i tercih eder (S4'te gerekecek).
- `m_peerList` **`push_front`** kullanır; yayın sırası "en yeni önce" (korundu).
- Login yaşam döngüsü ham işaretçi + `deleted` bayrağıyla yönetilir (Rust'ta arena ile aynı kurallara indirgendi).
- `GD_SETUP` birçok sisteme dokunur (parti, lonca, priv, event flag, evlilik, billing onarımı, login kurtarma).

## Orijinaldeki hatalar ve Rust'ta ele alınışı

| Bulgu | Etki | Rust portu |
|---|---|---|
| **SQL enjeksiyonu**: `snprintf` ile isim/değer SQL'e gömülüyor (`QUERY_CHANGE_NAME` vb.) | Karakter adıyla veritabanı komutu çalıştırılabilir | Tüm değerler bind parametresi; testte `x'; DROP TABLE player;--` literal saklanıyor |
| `EMPIRE_SELECT`: `g_start_map[bEmpire]` doğrulamasız indeks | Tanımsız davranış (taşan okuma) | `empire ∈ {1,2,3}` zorunlu, aksi hata + yanıt yok |
| `RESULT_LOGIN_BY_KEY`: `player_index` boş ve yarışta tekrar satır geldiğinde yanıt verilmiyor | Client'ın takılması | Tek yol: `INSERT IGNORE` + yeniden oku; sonuç yoksa `LOGIN_NOT_EXIST` |
| `SetPlay` vb. faturalama çağrıları | Ölü kod (faturalama sunucusu yok) | Taşınmadı |
| `QUERY_SETUP`: aynı login zaten varsa yeni `CLoginData` sızıyor (`emplace` no-op) | Bellek sızıntısı | Arena modeli: sızıntı yok, davranış (mevcut kaydı yeniden kullanma) korundu |
| `CInputMain::Refine` teklif olmadan da yükseltiyor (`m_bUnderRefine` denetlenmiyor) | Client demirciye gitmeden normal yükseltme yaptırabilir | Yanıt saklanan teklifle (hücre, eşya kimliği, tür) eşleşmeli; aksi yok sayılır (F4.20a) |
| Yükseltme iksiri bonusu quest bayraklarında denemeler arası kalıyor; iksir yalnız deneme karara bağlanınca siliniyor | İksir seçilip deneme reddedilince iksir satılıp bonus yine kullanılabilir | Bonus tek denemelik, iksir o denemede harcanır (F4.20a) |
| `DoRefine` (demirci): yığın hâlindeki eşya bütün yığınıyla yok olup tek bir üst seviye veriyor; parşömen yolu yığından yalnız birini alıyor | Yığın kaybı | Orijinal korundu: bugünkü veride yığılan yükseltilebilir eşyalar (ruh taşları, küme 769-771) için tarif yok, demirci onları yükseltemez. Veri değişirse karar gerekir |
| `DoRefineWithScroll`: büyülü metal (`HYUNIRON_CHN`) için "başarısızlıkta yok et" bayrağı kuruluyor ama hiçbir dal eşyayı yok etmiyor | Büyülü metalle başarısızlıkta eşya olduğu gibi kalır | Bu sunucunun oynanışı olarak korundu |
| `DoRefine`: bedava yükseltme hakkı (`main_quest_lv7.refine_chance`) sonraki denetimlerden (altın, sonuç eşyası) önce düşülüyor | Reddedilen denemede hak kaybolur | Korundu (oynanış) |
| Taş sökme sökülen her sokete kırık taş parçası (28960) yazıyor; soketi boşaltan kod yorum satırında | Sökülen soket bir daha taş almaz | Orijinal korundu (oynanış; F4.20b) |
| Bazı `LC_TEXT` metinleri kaynakta bozuk Korece (UTF-8 yerine geçen baytlar); `locale_string.txt`'te karşılığı yok | Client'a okunmaz metin gider | Yükseltmede en yakın numaralı satır (`[LS;1077]`) kullanıldı (F4.20a) |
| Efsun değiştirme: `ENABLE_DRAGON_SOUL_CHANGE_BONUS_WORLDARD` açıkken her değiştirme parşömeni sonunda düz `ChangeAttribute()` çağırıyor; `USE_CHANGE_ATTRIBUTE2` (72346, 72351) ve 76014 kendi seviye tablolarıyla bir kez daha önce çağrılıyor | Özel tabloların seviyeye etkisi yok; 72346 / 72351'in tablosu 73'e toplandığı için ilk çekilişte efsun düşebiliyor ve ikinci çekiliş azalmış sayıyla yapılıyor (parşömen efsun sildirebiliyor) | Orijinal korundu, karar kullanıcının (F4.20c) |
| `NEW_GET_EXP`: 20110-20113 bineklerinin +%10 tecrübesi bineğin benzersiz eşya hücresinde olmasını ister; binekler artık kostüm hücresinde | Bonus hiç verilmez | Taşınmadı (F4.21a) |
| `affect.add` (quest) çalışan etkiyi `APPLY_*` numarasıyla arıyor, ama etki `POINT_*` numarasıyla saklanıyor | Aynı bonus üst üste binebilir ya da ilgisiz bir bonus yüzünden verilmez | Aynı puana aynı anda tek bonus: niyet uygulandı (Q6b) |
| `CHARACTER_UPDATE` binek numarası taşıyor ama özgün client onu yok sayıyor | Binen oyuncu yaya görünür | Binince / inince karakter yeniden eklenir (F4.21a) |
| `CItem::RemoveAttributeType(BYTE)` bulduğu sırayı (`int`) yine `RemoveAttributeType`'a veriyor; aşırı yükleme `BYTE`'a dönüşüp kendini sıra numarasını efsun türü sanarak çağırıyor | Addon'un eski hasar efsunlarını silmesi çalışmıyor; değiştirmede efsunlar zaten temizlendiği için etkisi yok | Rust'ta temizlenmiş yuvalara eklendiği için silme gerekmiyor (F4.20c) |
| `[LS;398]` (değiştirme bekleme süresi) metni "dakika" diyor, koda saniye veriliyor | Yanlış süre gösterilir | Bekleme süresi taşınmadı (config'de kapalı, F4.20c) |
| `USE_CHANGE_ATTRIBUTE_PLUS` (71189) için `UseItemEx`'te dal yok | Eşya hiçbir şey yapmaz | Aynı (taşınacak bir davranış yok) |
| 71097 (ejderha taşı efsun değiştirme) yanlış eşyada client'a düz İspanyolca metin yolluyor | Okunmaz / yerelleştirilmemiş metin | `[LS;396]` kullanıldı (varsayım, F4.20c) |
| `DoRefineGrade` / `DoRefineStep` / `DoRefineStrength`: pencere kapalıyken, takılı eşyada ve boş seviye isteğinde yanıt paketi yok | Client bekler | Her istek yanıt alır (F4.24) |
| `DoRefineStep`: takılı taş denetimi ilk taşa uygulanmıyor | Takılı taş arındırmaya girebilir | Denetim hepsine (F4.24) |
| `Gamble`: zar tam 0 gelirse ağırlığı 0 olan ilk seçenek seçilebiliyor | Olmaması gereken sonuç | Ağırlıksız seçenek çekilmez (F4.24) |
| `PullOut`: taş çıkarma şansı tablodan okunup zar atılıyor, sonuç kullanılmıyor | Taş her zaman sağlam çıkar | Orijinal korundu (F4.24) |
| `ChangeAttributes` (71097): ek efsunları tablodaki ağırlıklara bakmadan çekiyor | Yeni taştan farklı dağılım | Orijinal korundu (F4.24) |
| Başlangıç efsun parşömenleri (71151, 76023, 71152, 76024) 40 üstü / yanlış eşyada bozuk Korece `LC_TEXT` yolluyor | Okunmaz metin | `[LS;396]` kullanıldı (varsayım, F4.20c) |
| `AccessorySocketDegrade`: `TEST_SERVER` açıkken düşüşten sonraki aşınma süresi 60'a bölünüyor, ilk takılan mücevherinki bölünmüyor | Test sunucusunda ilk mücevher 24 saat, sonrakiler dakikalar içinde düşer | Süre her zaman tam; test sunucusu kipi yok (kullanıcı, 2026-12-20; F4.20d-2) |
| `ModifyPoints`: mücevher artışı `MAX(grade, value * pct / 100)` eksi değerli bonusu da yukarı çekiyor | Eksi bonus mücevherle küçülür | Orijinal korundu (F4.20d) |
| `CInputDB::QuestLoad`: `Login` yalnız quest kayıtları gelince çalışır (oyun aşamasındaysa hemen, değilse olay bekler) | Rust'ta yalnız oyuna girişte çalışıyordu; hızlı client'ta kayıtlar geç gelince giriş betikleri ve görev listesi kayboluyordu | Orijinal gibi yapıldı (Q6a) |
| `set_quest_state` olmayan görev adında yalnız hata loglar; bilinmeyen durum adı 0 (başlangıç) sayılır | Veri hatası sessizce geçer | Orijinal korundu, uyarı loglanıyor (Q6a) |
| `GiveItemFromSpecialItemGroup`: `pct` grubunda hiçbir satır tutmazsa hiç yazılmamış `bSuccess` döner | Sandığın harcanıp harcanmayacağı belirsiz (tanımsız davranış) | Boş sayılır, sandık kalır (F4.38a); bugünkü veride oluşmaz |
| `GiveItemFromSpecialItemGroup`: satırlardan biri verilemezse öncekiler verilmiş hâlde `false` döner, sandık harcanmaz | Sandık yeniden açılıp aynı eşyalar tekrar alınabilir | Tanınmayan eşya dosya okunurken atlanır, durum oluşmaz (F4.38a) |
| `special_item_group.txt` satırındaki "nadirlik" sayısı `AutoGiveItem`'a verilir ama orada kullanılmaz | Dosyadaki 58 sayının etkisi yok | Okunmuyor (F4.38a) |
| `CHARACTER::OpenChest` (toplu açma) seviye sınırına bakmaz; önce sandıkları siler, sonra içeriğini arar | Seviyesi yetmeyen oyuncu sandığı toplu açarak açar; içeriği tanımsız sandıklar karşılıksız silinir | Tek açmanın kuralları geçerli: seviye denetlenir, bir şey vermeyen sandık kalır (F4.38b) |
| `TChestDropInfoTable::bItemCount` bir bayttır, adet kesilerek yazılır | 300 adet 44 görünür | 255 gösterilir (F4.38b) |

## Item ID aralığı (`ItemIDRangeManager`) bulgusu

`CPeer::CheckItemIDRangeCollision` çakışma **yokken** `true` döndürür, çağıran (`FCheckCollision`) ise dönüşü `hasCollision`
olarak okur ve `false` ise aralığı verir. Sonuç: en az bir peer bağlıyken (BOOT isteyen peer'in kendisi dahil) neredeyse her aralık
çöpe atılır ve çekirdeğe son aralık ya da sıfırlanmış aralık verilir (`NO MORE ITEM ID RANGE`). Çakışan id'ler veri bozulması demektir.
Port **amaçlanan kuralı** uygular (hiçbir peer'in çalışma/yedek aralığıyla kesişmeyen en eski aralık). Ayrıca peer kapanırken yalnızca
çalışma aralığı iade edilirdi; yedek de artık iade edilir. `CMonarch` aday listesi SQL'den yüklenmez (yalnızca bellekte yaşar).
`BOOT` paketindeki `time_t` 4 bayttır (sunucunun i386 olduğunu bir kez daha doğrular).

## Proto okuyucusu (`ProtoReader.cpp`) bulguları

- **Başlıklarla uyuşmayan bit tabloları**: item `FLAG` (166 satır), `WEAR` shield/unique (273 satır), mob AI bayrakları ve mob
  boyutu; ayrıntı ve karar seçenekleri: [docs/architecture/proto-tables.md](../architecture/proto-tables.md).
- `ITEM_SOUL "ITEM_PASSIVE"` arasında eksik virgül (C++ iki dizgiyi tek dizgiye yapıştırır); veride kullanılmadığından etkisiz.
- Bayrak çözümleme **toplama** ile yapılır (OR değil); aynı bayrak iki kez yazılırsa bit kayar.
- `cCsvFile::Load` satırları `getline(buf, 2048)` ile okur: ≥2048 baytlık bir satır `failbit` koyar ve **okuma sessizce durur**
  (sonraki tüm satırlar kaybolur); mevcut veri bu sınırın çok altında (en uzun satır ~800 bayt).
- Geçersiz item verisi `exit(0)` ile db'yi kapatır; geçersiz vnum aralığı ise yarım dolu bir kayıt bırakır.
- Shipped veride orijinalin yuttuğu ~180 sorunlu hücre vardır (bilinmeyen `ANTI_CHANGELOOK`, `ELEMENT_BUFF_ICE`, ...).

## Güvenlik notları

- **Sızmış yönetim parolası**: orijinal `CONFIG` dosyalarında `ADMINPAGE_PASSWORD` ve `ADMINPAGE_IP1` bulunuyor
  (`extern/legacy/server/main/srv1/.../CONFIG`, `gen_settings.py`). Yeni config'lere **taşınmadı**; üretimde asla kullanmayın,
  orijinal değerleri değiştirilmiş sayın. `extern/legacy/` dizini bu yüzden **yayınlanmamalıdır**.
- Varsayılan DB kimliği `mt2/mt2`; `.env` ile değiştirin.
- Paket protokolünde mesaj kimlik doğrulaması yok (CTR + DH, MAC yok). Client uyumluluğu için değiştirilmedi.
- DH grubu 1024-bit (~80-bit güvenlik); modern standartların altında, protokol sabit olduğundan değiştirilemez.

## Veri ve dosya bulguları

- `srv1_player.date_dungeon` ve `event_table` "crashed" MyISAM tabloları.
- `player`, `player_index` vb. tablolar `latin1`; isimler client'a ham baytlar olarak gider (`LOCALE = latin1`).
- `share/package/package` kendine dönen bir symlink; `cshybridcrypt*` pack anahtar dosyası **yok**. `ClientPackageCryptInfo`
  yalnızca bu dosyaları okuyup `HEADER_GC_HYBRIDCRYPT_KEYS/SDB` ile client'a iletir (şifreleme yapmaz); bu kurulumda iletilecek
  anahtar yok, görev (#15) Faz 4'e ertelendi.
- `item_proto`/`mob_proto`: `PROTO_FROM_DB = 0` → dosyadan (`share/conf/item_proto.txt`, `mob_proto.txt`) okunur (S3).
- Kanal/port düzeni orijinalde `gen_settings.py` içindedir (`13{kanal}{çekirdek}` önerisi); client `serverinfo.py` ile
  `30001` (auth) ve `30003` (kanal 1) portlarını kullanır, bu yüzden kanal 1/99 portları korundu.

## Client tarafı bulguları

- Kanal listesi client'ın `serverinfo.py`'sindedir (client paketi içinde, `*.nid`); kanal girişi çekirdek 1 portudur.
- Win32 client'ın `time_t` boyutu muhtemelen 8 bayttır (sunucu 4); `GameToClient::Time` ve `BiologManagerInfo` paketlerinde
  uyumsuzluk olabilir (doğrulanmadı).
- Client'ta `_IMPROVED_PACKET_ENCRYPTION_` açık: el sıkışmasız bağlantı mümkün değil ([docs/architecture/crypto.md](../architecture/crypto.md)).

## Hasar hesabı bulguları (F4.22, 2026-12-22)

- `POINT_ITEM_DROP_BONUS` hiçbir yerde okunmaz: "eşya düşürme şansı" efsunu yalnız gösterilir. Rust'ta da etkisiz bırakıldı.
- Beceri hasarında savunma sonuçtan düşülür ve alt sınır yoktur: savunması yüksek kurban eksi hasarla iyileşebilirdi. Rust'ta alt sınır 0.
- `CalcArrowDamage` kurbanın savunmasını saldıranın `POINT_DEF_BONUS` yüzdesiyle büyütür (yakın dövüş kurbanınkini kullanır): savunma
  efsunu takan okçu daha az vurur. Rust'ta düzeltildi: kurbanınki sayılır (kullanıcı kararı, 2026-12-23).
- `UseArrow` ok sayacını düşürmez (satırlar yorumda): ok bitmez. Rust'ta korundu.
- Düz ok atışında menzil denetimi yoktu; Rust'ta 25 metre + `BOW_DISTANCE`.
- `APPLY_MAX_HP(_PCT)` / `APPLY_MAX_SP(_PCT)` takılınca o anki can / SP azamiyle aynı oranda büyür, çıkınca küçülür (`ApplyPoint`). Rust'ta
  taşındı (F4.17e).
- `LoadAffect` sonunda can ve SP tamamen doldurulur (`@fixme118`): her giriş karakteri iyileştirir. Rust'ta taşınmadı, kayıtlı değer
  gelir; karar kullanıcının.
- `ProcessAffect` SP bedelini yalnız bedeli taşıyan etkiden alır: 63 gibi iki bonuslu becerinin ikinci bonusu SP bitince kapanmaz. Rust'ta
  korundu (F4.26).
- `CalcAttackRating` kurbanın kaçınmasını saldıranın seviyesiyle hesaplar; Rust'ta korundu.
- Savaş türü `SPECIAL` olan canavarların düz vuruşu yoktur (113 canavar / taş); Rust'ta yakın dövüş vururlar.
- Owsap v6.2.6 `CalcAttBonus`: element farkı beş elementte `100 + fark / 2`, buzda yalnız `fark` ile çarpılır; element gücü olmayan oyuncu
  güçlü buz canavarına çok az, diğerlerine fazla vurur. Rust'ta buz da
  öbür elementlerin formülünü kullanır (F4.28; karar: kullanıcı, 2026-12-27).

## Envanter düzenleme bulgusu (F4.30, 2026-12-27)

- `SortInventory` eşyaları önce çıkarır, sonra sırayla geri koyar; geriye dönüp boşluk aramadığı için uzun eşyalar sığmayabilir. Sığmayan
  eşya hiçbir yere konmaz ve yeniden girişe kadar görünmez olur. Rust'ta düzeltildi: ya hepsi yerleşir ya hiçbiri kıpırdamaz.

## Takas bulguları (F4.35, 2026-12-28)

- `CExchange::RemoveItem` eşyayı konuluş sırasıyla arar, client ise aynı sayıyı masa hücresi sayar: başka eşya geri alınabilir. Rust'ta iki
  yönde de hücre numarası.
- Son denetim won ve gaya sınırına bakar, altına bakmaz. Rust'ta altına da bakılır.
- Altın sınırı satırı kaynakta bozuk kodlanmış; Rust'ta won satırının kalıbıyla yazıldı.

## Parti bulguları (F4.36, 2026-12-28)

- `PartyInvite` kendini daveti reddetmez: tek kişilik parti kurulur. Rust'ta yok sayılır.
- `CParty::SetRole` rol sayacını client'ın gönderdiği role göre azaltır; sayaç gerçek sayıdan kayabilir. Rust'ta üyeler sayılır.
- Liderin yeni ölen üyeyi çağırma hakkı (liderlik 12) 180 saniyeyi milisaniyeyle karşılaştırır: hiç kullanılamaz. Rust'a alınmadı.
- `PartyParameter` lider denetimi yapmaz: her üye tecrübe paylaşımını değiştirir, öteki çekirdekler duymaz. Rust'ta korundu; karar kullanıcının.
- Parti sohbeti yalnız konuşanın çekirdeğindeki üyelere gider. Rust'ta kanalın bütün çekirdeklerine.

## Depo bulguları (F4.37, 2026-12-29)

- `CSafebox::MoveItem` eksi adedi denetlemez: kaynak yığın büyür, hedef küçülür (sınırı aşan yığın yapılabilir). Rust'ta reddedilir.
- Aynı fonksiyon yığının bir kısmı taşınırken kaynağı ızgaradan tümüyle çıkarır: kalan eşya depo yeniden açılana dek kaybolur. Rust'ta yerinde kalır.
- Nesne marketten alınan ejderha taşının efsunu, alma reddedilse de her denemede yeniden atılır. Rust'ta yalnız gerçekten alınınca atılır.
- Depo parolası veritabanında düz metindir (`safebox.password`). Rust'ta tuzlu hash saklanır (F4.37c, `docs/database/phase3-s5-helpers.md` S5b).
- Özgün client 85 ve 128 paketleri için boy tablosuna 59 bayt yazar ama paketi tam boy (`TPacketGCItemSet2`) okur; doğru boy sunucununkidir.
- Özel harita kopyasının numarası çekirdek yeniden başlayınca baştan sayılır ve girişte yalnız "bu numara var mı" diye bakılır: kaydı eski bir kopyada kalan oyuncu yabancıların zindanında uyanabilir. Rust'ta kopya yalnız gönderilen oyuncuyu kabul eder (F4.39a).
- `DungeonCreate` altını ve biletleri zindan açılmadan önce alır; açılamazsa geri vermez. Rust'ta önce açılır (F4.39b).
- `/dungeon_info create <patron> 1` (bedava deneme) herkese açıktır; client'taki düğmesi kapalıdır. Rust'ta yalnız GM (F4.39b).

## Karakter listesindeki kostüm bulguları (F4.40, 2026-12-30)

- Listedeki kostüm numarası yalnız çift tıkta yazılır ve `EquipItem` sonucuna bakılmaz: giyilemeyen kostüm de listeye geçer, sürüklenerek giyilen geçmez. Rust'ta alan takılı olana bakar.
- Kostüm çıkarılınca numara silinmez: liste artık giyilmeyen kostümü gösterir. Rust'ta şimdilik korundu; karar kullanıcının.
