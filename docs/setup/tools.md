# Geliştirme araçları (`hyunasf-tools`)

Sunucu geliştirmesini hızlandıran, veriyi doğrulayan araçlar tek bir Rust programında toplanır: `hyunasf-tools`.
Kaynak: `tools/hyunasf-tools/` (workspace üyesi). Sadece Rust; C/C++ bağımlılığı yok.

```sh
cd src
cargo run -q -p hyunasf-tools -- --help
cargo run -q -p hyunasf-tools -- quest-inspect natives --missing --limit 30
# veya derlenmiş hali:
../build/debug/hyunasf-tools quest-inspect summary
```

## Ortak seçenekler

| Seçenek | Anlamı |
|---|---|
| `--format text\|json` | `text` insanlar için tablo (varsayılan), `json` betikler için tek JSON belgesi |
| `--repository <KLASÖR>` | Depo kökü. Verilmezse bulunulan klasörden yukarı doğru `data/server` aranır |

Çıkış kodları: `0` başarılı, `1` komut veride sorun buldu (`quest-inspect check`, `proto validate`, fark bulan
`proto diff` / `proto db-diff`, yükleyicinin reddettiği `proto import`), `2` hata (dosya yok, hatalı argüman).
Çıktı `| head` gibi kapanan bir boruya yazılırken kesilirse hata sayılmaz.

## Mimari

```
tools/hyunasf-tools/src/
  main.rs                 komut satırı: kayıt defterinden clap komutu kurar, bağlamı çözer, komutu çalıştırır
  context.rs              ToolContext: veri yolları (DataPaths) + çıktı biçimi + çıktı hedefi (OutputSink)
  output.rs               Report trait'i (text / JSON stratejisi), OutputSink (standart çıktı / bellek), TextTable
  commands/mod.rs         ToolCommand trait'i + registry(); yeni araç = yeni modül + registry'ye bir satır
  commands/<araç>.rs      her araç (alt komutları olan araçlar klasör: commands/quest_inspect/)
  issues.rs               denetleyen komutların ortak bulgu tipi (hata/uyarı/bilgi) ve raporu
  formats/                dosya biçimi okuyucu/yazıcıları (saf, G/Ç yok): proto metni, CSV, latin1, questnpc.txt,
                          istemci paketi (eter_pack_index, compressed_object, lzo1x, tiny_encryption, crc32),
                          item_list / npc_list / race_description / sub_image, granny/ (.gr2 modeller)
  client_pack/            istemci paketleri (pack/*.nid + *.nidx): tek paket (archive) ve hepsi (collection); G/Ç burada
  client_assets/          "bu eşya / canavar hangi simgeyi, hangi modeli kullanıyor" + görsel çözme + disk önbelleği
  quest/                  quest ağacı modeli ve analizleri; quest/loader.rs tek G/Ç noktası
  localization/           istemci dillerindeki eşya / canavar adları ve eşya açıklamaları (17 dil)
  game_data/              ilişki dizini: düşürme, doğma, sandık, üretim, yükseltme, efsun, dükkan, görev eşyaları
  proto/                  proto araçlarının mantığı (listeleme, doğrulama, dışa/içe aktarma, fark); proto/loader.rs G/Ç
tests/                    gerçek veriyle entegrasyon testleri (veri yoksa sessizce geçer)
```

- `ToolCommand { name(), definition() -> clap::Command, run(arguments, context) -> CommandOutcome }`.
  Alt komutlar da aynı trait'i uygular (`quest-inspect` ve `proto` kendi alt komutlarını aynı yolla dağıtır).
- Komutlar sonucu bir `Report` yapısı olarak üretir; `--format` hangi yazıcının kullanılacağını seçer. JSON alan adları
  İngilizce ve kararlıdır, metin çıktısı Türkçedir.

## `version`

Program sürümünü ve kullanılan depo kökünü gösterir; kurulumun doğru veriyi bulduğunu kontrol etmek için.

```
$ hyunasf-tools version
hyunasf-tools 0.1.0
depo kökü: /home/.../HyunaSF (orijinal veri bulundu)
```

## `quest-inspect`

Derlenmiş quest ağacını (`data/server/locale/quest/object/`) çalıştırmadan inceler.
Başka bir quest klasörü için `--quest-dir <KLASÖR>`.

Ağacın düzeni (orijinal `qc.cc` yazar, `questnpc.cpp` okur):

```
object/state/<quest>                                   state tablosu: quest={["start"]=0,["x"]=<crc32>, yardımcı=function ... end}
object/<npc>/<olay>/<quest>.<state>                    düz script
object/<npc>/<olay>/<quest>.<state>.<n>.when|script|arg  etiketli script (chat menüsü vb.)
```

`<npc>` bir vnum (sayı) ya da `questnpc.txt`'teki bir isimdir; `notarget` hedefsiz olaylar içindir.

### `quest-inspect summary`

Quest, state tablosu, script, NPC klasörü sayıları ve olay başına script sayısı.

```
quest              : 68 (68 state tablosu, 0 başlangıç koşulu)
script dosyası     : 2891 (1487 düz, 1404 etiketli parça)
NPC klasörü        : 209 (167 vnum, 42 isimli)
questnpc.txt kaydı : 88
quest_functions    : 1014
```

### `quest-inspect quests [QUEST]`

Quest başına state'ler, state tablosundaki yardımcı fonksiyonlar ve bağlandığı `<npc>/<olay>` klasörleri.
Quest adı verilirse ayrıntılı döküm (dosya dosya):

```
$ hyunasf-tools quest-inspect quests couple_ring
quest        : couple_ring
state'ler    : start, __COMPLETE__, failure, kill, report
yardımcılar  : get_rest_count, is_completed
  394/kill [kill]
    object/394/kill/couple_ring.kill
  9006/chat [kill, report, start]
  ...
```

### `quest-inspect npcs [KLASÖR|VNUM]`

NPC klasörleri, vnum'ları (`questnpc.txt`'ten), **sunucunun klasörü yükleyip yüklemediği**, olaylar ve quest'ler.

### `quest-inspect check [--all]`

Ağacın orijinal yükleyicinin kurallarıyla tutarlılığı. Hata varsa çıkış kodu 1 (derleme/CI kapısı olarak kullanılabilir).
Kurallar C++ kaynağından alındı:

| Kural | Kaynak | Seviye |
|---|---|---|
| İsimli NPC klasörü sadece `questnpc.txt`'te varsa (veya `notarget`) yüklenir; sayısal klasörler vnum ile yüklenir | `CQuestManager::Initialize`, `RegisterNPCVnum` | hata |
| Sadece bilinen olay klasörleri açılır (`click`, `chat`, `kill`, ... 26 olay) | `m_mapEventName` (`questmanager.cpp`) | hata |
| Her scriptin quest'inin state tablosu olmalı (yoksa sunucu `assert` ile çöker) | `NPC::LoadStateScript` | hata |
| Scriptin state'i quest'in state tablosunda olmalı | `GetQuestStateIndex` | hata |
| Dosya adı `quest.state` veya `quest.state.n.when\|script\|arg` olmalı | `NPC::LoadStateScript` | hata |
| `questnpc.txt`: vnum okunamazsa dosyanın kalanı okunmaz; boş/sayısal isim atlanır; tekrarlanan isim/vnum | `CQuestManager::Initialize` | hata / uyarı |
| Etiketli girişin `.script` parçası olmalı | — | uyarı |
| Scripti olmayan `questnpc.txt` kaydı / state tablosu | — | bilgi (`--all`) |

Mevcut veride bulunan hatalar (orijinal veride de var, orijinal sunucuda da bu scriptler hiç çalışmaz). Karar
(2026-11-29): veriye dokunulmaz, orijinal davranış korunur; ilgili olaylar yazılırken gerekirse Rust'a destek eklenir
ya da veri düzeltilir.

```
hata    object/4517/attacked  'attacked' sunucunun bildiği bir olay değil
hata    object/pc             'pc' questnpc.txt'de yok ve sayı değil: sunucu bu klasörü hiç yüklemez
hata    object/pc/dead        'dead' sunucunun bildiği bir olay değil
hata    object/questscroll1   (questscroll1-4, ss_exit, ss_total_time aynı nedenle)
```

### `quest-inspect natives`

Scriptlerin çağırdığı fonksiyonlar, **kullanım sıklığına göre** sıralı; sunucuda yazılmış / eksik işaretli. Sunucu agent'ının
sıradaki native'leri seçmesi için iş listesidir.

| Seçenek | Anlamı |
|---|---|
| `--missing` | Sadece sunucuda henüz yazılmamış native'ler |
| `--category <TÜR>` | Tekrarlanabilir; varsayılan `native` + `unknown` |
| `--include-unused` | Hiç çağrılmayan native'leri de göster |
| `--limit <N>` | İlk N satır |

Nasıl çalışır:

- **Kaynaklar:** `object/**` (when/script/arg ve state tabloları), `questlib.lua`, `libraries/*.lua`. Dosyalar sunucunun
  kendi lexer'ıyla (`hyunasf_lua::tokenize`) okunur, böylece lehçe (`begin`, `!`, `!=`) iki yerde ayrışmaz; yorumlar ve metinler sayılmaz. Çağrı = `a.b.c` zinciri + `(` / metin / `{`. Metod çağrıları (`a:b()`) sayılmaz.
- **Türler** (öncelik sırasıyla):
  1. `library`: `questlib.lua` / `libraries/` içinde Lua ile tanımlı (`say_title`, `select`, ...).
  2. `standard`: Rust sunucusunun Lua'sı (`hyunasf-lua`) standart kütüphanesinde sağlıyor (`string.format`, `table.getn`, ...).
     Bu bilgi tahminle değil, gerçek çalışma zamanına sorularak bulunur.
  3. `native`: `quest_functions` listesinde; sunucunun sağlaması gerekir.
  4. `quest_local`: quest'in kendi tanımı (state tablosu yardımcıları `<quest>.<ad>` olarak da çağrılır).
  5. `unknown`: hiçbiri (çoğunlukla fonksiyon parametresi olan yerel değişkenler).
- **Takma adlar:** `questlib.lua` içindeki `setstate = q.setstate` gibi atamalar çözülür; `setstate(...)` çağrıları `q.setstate`'e sayılır.
- **"yazıldı" bilgisi:** sunucu crate'inin `hyunasf_game_service::quest::api::written_function_names()` fonksiyonundan
  gelir (boş bir Lua durumuna kayıtlı fonksiyonlar). Bu yüzden araç `hyunasf-game-service`'e bağımlıdır (tokio/sqlx'i de
  çeker; workspace bunları zaten derlediği için ek maliyet bağlama süresidir).

```
$ hyunasf-tools quest-inspect natives --missing --limit 5
quest_functions: 1014 ad, sunucunun sağlaması gereken 854 native (kalanı Lua ile tanımlı / standart), 252 tanesi
çağrılıyor; sunucuda 84 yazıldı, çağrılıp yazılmamış 183 native (1516 çağrı noktası)

#  ad             tür     durum  çağrı  dosya  quest  örnek
-  -------------  ------  -----  -----  -----  -----  ------------------------------------------------------------------
1  target.pos     native  EKSİK  226    214    2      object/notarget/letter/pony_levelup.training_valley_yellow_step3:1
2  char_log       native  EKSİK  100    64     17     object/71055/use/change_name.start:50
3  pc.warp_local  native  EKSİK  75     38     1      object/notarget/letter/pony_levelup.training_valley_red_step1:6
4  number         native  EKSİK  60     35     20     object/questscroll3/use/questscroll3.start:3
5  item_name      native  EKSİK  57     21     11     object/questscroll3/use/questscroll3.start:15
```

JSON çıktısında her satır: `name`, `category`, `written` (`true`/`false`/`null`), `calls`, `files`, `quests`, `example`;
ayrıca `totals` ve okunamayan dosyalar (`scan_failures`).

## `proto`

`item_proto.txt` / `mob_proto.txt` ve isim dosyaları (`item_names.txt`, `mob_names.txt`) için araçlar. Varsayılan klasör
`data/server/proto`; başkası için `--conf-dir <KLASÖR>`.

Dosyalar sunucunun kendi okuyucusuyla (`hyunasf_proto::csv::CsvTable`, orijinal `cCsvFile` portu) okunur, yani araç
satırları ve alanları sunucunun gördüğü gibi görür. Sütun anlamları (bayrak adları, tipler) `hyunasf-proto`
yükleyicilerinden gelir; araç ayrıca bir yazıcı taşır (`formats/proto_text.rs`): sekmeyle ayrılmış, CRLF, gerektiğinde
tırnaklı. Orijinaldeki satır sonu sekmeleri yeniden üretilmez (okuyucu onları zaten atar).

| Alt komut | Ne yapar |
|---|---|
| `list <item\|mob> [--type T] [--limit N]` | vnum, isim (isim dosyasından), özet sütunlar (item: tip/alt tip, mob: rank/tip/seviye) |
| `search <item\|mob> <ifade>` | vnum (`110050`, item aralıklarının içi de bulunur), aralık (`101-110`) ya da isim parçası (büyük/küçük harf duyarsız) |
| `show <item\|mob> <vnum>` | bir satırın bütün sütunları |
| `validate [item\|mob] [--all]` | denetim (aşağıda); hata varsa çıkış kodu 1 |
| `export <item\|mob> [--as json\|csv] [-o DOSYA]` | kayıpsız dışa aktarma |
| `import <GİRDİ.json\|csv> -o DOSYA [--kind item\|mob]` | proto metnine geri çevirir, yazdığını sunucu yükleyicisiyle denetler |
| `diff <ÖNCE> <SONRA> [--limit N]` | vnum ve sütun adına göre fark; proto metni, .json ve .csv karışık verilebilir; fark varsa çıkış kodu 1 |
| `db-diff [item\|mob]` | dosyalar ile veritabanı tabloları (aşağıda); fark varsa çıkış kodu 1 |

```
$ hyunasf-tools proto search item "sword+9" --limit 2
vnum  isim          item_type    sub_type
----  ------------  -----------  ------------
19    Sword+9       ITEM_WEAPON  WEAPON_SWORD
29    Long Sword+9  ITEM_WEAPON  WEAPON_SWORD
... 32 satır daha (--limit)
```

### `proto validate`

İki katman:
1. **Sunucunun yükleyicisi** (`load_item_proto` / `load_mob_proto`, db servisinin kullandığı): dosyayı reddederse hata;
   bulguları (bilinmeyen bayrak, `ENABLE_CHECK_SELL_PRICE` fiyat yükseltmesi, ...) satır numarasıyla. Fiyat yükseltmesi
   bilinçli sunucu davranışı olduğu için **bilgi** seviyesindedir (`--all` ile görünür).
2. **Satır denetimleri** (yükleyici ilk hatada durduğu için hepsini listeler): okunamayan vnum, tekrarlanan vnum / çakışan
   item aralığı (hata), isim dosyasında tekrarlanan / boş isim / okunamayan vnum (uyarı), isim kaydı olmayan proto satırı
   (uyarı: oyunda iç ad, item'larda Korece görünür), proto'da olmayan isim kaydı (bilgi).

Mevcut veride (orijinalde de var): `item_proto.txt` içinde **51998, 51999, 52000 iki kez** tanımlı (satır 9141-9143 ve
10883-10885); mob'larda yükleyicinin tanımadığı bayraklar (`FALL` AI bayrağı, `SUNGMAHEE` ırk bayrağı, bağışıklıkta
`NOATT*`); 7 mob'un isim kaydı yok. Özet: `3 hata, 205 uyarı, 1269 bilgi`.

### Dışa / içe aktarma biçimleri

- **JSON:** `{"kind": "item", "header": [...], "rows": [{"ITEM_VNUM~RANGE": "1", "ITEM_NAME(K)": "...", ...}]}`. Satır
  anahtarları başlık hücreleridir (boş / tekrarlanan hücreler ve başlıktan uzun satırların fazlası `COLUMN_<n>`), sütun
  sırası korunur. `jq` ile sorgulanabilir:
  `hyunasf-tools proto export mob | jq '.rows[] | select(.TYPE == "NPC") | .VNUM'`
- **CSV:** başlık satırı + satırlar, virgülle ayrılmış, gerektiğinde tırnaklı (hesap tablosu için).
- **Kayıpsızlık:** dosyalar UTF-8 değil (`ITEM_NAME(K)` EUC-KR Korece, isimler latin1). Her bayt aynı numaralı Unicode
  karaktere çevrilir (latin1): İngilizce metin normal okunur, Korece adlar bozuk görünür ama içe aktarınca bayt bayt geri
  gelir. İçe aktarmada latin1 dışı karakter (ör. `ş`) satır/sütun bilgisiyle hata verir.
- **Doğrulama:** gerçek `item_proto` ve `mob_proto` JSON ve CSV üzerinden gidip geldiğinde `diff` fark bulmaz ve sunucu
  yükleyicisi birebir aynı tabloları üretir (entegrasyon testi `tests/proto_real_data.rs`).
- **Koruma:** `import` / `export -o` `extern/legacy` altına yazmayı reddeder; çıktıyı `build/` altına yaz.

```sh
hyunasf-tools proto export item --as csv -o ../build/item_proto.csv
# ... hesap tablosunda düzenle ...
hyunasf-tools proto import ../build/item_proto.csv -o ../build/item_proto.txt
hyunasf-tools proto diff ../data/server/proto/item_proto.txt ../build/item_proto.txt
```

### `proto db-diff [item|mob]`

Dosyaları veritabanındaki `item_proto` / `mob_proto` tablolarıyla karşılaştırır; fark varsa çıkış kodu 1.

- **Bağlantı:** `tools/docker/config/db.conf` (`--db-config` ile değiştirilir) `LegacyConfig` ile okunur: `SQL_PLAYER`
  (kullanıcı, parola, veritabanı), `LOCALE` (bağlantı karakter seti), `TABLE_POSTFIX`. Config'teki host compose servis
  adıdır; araç host/port'u `127.0.0.1:3306` ile değiştirir (`--database-host`, `--database-port`). **Parola hiçbir
  çıktıda, hata mesajında yer almaz**; çıktıda sadece `kullanıcı@host:port/veritabanı` görünür.
- **Ne karşılaştırılır:** orijinal `MIRROR2DB`'nin (`MirrorItemTableIntoDB` / `MirrorMobTableIntoDB`) yazdığı sütunlar
  ve `locale_name`. Dosya tarafı sunucunun yükleyicisinden (`hyunasf-proto`) gelir. Ayna her değeri sayı olarak yazdığı için
  tablo `sütun+0` ile okunur (`SET` bit maskesi, `ENUM` 1 tabanlı sıra). Dosya değerine de MySQL'in saklama kuralı
  uygulanır: `ENUM`'a aralık dışı değer `''` (0) olur (boş mob `SIZE` = 255), `SET` tanımında olmayan bitler düşer
  (`SPAWN_ANIMATION`). `float` sütunlar küçük bir toleransla karşılaştırılır.
- **Not:** Rust db servisi protoları dosyadan yükler (`PROTO_FROM_DB` kullanılmıyor); tablolar bilgi amaçlıdır.

Mevcut durum (2026-11-29, yerel compose DB'si): tablolar dosyaların **eski bir kopyası**.
`item_proto`: 11 624 dosya satırının 9 528'i aynı; tabloda olmayan 711 vnum, dosyada olmayan 92 vnum, 1 385 farklı satır
(ör. 27987 tabloda bambaşka bir item). `mob_proto`: 2 945 satırdan 615'i farklı (en çok `dam_multiply`, altın, exp),
tabloda olmayan 214, dosyada olmayan 133 vnum.

```
$ hyunasf-tools proto db-diff mob --limit 1
veritabanı: mt2@127.0.0.1:3306/srv1_player

== mob_proto (2945 dosya satırı, 2864 tablo satırı)
tabloda olmayan vnum (214): 3421 ... (+213)
dosyada olmayan vnum (133): 4200 ... (+132)
farklı satır: 615; sütunlar: dam_multiply (436), gold_max (286), gold_min (269), exp (188), ...
```

## `pack` (istemci paketleri)

Oyun istemcisinin varlık paketlerini okur: `data/client/pack/*.nid` (dizin) +
`*.nidx` (veri). Başka klasör için `--pack-dir <KLASÖR>`. Okuyucu istemci kaynağından (`EterPack/EterPack.cpp`,
`EterPackManager.cpp`, `EterBase/lzo.cpp`, `tea.cpp`) saf Rust'a taşındı; C kütüphanesi kullanılmaz.

| Alt komut | Ne yapar |
|---|---|
| `info` | Paketler arama sırasıyla: dosya sayısı, boyut, saklama türleri |
| `list [PAKET] [--filter KALIP] [--limit N]` | Bir paketin ya da hepsinin dosyaları; `*` ve `?` kalıbı, büyük/küçük harf ayırmaz |
| `extract <YOL> -o <DOSYA> [--pack PAKET]` | Bir dosyayı çözüp diske yazar (`extern/` altına yazmayı reddeder) |
| `model <YOL>` | Bir `.gr2` modelini okur: mesh'ler, köşe / üçgen sayıları, dokular (doku eksikse çıkış kodu 1) |
| `strip-missing-objects -o <KLASÖR> [--except-pack PAKET]` | Haritaların `areadata.txt` dosyalarını, modeli / ağacı hiçbir pakette olmayan yerleşimler çıkarılmış olarak paket düzeninde yazar (yalnız değişenler); harita başına sayılar ve eksik dosya listesi. `tools/install-client-map-pack.sh` bununla `hyunasf_maps` paketini kurar (`docs/client/phase4-wine-client.md`, "Harita paketi") |
| `split -o <KLASÖR> [--part-size-mb MB]` | Paketleri depoda tutulan biçimde yazar: `Index`, listelenen her paketin `.nid` dosyası ve veri dosyası; 48 MiB'ı (ya da verilen boyutu) aşan `.nidx` dosyaları `.nidx.part000`, `.part001`, ... parçalarına bölünür. Hedef klasör boş olmalıdır. Client ve araçlar parçaları doğrudan okur (`docs/setup/extern.md`, "Oyun verisi") |

```
$ hyunasf-tools pack info
paket         : 33
dosya         : 125010 (122458 farklı yol)
veri          : 4,9 GB
$ hyunasf-tools pack list icon --filter "*.tga" --limit 3
$ hyunasf-tools pack extract icon/item/00010.tga -o ../build/tmp/00010.tga
$ hyunasf-tools pack model "d:/ymir work/monster/wolf/wolf.gr2"
```

### Paket biçimi

- **`Index`**: ilk satır `PACK` / `FILE`, sonra (klasör öneki, paket adı) satır çiftleri. Listedeki sıra önceliktir:
  aynı yol birden çok pakette varsa **listede önce gelen paket kazanır** (yama paketleri bu yüzden en üstte).
- **Dizin (`.nid`)**: `MCOZ` kabı içinde şifreli + sıkıştırılmış `EPKD` tablosu (sürüm 2). Kayıt 192 bayt: kimlik, dosya
  adı (161 bayt, küçük harf, `/` ayraçlı), ad CRC'si, ayrılan / saklanan boyut, veri CRC'si, veri konumu, saklama türü.
- **Veri (`.nidx`)**: her dosya kendi konumunda; saklama türü 0 düz, 1 `MCOZ` (LZO1X), 2 `MCOZ` + şifre (XTEA benzeri
  blok şifre, 32 tur) + CRC-32 denetimi. Buradaki 33 paketin 125 010 dosyasının tamamı tür 2'dir. Tür 3-5 (Panama,
  HybridCrypt; anahtarı sunucudan gelir) okunmaz ve bu pakette yoktur.
- **`MCOZ` kabı**: imza, şifreli boyut, sıkıştırılmış boyut, gerçek boyut; ardından (şifreliyse blok şifreyle) imza +
  LZO1X akışı. İçteki imza yanlış anahtarı ele verir.
- Yollar küçük harfe çevrilmiş saklanır (`force_filename_lowercase`); arama büyük/küçük harf ve `\` / `/` ayırmaz.
- Anahtarlar tek modülde durur (`client_pack/keys.rs`); hiçbir çıktıya, günlüğe ya da belgeye yazılmaz.
- Paketler tembel açılır: başlangıçta sadece `Index` okunur, bir paketin dizini ilk kullanımda, bütün dizinler ilk yol
  aramasında (paralel) okunur; veri dosyalarından sadece istenen dosyanın baytları okunur.

### Varlık tabloları (eşya / canavar -> simge / model)

| Dosya (root paketi) | Biçim | İstemcideki karşılığı | Okuyucu |
|---|---|---|---|
| `item_list.txt` | `vnum  TÜR  simge_yolu  [model_yolu]` (sekmeli; 3 ya da 4 alan) | `CItemManager::LoadItemList` (`ENABLE_LOAD_ITEM_LIST_FROM_ROOT`) | `formats/item_list.rs` (okuyucu `hyunasf-assets`'te: `formats/character/item_list.rs`) |
| `npclist.txt` | `vnum  ırk_adı` ve `0  ırk_adı  kaynak_klasör` | `CPythonLoading::__LoadNPCList` | `formats/npc_list.rs` |
| `<klasör>/<ırk>.msm` | `BaseModelFileName "....gr2"` | `CRaceData::LoadRaceData` | `formats/race_description.rs` |
| `*.sub` | başka bir görselin dikdörtgeni | `CGraphicSubImage::OnLoad` | `formats/sub_image.rs` |

Canavar modeli şöyle bulunur: `npclist.txt` vnum'u ırk adına çevirir; ırkın `.msm` dosyası `d:/ymir work/` altındaki
`monster`, `monster2`, `npc`, `npc2`, `npc_pet`, `npc_mount`, `guild` klasörlerinde (ve sezon klasörlerinde `shape.msm`
olarak) aranır; içindeki `BaseModelFileName` modeldir. İstemcide canavar portresi / simgesi yoktur (`mobtarget` paketi
sadece arayüz parçaları içerir), bu yüzden arayüz canavarlarda simge yerine amblem gösterir.

Görseller (`client_assets/decoded_image.rs`): TGA, DDS (DXT1/3/5), PNG, JPEG, BMP; saf Rust `image` crate'i. Çözülen
görseller `build/cache/hyunasf-toolkit/images/` altında saklanır (anahtar: paket adı + yol + veri CRC'si; paket
değişince kayıt kendiliğinden geçersiz kalır). Mevcut veride eşya listesindeki 4 280 farklı simgeden 20'si paketlerde
yok (ör. `icon/item/31021.tga`); gerisi çözülüyor.

### 3D modeller (`.gr2`)

`formats/granny/` Granny dosyalarını `granny2.dll` olmadan okur: `container.rs` (başlık, bölüm tablosu, işaretçi
düzeltmeleri), `oodle1.rs` + `bitknit.rs` (bölüm sıkıştırması), `object_tree.rs` (dosyadaki tür tanımlarıyla isimden alan
okuma), `model.rs` (mesh'ler: konum, normal, doku koordinatı, üçgenler, malzemenin doku dosyası; iskelet: kemik hiyerarşisi
ve bind pozu), `animation.rs` (iskelet animasyonu: iz grupları, kemik izleri, eğriler, t anında örnekleme). Ayrıntı ve
API: `docs/client/formats.md` "Granny: BitKnit + animasyon".

- **Okunan:** dosya sürümü 6 (Granny 2.4, oyunun özgün dosyaları) ve 7 (Granny 2.9+), little endian, 32 ve 64 bit;
  sıkıştırmasız, Oodle1 ve BitKnit 2 bölümler (BitKnit bölümlerinin sıkıştırılmış işaretçi tabloları dahil); sabit
  (rigid) ve iskeletli (skinned) mesh'ler; animasyonların oyunda geçen 18 eğri biçiminin hepsi. Bütün mesh'ler (sabit ve
  iskeletli) dosyada model uzayında, bind pozunda durur ve olduğu gibi kullanılır; kemik bağları ve köşe ağırlıkları da
  okunur (bkz. `docs/client/render.md` "İskelet animasyonu").
- **Durum:** paketlerdeki 17 664 `.gr2` dosyasından 17 415'i okunuyor. Okunamayan 249 dosya bozuk veri: 248'i
  `property/n/obj/snow.m/*` (metin kipinde aktarılmış, `\n` → `\r\n`), 1'i tamamen sıfır.
- **Okunmayan:** big endian dosyalar, morph hedefleri, kök hareketi / skaler / metin izleri, saydamlık / alfa kesme
  (dokunun alfa kanalı çoğu modelde parlaklık haritası olduğu için yok sayılır). Eğriler düğümler arası doğrusal
  örneklenir (Granny'nin B-spline hesabı değil; bkz. `docs/client/formats.md` karar notu).
- Oodle1 çözücüsü libopengrn'deki (MPL-2.0), BitKnit çözücüsü pybg3'teki (MIT) açık yeniden yazımın Rust portudur;
  nicemlenmiş eğri biçimleri LSLib'i (MIT) izler. Kaynaklar modül başlıklarında belirtilir.
- `cargo run -p hyunasf-tools --example granny_tree -- "<yol>" [derinlik]` bir modelin nesne ağacını döker (geliştirici
  yardımcısı).
- `cargo run --release -p hyunasf-tools --example granny_scan [-- --list]` bütün paketlerdeki `.gr2` dosyalarını okur:
  okunamayanlar (hata türüne göre), sıkıştırma ve eğri biçimi sayıları, animasyon örneklerinin tutarlılığı (≈1 dk).

## `uiscript` dökümü (arayüz yerleşimleri)

`tools/client-ui/dump-uiscript.py`: orijinal client'ın arayüz yerleşim betiklerini (`uiscript/*.py`,
`locale/common/ui/*.py`, `locale/<dil>/ui/*.py`) gerçek Python ile bir kez değerlendirip dosya başına nötr bir JSON
yazar. Rust client'ın klasik teması bu dökümden üretilecek (`docs/client/ui.md`, T1 / T2). Python betiğidir çünkü
kaynak dosyalar veri değil Python kodudur; paketleri `hyunasf-tools pack` ile okur.

```sh
tools/client-ui/dump-uiscript.py                                   # hepsi -> build/uiscript-dump
tools/client-ui/dump-uiscript.py --output build/baska-klasor
tools/client-ui/dump-uiscript.py --include "uiscript/inventory*.py"
tools/client-ui/dump-uiscript.py --define app.ENABLE_WOLFMAN_CHARACTER=0 --define SCREEN_WIDTH=800
python3 -I tools/client-ui/test_dump_uiscript.py                   # testler
```

| Seçenek | Ne yapar |
|---|---|
| `--output KLASÖR` | Çıktı klasörü (varsayılan `build/uiscript-dump`; `extern/` altı olamaz) |
| `--include KALIP` | Paket yolu kalıbı, birden çok verilebilir |
| `--locale DİL` | Dil klasörü (varsayılan `tr`) |
| `--define AD=DEĞER` | Koşullarda kullanılacak bilinen değer; dökümdeki ifadeler yine sembolik kalır |
| `--no-client-source` | Bayrakları client kaynağından okuma, bütün sembolik koşulları doğru say |
| `--source-dir KLASÖR` | Paket yerine önceden çıkarılmış dosyalar |
| `--keep-sources KLASÖR` | Paketten çıkarılan betikleri sakla |

Çıktı: `uiscript/x.py` -> `<çıktı>/x.json`, diğer klasörler kendi yollarıyla (`<çıktı>/locale/common/ui/x.json`);
`_report.md` (insan için özet: hatalar, `type` sayımları, semboller, dallar, eksik locale anahtarları) ve
`_index.json` (aynı bilgi makine için).

```json
"x": {"expression": "SCREEN_WIDTH - 176 - 200", "operator": "-", "operands": [...],
      "linear": {"terms": {"SCREEN_WIDTH": 1}, "constant": -376}},
"text": {"locale": "INVENTORY_PAGE_BUTTON_TOOLTIP_2", "module": "uiScriptLocale"},
"slot": [{"index": {"symbol": "item.EQUIPMENT_BODY"}, "x": 39, "y": 37, "width": 32, "height": 64}]
```

Kurallar ve ayrıntılar (bayrakların nereden okunduğu, varsayımlar, Python 2 farkları):
`docs/progress/agent-notes/ui-uiscript-dump.md`.

## Klasik tema üretimi (`uiscript` dökümü -> `.ui` + `.css`)

`tools/client-ui/generate-classic-theme.py`: `dump-uiscript.py` dökümündeki her ekranı Rust client'ın tema biçimine
(`docs/client/ui.md`) çevirir: ekran başına yapı (`<ekran>.ui`) + stil (`<ekran>.css`), tema başına bir ortak stil
dosyası (`common.css`). Kaynak `uiscript/` ve `locale/common/ui/` dökümleridir (aynı adlı ekranda ikincisi geçerli).
Çıktı incelenmek üzere `build/classic-theme/` altına yazılır; oyunun kullandığı `src/client/app/themes/` klasörüne araç
dokunmaz.

```sh
# gerekirse önce: tools/client-ui/dump-uiscript.py  ve  (src/ içinde) cargo build --release -p hyunasf-tools
tools/client-ui/generate-classic-theme.py                       # hepsi -> build/classic-theme
tools/client-ui/generate-classic-theme.py --include "inventory*"
tools/client-ui/generate-classic-theme.py --verify              # her ekranı interface_viewer ile de çizer
python3 -I tools/client-ui/test_generate_classic_theme.py       # testler (55)
```

| Seçenek | Anlamı |
|---|---|
| `--dump KLASÖR` | Döküm klasörü (varsayılan `build/uiscript-dump`) |
| `--output KLASÖR` | Tema dosyalarının klasörü (varsayılan `build/classic-theme`) |
| `--include KALIP` | Yalnız adı (döküm adı ya da ad tablosundaki dosya adı) kalıba uyan ekranları yazar (`"inventory*"`); yinelenebilir. Rapor yalnız bu ekranları anlatır. `common.css` yine bütün ekranlardan üretilir |
| `--names DOSYA` | Ad tablosu (varsayılan `tools/client-ui/classic-theme-names.json`) |
| `--verify` | Her ekranı `interface_viewer` ile 1024 x 768 yüzeye çizer (`common.css` ile birlikte); sonucu (temiz / uyarılı / ayrışmadı) ve uyarıların üreticinin bulamadığı resimlerle karşılaştırmasını rapora yazar |
| `--viewer DOSYA` | `interface_viewer` ikilisi (varsayılan `build/release/interface_viewer`) |
| `--preview KLASÖR` | `--verify` çizimlerinin klasörü (varsayılan `build/classic-theme-preview`) |
| `--tools-binary DOSYA`, `--pack-dir KLASÖR` | Resim boylarını paketlerden okumak için `hyunasf-tools` ve paket klasörü |
| `--picture-cache DOSYA` | Okunan resim boylarının saklandığı dosya (varsayılan `build/classic-theme-picture-sizes.json`) |

Çıktı: `common.css`, ekran başına `<ekran>.ui` + `<ekran>.css` ve `_report.md` (sayılar, yardımcı parça sayıları,
doğrulama sonucu, ortak dosyaya taşınan düğme görünümleri ve sınıf adı çakışmaları, ad tablosunun yaptıkları, biçimin
karşılayamadığı türler ve özellikler, yok sayılan anahtarlar, yaklaşık yazılan konumlar, bulunamayan resimler, kimlik
çakışmaları). Tam koşu (`--include` olmadan), çıktı klasöründe önceki koşudan kalan ve bu koşuda yazılmayan
**üretilmiş** dosyaları siler (ilk satırında `ÜRETİLMİŞ DOSYA` yazanlar; elle yazılmış dosyaya dokunmaz). İlk koşu
yaklaşık 10 saniye sürer (resim boyları paketlerden okunur), sonrakiler 1 saniyenin altında.

**Ortak stil dosyası (`common.css`).** Görüntüleyici ve oyun onu her ekranın stil dosyasından önce yükler. İçinde:
`* { position: absolute; }`, hazır parçaların kuralları (tahta, başlık çubuğu, kapatma düğmesi, ince tahtalar, slot
çubuğu, ölçer, kaydırma çubuğu, düğme yazısı, `text`, `slot`, `tooltip`; en az bir ekranın kullandıkları), temadaki
slotların olağan boyu ve **aynı sınıf adı + aynı resimlerle birden çok ekranda geçen** düğme görünümleri. Bir düğme
görünümü tek ekranda geçiyorsa o ekranın dosyasında kalır. Aynı sınıf adı farklı resimlerle iki ekranda geçiyorsa
çakışmadır: kurallar ekranların dosyasında kalır ve raporda listelenir. Sınıf adı ilk resmin dosya adından gelir;
seçilebilen düğmelerin (`radio_button`, `toggle_button`) görünümü `-selectable` eki alır.

**Ad tablosu (`tools/client-ui/classic-theme-names.json`).** Kimlikler ekran mantığı ile temalar arasındaki
sözleşmedir (`docs/client/ui.md`, "Kimlik sözleşmesi"); tablo elle düzenlenir, üretim yinelenebilir kalır.

```json
{
  "screens": {
    "inventorywindow": {
      "screen": "inventory",
      "identifiers": { "inventory-window": "inventory", "equipment-slot-4": "weapon", "item-slot": "bag" },
      "additional_parts": [ { "parent": "bag", "kind": "tooltip", "identifier": "bag-tooltip" } ]
    }
  }
}
```

| Alan | Anlamı |
|---|---|
| anahtar (`inventorywindow`) | Dökümdeki ekran adı |
| `screen` | Dosya adı (`inventory.ui`, `inventory.css`); yoksa döküm adı. `common` olamaz |
| `identifiers` | Üretilen kimlik -> yeni kimlik. Tabloda olmayan her kimlik üreticinin kuralıyla kalır |
| `additional_parts` | Betikte olmayan, ekran mantığının istediği parçalar: `parent` (yeni adıyla üst parça), `kind`, isteğe bağlı `identifier`, `classes`, `text`. Üst parçanın son alt parçası olarak eklenir |
| `centered` | `true`: pencere betikteki konumu yerine ekranın ortasında açılır (orijinalde pencerenin Python sınıfı `SetCenterPosition` çağırır, döküm bunu görmez); eni ve boyu sabit olmalı. Soru / bilgi pencereleri böyledir |

Üretim şu durumlarda hata verir ve hiçbir dosya yazmaz: tablodaki ekran dökümde yok, tablodaki kaynak kimlik ekranda
yok, yeni ad başka bir kimlikle çakışıyor, iki ekran aynı dosya adına düşüyor, ek parçanın üst parçası yok ya da
kimliği zaten var, bilinmeyen anahtar / geçersiz ad.

```
window#inventory {
    panel#board.board {
        panel#title-bar.title-bar {
            button#close.close-button { tooltip "@UI_CLOSE" }
            text#title "@INVENTORY_TITLE"
        }
        slots#bag {
            tooltip#bag-tooltip
        }
    }
}
```

```css
/* inventory.css; tahta, başlık çubuğu, slot boyu: common.css */
#inventory, #board, #title-bar { drag: window; }
#inventory { right: 0; bottom: 37; width: 176; height: 565; }
#title { left: 77; top: 3; width: 0; text-align: center; }
#bag { left: 8; top: 246; columns: 5; rows: 9; cell-size: 32; image: "d:/ymir work/ui/public/Slot_Base.sub"; image-fit: tile; }
```

Çeviri kuralları (tür eşlemesi, kimlik kuralı, konum ve hizalama), sayılar, sayfa parçaları tablosu ve varsayımlar:
`docs/progress/agent-notes/ui-classic-theme.md`.

## `game-data` (ilişki dizini)

"Bu eşya nereden gelir, nerede kullanılır; bu canavar ne düşürür, nerede doğar" sorularının cevabı. Kütüphane modülü
`game_data/`; ToolKit'in ayrıntı sayfaları ve filtreleri de aynı dizini kullanır.

| Alt komut | Ne yapar |
|---|---|
| `summary` | Kaynak başına kayıt sayıları, okunamayan dosyalar, veritabanı durumu |
| `item <vnum>` | Düşüren canavarlar (şansla), içinde bulunduğu / açtığı gruplar, üretim tarifleri, görevler, satan NPC'ler, yükseltme zinciri, olası efsunlar |
| `mob <vnum>` | Düşürdükleri (şansla), doğduğu haritalar, bağlı görevler, sattıkları |

`--no-database` veritabanına bağlanmaz. Veritabanı yanıt vermezse komut yine başarılıdır ve tek satır not düşer
("Veritabanına ulaşılamadı; yükseltme ve efsun bilgisi gösterilemiyor").

**Anlamın kaynağı.** Orijinal C++ sunucusu okunmaz; anlam yalnızca Rust sunucusundan ve veritabanından alınır:

| İlişki | Veri | Anlamı tanımlayan | Gösterim |
|---|---|---|---|
| Canavar düşürmeleri | `mob_drop_item.txt`, `etc_drop_item.txt` | `hyunasf_game_service::drop_tables` (`DropTables::parse`, `roll_items`) | öldürme başına yüzde |
| Doğma, gruplar | `map/<harita>/{regen,npc,boss,stone}.txt`, `group.txt`, `group_group.txt`, `map/index` | `spawn_rules::parse_spawn_file`, `MobGroups`, `spawn_planner::plan_rule_instance` | kesin / olası adet, yeniden doğma süresi |
| Görev eşyaları | `quest/object/**` | scriptler (`hyunasf_lua::tokenize`): `give_item(2)`, `count_item`, `remove_item` çağrılarının sabit ilk argümanı; `<vnum>/<olay>/` klasörleri | görev adı |
| Yükseltme | `refine_proto` + item_proto'nun `REFINE` / yükseltilmiş vnum sütunları | `src/db/src/repository/boot.rs::load_refine_table` | zincir, Yang, malzemeler; `prob` tablo değeri |
| Efsunlar | `item_attr`, `item_attr_rare` | `boot.rs::load_item_attr_table` / `load_item_rare_table` | seviye değerleri; `prob` tablo değeri |
| Dükkanlar | `shop`, `shop_item` | `boot.rs::load_shop_table`; fiyat `hyunasf_game_service::shop` (eşyanın `GOLD` sütunu x adet) | satan NPC ve fiyat |
| Sandık, üretim, karışım, balık | `special_item_group.txt`, `cube.txt`, `blend.txt`, `fishing.txt` | **yok** (Rust sunucusu bu dosyaları henüz okumuyor) | sayılar yorumlanmadan, "dosyadaki değer" olarak |

Düşürme şansı (`game_data/drops.rs`; öldüren canavarla aynı seviyedeyken seviye farkı çarpanı %100'dür):

- `drop` grubu: her satır ayrı zar; şans = dosyadaki sayı x 10 000 / 4 000 000 (dosyada 100 yazan satır %25'tir).
- `limit` grubu: yalnızca `level_limit` ve üstü seviyedeki öldürene; şans = sayı x 10 000 / 1 000 000, seviye çarpanı yok.
- `kill` grubu: öldürme başına `40 000 / kill_drop` bir `drop` satırı gibi atılır, tutarsa satırlardan biri payına göre seçilir.
- `etc_drop_item.txt`: canavarın `DROP_ITEM` sütunundaki eşya, dosyadaki şansla, `drop` satırı gibi.

`DropTables` gruplarını dışarı açmadığı için araç aynı dosyaları sunucunun blok okuyucusuyla (`text_blocks::blocks`)
okur; bir birim testi sunucunun kendi `roll_items` zarlarını 200 000 kez atıp yüzdelerin tuttuğunu doğrular. Sunucudan
istenenler `docs/progress/tools-requests.md` dosyasındadır (sandık / cube / blend / fishing okuyucuları, `DropTables`
erişimi, yükseltme ve efsun kuralları).

Henüz Rust'ta tanımlı olmayanlar: `refine_proto.prob` ve `item_attr.prob` yorumlanmaz; bir eşyanın efsun kümesi giyim
bayrağının adından çıkarılır (`WEAR_BODY` -> `body` sütunu). Sandık ile içeriği arasındaki bağ veriden okunur: grubun
`Vnum` değeri bir eşya numarasıysa o eşya sandıktır.

Mevcut veri: 4 125 düşürme satırı (388 canavar), 94 haritada 615 canavar, 281 grup, 51 tarif, 7 karışım, 38 balık
satırı; veritabanında 405 yükseltme tarifi, 53 + 20 efsun satırı, 333 dükkan satışı. Dizin debug derlemede ≈0,4 saniyede
kurulur.

### Diller (`localization/`)

İstemci paketlerindeki `locale/<kod>/item_proto`, `mob_proto` (yoksa `_gf` türevi) ve `itemdesc.txt` okunur
(`formats/client_proto.rs` [okuyucu `hyunasf-assets`'te: `formats/client_proto.rs`], `formats/item_description.rs`, `formats/code_page.rs`). 17 dilin tamamı çözülür:

| Kod sayfası | Diller |
|---|---|
| windows-1254 | `tr` |
| windows-1252 | `en`, `de`, `fr`, `es`, `it`, `pt`, `br`, `nl`, `dk` |
| windows-1250 | `pl`, `cz`, `hu`, `ro` |
| windows-1251 | `ru` |
| windows-1253 | `gr` |
| windows-1256 | `ae` |

Tablolardaki ad alanı 24 bayttır; alanı dolduran bir ad `itemdesc.txt` içindeki daha uzun yazımın başıysa uzun yazım
kullanılır. Gösterilen ad sırası: tercih edilen dil, İngilizce, sunucunun isim dosyası, iç ad. Tablo anahtarları
`client_pack/keys.rs` içinde kalır, hiçbir çıktıya yazılmaz.

## HyunaSF ToolKit (arayüz)

`hyunasf-toolkit`, sunucu verilerine son kullanıcı gözüyle bakan masaüstü uygulamasıdır: eşya ve canavar galerileri
(simgeler ve 3D modellerle), görevler, tek tıkla veri denetimi; ayrıca komut satırı araçlarının tamamı "Gelişmiş"
sayfasında. Kaynak: `tools/hyunasf-toolkit/` (workspace üyesi). Sadece Rust: `eframe`/`egui` (glow çizici, Wayland +
X11); pencere sistemi kütüphaneleri çalışma anında yüklenir, derlemede C derlenmez
(`CC=/bin/false CXX=/bin/false cargo check -p hyunasf-toolkit` başarılıdır).

```sh
cd src
cargo build --release -p hyunasf-toolkit
../build/release/hyunasf-toolkit
```

Pencerenin uygulama kimliği (Wayland `app_id` / X11 sınıfı) `hyunasf-toolkit`'tir; simge
`tools/hyunasf-toolkit/assets/hyunasf-toolkit.svg`. Yazı tipi Inter'dir (SIL OFL, `assets/fonts/`), programa gömülüdür.

### Sayfalar

| Sayfa | İçerik |
|---|---|
| **Ana sayfa** | Eşya / canavar / görev sayıları ve veri sağlığı kutuları (yeşil / sarı / kırmızı), eşya ve canavarlarda hızlı arama, son bakılanlar |
| **Eşyalar** | Simgeli galeri (≈11 600 eşya; sadece ekrandaki kartlar çizilir), isim / numara araması, tür ve alt tür süzgeçleri, sıralama. Karta tıklayınca ayrıntı: büyük simge, okunur özellikler (saldırı değeri, gereken seviye, fiyat, bonuslar, kullanabilen sınıflar, yükseltme zinciri), katlanır **Teknik ayrıntılar** (ham sütunlar) ve modeli varsa **3D modeli göster** |
| **Canavarlar** | Aynı düzen: tür ve güç (rank) süzgeçleri; ayrıntıda can, hasar, tecrübe, Yang, özellik rozetleri, 3D model |
| **Görevler** | Her görev için adımlar, ilgili karakterler (canavar sayfasına bağlantı), tetikleyiciler; üstte "görevlerin ihtiyaç duyduğu sunucu işlevleri" ilerleme çubuğu ve eksik işlevler |
| **Denetimler** | **Verileri denetle**: `proto validate` ve `quest-inspect check` ile aynı denetimler; alan başına durum, hata / uyarı / not sayıları, aynı şeyi söyleyen bulgular gruplanmış, ayrıntılar açılır |
| **Gelişmiş** | Otomatik üretilen komut çalıştırıcı (aşağıda) |

**Ayrıntı sayfaları** iki sekmelidir: *Genel* ve *Çeviriler* (17 dildeki ad, her biri kopyalanabilir). Genel sekmesi
ilişki dizinini gösterir; eşya ya da canavar adı geçen her satır o kaydın sayfasını açar:

- Eşya: **Sandık içeriği** (simge ızgarası; adet ve dosyadaki değer), **Nereden elde edilir** (düşüren canavarlar şans ve
  "yaklaşık N öldürmede bir" ile, Boss rozeti; sandıklar; üretim tarifleri; satan NPC'ler ve fiyat; görev ödülleri; balık),
  **Nerede kullanılır** (yükseltme / üretim malzemesi, görevler, karışım), **Yükseltme zinciri** (+0'dan sona yatay
  adımlar: Yang, `prob`, malzemeler), **Alabileceği efsunlar** (Türkçe adlar, 1-5. seviye değerleri, nadir efsunlar ayrı).
- Canavar: **Düşürdükleri**, **Doğduğu haritalar** (adet, yeniden doğma süresi), **Sattıkları**, **İlgili görevler**.

Veritabanı yanıt vermezse yükseltme / efsun / dükkan bölümleri sakin bir not ve **Yeniden dene** düğmesi gösterir;
uygulamanın geri kalanı çalışır.

**Filtreler.** Eşyalar ve Canavarlar sayfalarında galerinin solunda bir filtre paneli vardır (dar pencerede "Filtreler"
düğmesiyle açılan pencere olur). Bölümler katlanır; etkin bölümün başlığında nokta görünür.

| Sayfa | Bölümler |
|---|---|
| Eşyalar | Karakter sınıfı (onay kutuları + üç durumlu "Tümü"), Gereken seviye, Dükkan fiyatı, Satış değeri (çift tutamaçlı aralık kaydırıcıları + sayı alanları), Tür (onay kutusu ağacı: Silah → Kılıç, Hançer, ...; sayılarla, arama kutulu), Özellikler (Hepsi / Evet / Hayır: görev eşyası, canavardan düşebilir, sandıktan çıkar, üretilebilir, satılabilir, takas edilebilir, yükseltilebilir) |
| Canavarlar | Tür, Güç sınıfı (+ Boss), Seviye, Can, Tecrübe, Saldırgan, Irk, Doğduğu harita (aramalı liste) |

Galerinin üstünde sonuç sayısı, etkin filtrelerin düz yazı özeti, sıralama ve tek bir **Filtreleri temizle** düğmesi
bulunur. Filtreler ve panelin açık olması ayar dosyasında saklanır. Mantık saftır (`catalog/filters.rs`): sonuçlar
yalnızca filtre, arama ya da veri değişince yeniden hesaplanır.

**Arama ve gezinme.** Arama Türkçe harfleri ayırmaz ("kilic" → "Kılıç") ve bütün dillerdeki adlarda arar. `Ctrl+K` her
yerde arama penceresini açar (eşya, canavar, görev; ↑ ↓ ve Enter). `Alt+←` / `Alt+→` ve farenin yan düğmeleri geri /
ileri gider; sol menünün üstünde aynı düğmeler vardır. Açılan pencereler `Esc` ile, × ile ya da karartılmış arka plana
tıklanarak kapanır. Tıklanabilen her şeyin üzerine gelme, basılı, klavye odağı (Tab; Enter / boşluk) ve devre dışı
görünümü tek yerden gelir (`ui/widgets.rs`: `Interaction`).

Sol menü simge + etiketlidir ve daraltılabilir; açık sayfanın simgesine tekrar tıklamak ayrıntıdan galeriye döner.
Veriler açılışta arka planda yüklenir (ilk kare hemen gelir, sayfalar yüklenene kadar iskelet gösterir). Dostça
sayfalar veriyi `hyunasf-tools` kütüphanesinden doğrudan okur (`proto`, `quest`, `client_assets` modülleri).

Kod düzeni: saf mantık `src/catalog/` (kayıtlar, Türkçe etiketler, arama / sıralama, `filters` filtre modeli,
`localized` dil uygulama, `relations` şans / fiyat metinleri, görev özeti, denetim özeti), `src/gallery_layout.rs`
(sanal ızgara hesabı), `src/navigation_history.rs` (geri / ileri), `src/orbit_camera.rs` (kamera matrisleri); çizen her
şey `src/client/ui/` (`theme`, `widgets`, `icons`, `navigation`, `filter_panel`, `relations`, `translations`,
`search_palette`, `pages/*`, `asset_service`, `model_viewer`).

### Simgeler ve 3D görüntüleyici

- Simgeler istemci paketlerinden iş parçacıklarında okunur ve çözülür, sonra doku olarak yüklenir; çözülmüş hali
  `build/cache/hyunasf-toolkit/images/` altında saklandığı için galeri sonraki açılışlarda daha hızlı dolar.
  Paket klasörü yoksa uygulama yine çalışır, simge ve model yerine bilgi notu gösterir.
- **3D modeli göster**, modeli dokularıyla bir pencerede açar: sürükleyerek döndürme, tekerlekle yakınlaştırma, çift
  tıklama ya da "Görünümü sıfırla" ile başa dönme, `Esc` ile kapatma. Çizim egui'nin OpenGL bağlamında yapılır
  (`egui_glow` çizim geri çağrısı, derinlik tamponu, kameraya bağlı stüdyo ışığı). Desteklenen / desteklenmeyen model
  türleri için yukarıdaki "3D modeller" bölümüne bak; okunamayan modelde pencere nedenini yazar.

### Gelişmiş: komutlar kendiliğinden görünür

Bu sayfada hiçbir komutun adı yazılı değildir. Açılışta `hyunasf_tools::commands::registry()` ve `build_command_line`
ile kurulan clap tanımı okunur:

- alt komutlar soldaki ağacı oluşturur (gruplar katlanır başlık, çalışan komutlar seçilebilir satır);
- her argüman forma bir alan olur: bayrak (`ArgAction::SetTrue`) onay kutusu, sabit değerli argüman (`value_parser([...])`)
  açılır liste, tekrarlanabilir sabit değerli argüman (`ArgAction::Append`) onay kutuları, diğerleri metin alanı;
  zorunlu alanlar `*` ile işaretlenir, varsayılan değerler dolu gelir, `help` / `about` / `after_help` metinleri gösterilir;
- üst komutların global argümanları (`--conf-dir`, `--quest-dir`, `--pack-dir`) alt komutların formunda da yer alır.
  `--format` ve `--repository` forma konmaz: çıktı iki biçimde birden alınır, depo kökü Ayarlar'dan gelir.

Yani `registry()`'ye eklenen yeni bir `ToolCommand`, arayüz yeniden derlenince (`cargo build --release -p hyunasf-toolkit`)
kod değişikliği olmadan görünür (`pack` komutları böyle geldi). Formun altında aynı işi yapan komut satırı da yazar.

Komut, kütüphane üzerinden aynı süreçte ve arka plan iş parçacığında çalışır (`Ctrl+Enter` ya da metin alanında
`Enter`). Çıktı `OutputSink::Memory` ile yakalanır; tek çalıştırmada hem metin hem JSON alınır.

- Durum satırı: başarılı (çıkış kodu 0) / sorun bulundu (1) / hata (2, nedenleriyle birlikte) ve süre.
- **Sonuç** sekmesi JSON'u biçimine göre çizer: tekil değerler anahtar / değer listesi, nesne dizileri tablo (başlığa
  tıklayınca sıralama, süzme kutusu, satıra tıklayınca satırın ayrıntısı), iç içe nesneler katlanır bölümler.
- **Metin** sekmesi komut satırı programının metin çıktısıdır; **JSON** sekmesi ham JSON. İkisi de panoya kopyalanabilir.
- `severity` sütunu renklendirilir; tablonun sütunlarından kardeş `show` komutunun argümanları doldurulabiliyorsa
  ilgili sütun bağlantı olur (`proto list` içinde vnum'a tıklamak `proto show`'u açıp çalıştırır).

### Ayarlar

Sol alttaki **Ayarlar**: tercih edilen dil (varsayılan Türkçe; eşya ve canavar adları ile eşya açıklamaları bu dilde
gösterilir, değişiklik anında uygulanır), depo kökü (boşsa komut satırı programı gibi bulunulan klasörden yukarı doğru aranır, bulunamazsa
derlemedeki depo kullanılır; değişince veriler yeniden yüklenir), tema (Koyu / Açık / Sistem; masaüstü açıkça açık tema
istemedikçe koyu), hatırlanan argümanlar. Ayarlar, son açık sayfa, menünün daraltılmış olması, son bakılanlar ve her
komutun son argümanları `$XDG_CONFIG_HOME/hyunasf-toolkit/settings.json` dosyasında (yoksa
`~/.config/hyunasf-toolkit/settings.json`) saklanır. Adı parola / token olan argümanlar ekranda gizlenir ve dosyaya
yazılmaz; `db-diff` parolayı zaten `db.conf`'tan okur ve hiçbir çıktıda göstermez.

Duman testi için ortam değişkenleri:

| Değişken | Etkisi |
|---|---|
| `HYUNASF_TOOLKIT_START_PAGE` | Açılış sayfası: `home`, `items`, `mobs`, `quests`, `checks` (denetimi de başlatır), `advanced`, `item:<vnum>`, `mob:<vnum>`, `model:item:<vnum>`, `model:mob:<vnum>` |
| `HYUNASF_TOOLKIT_START_TAB` | Ayrıntı sayfasının açılış sekmesi (0 = Genel, 1 = Çeviriler) |
| `HYUNASF_TOOLKIT_OPEN_SETTINGS=1` / `HYUNASF_TOOLKIT_OPEN_SEARCH=1` | Açılışta Ayarlar / arama penceresi açık gelir |
| `HYUNASF_TOOLKIT_RUN_AT_START=1` | Gelişmiş sayfasındaki son komutu hatırlanan argümanlarıyla hemen çalıştırır |
| `HYUNASF_TOOLKIT_APP_ID` | Uygulama kimliğini değiştirir (test örneğini pencere kurallarıyla ayrı bir çalışma alanına almak için) |
| `XDG_CONFIG_HOME` | Geçici bir klasör verilirse kullanıcının ayar dosyasına dokunulmaz |

## Testler

```sh
cd src
cargo test -p hyunasf-tools          # birim testleri + tests/*_real_data.rs (veri / istemci paketleri yoksa atlanır)
cargo test -p hyunasf-toolkit        # arayüzün saf mantığı: katalog, etiketler, arama / süzme, ızgara, kamera, clap -> form, JSON -> tablo, ayarlar
cargo clippy --workspace --all-targets
```

Performans (debug derleme): tüm quest ağacı (≈2900 dosya) ve native raporu 0,1 saniyenin altında; `proto validate`
(item + mob, ≈14 600 satır) ≈0,9 saniye.
