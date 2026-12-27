# Ağ protokolü ve üretilmiş paket tipleri

## 1. DB bağlantı çerçevesi

Game/auth çekirdekleri ile db servisi arasındaki TCP bağlantısı (`CPeer::PeekPacket` ile doğrulandı):

```
| header: u8 | handle: u32 LE | payload_length: u32 LE | payload ... |
```

- `header`: paket tipi (`HEADER_GD_*` çekirdek→db, `HEADER_DG_*` db→çekirdek).
- `handle`: isteği yapan descriptor; yanıt aynı handle ile döner.
- `DbFrameCodec` (`hyunasf-protocol::db_frame`): en fazla 16 MiB yük; bozuk/aşırı uzunluk `PayloadTooLarge` hatası verir.

HyunaSF'nin kendi mesajları (2026-12-24) orijinal listede boş olan başlıkları kullanır: çekirdek→db 240 olay kaydı, 241 oyundaki
karakterler, 242 emir yanıtı, 243 çekirdek adı; db→çekirdek 240 emir. Yükleri `message_codec::MessageCodec` ile yazılır (değişken
uzunluklu metin, liste, seçenek); tipler `game_events.rs` ve `management.rs` içinde elle yazılıdır, client bunları görmez.

Client ↔ game paketleri ayrı biçimdedir (başlık baytı + sabit/dinamik struct) ve Faz 4'te kullanılır.

## 2. `WireCodec`

Bütün orijinal struct'lar `#pragma pack(1)`'dir: alanlar dolgu olmadan, little-endian, sırayla yazılır.
`hyunasf-protocol::wire`:

- `trait WireCodec { const WIRE_SIZE; encode; decode; to_wire_bytes }`
- İlkel tipler (`u8..u64`, `i8..i64`, `f32`, `bool`), `[T; N]` ve `FixedCString<N>` (NUL sonlu `char[N]`).
- `decode` eksik girdide panik yerine `WireError::InsufficientBytes` döner (ağdan gelen veri güvenilmez).
- `FixedCString::from_text` (UTF-8 metin) ve `from_bytes` (ham bayt; latin1 isimler yeniden kodlanmadan taşınır).

```rust
use hyunasf_protocol::generated::game_to_db::AuthLogin;
use hyunasf_protocol::wire::{FixedCString, WireCodec};

let request = AuthLogin { id: 1, login: FixedCString::from_text("admin"), ..AuthLogin::default() };
let bytes = request.to_wire_bytes();                       // orijinal C++ struct'ının birebir bellek görüntüsü
let decoded = AuthLogin::decode(&mut &bytes[..])?;
```

## 3. Üretilmiş tipler (`src/generated/`)

**Elle düzenlenmez.** `tools/protocol-gen` yeniden üretir:

```sh
cargo run -p hyunasf-protocol-gen -- ../extern/legacy/server/src/Server shared/protocol/src/generated ../tests/unit/shared/protocol/generated   # src/ dizininden
```

İkinci argüman kaynak çıktı klasörü, üçüncü argüman test çıktı klasörüdür: kaynak dosyalarında test kodu
bulunmadığı için `layout_tests.rs` ve `golden_vectors.txt` kökteki `tests/unit/shared/protocol/generated/` altına
yazılır. Üretilen `mod.rs`, testleri `#[cfg(test)] #[path = "../../../../../tests/unit/shared/protocol/generated/layout_tests.rs"]`
ile bağlar; yol iki klasörden üretici tarafından hesaplanır. Testler yine `generated::layout_tests` modülü olarak
`cargo test -p hyunasf-protocol` ile koşar.

(`clang++` gerekir.) Üretim **deterministiktir**: iki çalıştırma aynı dosyaları verir.

### Nasıl çalışır

1. `tables.h` + `packet.h` (ve `length.h`, `item_length.h`) bir `stdafx.h` taklidiyle **`clang++ -m32`** ile ayrıştırılır.
   `CommonDefines.h`'deki `#ifdef` anahtarları önişlemcide çözülür; yani üretilen alan kümesi, orijinalin gerçekten
   derlediği özellik kümesidir. Bundan önce başlıkların çalışma kopyasına port'un ek tanımları eklenir (aşağıda
   "Ek tanımlar").
2. Clang'ın JSON AST'sinden struct/enum/typedef bilgisi, `-fdump-record-layouts`'tan gerçek boyut ve offset alınır.
3. Rust struct + `WireCodec` + `Default` üretilir.

### Hizalama dolgusu ve ad alanları

- `#pragma pack` **kullanmayan** struct'lar (ör. `building::TLand`) kabloda doğal hizalama dolgusu taşır (`BYTE` + `DWORD` arası 3 bayt).
  Üretici dolguyu clang'ın offset'lerinden çıkarır ve açıkça yazar (`put_bytes(0, n)` / `skip_bytes`); **paketli** struct'larda ise
  dolgu görürse üretimi durdurur (sıkı doğrulama korunur). Golden testlerde C++ görüntüsündeki dolgu baytları sıfırlanır.
- Yalnızca izin listesindeki ad alanlarına inilir (`INCLUDED_NAMESPACES`, şimdilik `building`); `ikashop` gibi sistemler kendi
  dilimleri başlayınca eklenecek. Ad alanı yeni tip adının parçası olmaz (`building::SLand` → `tables::Land`).

### Ek tanımlar (header extensions): özgün başlıkta olmayan alanlar

Özgün başlıklar (`extern/`) değiştirilmez. Port'un bilerek eklediği alanlar ve yapılar
`tools/protocol-gen/extensions/*.txt` dosyalarında tanımlanır (depoda durur, dosya adı sırasıyla okunur). Üretici
başlıkların **kendi çalışma kopyasına** (`$TMPDIR/hyunasf-protocol-gen/inc`) bu tanımları ekler ve clang'ı ondan sonra
çalıştırır. Yani eklenen alanlar özgün alanlarla aynı yoldan geçer: clang yerleşimi, sabit doğrulaması ve C++ bellek
görüntüsü (golden) onları da kapsar; elle yazılmış bayt düzeni yoktur.

```text
# '#' ile başlayan satır açıklamadır (bu yüzden gövdede önişlemci satırı olamaz). Dosya ASCII olmalı.
[declare after TPlayerItemAttribute]        # bu yapının tanımından sonra (kapanan `};` satırının ardından)
typedef struct SPlayerItemApplyRandom { ... } TPlayerItemApplyRandom;

[fields SPlayerItem after aAttr]            # bu yapının içinde, `aAttr` alanının satırından sonra
	TPlayerItemApplyRandom	aApplyRandom[ITEM_APPLY_MAX_NUM];
```

- Hedef yapı kopyalanan başlıklarda **tam bir kez** tanımlı, çapa alan o yapıda **tam bir kez** geçiyor olmalıdır;
  `fields` gövdesinde her satır tek bir üye bildirir. Aksi her durumda üretim, dosya:satır gösteren bir hatayla durur.
- clang'dan sonra her eklemenin modele gerçekten ulaştığı denetlenir (etkin olmayan bir `#ifdef` dalına düşen ekleme
  sessizce kaybolmaz, hata olur). Eklenen yapılar o noktadaki `#pragma pack`'i alır.
- Üretilen Rust'ta eklenen alanın yorumu `HyunaSF extension field ... (tools/protocol-gen/extensions/<dosya>)`,
  eklenen yapınınki `HyunaSF extension struct ...` olur; alan eklenmiş özgün yapının yorumu, özgün C++ sunucu ve
  client'ın bu düzeni anlamadığını söyler.
- Kod: `tools/protocol-gen/src/extensions.rs` (ayrıştırma ve ekleme saf, birim testli); `GenerationPaths::extension_directory`.

**Bugünkü ek tanımlar:** `item_apply_random.txt` (rastgele temel efsun, `docs/plans/apply-random.md` AR4, 2026-12-21):
yeni `tables::PlayerItemApplyRandom` (`kind: u8`, `value: i16`, `path: u8`; 4 bayt) ve `aAttr`'dan sonra
`apply_random: [PlayerItemApplyRandom; 3]` (+12 bayt):

| Yapı | Önce | Sonra |
|---|---|---|
| `tables::PlayerItem` (`SPlayerItem`, db ↔ game) | 68 | 80 |
| `game_to_client::ItemSet` (`packet_item_set`, başlık 21) | 68 | 80 |
| `game_to_client::ItemUpdate` (`packet_item_update`, başlık 25) | 55 | 67 |
| `game_to_client::ItemDelDeprecated` (başlık 20, `ITEM_DEL`) | 59 | 71 |
| `tables::EquipmentItemSet` | 50 | 62 |
| `common_packets::ViewEquip` (32 × `EquipmentItemSet`, başlık 99) | 1605 | 1989 |
| `tables::IShopData` | 79 | 91 |
| `tables::SwitchbotUpdateItem` | 48 | 60 |

`target_elements.txt` (seçili canavarın elementleri, F4.28, 2026-12-27): `packet_target` yapısında `iMaxHP`'den sonra
`elements: [u8; 6]` (+6 bayt). Sıra elektrik, ateş, buz, rüzgâr, toprak, karanlık; değer 0..100, 0 = o elementi yok:

| Yapı | Önce | Sonra |
|---|---|---|
| `game_to_client::Target` (`packet_target`, başlık 63) | 14 | 20 |

Bu paketleri Wine altındaki özgün client okuyamaz (kabul edilmiş bedel, karar 5, kullanıcı, 2026-12-21). Rust
client'ın çerçeveleme tablosu (`src/client/core/src/server_packets.rs`) yeni boyları taşır.

### Üretilen dosyalar

| Dosya | İçerik |
|---|---|
| `tables.rs` | Veri tabloları (`PlayerTable`, `ItemTable`, `AccountTable`, `SimplePlayer`, ...) |
| `game_to_db.rs` / `db_to_game.rs` | `GD_*` / `DG_*` paketleri |
| `client_to_game.rs` / `game_to_client.rs` | `CG_*` / `GC_*` paketleri |
| `game_to_game.rs` | `GG_*` (çekirdekler arası) |
| `common_packets.rs` | Yönü belirsiz paketler |
| `headers.rs` | `HEADER_*` numaraları, yöne göre modüllerde (`game_to_db::SETUP` ...) |
| `constants.rs` | `length.h`/`item_length.h` sabitleri, kapsamlı `enum class` üyeleri alt modüllerde |
| `layout_tests.rs`, `golden_vectors.txt` | Otomatik testler ve C++ bellek görüntüleri (`tests/unit/shared/protocol/generated/` altında) |

### İsimlendirme

- **Yön**: `TPacketGCCharacterAdd` → `game_to_client::CharacterAdd`. Kısaltmalar: GC=GameToClient, CG=ClientToGame,
  GD=GameToDb, DG=DbToGame, GG=GameToGame.
- **Kanonik ad typedef'ten gelir**: struct etiketi çoğu zaman yön taşımaz (`packet_party_add`), typedef taşır
  (`TPacketGCPartyAdd`).
- **Alanlar**: Macar notasyonu soyulur ve snake_case yapılır: `dwVnum → vnum`, `szName → name`,
  `aiApplyOn → apply_on`, `wP2PPort → p2p_port`, `bType → kind` (`type` anahtar sözcük olduğu için).
  Çakışmada ham ad kullanılır. Alan adları mekaniktir; açıklayıcı isimlere elle rafine edilebilir.
- Her alanın üstünde orijinal C++ alan adı yorum olarak durur (`/// C++ field dwVnum.`).

## 4. Doğrulama (üç bağımsız katman)

1. **Düzen**: her struct için üretilen boyut ve **her alan offset'i** clang'ın raporuyla karşılaştırılır; uyuşmazlık
   üretimi durdurur. `layout_tests.rs` 427 boyut iddiasını testlere dökmüştür.
2. **Sabitler**: ~2000 sabitin her biri için `static_assert(ADI == DEĞER)` içeren C++ derlenir; yanlış değer üretimi durdurur.
   (Bu katman, başlatıcı değerlerini yanlış çıkaran bir ayrıştırma hatasını yakalamıştır.)
3. **Bellek görüntüsü**: üretici bir C++ programı derleyip çalıştırır (`-m32`); program her struct'ı bilinen alan
   değerleriyle (gerçek C++ tipleriyle) doldurup baytlarını döker. Rust testleri bu baytları çözer, **her skaler alanın
   beklenen değeri taşıdığını** doğrular ve yeniden kodlanan baytların aynı olmasını şart koşar.
   Mutasyon testiyle (iki alanın sırasını bilerek değiştirme) testin hatayı yakaladığı gösterilmiştir.

## 5. Bilinen tuzaklar

| Konu | Açıklama |
|---|---|
| `long` = 4 bayt | Orijinal i386; client paketlerinde `long` yaygın (koordinatlar). Üretim `-m32` ile yapılır |
| `time_t` | Sunucuda 4 bayt; Win32 client (VS2022) 8 bayt bekliyor olabilir (`GameToClient::Time`, `BiologManagerInfo`). **Doğrulanmadı** |
| Pointer alanlar | `BYTE*` üyeler (ör. `m_pStream`) kablo üzerinde 4 opak bayt (`u32`) olarak taşınır |
| Boş struct'lar | Üretilmez (clang boyutu 1 verir, kabloda alan yok) |
| Kalıtım | Taban struct alanları türetilmişin önüne düzleştirilir (`SMobTable : SEntityTable`) |
| Struct içi `enum` | `EnumDecl` yalnızca üst düzeyde taranır; struct içindeki enum'lar sabitlere alınmadı |
| `Default` | Sıfır değer; C++ kurucularının (ör. `TItemPos`) varsayılanlarını taklit etmez |
| Enum alanlar | 4 baytlık `u32` olarak taşınır |
| `char[N]` alanlar | Metin (`FixedCString`), **Macar `c` önekli olanlar hariç**: `cEnchants`, `cResists` gibi alanlar işaretli sayı dizisidir (`[i8; N]`) |
