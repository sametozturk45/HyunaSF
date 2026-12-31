# Client veri biçimleri (`hyunasf-assets`)

Rust client'ın okuduğu oyun dosyası biçimleri. Okuyucular `src/shared/assets/src/formats/` altındadır ve saftır (bayt
girer, model çıkar); dosya / paket G/Ç'si `client_pack/` ve çağıran taraftadır. Araçlar tarafındaki kullanım:
`docs/setup/tools.md`.

## Granny: BitKnit + animasyon

Modül: `src/shared/assets/src/formats/granny/`. Bu bölüm R1 işinin sonucudur: BitKnit sıkıştırması, 64 bit dosyalar,
iskelet ve animasyon.

| Dosya | Ne yapar |
|---|---|
| `bitknit.rs` | BitKnit 2 çözücü (LZ77 + iki iç içe rANS). pybg3 `src/rans.h` (MIT, © 2024 Mackenzie Straight) Rust portu. |
| `container.rs` | Bölüm türleri 3 / 4 (BitKnit1 / BitKnit2) ve bunların **sıkıştırılmış işaretçi (fix-up) tabloları**; 64 bit (LE, sürüm 7) imzası. |
| `object_tree.rs` | İşaretçi boyutu dosyadan gelir (4 / 8 bayt); 64 bit tür tanımları 44 bayt. |
| `model.rs` | `BoneTransform` (konum, quaternion, ölçek/kesme), `Skeleton` / `Bone` (hiyerarşi + bind pozu), `world_transforms`. |
| `animation.rs` | `Animation` → `TrackGroup` → `TransformTrack` → 3 `Curve`; eğri biçimleri ve örnekleme. |

### Ne okunuyor

- **BitKnit:** oyundaki 193 dosya (571 bölüm) BitKnit 2 kullanıyor (Granny 2.11 dışa aktarıcısı; ör.
  `npc/blacksmith/blacksmith.gr2`, `item/weapon/07*.gr2`, `daimao_dun/da_topaz/*`). Hepsi açılıyor. BitKnit
  bölümlerinde işaretçi tablosu da sıkıştırılmıştır: `u32 sıkıştırılmış boyut` + BitKnit akışı (Knit / Granny2File.cs ile
  doğrulandı). Tür 3 (BitKnit1) aynı çözücüye gider; oyunda geçmiyor.
- **64 bit dosyalar:** 139 dosya (ör. `monster/halloween_barrel/*`) little endian 64 bit, sürüm 7. Artık okunuyor.
- **Animasyon:** 8 438 dosya animasyon taşıyor (dosya başına 1 animasyon, toplam 608 283 kemik izi). Okunamayan eğri: 0.
  Eğri biçimlerinin gerçek veride dağılımı (iz × kanal sayısı, `granny_scan` çıktısı):

  | Biçim | Kanal | Sayı |
  |---|---|---|
  | Legacy (Granny 2.4 `granny_curve`: Degree, Knots[], Controls[]) | konum / dönüş / ölçek | 439 076'şar |
  | DaIdentity | ölçek / dönüş / konum | 149 863 / 8 325 / 5 645 |
  | D3Constant32f | konum | 132 903 |
  | DaK32fC32f | dönüş / konum / ölçek | 79 707 / 12 956 / 3 915 |
  | D4nK16uC15u | dönüş | 44 518 |
  | D4Constant32f | dönüş | 16 025 |
  | D4nK8uC7u | dönüş | 15 754 |
  | DaConstant32f | ölçek | 10 385 |
  | D3I1K8uC8u | konum | 5 139 |
  | DaKeyframes32f | ölçek / dönüş / konum | ≈4 880'er |
  | D3K16uC16u / D3K8uC8u / D3I1K16uC16u | konum | 3 667 / 3 520 / 495 |
  | D9I1K8uC8u / D9I1K16uC16u / D9I3K16uC16u / D9I3K8uC8u | ölçek | 53 / 44 / 44 / 9 |
  | D3I1K32fC32f / DaK8uC8u | konum / ölçek | 5 / 4 |

  `granny2.11.8.0.h`'deki 19 `curve_data_*` biçiminin 18'i gerçek veride geçiyor; hepsi destekleniyor (geçmeyen
  `DaK16uC16u` de `DaK8uC8u` ile aynı kodla okunuyor). Biçim, değişken türün ilk alanının adından (`CurveDataHeader_<biçim>`)
  bulunur; nicemlenmiş biçimlerin çözümü LSLib'in (MIT, © 2015 Norbyte) `CurveData/*.cs` dosyalarını izler.

### API

```rust
use hyunasf_assets::formats::granny::{animation::Animation, container::GrannyFile, model::Skeleton};

// İskelet: modelin .gr2 dosyasından (bind pozu dahil).
let model_file = GrannyFile::parse(&model_bytes)?;
let skeleton = Skeleton::all_from_file(&model_file)?.remove(0);

// Animasyon: hareketin .gr2 dosyasından (ör. "monster/wolf/00_1.gr2").
let animation = Animation::all_from_bytes(&motion_bytes)?.remove(0);
println!("{} {:.2} sn", animation.name, animation.duration);

// t anında her kemiğin yerel dönüşümü (konum, quaternion x/y/z/w, 3x3 ölçek/kesme); izi olmayan kemik bind pozunda kalır.
let time = animation.looped_time(elapsed_seconds);
let local_transforms = animation.sample_skeleton(&skeleton, time);
// Model uzayı matrisleri (skinning için; mesh'in bind pozunun tersiyle çarpılarak kullanılır).
let world_transforms = skeleton.world_transforms(&local_transforms);

// Tek kemik: animation.track("Bip01 Spine")?.sample(time, &bone.rest_transform)
```

- **Kimlik eğrisi bir değerdir, boşluk değil** (2026-12-22): düğümsüz eğri (`DaIdentity` ya da boş `granny_curve`)
  konumu 0, dönüşü yok, ölçeği 1 demektir; kemiğin duruş (rest) pozu ne olursa olsun. Duruş pozu yalnız ortada değer
  yoksa kullanılır: kemiğin izi yoksa, eğri okunamadıysa (`CurveFormat::Unreadable`, `Curve::unreadable`) ya da değer
  sonlu değilse (NaN). Örnek: `pc/assassin/horse/wait.gr2` binicinin `Bip01` konumunu kimlik verir; zırh gövdelerinde
  duruş konumu zaten 0'dır, 49060 kostümünün gövdesinde 93 cm'dir.
- `Curve::sample(time, normalize)` saf fonksiyondur; zamanı ilk/son düğüme sıkıştırır.
- `Animation::unreadable_curve_count` biçimi / boyutu kullanılamayan eğrileri sayar (gerçek veride 0).

### Animasyon dosyalarının adları

Animasyon `.gr2` dosyaları modelin klasöründe durur ve `.msa` dosyalarıyla eşlenir (`.msa`: bkz. "Karakter hareketleri"):

- Eski içerik (`monster/`, `npc/`, ...): sayısal adlar, her biri aynı adlı bir `.msa` ile: `00.gr2` (bekleme),
  `00_1.gr2`, `02`, `03`, `20`, `20_1`, `30`–`37`, ...; klasördeki `motlist.txt` listeler.
- Yeni içerik (`monster2/`, ...): sözcük adları: `wait.gr2` (547 dosya), `run.gr2` (533), `walk.gr2` (322),
  `front_damage`, `front_dead`, `wait1`, `normal_attack1`, `front_knockdown`, `front_standup`, `dead`, ...
- 136 dosya hem mesh hem animasyon taşır (kanatlar `item/wing/*`, bazı silahlar, `guild/object/guild_symbol/wait.gr2`):
  model ve kendi animasyonu aynı dosyada.

### Okunamayan dosyalar

Tüm paketlerdeki 17 664 farklı `.gr2` dosyasından **17 415'i okunuyor, 249'u okunamıyor** (önce: BitKnit 193 + 64 bit
139 dosya da okunamıyordu). Kalan 249'un tamamı bozuk veri, okuyucu eksikliği değil:

- 248 dosya `property/n/obj/snow.m/*`: dosyalar metin kipinde aktarılmış, her `0x0A` baytının önüne `0x0D` eklenmiş
  (`\r\n` → `\n` geri dönüşümü boyutu başlıktaki toplam boyuta tam olarak indiriyor; 3 örnekte doğrulandı). Hata türleri:
  130 "eksik (kesilmiş)", 98 "Oodle1 verisi bozuk", 20 "bölüm tablosu bozuk".
- 1 dosya (`zone/plechi_env/obj/greendragon_brknwall00b.gr2`) baştan sona sıfır.

Tarama: `cd src && cargo run --release -p hyunasf-tools --example granny_scan [-- --list]` (≈1 dk). Test:
`tools/hyunasf-tools/tests/granny_real_data.rs` (her 40. dosya, BitKnit / 64 bit modeller, kurt bekleme hareketi).

### Karar / varsayım

- **Ara değer hesabı (B-spline, 2026-12-24):** derece 0 basamak, derece 1 komşu kontroller arası doğrusal, derece 2 ve 3
  saklanan düğümler üzerinde B-spline (`Curve::spline_weights`, de Boor). Eğri kontrol noktasından geçmez, yakınından geçer.
  Önceki okuyucu her kontrolü kendi düğümündeki değer sayıyordu; baştaki tekrarlı düğümler yüzünden binekler bekleme
  başlarken zıplıyordu. Kurallar: `i` = zamandan sonraki ilk düğüm (en çok sonuncusu), değere `i-d..=i` kontrolleri katılır;
  tek sefer oynayan harekette uçların dışındaki düğüm ve kontroller uçtakini tekrarlar; son düğümden sonra son aralık sürer. Konum, yönelim ve
  ölçek / kesme aynı hesabı kullanır.
  - **Özgünle karşılaştırma:** özgün `granny2.dll` (2.11.8) penceresiz Wine'da çalıştırıldı (`GrannyEvaluateCurveAtT`;
    araç `build/tmp/granny-oracle/`, depoda değil). 122 hareket dosyası, bütün biçimler: derece 2 / 3'te fark yalnız kayan nokta
    hassasiyetinde. 12 hareketin tek sefer oynatılan bütün pozları (`GrannySampleModelAnimations`) da aynı.
  - **Quaternion işareti:** derece 2 / 3'te komşu kontroller aynı işarete çevrilmez, sonuç normalize edilir; özgün böyle yapıyor
    (bakılan dosyalarda komşuları ters işaretli 30 eğri var, çevirince sonuç özgünden ayrılıyor). Derece 1 eskisi gibi kısa
    yayı kullanır; özgünden ayrıldığı 3 örnek görüldü (`clown_boss/attack.gr2`).
  - **Döngü dikişi (2026-12-24, karar: kullanıcı):** başa saran harekette (`PlaybackMode::Looping`: bekleme, yürüme, koşma, silahın
    kendi hareketi; özgünde tekrar sayısı 0) son düğüm bir sonraki turun ilk düğümüdür: eğri `n - 1` düğümlük turlarla sürer
    (`düğüm(i) = düğüm(i mod (n-1)) + tur x süre`), iki uç birbirini biçimlendirir (`Animation::sample_looping_skeleton`). Quaternion eğrisi
    başladığının negatifiyle bitiyorsa her turda işaret değişir. Tek sefer oynayan hareket (saldırı, beceri, ölüm) kendi uçlarında
    durur. Özgün oynatıcıda tekrar sayısı 0 ile iki tur oynatılan 12 hareketin 145.888 kemik pozu aynı çıktı. Başı sonuna uymayan bir eğri döngüde son
    aralıkta başa döner; özgün de böyle yapar. Derece 0 değişmedi.
- **DaKeyframes32f:** düğüm saklanmaz; değerler animasyon süresine eşit aralıkla yayılır (süre / (değer sayısı − 1)).
  Gerçek veride değer sayısı = süre / `TimeStep` + 1 olduğu doğrulandı.
- **NaN içeren eğriler:** 4 iz (ör. `monster2/redthief_general/back_damage.gr2` / `Bip01 L Finger2`) dosyada NaN değer
  saklıyor. Sonlu olmayan örnek veren kanal kemiğin bind pozuna döner.
- **Kök hareketi / döngü bilgisi:** `TrackGroup.LoopTranslation` okunur (`Animation::carrying_speed`: bir döngüde gidilen
  yol / süre; binek hızı). `InitialPlacement`, `PeriodicLoop`, metin ve skaler izler okunmuyor; döngü için `Animation::looped_time` kullanılır.
- **Tarama örneği ve testlerin yeri:** paket klasörünü bulan yardımcılar (`DataPaths`, `ClientAssets`) araç crate'inde
  olduğu için tam tarama `tools/hyunasf-tools/examples/granny_scan.rs`, gerçek veri testleri mevcut
  `tools/hyunasf-tools/tests/granny_real_data.rs` içinde.
- **Bozuk `snow.m` dosyaları onarılmıyor:** `\r\n` → `\n` dönüşümü dosyada gerçekten `0D 0A` bulunan yerleri de bozabilir;
  başlıktaki CRC ile doğrulanabilir bir onarım (ya da paketin düzgün kopyasının bulunması) ayrı bir karar.

### Bilinen eksikler

- Skinning verisi (R4, 2026-11-30) artık okunuyor: `ModelMesh::{bone_bindings, bone_indices, bone_weights}`,
  `Bone::inverse_bind_world`, `Skeleton::initial_placement`, saf palet hesabı `granny/skinning.rs`. Ayrıntı:
  `docs/client/render.md` "İskelet animasyonu".
- Big endian dosyalar (oyunda yok), morph hedefleri, skaler / metin izleri, kök hareketi.
- `.msa` artık okunuyor: bkz. "Karakter hareketleri".
- `granny_scan` yalnızca okunabilirliği ve değerlerin sonlu / birim uzunlukta olduğunu denetler; oyundaki görüntüyle
  kare kare karşılaştırma yapılmadı.

## Arazi/harita

Modül: `src/shared/assets/src/formats/terrain/`. Biçimlerin kaynağı client kodu: `PRTerrainLib/Terrain.cpp`,
`TextureSet.cpp`; `GameLib/MapOutdoorLoad.cpp`, `MapOutdoor.cpp`, `AreaTerrain.cpp`, `Area.cpp`, `MapBase.cpp`,
`MapUtil.cpp`, `Property.cpp`, `MapType.cpp`; `EterLib/Util.cpp` (`LoadMultipleTextData`), `TextFileLoader.cpp`.
İkili değerlerin hepsi little endian, başlıklar `#pragma pack(1)`.

| Dosya | Okuyucu | Ne okunuyor |
|---|---|---|
| `<harita>/setting.txt` | `map_setting::MapSetting` | blok sayısı (1..=256), `HeightScale`, `ViewRadius`, `BasePosition`, doku seti yolu, ortam adı, `TerrainVisible` |
| `<harita>/mapproperty.txt` | `map_setting::MapProperty` | dış/iç mekân, kopya haritalar için `ParentMapName` |
| `textureset/*.txt` | `texture_set::TextureSet` | doku yuvaları (dosya, u/v ölçek ve kayma, splat, yükseklik aralığı) + doku koordinatı hesabı |
| `<blok>/height.raw` | `height_map::HeightMap` | 131×131 `u16` (kenarlıklı); iki üçgenli yükseklik örnekleme, köşe normali |
| `<blok>/tile.raw` | `tile_map::TileMap` | 258×258 `u8` doku numarası; client'ın splat alfa maskesi (yayma + bulanıklaştırma) |
| `<blok>/attr.atr` | `attribute_map::AttributeMap` | 6 bayt başlık (sihirli 2634, 256, 256) + 256×256 bayrak: engel, su, PK yasağı, çimen |
| `<blok>/water.wtr` | `water_map::WaterMap` | 7 bayt başlık (sihirli 5426, 128, 128, katman sayısı) + 128×128 katman no (255 = su yok) + katman yükseklikleri (`i32`, bazı dosyalarda `u16`) |
| `<blok>/shadowmap.raw` | `shadow_map::ShadowMap` | 256×256 `u16` 5-5-5 renk (karakteri gölgede karartmak için) |
| `<blok>/areadata.txt` | `area_data::AreaData` | yerleştirilmiş nesneler: konum, property CRC, dönüş (client'ın `atoi` kırpması dahil), yükseklik kayması, portal no |
| `<blok>/areaambiencedata.txt` | `area_data::AreaAmbience` | ses kaynakları: konum, CRC, menzil, tam ses oranı |
| `<blok>/areaproperty.txt` | `area_data::AreaProperty` | blok adı; geçerli değilse blok yüklenmez (client gibi) |
| `*.msenv` | `environment::Environment` | yönlü ışıklar (arka plan / karakter), malzeme, sis, ekran filtresi, gökyüzü kutusu (6 yüz, gradyan, bulut), mercek parlaması |
| `property/**/*.pr?` | `property::ObjectProperty` | CRC → tür: ağaç (`.spt`), bina (`.gr2`, gölge), efekt (`.mse`), ses, zindan bloğu |
| ortak metin | `token_text` | `KeyedTokenFile` (`anahtar değer` + `Start/End` blokları), `TokenGroup` (`Group { }` / `List { }`), C `atoi`/`atof` |

`shadowmap.dds` ve `minimap.dds` sıradan resimler (`decoded_image`); ayrı okuyucu yok.

### API

```rust
use hyunasf_assets::client_pack::PackCollection;
use hyunasf_assets::formats::terrain::map::TerrainMap;

let packs = PackCollection::open(&pack_directory)?;
// Dosya G/Ç'si çağıranda: yol -> bayt (yoksa None). Yollar '/' ile kurulur, paket araması büyük/küçük harf duyarsız.
let map = TerrainMap::load("metin2_map_a1", |path| packs.read(path).ok())?;

let (map_x, map_y) = map.map_position_from_global(server_x, server_y); // BasePosition çıkarılır
let ground_z = map.height_at(map_x, map_y);            // Option<f32>, dünya z (cm)
let attribute = map.attribute_at(map_x, map_y);        // Option<AttributeFlags>: is_blocked(), is_water(), ...
let water_z = map.water_height_at(map_x, map_y);       // Option<f32>, su yoksa None
for block in map.blocks() {
    let heights = block.height_map.raw_values();       // 131*131 u16, kenarlık dahil
    let mask = block.tile_map.splat_alpha_texture(3);  // 256*256 u8, 3 numaralı dokunun alfa maskesi
    let texture = map.texture_set.as_ref().and_then(|set| set.texture(3));
    let objects = &block.area_data.objects;            // property CRC'leri ObjectProperty ile çözülür
}
// map.problems: okunamayan / eksik dosyalar ("yol: neden"); harita yine yüklenir.
```

Her okuyucu tek başına da kullanılabilir (`HeightMap::parse(&bytes)`, `Environment::parse(&bytes)`, ...).

### Okunamayan dosyalar

Paketlerde 205 harita (`setting.txt` taşıyan klasör; üst düzey ya da `season1/...` gibi iç içe) var. **205'inin hepsi
yükleniyor, 2492 blok okunuyor**; okuyucu hatası yok. `TerrainMap::problems` içinde kalanlar verinin kendisinden:

- 97 blok yuvasında `areaproperty.txt` yok (çoğu `nevoria_works/wikipedia/mapdata/map/*` kopyaları); client da bu
  blokları yüklemez.
- 16 blokta `shadowmap.raw` yok (ör. `season1/metin2_map_ew02/000000`); gölgesiz kabul edilir.
- 5 haritada `mapproperty.txt` yok (dış mekân kabul edilir); 1 haritanın doku seti (`textureset\zylon_dung.txt`)
  paketlerde yok.
- 1 blokun `tile.raw`'ı 3 bayt uzun; client boyut denetlemeden ilk 66 564 baytı kopyaladığı için okuyucu da öyle yapar.

Ayrıca bütün `.msenv` dosyaları okunuyor; `property/` altındaki dosyaların en az %99'u okunuyor ve türü tanınıyor,
`metin2_map_a1` nesnelerinin en az %95'i bir property'ye çözülüyor (testte denetleniyor).

Tarama: `cd src && cargo test --release -p hyunasf-assets every_map_in_the_packs -- --ignored --nocapture` (≈2 sn).
Gerçek veri testleri: `src/shared/assets/src/formats/terrain/real_data_tests.rs` (paketler yoksa sessizce geçer).

### Karar / varsayım

- **Koordinatlar:** "harita konumu" haritanın köşesinden cm, y blok satırıyla artar (sunucu ve
  `CMapOutdoor::GetTerrainHeight` gibi). Sunucu (global) konum − `BasePosition` = harita konumu. Eski client çizimde
  `(x, -y, z)` kullanır; `areadata.txt` konumları bu çizim uzayındadır (y negatif). Haritanın uzak kenarı son bloğa ait.
- **Yükseklik örnekleme** `CTerrain::GetHeight`'ın iki üçgenli yüzeyidir; client konumu önce tam sayıya yuvarlar,
  burada kesir korunur (tam sayılarda aynı sonuç).
- **Su yüksekliği:** dünya z = ham katman yüksekliği × `HeightScale`. Hücre `yerel / 200` ile bulunur; client'ın
  kullanılmayan `CMapOutdoor::GetWaterHeight`'ı 128'e bölüyor (yanlış hücre), bu taklit edilmedi.
- **Eksik / bozuk blok dosyası** haritayı düşürmez: yükseklik düz 0, öznitelik boş, su yok, gölge yok, nesne yok
  (client'ın yükleme hatasından sonra kalan durumu); `problems` listesine yazılır. Yalnızca eksik/bozuk `setting.txt`
  yüklemeyi durdurur.
- **Kısa nesne kaydı:** client'ın dizinlediğinden az değer taşıyan `ObjectNNN` girdisi (client'ta tanımsız davranış)
  atlanır ve `skipped_entry_count`'a sayılır. Doku setinde 8'den az değerli giriş ise hatadır (gerçek veride yok).
- **CRC sayıları** `atoi` ile `DWORD`'e okunur; 2³¹ üstü değerler (ör. `2293772607`) sarmalanarak aynı 32 bite
  çevrilir. Property dosyasının CRC'si de aynı yolla okunduğu için eşleşme tutarlıdır.
- **`ObjectCount`** dört milyara kadar olabilir; `Object000..` tek tek denenmez, dosyadaki `object%03d` biçimli
  anahtarlardan sayının altındakiler alınır (aynı sonuç).
- **Ortam dosyası:** önce `<harita>\<ad>`, sonra `d:/ymir work/environment/<ad>`; ad yoksa harita adının son iki harfi
  (`a1.msenv`). Eksik ya da yanlış sayıda değer varsayılanı korur (`Environment_Init` değerleri).
- **Önceki eşzamanlı yazım:** bu modül bir süre iki ajan tarafından iki farklı tasarımla yazıldı; `KeyedTokenFile` /
  `TokenGroup` tasarımı tutuldu, diğerinin içeriği (`dimensions`, `group_text`, `area_ambience`, `area_property`,
  `map_property`) bu dosyalara taşınıp silindi.

### Bilinen eksikler

- `.mdatr`, `.spt`, `regen.txt` / `npc.txt` / `town.txt` artık okunuyor (aşağıdaki bölümler). `monsterareainfo.txt`,
  `monsterarrange.txt` (client okumuyor) ve `areaglobalpointlightdata.txt` okunmuyor.
- İç mekân (`Indoor`) haritaların zindan blokları yalnızca property düzeyinde; zindan bloğu `.gr2` yerleşimi çizim işi.
- Arazi normal haritası client'taki gibi köşe başına hesaplanıyor (`HeightMap::normal`); yama (patch) / LOD üretimi
  çizim tarafının işi.
- Arazi gölgesi `shadowmap.dds`'tir (256×256 DXT1; başlığında zorunlu DDS bayrakları eksik, `DecodedImage::decode` tamamlar); çizim tarafı bunu (gölge × ışık) olarak zemine çarpar. Minimap yalnızca resim.

## Aynı dosya birden çok pakette (2026-12-23)

Paketlerde aynı yolu taşıyan çok sayıda dosya var; hangisinin okunduğu görünümü belirler. Özgün client
(`CEterPackManager`) `Index`'teki sırayı izlemez: kayıtları bir Boost `unordered_multimap`'e koyar ve ilk bulduğunu okur. Kapta aynı
anahtarın kayıtları tablo büyüdükçe ters döndüğü için kazanan her zaman ilk ya da son paket değildir. `client_pack/hash_table_order.rs` bu sırayı
(Boost 1.83, 32 bit) hesaplar, `PackCollection` onu kullanır; `root` paketi özgündeki gibi sona bir kez daha eklenir.
Doğrulama: çalışan özgün client'ın sırasıyla 122 461 / 122 461 dosya aynı.

- Property dosyaları yalnız `property` paketinden okunur; aynı CRC'yi taşıyanlardan, özgünün gezme sırasında sonuncusu geçerlidir
  (özgünün belleğindekiyle 9 904 / 9 904 aynı).
- **Tuzak:** `Index`'e paket eklemek ya da pakete dosya eklemek, ilgisiz yinelenen dosyalarda da kazananı değiştirebilir.

## Ortak metin katmanı (R1b)

`formats/token_text.rs` (araziden `formats/`'a taşındı; `terrain::token_text` yolu `pub use` ile duruyor), ortak hata
`formats/format_error.rs` (`FormatError`; `TerrainError` onun takma adı), ikili okuma `formats/byte_reader.rs`.

- `TokenGroup::parse` artık client'ın `CTextFileLoader::LoadGroup`'unu birebir izler: `{` / `}` satırları eşlenmez,
  **sayılır**; grup bittiğinde sayı sıfır değilse yükleme başarısızdır (üst düzeyde fazladan `}` dahil). Değeri olmayan
  anahtar grubu bitirir: iç grupta dosya okunamaz, üst düzeyde dosyanın kalanı sessizce atlanır. Adı olmayan
  `Group` / `List` satırı atlanır ama parantezleri bulunduğu gruba sayılır. Bu değişiklikle 168 `.msenv` dosyasının hepsi
  hâlâ okunuyor.
- `client_text_lines`: `CMemoryTextFileLoader::Bind`'in satır kesimi (`\r` / `\n` bir sonraki `\r` / `\n`'yi yutar, boş
  satırlar durur, 128 üstü bayt sonraki baytı yanına alır, her zaman bir son satır vardır).
- Geliştirici örnekleri: `cargo run --release -p hyunasf-assets --example token_census -- <paket klasörü> .msa
  [--values anahtar]` (grup yoluna göre anahtar sayımı) ve `--example extract_by_extension -- <paket klasörü> <çıktı>
  .msa .spt ...`.

## Karakter hareketleri

Modül: `src/shared/assets/src/formats/motion/`. Kaynak: `GameLib/RaceMotionData.cpp`, `RaceMotionDataEvent.h`,
`RaceDataFile.cpp`, `RaceData.cpp`, `RaceManager.cpp`, `GameType.cpp`, `MilesLib/Type.cpp`,
`UserInterface/PythonLoading.cpp` / `.hpp`.

| Dosya | Okuyucu | Ne okunuyor |
|---|---|---|
| `npclist.txt` | `race_table::RaceTable` | vnum → ırk adı → klasör; client'ın vnum'a bağlı klasör sırası (`__GetRaceResourcePathes`) |
| `<ırk>.msm` / `shape.msm` | `race_data::RaceData` | ana model, `ShapeData` (zırh/kostüm + doku değişimleri), `HairData`, duman efektleri, `AttachingData` (çarpışma küreleri, kemiğe bağlı efektler), `MotionListFileName` |
| `motlist.txt` | `motion_list::MotionList` | mob/NPC hareketleri: tür sözcüğü → hareket adı + `.msa` + yüzde |
| (client koduna gömülü) | `player_motion_table` | 9 oyuncu ırkı: mod → hareket → `.msa` + yüzde, kombo dizileri, silah/kuşak kemikleri |
| `*.msa` | `motion_data::MotionData` | `.gr2` animasyonu, süre, `Accumulation` (kök hareketi), kombo zamanları, `AttackingData` (vuruş pencereleri + silah ucu konumları), `LoopData`, olaylar |
| `sound/**.mss` | `sound_script::SoundScript` | hareketin sesleri ve zamanları |
| (sabitler) | `motion_names` | `MotionMode` (19 mod), hareket adı numaraları, `MotionCategory` (bekle / hareket / saldırı / kombo / ...) |

Hareket `(mod, ad)` ile adreslenir; bir adın birden çok dosyası olabilir (yüzdeyle rastgele seçim). Olay türleri
(gerçek veride sayılar): 1 efekt (2871), 2 ekran sarsma (501), 4 özel saldırı + çarpışma küreleri (1679), 6 uçan nesne
`.msf` (446), 7 / 8 karakteri göster / gizle (57 / 63), 9 ışınlan (44), 10 hedefte efekt (82), 11 animasyon hızı (4),
12 (4). Tür 3 (ekran parlaması) ve 5 (ses) gerçek veride yok; okuyucu ikisini de tanır.

### API

```rust
use hyunasf_assets::formats::motion::{motion_data::{MotionData, sound_script_path_for_motion}, motion_list::MotionList,
    player_motion_table::{PlayerRace, player_motion_registrations, player_combo_sequences}, race_data::RaceData,
    race_table::RaceTable, sound_script::SoundScript};

// Mob / NPC: vnum -> klasör -> .msm -> motlist.txt -> kayıtlar.
let table = RaceTable::parse(&packs.read("npclist.txt")?);
let (location, race) = table.race_file_locations(vnum).into_iter().find_map(|location| {
    let race = RaceData::parse(&packs.read(&location.description_file).ok()?).ok()?;   // ilk yüklenen klasör
    Some((location, race))
})?;
let registrations = MotionList::parse(&packs.read(&format!("{}{}", location.directory, race.motion_list_file_name))?)
    .registrations(&location.directory);          // Vec<MotionRegistration { mode, name, motion_file, percentage }>

// Oyuncu: tablo koddan.
let registrations = player_motion_registrations(PlayerRace::WarriorMale);   // 210 kayıt
let combos = player_combo_sequences(PlayerRace::WarriorMale);

// Bir hareket: .msa -> .gr2 (formats::granny::animation) + sesler.
let motion = MotionData::parse(&packs.read(&registration.motion_file)?)?;
let animation_path = motion.animation_path();     // paket biçimi: küçük harf, '/'
let sounds = sound_script_path_for_motion(&registration.motion_file).and_then(|path| packs.read(&path).ok())
    .and_then(|data| SoundScript::parse(&data).ok());
for event in &motion.events { /* event.start_time, event.kind, event.frame(240.0) */ }
```

### Okunamayan dosyalar

| Biçim | Okunan / toplam | Okunamayanlar |
|---|---|---|
| `.msa` | 10 312 / 10 313 | `npc/ridack_wolfmount/03.msa`: fazladan `}`; client da yükleyemez |
| `.mss` | 5 122 / 6 131 | 1 008 dosya `ScriptType MotionScript` ve içi boş (`SoundDataCount` yok; client'ta da sessiz), 1 dosya 11. sesi `SoundData010` diye numaralamış |
| `.msm` | 3 825 / 3 825 | yok. 2 271'i `ItemDataScript`, 1'i `ObjectDataScript`: client kodu bunları okumuyor, ırk alanları boş gelir |
| `motlist.txt` | 948 / 948 | bilinmeyen tür sözcükleri atlanır: `COMMAND1..3` (46), `SPECIAL_ATTACK*` (9), `ATTACK` (2), `wait` (2), `DAMAGE` (1) |
| oyuncu tabloları | 1 880 kayıt | 9 ırkın bütün `.msa` dosyaları paketlerde var |

`.msa`'ların 8 041'i kendi adını taşıyan `.gr2`'yi gösterir; 55'inin gösterdiği `.gr2` paketlerde yok (başka klasör,
sanatçının `c:/documents and settings/...` yolu). Tarama:
`cd src && cargo test --release -p hyunasf-assets every_motion_file_in_the_packs -- --ignored --nocapture`.

### Karar / varsayım

- **Oyuncu hareketleri veri dosyasında değil:** client bunları `PythonLoading.cpp`'de kodla kurar. Aynı tablolar
  `player_motion_table.rs`'e veri olarak taşındı (derleme bayrakları: kurt adam ve kuşak açık, 6-7-8. beceri ve yeni
  duygu ifadeleri kapalı). Client'taki tuhaflıklar korundu: kurt adamın `horse/` dosyaları `HorseClaw` moduna kaydedilir
  (düz `Horse` modu yoktur), kurt adam becerileri `Claw` modunda ve dosya soneki `_1.._3`, diğerlerinde `_2.._4`; şamanın
  0. derece becerileri ayrı adlarla (`hosin_target.msa`); genel `WAIT`'in ilk dosyasının ağırlığı sonradan 70 / 50 yapılır.
- **`motlist.txt` `sscanf` davranışı korundu:** mod sütunu yok sayılır; satır `sscanf("%s %s %s %d")` ile satırlar arası
  yaşayan değişkenlere okunur, bu yüzden eksik alanlı (ya da boş) satır bir önceki hareketi **bir kez daha** kaydeder.
  Dosyaların çoğu satır sonuyla bittiği için son hareket genelde iki kez kayıtlıdır (rastgele seçimde o varyantın şansı
  artar). `SPAWN` satırı yoksa son `FRONT_DAMAGE*` dosyası doğma hareketi olur.
- **Olay alanları:** client bir olayın kendi `Load` sonucunu yok sayar; eksik anahtar C++'ta alanı çöp bırakır. Burada
  alan sıfır değerini alır ve `MotionEvent::incomplete` işaretlenir (gerçek veride ≤ 5 olay).
- **Kare numarası:** client olayı `başlangıç × FPS` karesinde tetikler; bu derlemede FPS 240
  (`ENABLE_FPS_SYSTEM_LIMIT_REWORK`). Okuyucu saniyeyi saklar, `frame(fps)` yardımcıdır.
- **Vuruş konumları:** `HitPosition` 7'li satırlardır; yarım kalan son satır atılır (client listenin dışını okurdu),
  aynı zamanlı satırlardan sonuncusu kalır (client `std::map`).
- **`.msm` `Local_SourceSkin2..9`:** client değer yerine anahtar adını geçirir (hata); bu yüzden hiçbir şeyi
  değiştirmezler, okuyucu atlar. `SourceSkin10..14` client'ın 2..9 aralığının dışında, okunmaz.
- **Araçlardaki `npc_list`:** okuyucu buraya taşındı (`race_table`), araç `pub use` ediyor; klasör sırası artık yaklaşık
  değil client'ınkiyle aynı. Araçlardaki `race_description` (yalnız `BaseModelFileName`) yerinde duruyor; `RaceData`'ya
  geçirilebilir.

### Bilinen eksikler

- Hareket seçimi / harmanlama / kombo durum makinesi (`ActorInstance*`) okuyucu değil, oyun mantığı.
- `race_height.txt` okunmuyor. `item_list.txt` ile silah / zırh / saç / kuşak eşlemesi: bkz. "Karakter görünümü".

## Nesne özellikleri ve ağaç

Modül: `src/shared/assets/src/formats/object/` + mevcut `terrain/property.rs`. Kaynak: `GameLib/Property.cpp`,
`MapType.cpp`, `EterLib/AttributeData.cpp`, `CollisionData.h`, `SpeedTreeLib/SpeedTreeWrapper.cpp`.

| Dosya | Okuyucu | Ne okunuyor |
|---|---|---|
| `property/**.pr[tbead]` | `terrain::property::ObjectProperty` | (önceden vardı) tür + dosyalar; yeni: `attribute_data_file()` (model yolu + `.mdatr`) |
| `*.mdatr` | `object::attribute_data::AttributeData` | çarpışma hacimleri (düzlem, kutu, küre, silindir, AABB, OBB; ad, konum, boyut, quaternion) ve yürünebilir yükseklik mesh'leri (üçgen listesi) |
| `*.spt` | `object::speed_tree::SpeedTree` | gövde / yaprak / dal (frond) / bileşik (yaprak atlası) / gölge dokuları, boyut + varyans, tohum, dal seviyesi sayısı, yaprakların atlastaki köşeleri, bütün token'lar ham |

Property anahtarlarının gerçek veride dağılımı: `.prb` 9 188 (`buildingfile`, `shadowflag`, 1 012'sinde
`isattributedata` — client okumuyor), `.prt` 3 076, `.pre` 1 982, `.prd` 378, `.pra` 20. Hepsinin türü tek: uzantı =
tür.

### `.mdatr` şeması

```text
char[14]  "AttributeData\0"
u32       çarpışma hacmi sayısı,  u32 yükseklik mesh'i sayısı
hacim:    u32 tür, char[32] ad, f32[3] konum, türe göre f32 boyutlar, f32[4] dönüş (x y z w)
          0 düzlem 2, 1 kutu 3, 2 küre 1, 3 silindir 2, 4 AABB 3, 5 OBB 3; diğer türlerde boyut yok
mesh:     char[32] ad, u32 köşe sayısı, köşe sayısı × f32[3]
```

Gerçek veride: 15 223 düzlem, 1 591 silindir, 406 küre, 65 bilinmeyen tür, 838 yükseklik mesh'i (kutu / AABB / OBB yok).

### `.spt` (SpeedTreeRT 1.x, `__IdvSpt_02_`)

Dosyada **geometri yok**: client baytları kapalı SpeedTreeRT kütüphanesine verir, o da dalları ve yaprakları bu
parametrelerden (dal seviyesi başına `BezierSpline` eğrileri, tohum) üretir. Biçimin belgesi yok; yapı 1 076 dosyadan
çıkarıldı: düz bir token akışı, `u32 kimlik` + türü yalnız kimliğe bağlı yük (yok / 1 bayt / 4 bayt / sabit boy / metin
`u32 uzunluk + bayt` / sayılı kayıt `u32 adet + kayıt`). 40000 altındaki 220 kimliğin yük türü `TOKEN_TABLE`'da.
Anlamı bilinenler: 1000 başlık, 1006 yaprak dokusu sayısı, 1014 dal seviyesi sayısı, 2000 gövde dokusu, 2001 uzak /
2003 yakın LOD mesafesi, 2005 tohum, 2006 boyut, 2007 boyut varyansı (düzeltme: eski sürüm 2001'i boyut sanıyordu;
orijinal kütüphanenin `GetTreeSize` / `GetLodLimits` çıktısıyla doğrulandı), 4003 yaprak dokusu, 6000–6007 dal
eğrileri, 10002 yaprak / 10003 billboard / 10004 frond atlas köşeleri, 14002 frond dokusu, 18005 gölge dokusu, 20002
bileşik doku. Dal, yaprak, frond, LOD ve rüzgâr parametrelerinin adları aşağıda "SpeedTree geometrisi" bölümünde;
kalanlar `SpeedTree::tokens`'ta ham.

### API

```rust
use hyunasf_assets::formats::object::{attribute_data::AttributeData, speed_tree::SpeedTree};

if let Some(path) = property.attribute_data_file() {                 // bina / zindan bloğu
    let attribute = AttributeData::parse(&packs.read(&path)?)?;      // collision_volumes, height_meshes, maximum_radius()
}
let tree = SpeedTree::parse(&packs.read(tree_path)?)?;
let bark = tree.branch_texture.as_deref().map(|name| SpeedTree::texture_path(tree_path, name));   // <spt klasörü>/<ad>.dds
let size = tree.size;   // 2006; yerleştirilen nesnenin TreeSize / TreeVariance'ı (property) negatif değilse onun yerine geçer
```

### Okunamayan dosyalar

- `.mdatr`: 2 888 dosyadan **2 857'si okunuyor**. 31'i bozuk: sıfır baytları boşluğa (`0x20`) çevrilmiş (ör.
  `zone/devils_dragon_island/*`, `zone/old_ruins/*`), imza tutmuyor. Okunanların 17'si yalnız 13 harflik imzadan ibaret
  (`daimao_dun/da_ruin_castle/*`): "çarpışma yok" sayılır.
- `.spt`: 1 076 dosyadan **1 074'ü okunuyor** (1 073'ünden geometri üretiliyor; `nightshadow/grunsmall.spt`'de boyut
  token'ı yok, orijinal kütüphane de reddediyor). 2'si bozuk (`ridack_tree/columnarbig5.spt`: sıfırlar boşluk olmuş;
  `wom_2/trident.spt`: içi düz metin). 47 dosyada 40000+ kimlikli uzantı bloğu **atlanıyor** (aşağıda). 13 dosyada gövde
  dokusu yok (yalnız yaprak / daldan oluşan çalılar): `branch_texture` `None`.
- Gövde dokularının ≥ %90'ı ve bileşik dokuların ≥ %90'ı client'ın yol kuralıyla paketlerde bulunuyor (testte).

Tarama: `cd src && cargo test --release -p hyunasf-assets every_object_file_in_the_packs -- --ignored --nocapture`.

### Karar / varsayım

- **Ağaç çizimi:** geometri artık üretiliyor, bkz. aşağıda "SpeedTree geometrisi".
- **40000 ve üstü kimlikler** (46 dosyanın sonunda): SpeedTreeCAD 4'ün eklediği bloklar. 40000–40008 kökler (kök
  seviyesi için ikinci bir 1016…1017 dal bloğu + 15xxx / 16xxx / 23xxx / 26xxx ayarları), 50000–50018 yaprak kümesi
  kayıtları, 60000–60009 + 70000–70008 doku katmanları (gövde / yaprak / frond / bileşik dosya adları), 71000–75005
  diğer ayarlar. Client'ın `SpeedTreeRT.dll`'i bu bloklardan eski: dosyaları hatasız yükler ama blokları **yok sayar**
  (bu 46 ağaç için kök üretmediği orijinal kütüphane çalıştırılarak görüldü). Geometriyi etkilemedikleri için okuma
  orada durur (`extension_offset`).
- **Doku yolu:** `.spt` içindeki ad çoğu dosyada sanatçının tam yoludur; yalnız dosya adı alınır, uzantı `.dds` yapılır,
  `.spt`'nin klasörüne konur. Tam yol kullanılsaydı gövde dokularının %70'i bulunamazdı.
- **Yalnız imzalı `.mdatr`:** client tamponun dışını okurdu; burada boş veri döner.
- **`ShadowFlag` düzeltmesi:** önceki okuyucu anahtar yokken gölgeyi açık sayıyordu; client `FALSE` sayar. Düzeltildi
  (gerçek veride 9 185 / 9 188 dosyada anahtar var).

### Bilinen eksikler

- SpeedTree: gövde genişlemesi (flare, 16xxx), yaprak sallanma tabloları (5xxx), gölge izdüşümü (18002–18004) ve
  malzemeler (8xxx) adlandırılmadı / üretilmiyor; ayrıntı "SpeedTree geometrisi" bölümünde.
- `.mdatr` hacimlerinin oyun içi kullanımı (karakter çarpışması, yükseklik mesh'inde yürüme) okuyucu değil, oyun mantığı.

## SpeedTree geometrisi

Modül: `src/shared/assets/src/formats/object/speed_tree_curve.rs` (`BezierSpline` eğrileri),
`speed_tree_parameters.rs` (token'ların adlı hâli), `speed_tree_geometry.rs` (üretici). GPU'dan bağımsız saf veri;
çizim kodu yok. Kaynak: `SpeedTreeLib/SpeedTreeWrapper.cpp` (kütüphanenin nasıl çağrıldığı), `Extern/include/SpeedTreeRT.h`.

### Ne kadar aslına uygun

`.spt` içinde mesh yok; client parametreleri kapalı kaynak `SpeedTreeRT.dll`'e verir (yalnız `.dll` / `.h` / `.lib`
var), dalları o büyütür. Kütüphanenin rastgele sayı üreteci ve çekiliş sırası bilinmediği için **dal dal birebir aynı
ağaç üretilmiyor**. Üretici aynı parametrelerden aynı kurallarla, **deterministik** (aynı dosya = aynı ağaç) bir ağaç
büyütür. Kurallar tahmin değil: orijinal DLL bir kez ürün dışında (başsız Wine + küçük test programı,
`build/tmp/spt-oracle/`) 1 076 dosyanın hepsi için çalıştırıldı, çıktısı (köşe, normal, UV, rüzgâr, LOD, yaprak
tablosu) ölçüldü. Client'ın `Compute`'a verdiği tohum (hep 1) geometriyi değiştirmiyor; ağaç tümüyle dosyadan çıkıyor.

Üretilen / orijinal oranı (1 073 ağaç, medyan [%25 – %75]): yükseklik 1,01 [0,94 – 1,07], genişlik 0,92
[0,80 – 1,00], dal köşe sayısı 1,00 [0,98 – 1,02], yaprak sayısı 1,01 [0,75 – 1,31], frond köşe sayısı 0,83
[0,31 – 1,40].

### Parametreler (`SpeedTreeParameters`)

| Kimlik | Anlam |
|---|---|
| 1016 … 1017 | bir dal seviyesi; 0 = gövde, **son seviye yaprakları** tarif eder (dal değil) |
| 6000 … 6007 | eğriler: disturbance, gravity, flexibility, flexibility scale, length, radius, radius scale, start angle |
| 6008, 6009 | kesit kenar sayısı, dal boyunca segment sayısı |
| 6010, 6011, 6012 | çocukların ilk / son konumu (0–1), sıklık |
| 6013, 6014 | doku tekrarı: dalın çevresinde / bir ağaç boyu uzunlukta |
| 3007 | yaprak aralığı toleransı |
| 1007 … 1008 | bir yaprak dokusu: 4001 renk, 4002 renk varyansı, 4003 dosya, 4004 pivot, 4005 boyut / ağaç boyu |
| 9007, 9011, 9009 | dal LOD sayısı, yaprak LOD sayısı, LOD başına yaprak büyümesi |
| 11002 | rüzgârın etkilediği ilk dal seviyesi |
| 13002, 13007 | frond'a dönüşen ilk seviye, frond açık mı |
| 13003, 13004, 13009 | frond türü (0 düz kanat, 1 dalı izleyen şerit), kanat sayısı, frond LOD sayısı |
| 14003 … 14006 | frond en-boy oranı, boyut çarpanı, en küçük / en büyük dönme açısı |

Eğri metni: `BezierSpline <min> <max> <varyans> { n  (x y teğet_x teğet_y tutamaç)×n }`; değer =
`min + (max − min) × profil(x)` ± varyans.

### Kurallar (orijinalden ölçüldü)

- Çocuk sayısı = `floor(sıklık × dal uzunluğu / ağaç boyu)`; konum ilk–son arasında rastgele.
- Çocuğun uzunluğu, taban yarıçapı, başlangıç açısı: eğrinin `x' = (konum − ilk) / (son − ilk)` noktasındaki değeri;
  uzunluk ve yarıçap ağaç boyunun kesri, açı **ebeveynin yönünden** ölçülür; çocuk bağlandığı yerdeki ebeveynden kalın
  olamaz. Ağaç boyu bir birimdir, yükseklik değil (paketlerdeki baobablar 11 ağaç boyu).
- Bükülme: her segment, disturbance eğrisinin **varyansı (derece) × değeri** kadar rastgele döner; pozitif gravity her
  eklemde yukarı çeker.
- Yaprak = son seviyenin "dalı"; `3007 × ortalama yaprak boyu`'ndan yakın düşen aday atılır (yaprak sayısını bu belirler).
- Frond seviyesinden itibaren dallar tüp yerine dokulu dörtgendir (genişlik = uzunluk × 14004 × 14003).
- Rüzgâr ağırlığı = bağlandığı noktanın ağırlığı + `flexibility × flexibility_scale(t)²`, rüzgâr seviyesinin altında 0;
  frond ve yapraklar asıldıkları noktanın ağırlığını alır; matris indeksi (0–3) gövdenin dallarında sırayla döner,
  torunlar devralır.
- Dal / frond LOD'u indeks listesinin **önekidir** (gövde, sonra büyükten küçüğe dallar; son dal LOD'u yalnız gövde, son
  frond LOD'u boş). Yaprak LOD'u: daha az ve `1 + k × 9009` kat büyük yaprak.

### Veri (`TreeGeometry`)

| Alan | İçerik |
|---|---|
| `branches`, `fronds: TreeMesh` | `vertices` (konum, normal, UV, `wind_weight`, `wind_matrix_index`), `indices` (üçgen listesi), `level_of_detail_index_counts` |
| `leaves: Vec<LeafCard>` | merkez, normal, boyut (cm), pivot, doku indeksi, atlas UV'leri (4 köşe), renk, rüzgâr alanları; `corners(sağ, yukarı, ölçek)` |
| `leaf_levels_of_detail` | seviye başına `leaf_indices` + `size_scale` |
| `billboard` | uzak mesafe için tek kart: `half_width`, `height`, atlas UV'leri |
| `bounding_box`, `size` | sınır kutusu, kullanılan ağaç boyu |
| `textures: TreeTexturePaths` | paket yolları: `branch` (gövde), `composite` (yaprak + frond + billboard atlası), `leaves`, `frond`, `self_shadow` |

Kurallar: Z yukarı, birim cm, ağaç orijinde; üçgenler dışarıdan bakınca saat yönünün tersine; UV orijini sol üst
(`v = 1 − dosyadaki v`, client'ın `SetTextureFlip(true)`'su); gövde UV'si 0–1'i aşar (wrap gerekir); frond iki yüzlü
çizilmeli (culling yok); yaprak kartı kameraya döner.

```rust
use hyunasf_assets::formats::object::speed_tree_geometry::{GenerationOptions, TreeGeometry};

let options = GenerationOptions { size: None };            // Some(TreeSize): property'deki boyut negatif değilse
let tree = TreeGeometry::from_file(tree_path, &packs.read(tree_path)?, &options)?;
let bark = tree.textures.branch.as_deref();                 // d:/ymir work/tree/beechbark.dds
let far = tree.branches.indices_of_level(2);                // 2. ayrıntı seviyesinin indeksleri
for index in &tree.leaf_levels_of_detail[0].leaf_indices {
    let corners = tree.leaves[*index as usize].corners(camera_right, camera_up, 1.0);
}
```

Gözle kontrol: `cargo run --release -p hyunasf-assets --example speed_tree_to_obj -- <paket klasörü> "d:/ymir work/tree/b1_beech_rt.spt"`
→ `build/tmp/speed_tree/b1_beech_rt.obj` (+ `.mtl`; yapraklar taç dışına bakan kart olarak yazılır). Diğer yardımcılar:
`speed_tree_census` (her ağaç için bir satır: kutu + sayılar), `speed_tree_tokens` (bir dosyanın token dökümü).

### Gerçek veri

1 076 `.spt`'den 1 073'ü için geometri hatasız üretiliyor (3,9 sn, release): toplam 4,15 M dal köşesi, 5,14 M dal
üçgeni, 142 K frond üçgeni, 262 K yaprak; 491 ağaçta frond var, 13 ağaçta gövde dokusu yok; en büyük ağaç 83 K üçgen
(`treeenglishoakunique01su.spt`). Üretilemeyen 3 dosya orijinal kütüphanenin de yükleyemediği dosyalar.
Tarama: `cd src && cargo test --release -p hyunasf-assets every_object_file_in_the_packs -- --ignored --nocapture`.

### Bilinen eksikler

- Birebir dal dizilimi yok (yukarıda). Birebir gerekiyorsa tek yol orijinal DLL'in çıktısını önbelleğe almak
  (oracle bunu yapabiliyor) ya da DLL'i tersine çözmek; ikisi de yapılmadı, karar kullanıcıda.
- Frond sayısı ve biçimi en zayıf kısım: şerit türü (13003 = 1, 152 dosya) orijinalde kesit profiliyle (13005 / 13006)
  daha çok köşe üretiyor, burada düz şerit; 5 seviyeli ağaçlarda frond sayısı ~2,5 kat fazla; 6 dosyada orijinal
  frond üretmezken burada üretiliyor.
- Alt yaprak LOD'ları orijinalde yeniden yerleştiriliyor; burada en ayrıntılı seviyenin eşit aralıklı alt kümesi.
  Dal LOD'larındaki dal sayısı tahmin (kalan pay = `(1 − k / (n − 1))²`).
- Üretilmiyor: gövde genişlemesi ve kökler, yaprak sallanma tablosu, öz-gölge UV'leri, 360° billboard dizisi (yalnız
  ilk görüntü), boyut varyansı (2007; her örnek dosyadaki boyutla üretilir, harita nesnesi kendi boyutunu verir).
- Yaprak rengi: doku rengi × rastgele koyulaştırma (4002). Client yaprak rengini köşe verisine koymuyor, ışığı normalden
  hesaplıyor.

## Efektler

Modül: `src/shared/assets/src/formats/effect/`. Kaynak: `EffectLib/EffectData.cpp`, `EffectElementBase.cpp`,
`EffectMesh.cpp`, `ParticleSystemData.cpp`, `SimpleLightData.cpp`, `Type.cpp`, `GameLib/FlyingData.cpp`,
`UserInterface/PythonLoading.hpp`.

| Dosya | Okuyucu | Ne okunuyor |
|---|---|---|
| `*.mse` | `effect_data::EffectData` | sınır küresi + öğeler: parçacık (`EmitterProperty` + `ParticleProperty`), mesh (`.mde` + alt mesh stilleri), ışık; her öğenin başlangıç zamanı ve yolu |
| `*.mde` | `effect_mesh::EffectMeshFile` | efekt mesh'i: alt mesh başına resim (`.ifl` ise resim listesi) ve kare kare üçgenler; client'ın kendi biçimi (`EffectData`, `MDEData002`) |
| `*.msf` | `fly_data::FlyData` | uçan nesne: hız, koni, yerçekimi, ivme, güdüm, delme, patlama efekti, ekli efekt + iz (kuyruk) |
| (tablolar) | `time_event` | `List TimeEventXxx { zaman değer ... }` tabloları (doğrusal örnekleme), `TimeEventPosition` (doğrudan / Bézier) |
| (client koduna gömülü) | `client_effect_table` | sabit dizinli 255 efekt (`EFFECT_HIT`, `EFFECT_REFINED + n`, ...), 13 emoticon, 17 uçan nesne |
| (dizin) | `effect_usage::EffectUsageIndex` | efekt → nerede kullanılıyor: hareket olayı, ırk eki / dumanı, harita nesnesi (`.pre`), uçan nesne, client tablosu |

"Parçacık dosyası" ayrı bir biçim değil: parçacıklar `.mse` içindeki `Group Particle` öğeleridir (`.prt` uzantısı ağaç
property'sidir). Gerçek veride 3 120 efektte 11 193 parçacık, 1 453 mesh öğesi var; ışık öğesi hiç yok.

### API

```rust
use hyunasf_assets::formats::effect::{effect_data::EffectData, effect_usage::EffectUsageIndex, fly_data::FlyData};

let effect = EffectData::parse(&packs.read(path)?, path)?;       // yol: göreli doku / mesh adlarını çözer
for particle in &effect.particles {
    let textures = &particle.particle.texture_files;             // paket biçiminde tam yollar
    let rate = particle.emitter.emission_count_per_second.sample(elapsed);
    let color = particle.particle.color_at(life_fraction);       // [r, g, b, a]
}
let fly = FlyData::parse(&packs.read(fly_path)?, fly_path)?;

let mut index = EffectUsageIndex::with_client_tables();
index.add_motion(motion_path, &motion);                          // + add_race, add_property, add_fly
for usage in index.usages("d:/ymir work/effect/hit/blow_1/blow_1_low.mse") { /* ClientTable { index_name: "EFFECT_HIT", .. } */ }
```

### Okunamayan dosyalar

- `.mse`: **3 120 / 3 120**, okunamayan öğe 0. Parçacık dokularının ve efekt mesh'lerinin ≥ %90'ı paketlerde (testte).
- `.msf`: **182 / 182**.
- `.mde`: **982 / 985**; `effect/background/` içindeki `pattern1`, `pattern1_glow1`, `statue1_glow1_1` bozuk (başlıklarını özgün client da tanımaz).
- Kullanım dizini (hareketler + uçan nesneler + client tabloları): 1 719 efekt / uçan dosya; 34'ü paketlerde yok
  (hepsi `d:/metin2data/season1/effect/...` gibi paket dışı yollar).

Tarama: `cd src && cargo test --release -p hyunasf-assets every_effect_file_in_the_packs -- --ignored --nocapture`.

### Karar / varsayım

- **Bozuk öğe:** client bir öğenin yükleme sonucunu yok sayıp onu yarım bırakır; burada öğe atlanır ve nedeni
  `unreadable_elements`'a yazılır (gerçek veride 0).
- **Renk:** client dört kanal tablosunu anahtar zamanlarının birleşiminde tek renk tablosuna çevirir; okuyucu kanalları
  ayrı tutar, `color_at` aynı sonucu verir (ikisi de doğrusal).
- **Sayılar Direct3D 9 değerleridir** (`SrcBlendType` 5 = `SRCALPHA`, 2 = `ONE`; `ColorOperationType` 4 = `MODULATE`);
  çizim tarafı kendi karışım kiplerine çevirir.
- **Client tabloları** `PythonLoading.hpp`'den derleme bayraklarıyla bir kez üretildi; dizinler client'ın enum **adı**
  olarak tutulur (`EFFECT_REFINED + 91`). Adı sayıya çevirmek (`CInstanceBase::EEffect`) efekti oynatan kodun işi.
  Emoticon sohbet kodları (CP949 Korece) tutulmadı.
- **`TailColor 1972240639d`:** sondaki `d` `atoi` ile yok sayılır (client gibi).

### Bilinen eksikler

- Efekt oynatma (parçacık simülasyonu, mesh animasyonu) çizim tarafında.
- `EFFECT_*` adlarının sayısal değerleri ve sunucu paketleriyle eşlemesi tabloda yok.

## Harita kalanları

`terrain/spawn_area.rs`, `terrain/town.rs`; `.mdatr` yukarıda ("Nesne özellikleri").

| Dosya | Okuyucu | Ne okunuyor |
|---|---|---|
| `<harita>/regen.txt`, `npc.txt` (aynı düzen: `boss.txt`, `stone.txt`) | `spawn_area::SpawnFile` | tür (`m` / `g` / `r` / `e` / `s`, `a` soneki = saldırgan), merkez + yarı boyut (metre), yön, yeniden doğma süresi, yüzde, adet, vnum / grup |
| `<harita>/town.txt` | `town::TownPositions` | kasaba (dönüş) noktası, metre |

`TerrainMap::load` `regen.txt`'yi de yükler (`map.monster_areas`; dosya yoksa boş, client gibi sessiz).

- **Gerçek veri:** 197 dosya (116 `regen.txt` + 81 `npc.txt`), 38 502 satır; kısa / bozuk satır 0, süresi okunamayan 0.
  Türler: `r` 29 096, `g` 4 167, `m` 2 753, `ma` 1 308, `ga` 1 157, `s` 21; `e` yok. `town.txt` 9 dosya, hepsi okunuyor.
- **Client ne kullanıyor:** yalnız `regen.txt`'nin `m` ve `g` satırlarını "canavar alanı" olarak
  (`CMapOutdoor::LoadMonsterAreaInfo`; `ma` / `ga` / `r` satırlarını tür karşılaştırması tam eşleşme olduğu için görmez):
  `SpawnFile::client_monster_areas()`. `npc.txt` ve `town.txt`'yi client okumaz; NPC'ler sunucudan gelir.
- **Karar:** anlamlar HyunaSF sunucusunun `src/game/src/spawn_rules.rs`'iyle aynı tutuldu (süre `30s` / `1m` / `1h30m`,
  yön 0 = rastgele). Client süreyi `atol` ile yalnız baştaki sayı olarak okur; burada saniyeye çevrilir.
- **Desteklenmiyor:** `monsterareainfo.txt`, `monsterarrange.txt` (client kodu okumuyor), ayrı bir "townlist" dosyası
  (paketlerde yok; kasaba bilgisi harita başına `town.txt`).

## Karakter görünümü

Sunucunun her karakter için gönderdiği 5 parçalık diziden (`CharacterAdditionalInfo::part`, `CharacterUpdate::part`)
çizilecek model dosyalarına giden saf çözüm. Modül: `formats/character/` (+ ikili eşya tablosu `formats/client_proto`).
Kaynak: `UserInterface/InstanceBase.cpp` (`SetArmor`, `SetHair`, `SetWeapon`, `SetAcce`, `RefreshState`),
`GameLib/ActorInstanceData.cpp` (`SetShape`, `SetHair`), `GameLib/ActorInstanceAttach.cpp` (`AttachWeapon`,
`AttachAcce`), `GameLib/ItemManager.cpp`, `GameLib/ItemData.cpp`.

| Dosya (paket yolu) | İçerik | Okuyucu |
|---|---|---|
| `item_list.txt` (kök; `ENABLE_LOAD_ITEM_LIST_FROM_ROOT`, `locale/<dil>/` kopyaları kullanılmaz) | `vnum  TÜR  simge  [model]` (sekmeli) | `character::item_list::ItemAssetTable` |
| `item_scale.txt` (kök) | `vnum  JOB_X  M/F  x  y  z  [parçacık]`, yüzde; satır `vnum..=vnum+4` için geçerli | `character::item_scale::ItemScaleTable` |
| `shining.txt` (kök, `hyunasf_costume_tables` paketi; özgün client'ta yok) | `vnum  "efekt.mse"  ["kemik"]`; kıyafetin, silah kostümünün ve kanadın parıltısı | `character::equipment_shine::EquipmentShineTable` |
| `locale/<dil>/item_proto` | ikili tablo; 156 baytlık kayıtta tip @58, alt tip @59, anti bayrak @62, 6 değer @111, parlaklık @154 | `client_proto::ClientItemTable` (`details()`) |
| `locale/<dil>/mob_proto` | ikili tablo; numara + adlar | `client_proto::ClientMobTable` |
| üçünün birleşimi (`CItemManager`) | numara → tip, değerler, simge, model, ölçek | `character::item_catalog::ItemCatalog` |

Parça dizisi (`CHR_EQUIPPART_*`) ve anlamı:

| Sıra | Parça | Değer | Çözüm |
|---|---|---|---|
| 0 | zırh | eşya numarası (ya da çıplak şekil numarası) | şekil = eşyanın **değer 3**'ü (`__ArmorVnumToShape`; client `ARMOR_SPECULAR_ENABLE = 1` ile çalışır) → ırk `.msm`'sindeki `ShapeIndex` → model + doku değişimleri. 0, 1 ve tabloda olmayan değer doğrudan şekil numarasıdır; şekil yoksa temel model |
| 1 | silah | eşya numarası | model `item_list.txt` 4. sütun; el ve kemik silah tipinden |
| 2 | baş | client çizmez | - |
| 3 | saç | doğrudan `HairIndex` | ırk `.msm`'sindeki saç modeli (gövde iskeletini paylaşır) + doku değişimi |
| 4 | kuşak | eşya numarası; son üç hanesi ≥ 500 ise `−500` + arka efekti | model `item_list.txt`, kemik `Bip01 Spine2`, ölçek `item_scale.txt` (iş + cinsiyet) |

Silah kuralları: tip = eşyanın alt tipi, silah kostümünde (tip 28, alt tip 4) değer 3. Hançer ve pençe iki elde, yay
yalnız sol elde, yelpaze atta iki elde, diğerleri sağ elde; iki el de **aynı modeli** çizer (client'ta "alt model"
hiçbir yükleyici tarafından atanmıyor). Sol el kemiği olmayan ırkta (savaşçı, sura) sol el çizilmez. Lycan olta /
kazmayı `equip_right` kemiğinde tutar. Hareket kipi silahın modeli olmasa da eşyadan gelir: kılıç → `OneHandSword`,
çift el → `TwoHandSword`, hançer → `DualHandSword`, yay → `Bow`, yelpaze → `Fan`, çan → `Bell`, pençe → `Claw`
(atta `Horse*` karşılıkları), olta → `Fishing`, kazma (29101..29110) / ok / silahsız → `General`. Kıyafetler: şekil
201 (gelinlik) buket (50201..50204) dışındaki silahı ve kuşağı gizler, kip `WeddingDress`; şekil 100..103 (hayvan
kostümü) silahı ve kuşağı gizler.

Kullanım (oyun tarafı):

```rust
use hyunasf_assets::formats::character::appearance::{AppearanceSource, CharacterParts, resolve_appearance};
use hyunasf_assets::formats::character::item_catalog::ItemCatalog;

let items = ItemCatalog::from_packs(&packs, "tr")?;                       // bir kez
let race_data = RaceData::parse(&packs.read(race.description_file())?)?;  // ırk başına bir kez
let source = AppearanceSource { race, race_data: &race_data, items: &items, assets: &packs };
let appearance = resolve_appearance(&source, CharacterParts::from(packet.part), mounted);
// appearance.body: model_path + skins        -> temel model yerine yüklenecek gövde
// appearance.hair: model_path + skin         -> AnimatedModel::add_linked_part
// appearance.weapon.models: (hand, model_path, bone_name) -> AnimatedModel::attach_part (0, 1 ya da 2 tane)
// appearance.sash: model_path, bone_name, scale           -> AnimatedModel::attach_part
// appearance.motion_mode                     -> oynatılacak hareket kümesi
// appearance.unresolved                      -> hangi parça neden çözülemedi (Display: Türkçe)
```

Parça parça çağrılar da var: `resolve_body`, `resolve_hair`, `resolve_weapon`, `resolve_sash`, `weapon_motion_mode`,
`armor_shape`. Hiçbiri hata döndürmez: çözülemeyen parça `None` / boş kalır, nedeni `UnresolvedPart { part, reason }`
olarak bildirilir (`UnknownItem`, `ItemHasNoModel`, `UnknownShape`, `UnknownHair`, `HairHasNoModel`,
`ModelNotInPacks`, `TextureNotInPacks`, `RaceHasNoBone`, `HiddenByOutfit`, `RaceHasNoModel`). Dosya varlığı
`AssetPresence` üzerinden sorulur (`PackCollection`, herhangi bir `Fn(&str) -> bool` ya da `EveryAssetPresent`), bu
yüzden fonksiyonlar G/Ç'siz test edilir. Dönen model yolları normalleştirilmiştir (küçük harf, `/`).

Gerçek veri taraması (9 ırk, her ırkın giyebildiği tablo eşyaları; anti bayraklarına göre süzülür):

| Tür | Çözülen / toplam | Çözülmeyenler |
|---|---|---|
| zırh + gövde kostümü | 6121 / 6288 | kadın ırklarda 34'er, Lycan'da 31 eşyanın şekli ırk `.msm`'sinde yok (temel model çizilir) |
| silah + silah kostümü | 5913 / 5922 | 41000'in `item_list.txt`'de modeli yok (her ırkta) |
| saç kostümü eşyası | 3196 / 3221 | Lycan'da 25 saç numarası yok |
| ırkların saç girdileri | 1876 / 1876 | - |
| kuşak | 810 / 846 | 86074, 86076, 86077, 86078'in modeli yok (client bunlara efekt takıyor) |

Toplam 17 916 / 18 153. Ayrıca birkaç doku değişiminin hedefi pakette yok (parça yine çizilir, o değişim atlanır) ve
bazı kuşakların `item_scale.txt` satırı eksik (`scale: None`; orijinal client bunları sıfır ölçekle çizer).

Kapsam dışı: dönüşüm (`IsPoly`: temel model + genel hareketler), LOD modelleri (neden: `game.md` "Uzaktaki nesneler"), yükseltme /
parıltı efektleri (`__GetRefinedEffect`, shining), ok kılıfı (`SetArrow`), saç ve zırh parlaklığının çizimi
(`specular_power` yalnız değer olarak döner), `_gf` eşya tablosunun (199 bayt) adlardan sonraki alanları.

Doğrulama: `cd src && cargo test -p hyunasf-assets`, tarama için
`cargo test --release -p hyunasf-assets every_wearable_item_resolves_to_a_model -- --ignored --nocapture`.
