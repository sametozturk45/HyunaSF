# Rastgele temel efsun (APPLY_RANDOM): Yılan eşyaları, Yohara eldiven / takı / tılsım / kalkan / kemerleri

Durum: **AR1, AR2, AR3, AR4 yapıldı; AR5 büyük ölçüde yapıldı** (2026-12-21, commit'lenmedi). AR1 / AR2 ve AR3 / AR4'ün
sunucu kısmı Files Geliştirici (`docs/game/phase4-game-service.md` "AR1 / AR2" ve "AR3 / AR4"), AR3 şeması DB Admin,
AR4 üreticisi Tool Developer, AR5 Client Geliştirici. Atılan efsun eşyanın kendisinde taşınır, `item` tablosunun 9
kolonuna kaydedilir ve `ItemSet` ile client'a gider. **Canlıda henüz değil:** canlı veritabanına `ALTER` çalıştırılmadı
ve yığın yeniden kurulmadı (kullanıcının adımı; sıra aşağıda "Devir → Files Geliştirici: AR3 / AR4"). Kalan: yükseltme
penceresi önizlemesi (AR5), AR6. AR7 yapıldı (2026-12-27, F4.28).
Sunucu kartları Files Geliştirici'nin, şema kartı DB Admin'in, client kartı Client Geliştirici'nindir.

## Ne eksik, neden

Bazı eşyaların temel efsunları sabit değildir: eşya yaratılırken bir gruptan **rastgele** seçilir. Bu yüzden aynı Yılan
kılıcının iki kopyası farklı efsunlarla çıkar. Proto'da bu, efsun tipi `APPLY_RANDOM` ve efsun değeri **grup numarası**
olarak yazılır.

Bizim `data/server/proto/item_proto.txt` dosyamız bu veriyi `APPLY_RANDOM` destekleyen bir sunucudan almış, ama
özgün Nidavelir2 bu tipi tanımadığı için tip sütunu `APPLY_NONE` olmuş. Grup numarası değer sütununda kalmış.
Örnek: Yılan Kılıcı +0 satırında `APPLY_NONE 18  APPLY_NONE 19  APPLY_NONE 20` yazıyor. Özgün Nidavelir2 sunucusu,
client'ı ve `uitooltip.py` bu grupları hiç okumaz; yani özgünde de bu eşyalar efsunsuzdu. Bu plan, özgünden bilinçli bir
sapmadır (karar: kullanıcı, 2026-12-21).

Etkilenen eşyalar (478 satır, 1064 efsun yuvası; grup numaraları değer sütunlarında. Planın ilk sürümü 279 satır
diyordu, AR1'de sayılınca 478 çıktı):

| Eşya | Gruplar |
|---|---|
| Yılan silahları: kılıç, pala, hançer, yay, çift el, çan, yelpaze, pençe (+0..+15) | 18 / 19 / 20 |
| Serpent Jacket (Yılan zırhı) | 21 / 22 / 23 |
| Yılan eldivenleri (GÜÇ / DAY / CAN / ZEKA) | 24, 25, 26, 27 |
| Yohara eldivenleri (Power, Speed, Armour, Protection) | 1, 2, 3, 4 |
| Jadite bilezik / kolye / küpe (Fog, Sun, Dark, Smoky) | 5 + 6..9 |
| Will tılsımları (GÜÇ / DAY / CAN / ZEKA) | 10..13 + 14..17 |
| Mysterious Talisman | 28 / 29 |
| Damnation Shield | 32 |
| Titanium Belt | 34 |

Proto'da `APPLY_NONE` + değer taşıyan üç eşya grubu daha var. Bunlar rastgele **değildir**; sabit efsunları kaybolmuş:

| Eşya | Bizde | Owsap / Anka proto'sunda |
|---|---|---|
| Blood Red Anubis (evcil hayvan, 53308) | `APPLY_NONE 5`, `APPLY_NONE 5` | `APPLY_HIT_PCT 5`, `APPLY_SUNGMA_HP 5` |
| Binek kostümü 71260 | `APPLY_NONE 10`, `APPLY_NONE 10` | `APPLY_SUNGMA_STR 10`, `APPLY_SUNGMA_MOVE 10` |
| 19 kostüm silahı (40213 Symbiont Sword ...) | `APPLY_NONE 5` | Owsap'ta yok; Anka'da 18'inden 2'si `APPLY_MALL_ITEMBONUS 5`, kalanı efsunsuz. **Belirsiz, bu planın dışında** |

## Kaynak

Kullanıcının verdiği paketler incelendi (indirilenler klasörü; depoya alınmadı, `extern/` altına da kopyalanmadı):

- **`Owsap v6.2.6 Renewal.rar` (2025, esas kaynak):** Owsap'ın kendi sunucu dosyaları ve kaynağı. Sistem burada tam
  uygulanmış: `Srcs/Server/game/src/item_apply_random_table.cpp/.h` ve `item.cpp`, `item_manager.cpp`, `char_item.cpp`,
  `battle.cpp`, `exchange.cpp`, `shop.cpp`, `safebox.cpp`, `MailBox.cpp`, `cube.cpp`, `char_acce.cpp`, `char_aura.cpp`
  içindeki `__ITEM_APPLY_RANDOM__` blokları; client tarafı `Srcs/Client/UserInterface/*`. Tablo
  `Server/share/locale/uk/apply_random_table.txt`. Paket SungMa ve Şampiyon seviyesi (`__CONQUEROR_LEVEL__`)
  sistemlerinin kodunu da içerir; AR6 için başvuru kaynağıdır.
- `APPLY_RANDOM.rar` (2022): aynı sistemin eski, bağımsız yaması. Tablosunda 5, 14..17, 28, 29, 32, 34 grupları yoktu
  ve birkaç değeri 2025 sürümünde düzeltilmiş (aşağıda "Bulgular").
- `Anka2Source.zip`: sistemin başka bir sunucuya uygulanmış hâli. Veritabanı kolonları `randomtype0..2`,
  `randomvalue0..2`, `randomrow0..2`. Proto'sundaki grup numaraları bizimkiyle birebir aynı.

Tablonun **tam sürümü** esas alındı (karar: kullanıcı, 2026-12-21). Değerler 2025 sürümünden kendi biçimimizde yeniden
yazıldı (karar: kullanıcı, 2026-12-21; dosyanın kendisi telif notu taşıdığı için olduğu gibi kopyalanmadı).

## Veri dosyası: `data/server/locale/item_apply_random.txt`

Ek kütüphane istemeyen düz bir tablo. `#` ile başlayan satırlar açıklamadır. Diğer her satır sekmeyle ayrılmış 19 alandır:

```
grup  efsun_tipi  yol  +0  +1  ...  +15
18    APPLY_NORMAL_HIT_DAMAGE_BONUS  1  2  3  4  5  6  7  8  9  10  13  14  15  16  17  18  25
18    APPLY_NORMAL_HIT_DAMAGE_BONUS  2  4  6  7  8  9  10  11  13  16  19  22  25  28  31  34  40
```

- Bir grubun efsun tipleri, o grubun satırlarında geçen farklı tiplerdir. Bir tipin yolları da o tipin satırlarıdır.
  Çoğunda 2 yol var. Mysterious Talisman'ın element grubunda (29) 11 yol var; okuyucu sayıyı sınırlamamalı.
- Gruplar: 1..29, 32, 34; proto'daki bütün rastgele grupların karşılığı var (274 satır). +9'da biten eşyalarda
  (Yohara eşyaları, kalkan, kemer) +10..+15 değerleri 0'dır.
- Okuyucu, tanımadığı bir efsun adını ya da eksik sütunu **hata** saymalı ve sunucuyu açık bir mesajla durdurmalıdır
  (yazılmamış bir şey sessizce "hiçbir şey yapmaz" olmamalı).

## Kurallar (Owsap / Anka kodundan)

1. **Atış:** eşya yaratılırken (`id == 0`, yeni eşya) proto'daki her `APPLY_RANDOM` satırı bağımsız atılır:
   - grubun efsun tiplerinden biri eşit olasılıkla seçilir;
   - o tipin yollarından biri eşit olasılıkla seçilir (yol 2 iyi olanıdır);
   - değer, yolun eşyanın yükseltme seviyesindeki karşılığıdır.

   Eşyada her satır için **(tip, değer, yol)** saklanır.
2. **Yükseltme:** yeni eşya eskinin tipini ve yolunu alır. Değer, aynı tip ve yolun yeni seviyedeki karşılığı olarak
   tablodan yeniden okunur (`TransferApplyRandom`; Owsap'ta `GetNextRandomApplies`). İyi atılmış eşya iyi kalır.
3. **Yükseltme penceresi:** sonraki seviyenin önizlemesi bu değerlerle gösterilir (Owsap `RefineInformation` paketine
   `aApplyRandom` ekler).
4. **Etki:** atılan efsun karaktere sıradan bir efsun gibi uygulanır. Takılarda taş bonusu
   (`aiAccessorySocketEffectivePct`) özgün kuraldaki gibi bunun üstüne eklenir. Proto satırındaki `APPLY_RANDOM` ve
   grup numarası kendi başına hiçbir şey uygulamaz.
5. **Eski eşyalar:** bugün oyuncuların elinde duran efsunsuz Yılan / Yohara eşyaları **düzeltilmez**. Yeni yaratılanlar
   doğru olur (karar: kullanıcı, 2026-12-21). Anka'daki "yüklenirken eksik olanı at" (`RollApplyRandom(true)`)
   davranışı bu yüzden taşınmaz.

## Eksik efsun tipleri

Tablonun kullandığı tiplerden altısı bizim efsun listemizde (`src/shared/proto/src/tables.rs`
`ITEM_APPLY_TYPE_NAMES`) yok. Hepsi eklenecek (karar: kullanıcı, 2026-12-21):

| Tip | Nerede kullanılıyor | Ne gerektirir |
|---|---|---|
| `APPLY_ATTBONUS_STONE` (Metin taşlarına karşı güç) | Yılan silahı grup 20 | Yeni puan; metin taşına vuruşta hasara yüzde olarak eklenir. Anka: `battle.cpp` `iAtk += iAtk * POINT_ATTBONUS_STONE / 100` |
| `APPLY_HIT_PCT` (İsabet) | Jadite takıların ilk satırı (grup 5), Blood Red Anubis | Yeni puan. Owsap: `POINT_HIT_PCT`, `char_battle.cpp` ve `char_skill.cpp` içinde kullanılıyor; tam kuralı AR2'de Owsap kaynağından okunmalı |
| `APPLY_SUNGMA_STR` | gruplar 1, 9, 10, 19, 22, 24, 28; binek 71260 | SungMa sistemi (aşağıda) |
| `APPLY_SUNGMA_MOVE` | 2, 6, 11, 19, 22, 25, 28; binek 71260 | SungMa sistemi |
| `APPLY_SUNGMA_HP` | 3, 8, 12, 19, 22, 26, 28; Blood Red Anubis | SungMa sistemi |
| `APPLY_SUNGMA_IMMUNE` | 4, 7, 13, 19, 22, 27, 28 | SungMa sistemi |

Ayrıca `APPLY_RANDOM` tipinin kendisi listeye girer.

Element efsunları (`APPLY_ENCHANT_ELECT` / `FIRE` / `ICE` / `WIND` / `EARTH` / `DARK`; Will tılsımları 14..17,
Mysterious Talisman 29) F4.22'den beri etkilidir; 2026-12-27'den beri Owsap'ın formülüyle
(AR7; `docs/game/phase4-game-service.md` "F4.28").

**SungMa iradesi** Yohara kıtasının sistemidir. Yohara haritaları karakterden belirli SungMa değerleri ister
(Anka: harita klasörlerindeki `sungma_attr.txt`); karşılanmazsa ceza uygulanır. Bu efsunlar o sistem olmadan yalnız
karakter penceresinde görünen sayılardır. Kullanıcı bu sistemlerin de ekleneceğine karar verdi (2026-12-21). SungMa ve
Yohara ayrı ve büyük bir plan konusudur (bkz. "Kart listesi" AR6); bu plandaki kartlar onu beklemez. Tipler eklenir,
puanlar karaktere yazılır, ipucunda görünür; etkisi SungMa kartıyla gelir.

## Proto düzeltmesi

`data/server/proto/item_proto.txt` içinde değişecek satırlar (AR1):

- Rastgele gruplu eşyalarda (yukarıdaki ilk tablo, 478 satır) `APPLY_NONE <grup>` → `APPLY_RANDOM <grup>`.
- Blood Red Anubis ve binek 71260 satırlarında kaybolan sabit tipler (ikinci tablo). Aynı durumdaki ikinci evcil
  hayvan 53317 de (Owsap'ta 53308 ile aynı: `HIT_PCT 5`, `SUNGMA_HP 5`) düzeltildi (varsayım, AR1: bitiş ölçütü
  "yalnız 19 kostüm silahı kalır" bunu gerektiriyordu).

**Yapıldı (AR1, 2026-12-21):** 481 satır değişti (478 rastgele + 53308, 53317, 71260); yalnız tip sözcükleri değişti
(1064 × `APPLY_RANDOM`, 2 × `APPLY_HIT_PCT`, 2 × `APPLY_SUNGMA_HP`, 1 × `APPLY_SUNGMA_STR`, 1 × `APPLY_SUNGMA_MOVE`);
kod sayfası ve CRLF korundu (`git diff --word-diff` ile denetlendi). Hangi yuvanın rastgele olduğu Owsap'ın
`item_proto.txt` dosyasıyla vnum vnum karşılaştırılarak bulundu (grup numaraları da birebir aynı).
- Kostüm silahlarına dokunulmaz (belirsiz; "Bulgular").

Sunucu açılışta proto'daki her `APPLY_RANDOM` grubunun tabloda karşılığı olduğunu denetlemeli; olmayan grup **hata**dır
(bugün bütün gruplar var).

## Paketler ve saklama

Paketler genişletilir (karar: kullanıcı, 2026-12-21). Bunun bilinen bedeli: Wine altındaki özgün client genişlemiş
paketleri okuyamaz. Kullanıcı bunu kabul etti; hedef Rust client'tır.

Her eşya için 3 × (tip `u8`, değer `i16`, yol `u8`) eklenir. Bugünkü üretilmiş tiplerde eşya efsunu taşıyan yapılar:

- client'a giden: `ItemSet` (`packet_item_set`), `ItemUpdate` (`packet_item_update`), `ItemDelDeprecated`;
- ortak tablolar: `PlayerItem` (`SPlayerItem`, db ↔ game), `EquipmentItemSet` (başkasının ekipmanına bakma),
  `IShopData`, `SwitchbotUpdateItem`;
- ileride: yükseltme bilgisi (`RefineInformation`), takas, dükkân, depo paketleri (`docs/plans/social-systems.md`).

Paket tipleri `tools/protocol-gen` ile özgün C++ başlıklarından **üretilir**; elle düzenlenmez. Alan eklemek,
üreticinin girdisine bir ek tanımı gerektirir (Tool Geliştirici). Gerekirse önce bu mekanizma gelir.

Veritabanında `item` tablosuna 9 kolon. Eski şemada (bugün çalışan) `random_apply_type0..2`,
`random_apply_value0..2`, `random_apply_path0..2`; yeni şemada (Faz 6) `random_apply_type_0..2`, ... (DB Admin,
2026-12-21; ayrıntı aşağıda "Devir → DB Admin"; Anka'daki adlar `randomtype0`, `randomvalue0`, `randomrow0`).

## Client

Rust client bugün ipucunda proto satırlarını gösterir (`src/client/app/src/game/item_tooltip.rs`). Yapılacaklar:

- genişlemiş paketlerden (tip, değer) üçlüsünü okuyup eşya durumuna yazmak;
- `APPLY_RANDOM` satırı yerine atılan efsunu göstermek. Özgün sistem bunu ayrı bir renkle gösterir (`0xff7AF6D4`,
  açık turkuaz). Satırın yeri proto efsunlarının yeridir;
- yeni beş efsunun ipucu metinleri (Türkçe, `locale_game.txt` karşılıklarına bakılarak);
- yükseltme penceresi geldiğinde sonraki seviyenin önizlemesi.

## Kararlar

| # | Karar | Tarih |
|---|---|---|
| 1 | Tablonun tam sürümü (SungMa efsunlarıyla); eksik efsun tipleri eklenecek | kullanıcı, 2026-12-21 |
| 2 | `ATTBONUS_STONE` eklenecek | kullanıcı, 2026-12-21 |
| 3 | Yılan eldivenleri ve SungMa / Yohara sistemleri de eklenecek | kullanıcı, 2026-12-21 |
| 4 | Eski eşyalar düzeltilmez; yalnız yeni yaratılanlar | kullanıcı, 2026-12-21 |
| 5 | Paketler genişletilir (Wine client uyumu bırakılır) | kullanıcı, 2026-12-21 |
| 6 | Değerler kendi biçimimizde bir veri dosyasına yazılır | kullanıcı, 2026-12-21 |
| 7 | Yeni efsun tiplerinin numaraları Owsap'tan alınır: `ATTBONUS_STONE` 214, `SUNGMA_STR` 239, `SUNGMA_HP` 240, `SUNGMA_MOVE` 241, `SUNGMA_IMMUNE` 242, `HIT_PCT` 243, `RANDOM` 244. Bizim 0..118 listemiz Owsap'ınkiyle birebir aynı (tek fark: 117 bizde adsız `APPLY_UNK117`, Owsap'ta `APPLY_RESIST_FIST`). Aradaki numaralar şimdilik adsız kalır; Owsap'tan başka bir sistem taşınırken aynı numarasıyla eklenir. Hepsi pakette bir bayta sığar | kullanıcı, 2026-12-21 |

## Kart listesi

| Kart | Sahip | İçerik | Bağımlı |
|---|---|---|---|
| AR1 | Files Geliştirici | Efsun listesine `APPLY_RANDOM`, `ATTBONUS_STONE`, `HIT_PCT`, `SUNGMA_*` (numaralar karar 7'deki gibi); proto okuyucusunun bunları tanıması. "Proto düzeltmesi" bölümündeki veri değişikliği (`git diff` ile gözden geçirilir) | — |
| AR2 | Files Geliştirici | `item_apply_random.txt` okuyucusu (saf, birim testli; bilinmeyen ad, eksik sütun ya da proto'da olup tabloda olmayan grup = hata). Eşya yaratılırken atış; yükseltmede tip ve yolun taşınması; karaktere uygulanması; `ATTBONUS_STONE`'un metin taşına vuruşa eklenmesi; `HIT_PCT`'nin etkisi. Başvuru: Owsap v6.2.6 kaynağı | AR1 |
| AR3 | DB Admin + Files Geliştirici | `item` tablosuna 9 kolon (eski ve yeni şema), db servisinin yükleme / kaydetmesi | AR2 |
| AR4 | Tool Geliştirici + Files Geliştirici | `protocol-gen` ile eşya paketlerine ve `PlayerItem`'a 3 × (tip, değer, yol) eklenmesi; sunucunun doldurması | AR2 |
| AR5 | Client Geliştirici | Paketin okunması, ipucunda atılan efsunun ayrı renkle gösterilmesi, yeni efsunların metinleri | AR4 |
| AR6 | (ayrı plan) | SungMa iradesi ve Yohara sistemleri: haritaların istediği SungMa değerleri, ceza, karakter penceresi. Başvuru: Owsap v6.2.6 kaynağı | — |
| AR7 | Files Geliştirici | Element efsunlarının (`ENCHANT_*`) etkisi: yapıldı (2026-12-27, F4.28) | AR1 |

### AR7: element sistemi (yapıldı, 2026-12-27)

Karar (kullanıcı, 2026-12-27): Owsap'taki gibi. Canavara hasar formülü, oyuncu direncinin %75'i ve canavar verisi oradan
alındı; kurallar ve sayılar `docs/game/phase4-game-service.md` "F4.28". Silaha element basma (`__REFINE_ELEMENT_SYSTEM__`)
kapsamda değildir; karar (kullanıcı, 2026-12-27): ayrı bir iş olarak yapılacak, plan [weapon-elements.md](weapon-elements.md).

## Devir (2026-12-21)

Client Geliştirici planı kullanıcının isteğiyle devretti. Bütün kararlar verildi; bekleyen karar yok. Her sahip işe bu
belgenin tamamını okuyarak başlar. Kartlar PureKit görev tahtasına eklendi (2026-12-21):

| Kart | Tahta no | Atanan | Sprint |
|---|---|---|---|
| AR1 | #79 | Files Geliştirici | Sprint 1 |
| AR2 | #80 | Files Geliştirici | Sprint 1 (AR1'den sonra) |
| AR3 | #81 | DB Admin | Sprint 1 |
| AR4 | #82 | Tool Developer | Sprint 1 |
| AR5 | #83 | Client Geliştirici | birikim (AR4'ü bekler) |
| AR7 | #84 | Files Geliştirici | birikim |
| AR6 | #85 | atanmadı | birikim (önce plan yazılmalı) |

**Başvuru kaynağı (Owsap v6.2.6):** kullanıcının indirilenler klasöründe `Owsap v6.2.6 Renewal.rar`. Depoya ve
`extern/` altına alınmadı (telif, herkese açık depo). Açmak için boş bir geçici klasör kullanın (ör. `mktemp -d`):
dış arşivden yalnız `Srcs.rar` ve `Server.rar` çıkarılır (`unrar e <dış arşiv> "Owsap v6.2.6 Renewal/Srcs.rar" .`).
2 GB'lık `Client.rar` gerekmez. İlgili yerler: `Srcs/Server/game/src/item_apply_random_table.cpp`,
`__ITEM_APPLY_RANDOM__` geçen bütün dosyalar (liste "Kaynak" bölümünde), `Srcs/Server/common/length.h`
(`EApplyTypes`, `EPointTypes`), `Srcs/Server/common/tables.h` (`TPlayerItem`), `Server/db/item_proto.txt`. Bu kaynak
yalnız okunur; kuralın otoritesi Rust'a taşındıktan sonra bu belge ve testlerdir.

### Files Geliştirici: AR1, ardından AR2

1. **AR1:**
   - `ITEM_APPLY_TYPE_NAMES` listesine 214 `APPLY_ATTBONUS_STONE`, 239..242 `APPLY_SUNGMA_STR` / `HP` / `MOVE` /
     `IMMUNE`, 243 `APPLY_HIT_PCT`, 244 `APPLY_RANDOM` eklenir. Aradaki numaralar adsız kalır; listenin bugün sırayla
     dizildiği için biçimi (dizi yerine numaralı tablo vb.) sizin kararınızdır.
   - Proto okuyucusu bu adları tanır.
   - "Proto düzeltmesi" bölümündeki veri değişikliği yapılır.
   - Bitiş ölçütü: `item_proto.txt` içinde değer taşıyan `APPLY_NONE` yalnız 19 kostüm silahında kalır.
2. **AR2:**
   - `data/server/locale/item_apply_random.txt` için saf bir okuyucu yazılır (birim testli).
   - Eşya yaratılırken atış, yükseltmede taşıma ve karaktere uygulama "Kurallar" bölümündeki gibi yapılır.
   - `ATTBONUS_STONE` ve `HIT_PCT` puanları ile etkileri eklenir. `HIT_PCT`'nin kuralı Owsap'ta
     `char_battle.cpp` / `char_skill.cpp` içinde okunur. SungMa puanları yalnız tutulur; etkileri AR6'nın işidir.
   - Kayıt AR3 gelene kadar yoksa atılan efsun bellekte kalır. Bu durum belgede ve testte açıkça yazılır, sessizce
     kaybolmaz.
3. AR3 ve AR4'ün sunucu tarafı (db servisinin yükleme / kaydetmesi, paketlerin doldurulması) da sizdedir.

**Yapıldı (Files Geliştirici, 2026-12-21, commit'lenmedi).** Ayrıntı `docs/game/phase4-game-service.md` "AR1 / AR2".

- **AR1:** yeni tipler üretilmiş `tables.rs`'e değil (o dosya `tools/proto-tables/extract.sh` çıktısı) elle yazılmış
  `src/shared/protocol/src/apply_types.rs` modülüne girdi: numaralı sabitler (`APPLY_ATTBONUS_STONE` = 214, ...,
  `APPLY_RANDOM` = 244) ve ad tablosu. Proto okuyucusu (`hyunasf_proto::item_proto::apply_type_value`) önce özgün
  listeye, sonra bu tabloya bakar. Sabitler `hyunasf-protocol`'de olduğu için client da aynı numaraları buradan alır.
  Proto değişikliği yukarıda "Proto düzeltmesi".
- **AR2:** `src/game/src/item_apply_random.rs` (saf: okuyucu, atış, taşıma, etkili efsunlar). Kanal çekirdeği
  açılışta `GROUP_DIR/item_apply_random.txt` dosyasını okur; dosya yoksa ya da bozuksa açılmaz. db servisinin eşya
  tablosu gelince proto'daki her `APPLY_RANDOM` grubu tabloda aranır; olmayan varsa çekirdek hata mesajıyla durur.
  Atış her yeni eşyada (`give_new_item`: GM `/item`, dükkân, quest, canavar düşürmesinin yerden alınması); yükseltme
  (demirci, parşömen başarısı ve kutsama parşömeninin bir derece geri düşürmesi) tip ve yolu taşır; giyili eşyanın
  atılan efsunu karaktere sıradan efsun gibi uygulanır (takıdaki mücevher artışı dahil). `ATTBONUS_STONE` metin
  taşına vuruşta canavar bonusundan sonra yüzde olarak eklenir. Yere atılıp alınan eşya atılan efsununu taşır.
- **Saklama (bilinen eksik, AR3 / AR4'e kadar):** atılan efsun karakterin envanterinde, eşya kimliğine bağlı olarak
  **yalnız bellekte** durur. Çıkışta, çekirdek değişince, sunucu yeniden başlayınca kaybolur; db'ye giden eşyada ve
  client'a giden pakette yoktur. Bu, testte de sabitlendi (`tests/unit/game/player_character.rs`: aynı eşya yeniden
  yüklenince atılmamış görünür). AR3 / AR4 gelince bu test "atıldığı gibi döner" olur.
- **Varsayımlar:** (1) yol 1'den sayılır, 0 = atılmamış (Owsap 0'dan sayıyordu, "atılmamış"ın ayrı değeri yoktu).
  (2) Yükseltmede değer yeni eşyanın kendi derecesinden okunur (Owsap eski derece ± 1; gerçek zincirlerde aynı sayı).
  (3) Tabloda fazla sütun da hatadır (eksik sütun gibi). (4) Yeni puanların numaraları 183..188
  (`POINT_ATTBONUS_STONE`, `POINT_SUNGMA_STR` / `HP` / `MOVE` / `IMMUNE`, `POINT_HIT_PCT`): Owsap'ın numaraları
  400'ün üstünde, `GC_CHARACTER_POINTS` 255 puan taşıyor; özgün listenin (182'de biten) ilk boş numaraları alındı.
  (5) 53317 de 53308 gibi düzeltildi (yukarıda).
- **`HIT_PCT`'nin etkisi:** Owsap'ta yalnız Yohara (yeni dünya) haritalarında ve Şampiyon seviyesi olan karakterde
  çalışır: harita karakterden belli bir isabet ister, eksik payı kadar vuruş ıskalar (`char_battle.cpp`). Kural saf
  fonksiyon olarak yazıldı ve testli (`combat::precision_miss_percent`); bağlanması haritaların istediği değerlerle
  birlikte AR6'dadır. Bugün hiçbir harita isabet istemediği için puan yalnız tutulur ve gösterilir. `char_skill.cpp`
  içindeki `SKILL_HIT` (isabet becerisi) ve 9. beceriler bizde yok.
- **AR4 için sunucu tarafında hazır olanlar:** eşyanın atılan efsunları `Inventory::random_applies(item_id)` ile
  okunur (`[RandomApply; 3]`, her biri `kind: u8`, `value: i16`, `path: u8`; paketteki sıra proto'daki efsun
  yuvasının sırası). Paket alanı gelince: `inventory::item_set_packet` (ve `ItemUpdate`) bu üçlüyü doldurur;
  `PlayerItem`'a alan gelince `Inventory`'deki ayrı harita kaldırılır, değer doğrudan eşyada taşınır (atış
  `give_new_item`'da, taşıma `refine.rs` `put`'ta, yer `GroundItem::random_applies`). Yükseltme penceresi önizlemesi
  için `ItemApplyRandomTable::carry_over(eskinin efsunları, sonraki derecenin proto'su)` hazır.

### DB Admin: AR3 (şema kısmı)

`item` tablosuna 9 kolon: her satır için tip, değer ve yol. Eski şemaya (bugün çalışan) ve yeni şemaya (Faz 6) nasıl
gireceği, kolon adları ve varsayılanlar (0 = atılmamış) sizin şema kurallarınıza göre belirlenir. Anka'daki adlar
`randomtype0..2`, `randomvalue0..2`, `randomrow0..2`. Değer `i16`, tip ve yol `u8` aralığındadır.

**Yapıldı (DB Admin, 2026-12-21; şema kısmı).** Adlar: tam kelime, "rastgele temel efsun" anlamı adda (`attrtype`
ile karışmasın diye `random_apply_`), dizi sırası 0'dan (paketteki dizinle aynı). Tipler: tip ve yol
`TINYINT UNSIGNED` (yeni tipler 214..244; işaretli `tinyint` sığmaz), değer işaretli `SMALLINT` (Yılan zırhının
hareket hızı +0'da −15). Varsayılan `0` = atılmamış (`APPLY_NONE`). Sıra: `attrvalue6`'nın hemen ardından, üçlü üçlü.

- **Yeni şema (Faz 6):** yeni şemada henüz eşya tablosu yok (yalnız `hyn_account` kurulu) ve tablo tasarımı
  kullanıcıyla yapılacak; bu yüzden betik yazılmadı. Kolonlar, önerilen `CHECK` kısıtı ve gerekçeleri kurulum
  rehberine "kesinleşmiş kolonlar" olarak yazıldı: `src/db/scripts/mariadb/KURULUM.md` bölüm 6.2. Eşya tablosu
  tasarlanırken oradan alınır.
- **Eski şema (bugün çalışan, `srv1_player.item`):** şeması `tools/docker/mariadb/init/` altındaki dökümlerden
  gelir; o klasör Files Geliştirici'nindir, DB Admin dokunmadı. Gereken `ALTER` aşağıda; MariaDB 10.6 geçici
  konteynerinde dökümdeki `item` tanımına karşı denendi (iki kez çalıştırıldı, ikincisi hatasız; eski satır `0`
  ile doldu; `(244, −15, 11)` ve `(255, 32767)` yazılıp okundu; 256 katı kipte reddedildi; `ALGORITHM = INSTANT`
  ile de geçiyor, yani tablo kopyalanmaz). Canlı tabloda (534 satır, 28 kolon) bu kolonlar bugün yok (yalnız
  `SELECT` ile bakıldı).

```sql
-- tools/docker/mariadb/init/30_item_apply_random.sql (önerilen ad; dökümlerden SONRA çalışmalı, çünkü
-- dökümdeki INSERT'ler kolon sırasına göre yazılmış: 28 değer)
SET SESSION lock_wait_timeout = 10;
ALTER TABLE `srv1_player`.`item`
    ADD COLUMN IF NOT EXISTS `random_apply_type0`  tinyint(3) unsigned NOT NULL DEFAULT 0 AFTER `attrvalue6`,
    ADD COLUMN IF NOT EXISTS `random_apply_value0` smallint(6)         NOT NULL DEFAULT 0 AFTER `random_apply_type0`,
    ADD COLUMN IF NOT EXISTS `random_apply_path0`  tinyint(3) unsigned NOT NULL DEFAULT 0 AFTER `random_apply_value0`,
    ADD COLUMN IF NOT EXISTS `random_apply_type1`  tinyint(3) unsigned NOT NULL DEFAULT 0 AFTER `random_apply_path0`,
    ADD COLUMN IF NOT EXISTS `random_apply_value1` smallint(6)         NOT NULL DEFAULT 0 AFTER `random_apply_type1`,
    ADD COLUMN IF NOT EXISTS `random_apply_path1`  tinyint(3) unsigned NOT NULL DEFAULT 0 AFTER `random_apply_value1`,
    ADD COLUMN IF NOT EXISTS `random_apply_type2`  tinyint(3) unsigned NOT NULL DEFAULT 0 AFTER `random_apply_path1`,
    ADD COLUMN IF NOT EXISTS `random_apply_value2` smallint(6)         NOT NULL DEFAULT 0 AFTER `random_apply_type2`,
    ADD COLUMN IF NOT EXISTS `random_apply_path2`  tinyint(3) unsigned NOT NULL DEFAULT 0 AFTER `random_apply_value2`;
```

`ADD COLUMN IF NOT EXISTS` MariaDB'ye özgüdür (eski yığın MariaDB 10.6; sorun değil). Başvuru paketindeki
`APPLY_RANDOM/Server/database/player.item.sql` bu iş için kullanılamaz: `BEFORE` diye bir sözdizimi yok (10.6'da
sözdizimi hatası verdiği denendi) ve tipi işaretli `tinyint` (−128..127; 214..244 sığmaz).

`item` dışındaki eski tablolar değişmez: `item_award` ve `ishop_data` da efsun kolonu taşır ama verilecek eşyanın
tarifidir; atış, oyun eşyayı yarattığında yapılır.

**Files Geliştirici'ye (AR3'ün sunucu kısmı; AR4'teki `PlayerItem` alanına bağlı):**

1. Yukarıdaki dosyayı `tools/docker/mariadb/init/` altına ekleyin (yeni kurulumlar için). Bugünkü volume'da init
   betikleri yeniden çalışmaz: aynı dosya canlı veritabanında **bir kez** elle çalıştırılır (idempotent; tekrar
   zarar vermez) ve bu, yeni db servisi yayına girmeden **önce** yapılır, yoksa `SELECT` "Unknown column" ile düşer.
   `20_account_mileage.sql` aynı kalıptır.
2. `src/db/src/repository/item.rs`: `ASSIGNMENTS` içine 9 kolon (`attrvalue6=?` ile `look=?` arasına, üçlü
   sırayla); `bind_item` her üçlü için tip (`u8`), değer (`i16`), yol (`u8`) bağlar; `load_where` SELECT listesine
   aynı 9 kolon `CAST(... AS SIGNED)` ile eklenir ve çözülür (`look`'un sütun dizini 25'ten 34'e kayar). Bütün eşya
   SQL'i bu dosyadan geçer (önbellek yazmaları, depo / nesne market yüklemesi, ödül eşyası `insert`); başka yerde
   değişiklik gerekmez. Önbellek (`cache/item.rs`) satırı bütün olarak tuttuğu için yalnız yeni alanı taşır.
3. Test: MariaDB'li repository testine bir gidiş-dönüş (eksi değer, 214..244 arası tip, yol > 1) ve kolonları `0`
   olan eski satırın "atılmamış" okunması.
4. Faz 6'da yeni şemaya geçerken kolon adları `random_apply_type_0` biçimine döner (bkz. `KURULUM.md` 6.2); o
   zamana kadar repository yalnız eski adları bilir.

### Tool Developer: AR4 (üretici kısmı)

Eşya paketlerine (`ItemSet`, `ItemUpdate`, `ItemDelDeprecated`) ve ortak yapılara (`PlayerItem`, `EquipmentItemSet`,
`IShopData`, `SwitchbotUpdateItem`) her eşya için 3 × (tip `u8`, değer `i16`, yol `u8`) eklenmesi gerekiyor. Bu tipler
`tools/protocol-gen` ile özgün C++ başlıklarından üretiliyor. Özgün başlıkta olmayan bir alanı eklemenin yolu (ek tanım
dosyası, yama) henüz yok. İstek, bu mekanizmanın kurulması ve yukarıdaki alanların eklenmesidir. Alanın yapı içindeki
yeri Owsap'taki gibi (`aAttr` dizisinden sonra) önerilir. Wine client'ın bu paketleri okuyamaması kabul edilmiş bir
bedeldir (karar 5).

**Yapıldı (Tool Developer, 2026-12-21, commit'lenmedi; kart #82'nin üretici kısmı).**

- **Mekanizma:** `tools/protocol-gen/extensions/*.txt` ek tanım dosyaları. Üretici özgün başlıkları değiştirmez;
  kendi çalışma kopyasına `[declare after <yapı>]` (yeni C++ bildirimi) ve `[fields <yapı> after <alan>]` (yeni
  üye) bölümlerini ekler, clang'ı ondan sonra çalıştırır. Eklenen alanlar clang yerleşimi, sabit doğrulaması ve C++
  bellek görüntüsü (golden) testlerinden özgün alanlarla aynı yoldan geçer. Bulunamayan / tekrarlanan hedef ya da
  çapa ve etkin olmayan `#ifdef`'e düşen ekleme üretimi durdurur. Biçim: `docs/architecture/protocol.md` "Ek tanımlar";
  kod `tools/protocol-gen/src/extensions.rs`.
- **Alanlar** (`extensions/item_apply_random.txt`): yeni yapı `tables::PlayerItemApplyRandom { kind: u8, value: i16,
  path: u8 }` (C++ `SPlayerItemApplyRandom` / `TPlayerItemApplyRandom`, 4 bayt, `TPlayerItemAttribute`'un hemen
  ardından); 7 yapıya `aAttr`'dan sonra `apply_random: [PlayerItemApplyRandom; 3]` (`ITEM_APPLY_MAX_NUM`; +12 bayt).
  Boylar: `PlayerItem` 68 → 80, `ItemSet` 68 → 80, `ItemUpdate` 55 → 67, `ItemDelDeprecated` 59 → 71,
  `EquipmentItemSet` 50 → 62 (dolayısıyla `ViewEquip` 1605 → 1989), `IShopData` 79 → 91, `SwitchbotUpdateItem` 48 → 60.
  Başka hiçbir üretilmiş tip değişmedi (`git diff` ile okundu).
- **Mekanik dokunuşlar (başkasının alanı, yalnız ağacı derlenir / yeşil tutmak için):** `src/game/src/inventory.rs:278`
  (`item_set_packet`) ve `src/game/src/refine.rs:660` (`new_item`) `apply_random: Default::default()`;
  `tests/unit/client/core/events.rs:51` aynısı; `src/client/core/src/server_packets.rs:54-59, 111-113` çerçeveleme
  tablosunda başlık 20 / 21 / 25 / 99 boyları 71 / 80 / 67 / 1989 (testin istediği 21 / 25 / 99; 20 testte yok ama
  sunucu `ITEM_DEL`'i `ItemDelDeprecated` ile gönderiyor).
- **Bugün davranış:** sunucu her pakette üçlüyü sıfır gönderir, client okumaz; db servisi `PlayerItem`'ın yeni alanını
  henüz ne yükler ne kaydeder (sıfır kalır).

**Sıradaki — Files Geliştirici (AR4 sunucu kısmı + AR3 sunucu kısmı):** `item_set_packet` ve `ItemUpdate` / takas
dışı diğer paket kurucularında `apply_random`'ı `Inventory::random_applies` ile doldurmak; `PlayerItem.apply_random`
gelince `Inventory`'deki ayrı haritayı kaldırıp değeri eşyada taşımak (`refine.rs:660`'taki yer tutucu, `give_new_item`,
`GroundItem`); db servisinin `repository/item.rs`'sinde 9 kolon (yukarıda "Devir → DB Admin"); `EquipmentItemSet`
(başkasının ekipmanı) kurulduğu yerde doldurmak. **Client Geliştirici (AR5):** `ItemSet` / `ItemUpdate`'teki
`apply_random`'ı `ItemProperties`'e almak (`src/client/core/src/events.rs`), ipucunda göstermek.

### Files Geliştirici: AR3 / AR4 (sunucu kısmı)

**Yapıldı (Files Geliştirici, 2026-12-21, commit'lenmedi; AR3 / AR4 sunucu kısmı).** Ayrıntı
`docs/game/phase4-game-service.md` "AR3 / AR4".

- `Inventory`'deki ayrı harita kaldırıldı; atılan efsun `PlayerItem::apply_random`'da (atış `give_new_item`, taşıma
  `refine.rs` `new_item`, yer `GroundDrop::original`; dönüşüm `item_apply_random::rolled` / `set_rolled`).
- `item_set_packet` üçlüyü doldurur. `ItemUpdate`, `EquipmentItemSet` / `ViewEquip`, `IShopData`,
  `SwitchbotUpdateItem` sunucuda hiç kurulmuyor (o sistemler yok); doldurulacak yer olmadı. `ItemDelDeprecated` boş
  eşyadır, sıfır kalır.
- db servisi (`repository/item.rs`) 9 kolonu yazar ve okur; `tools/docker/mariadb/init/30_item_apply_random.sql`
  eklendi (DB Admin'in `ALTER`'ı, yeni kurulumlar için). MariaDB testleri `tests/database/item_flow.rs`.
- AR2'nin "yeniden yüklenince atılmamış" testi "atıldığı gibi döner" oldu (davranış bilerek değişti).
- **Canlıya geçiş (kullanıcı, bir kez, bu sırayla):** (1) `src/` içinden
  `docker compose exec -T mariadb sh -c 'exec mariadb -uroot -p"$MARIADB_ROOT_PASSWORD"' < ../tools/docker/mariadb/init/30_item_apply_random.sql`
  (idempotent); (2) `docker compose --profile channel-1 up -d --build`. Ters sırada yeni db servisi eşya yüklerken
  "Unknown column" ile düşer.

### Client Geliştirici: AR5

AR4 bitince: genişlemiş paketlerin okunması, ipucunda atılan efsunun `0xff7AF6D4` renginde proto satırının yerinde
gösterilmesi, yeni altı efsunun ipucu metinleri, yükseltme penceresinin önizlemesi.

**Yapıldı (Client Geliştirici, 2026-12-21, commit'lenmedi):** paket okuma, ipucu (`random-bonus` sınıfı, Owsap'ın
sırası: kendi bonuslardan sonra, eklenmiş efsunlardan önce) ve metinler; ayrıntı `docs/client/ui.md` Görevler → AR5.
**Kalan:** yükseltme penceresinin önizlemesi: client'ta yükseltme penceresi henüz yok (tahtada "Yükseltme penceresi"
kartı, #39) ve önizleme için `RefineInformation` paketine de alan gerekir (AR4 listesinde yoktu; pencere kartı
açılırken Tool Developer'dan istenir). Klasik temaya sınıf Tool Developer'dan, `neo` / `obsidian`'a Arayüz
Tasarımcısı'ndan istendi (isteğe bağlı; yoksa satır varsayılan renkte).

## Bulgular

- (AR3 / AR4, Files Geliştirici) db servisinin kendisinin yarattığı eşyalar **atış yapmaz**: `item_award` ile verilen
  eşyalar (nesne market / ödül deposu; `src/db/src/handlers/item_award.rs` `prepare_award_item`). Oradan bir Yılan /
  Yohara eşyası verilirse efsunsuz çıkar. Seçenekler: (a) db servisi de tabloyu okuyup atar, (b) game çekirdeği
  eşyayı ilk yüklediğinde / depodan aldığında atılmamış `APPLY_RANDOM` yuvalarını atar (Anka'nın
  `RollApplyRandom(true)`'suna benzer; ama karar 4 eski eşyaları düzeltmemeyi seçti, ayırt etmek gerekir). Öneri (a);
  karar kullanıcının.
- (AR3 / AR4) Yükseltme penceresi önizlemesi için `RefineInformation` paketinde alan yok (AR5'te de yazıldı); sunucu
  tarafı hazır (`carry_over`).

- Efsun 117 bizde adsız (`APPLY_UNK117`); Owsap'ta `APPLY_RESIST_FIST`. Adlandırmak bu planın işi değil. AR1'de
  yapılmadı: ad listesi üretilmiş bir dosyada (`tables.rs`, `tools/proto-tables/extract.sh`); adlandırma üreticiye ya
  da `apply_types.rs`'e girer, kararı kullanıcının.
- Plan 279 satır diyordu; proto'da rastgele gruplu 478 satır (1064 efsun yuvası) var. Hepsi Owsap proto'sunda
  `APPLY_RANDOM`; AR1 hepsini düzeltti.
- Evcil hayvan 53317 (53308'in eşi) planda yoktu; aynı kayıp sabit efsunlar, AR1'de düzeltildi (varsayım).
- Araç tarafı: `tools/hyunasf-tools/src/data_check/special_items.rs` sayıyla yazılmış efsun tipini
  `ITEM_APPLY_TYPE_NAMES.len()` (119) altında arıyor; 214..244 sayıyla yazılırsa geçersiz sayılır (bugün veride yok).
  Tool Developer'ın bilmesi için.
- Yılan silahının EXP bonusunda (grup 20, yol 2) +8 değeri 17, +9 değeri 13: dizideki tek düşüş, büyük olasılıkla
  kaynakta yazım hatası (12 olmalı). 2025 sürümünde de aynı. Veri dosyasına kaynaktaki gibi (17) yazıldı. Düzeltip
  düzeltmemek kullanıcının kararı.
- 2025 tablosu 2022 sürümündeki şu değerleri düzeltmiş; veri dosyasında 2025 değerleri var: grup 18'deki ırk
  efsunları yol 1 +5 (5 → 4); grup 19 canavar efsunu (iki yol); grup 19 SungMa yol 2 +3 (10 → 11); Will tılsımları
  (10..13) yol 1 +0 (0 → 1).
- Kemerin (grup 34) bazı satırlarında kaynakta 16 yerine 17 değer var (sonda fazladan bir 0); Owsap'ın okuyucusu başlık
  sütunlarını okuduğu için fazlası yok sayılıyor. Biz de yalnız +0..+15'i aldık.
- `SA23A` (Yılan zırhı hareket hızı) düşük seviyelerde eksi değer verir (+0'da −15 / −9). Bu bilinçli bir resmi
  tasarım gibi görünüyor ve korundu.
