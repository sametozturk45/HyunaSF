# Proto dosyaları (`hyunasf-proto`)

`item_proto.txt`, `mob_proto.txt` ve isim dosyalarını okuyup oyun protokolünün struct'larına (`ItemTable`, `MobTable`)
çeviren kütüphane. Orijinal karşılığı: `db/src/ProtoReader.cpp`, `CsvReader.cpp` ve `ClientManagerBoot.cpp`
içindeki `InitializeItemTable` / `InitializeMobTable`. db servisi boot'ta ve `RELOAD_PROTO`'da kullanır; ileride
birleşik araçlar programı da aynı kodu kullanacaktır.

## Dosya biçimi

- Sekme ayraçlı, CRLF, **latin1**. İlk satır başlıktır ve her zaman atlanır.
- Değerler **ad** olarak yazılır: `ITEM_WEAPON`, `WEAPON_SWORD`, `ANTI_MUDANG | ANTI_WOLFMAN`, `AGGR,BERSERK`.
  Sayısal hücreler (yalnızca rakam ve `+`/`-`) olduğu gibi alınır (`ENABLE_NUMERIC_FIELD`).
- `item_proto.txt`: 33 sütun okunur (verideki satırlar 33 veya 35 sütunlu). `ITEM_VNUM` tek sayı ya da aralık (`10~19`).
- `mob_proto.txt`: 71 sütun, orijinaldeki `col++` sırasıyla okunur; `MOUNT_CAPACITY` ve `MOB_COLOR` sütunları dosyada
  vardır ama orijinal bunları **kopyalamaz** (struct'ta 0 kalır).
- İsim dosyaları (`item_names.txt`, `mob_names.txt`): `VNUM<TAB>ISIM`, başlık satırı atlanır, ismi olmayan satırlar atlanır,
  tekrarlı vnum'da sonraki kazanır. Dile özgü isimler isteğe bağlıdır (`ikashop_search/<dil>/item_names.txt`, 12 dil).

## Modüller

| Modül | İçerik |
|---|---|
| `csv` | Orijinal `cCsvFile` ayrıştırıcısının portu: satır kırpma (`" \t\r\n"`), `#` yorum, tırnaklı/çok satırlı alan, `strtol`/`atof` semantiği |
| `flags` | Ad → sayı çözümleme (`parse_flag_list`, `lookup_index`), sayısal kısayol |
| `reader` | Sütun okuyucu: sıralı erişim + satır/sütun bağlamlı hata |
| `tables` | **Üretilmiş** isim tabloları (14 tablo + 19 alt tür grubu) |
| `names` | `NameMap` (isim dosyaları) |
| `item_proto` | `load_item_proto` → `ItemProtoSet { items, warnings }` |
| `mob_proto` | `load_mob_proto` → `MobProtoSet { mobs, warnings }` |
| `error` | `ProtoError::{MissingColumn, InvalidValue, InvalidVnum}` |

```rust
use hyunasf_proto::item_proto::{ItemProtoSources, load_item_proto};

let set = load_item_proto(&ItemProtoSources { proto: &proto_bytes, names: &names_bytes, language_names: &[] })?;
for warning in &set.warnings { tracing::warn!("{warning}"); }   // veri sorunları, fatal değil
// set.items vnum'a göre sıralıdır
```

## Orijinal davranışlar ve sapmalar

| Konu | Orijinal | Rust portu |
|---|---|---|
| Geçersiz item türü/alt türü/limit/apply | `exit(0)` (db kapanır) | `ProtoError::InvalidValue` (satır ve sütunla) |
| Geçersiz `ITEM_VNUM` aralığı | hata basar, **yarım dolu** kaydı bırakıp devam eder | `ProtoError::InvalidVnum`, yükleme durur |
| Eksik sütun | `std::vector::at` → çökme | `ProtoError::MissingColumn` |
| Tanınmayan bayrak adı | sessizce yok sayılır | yok sayılır **ve uyarı verilir** (`NONE` hariç) |
| Mob enum'unda tanınmayan ad | `-1` bir `BYTE`'a yazılır (255) | aynı (255) + uyarı; **boş hücre** uyarısız |
| Aynı bayrak iki kez yazılırsa | `retValue += 2^i` (OR değil) → bit kayar | aynı (toplama), kasıtlı |
| `ITEM_SOUL`, `ITEM_PASSIVE` | eksik virgül yüzünden tek metne yapışır (`"ITEM_SOULITEM_PASSIVE"`) | iki ayrı ad (veride kullanılmıyor, sonuç etkilenmez) |
| `ENABLE_CHECK_SELL_PRICE` | `gold < shop_buy_price/5` ise `gold` yükseltilir | aynı + uyarı (shipped veride 606 satır) |
| Satır uzunluğu | `getline(buf, 2048)`: ≥2048 baytlık bir satır `failbit` koyar, o satır kesilir ve **okuma sessizce durur** (sonraki tüm satırlar kaybolur) | sınır yok, tüm satırlar okunur |
| `size` | `MINMAX(1, size, 3)` | aynı |
| Sıralama | `std::sort` (vnum) | `sort_by_key(vnum)` (kararlı) |

## İsim tablolarının üretimi

`tools/proto-tables/extract.sh > src/shared/proto/src/tables.rs` — `ProtoReader.cpp`'deki dizileri **metin olarak**
çıkarır (elle kopyalama yok): her dizideki tırnaklı dizgiler sırayla toplanır; alt tür haritası `{tür, {adlar...}}` grupları
halinde okunur. `__BUFFI_SUPPORT__` ve `ENABLE_ASLAN_GROWTH_PET_SYSTEM` açık olduğundan `#ifdef` satırları atlanır.
Bir adın **dizideki sırası** onun değeridir (bayraklar için bit numarası).

## Doğrulama

- 25 birim testi (CSV kuralları, bayrak çözümleme, sütun eşleme, hata yolları, ayrıntılı davranışlar).
- **Gerçek veri**: `extern/legacy/` içindeki dosyalar tam yüklenir: **11.627 eşya, 2.945 mob** (sayılar TSV'den bağımsız sayılmıştır;
  zırh 3.936, kostüm 2.297, silah 2.065 gibi dağılımlar doğrulanır).
- **Başlıklarla tutarlılık**: tablolardaki sıralar, `protocol-gen`'in C++ başlıklarından ürettiği sabitlerle karşılaştırılır:
  eşya türleri **43/43**, apply türleri **118/119**, limit türleri **9/11** doğru.

## ⚠ Başlıklarla uyuşmayan tablolar (orijinal sunucuda var, kasıtlı olarak korundu)

`ProtoReader.cpp` bit numaralarını kendi tablolarındaki sıradan türetir; birkaç tablo, oyunun karşılaştırdığı
`item_length.h` / `length.h` maskeleriyle **hizalanmıyor**. Port, orijinal çıktıyı değiştirmemek için bunları **olduğu gibi**
üretir; `tests/real_data.rs::known_discrepancies_with_the_cpp_headers_are_pinned` tam listeyi sabitler (kasıtsız değişiklik
testi bozar):

| Tablo | Fark | Shipped veride etkilenen satır |
|---|---|---|
| `ITEM_FLAG` | Başlıktaki kullanılmayan bit 5 atlanmış: `UNIQUE`..`QUEST_GIVE` bir bit aşağıda; 14-18. sıradaki alternatif yazımlar (`STACKABLE`, `SLOW_QUERY`, `REFINEABLE`, `IRREMOVABLE`, `ITEM_APPLICABLE`) ilgisiz bitlere düşüyor | **166** (`QUEST_USE_MULTIPLE` 125, `CONFIRM_WHEN_USE` 14, `STACKABLE` 10, ...) |
| `WEAR` | `WEAR_SHIELD` bit 7 (başlıkta `WEARABLE_UNIQUE`), `WEAR_UNIQUE` bit 8 (başlıkta `WEARABLE_SHIELD`) | **273** (kalkan 163, unique 110) |
| `MOB AI` | `NOATTCHUNJO` ve `NOATTJINNO` yer değiştirmiş; `SPAWN_ANIMATION` bit 12 (başlıkta 22) | — |
| `MOB SIZE` | Dosyada `SMALL`=0, başlıkta `MOBSIZE_SMALL`=1 (0 = RESERVED); ayrıca shipped dosyada SIZE sütunu **tamamen boş** (255 olarak saklanır) | 2.945 |
| `ANTI` | `ANTI_PET20/21` başlıkta yok (zararsız uzantı) | — |

Bu farkların oyunda gerçekten bozukluk üretip üretmediği, game tarafı portlanırken (Faz 4) doğrulanmalıdır; **karar kullanıcıdadır**:
(a) olduğu gibi bırakmak (orijinal davranış), (b) tabloları başlık değerlerine göre düzeltmek.

## Verideki sorunlar (uyarı olarak raporlanır)

Shipped dosyalarda orijinalin sessizce yuttuğu değerler: item `ANTI_FLAG` sütununda tabloda olmayan adlar
(`ANTI_CHANGELOOK` 11, `ANTI_RT_REMOVE` 2, ayraçsız `ANTI_PKDROP ANTI_MYSHOP` 1), `IMMUNE` sütununda yanlış yere
yazılmış `ITEM_STACKABLE`, mob `AI_FLAG`/`RACE_FLAG`/`IMMUNE_FLAG` sütunlarında tabloda olmayan adlar
(ör. `ELEMENT_BUFF_ICE`; toplam 160 uyarı). Bu bulgular veri temizliği için bir listedir.
