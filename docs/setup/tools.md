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

Çıkış kodları: `0` başarılı, `1` komut veride sorun buldu (`quest-inspect check`, `quest-compile check` / `build` / `diff`, `data-check`, `proto validate`, fark bulan
`proto diff` / `proto db-diff`, yükleyicinin reddettiği `proto import`, sorunlu girdi veren `packet-dump`, farklı bulan `generate --check`, güncel olmayan dosya bulan `protocol-gen`, yazılamayan / ayrışmayan ekranı olan `classic-theme`), `2` hata (dosya yok, hatalı argüman).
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
  quest/                  quest ağacı modeli ve analizleri; quest/compiler/ (qc portu); quest/loader.rs tek G/Ç noktası
  localization/           istemci dillerindeki eşya / canavar adları ve eşya açıklamaları (17 dil)
  data_check/             veri dosyası denetimleri (data-check, map-info); data_check/loader.rs G/Ç
  generators/             türetilmiş kaynak dosyası üreticileri (generate; eski gen-*.py betikleri)
                          (protocol-gen: tools/protocol-gen kütüphanesi, commands/protocol_gen.rs)
  packets/                paket tabloları, başlık -> tip çözücüleri, çerçeveleme (packet-table, packet-dump)
  uiscript_dump/          client yerleşim betikleri -> nötr JSON (uiscript-dump; içinde küçük Python yorumlayıcısı)
  classic_theme/          uiscript dökümü -> klasik tema dosyaları (classic-theme; generate-classic-theme.py portu)
  game_data/              ilişki dizini: düşürme, doğma, sandık, üretim, yükseltme, efsun, dükkan, görev eşyaları
  stack_environment.rs    yığının bu makinedeki ayarları (src/.env): yayımlanan portlar, yönetim kanalının anahtarı
  management/             çalışan oyunun yönetimi (manage): yönetim kanalı (channel), değişikliğin hangi yoldan yapılacağı
                          (changes) ve veritabanı yolu (direct, audit, placement), oyun kayıtları (event_logs, game_logs),
                          servis durumu ve günlüğü (stack, server_log), kim oyunda (presence)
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

### `quest-inspect show <QUEST> [--language tr]`

Görevin **içi**: adım adım hangi olayda ne söylendiği, hangi seçeneklerin çıktığı, ne alınıp ne verildiği ve hangi adıma
geçildiği. Metinler oyuncunun gördüğü sözlerdir: `translate.lua` ve `quest/locale.lua` anahtarları sunucunun Lua
yorumlayıcısıyla okunur, `[LC;n]` numaraları client paketindeki `locale/<dil>/locale_quest.txt` ile çevrilir (dilde yoksa
İngilizce).

```
$ hyunasf-tools quest-inspect show pony_buy
quest pony_buy

adım start

  [chat] 20349
  menü: At sürmek istiyorum.
  koşul: horse.get_grade() == 0
    eğer pc.level <= 24:
        ## Seyis:
        At sürebilmek için en az seviye 25 olmalısın.
        Bence, önce daha iyi olmaya gayret etmelisin.
  ...
```

- Adımlar oyuncunun geçtiği sıradadır: `start` ve onun götürdükleri, sonra hiçbir yerden gidilmeyenler, en sonda `__COMPLETE__`.
- Aynı işi yapan karakterler ve olaylar tek satırda birleşir. Haritadaki işaretin olayları `target.click`, `target.die`,
  `target.arrive` diye görünür.
- `‹...›` içindeki parça görev çalışırken hesaplanır. Görevin kendi kayıtları (`pc.setqf`, zamanlayıcılar, ...) yazılmaz; tamamı
  kaynak dosyadadır.
- Gerçek veride 68 görevin hepsi sorunsuz okunur; bunu `tests/quest_inspect_real_data.rs` sınar. Olmayan görev adı: çıkış kodu 2.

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

## `quest-compile`

Orijinal quest derleyicisinin (`quest/pre_qc.py` + `quest/qc`, kaynağı
`extern/legacy/server/src/Server/game/src/quest/qc.cc`) Rust karşılığı. `quest_list`'teki `.quest` / `.lua` kaynaklarını
sunucunun yüklediği `object/` ağacına derler. **Çıktı, depodaki `data/server/locale/quest/object` ile bayt bayt aynı**
(71 kaynak, 2959 dosya; entegrasyon testi `tests/quest_compile_real_data.rs` her çalıştırmada bunu doğrular). Bütün
ağaç release derlemede ≈0,04 saniyede derlenir.

```
quest-compile check [--file YOL]... [--compare]   diske yazmadan derler, hataları raporlar
quest-compile build [--file YOL]... [-o KLASÖR] [--clean]
quest-compile diff <SOL> <SAĞ> [--all]           iki object/ ağacını karşılaştırır
```

`--quest-dir <KLASÖR>` hepsinde geçerli (varsayılan `data/server/locale/quest`; `quest_list`, `quest_functions` ve
kaynaklar oradan okunur). `--file` verilmezse `quest_list`'in tamamı derlenir.

### `quest-compile check`

Kaynakları bellekte derler; şunları raporlar (hata varsa çıkış kodu 1):

- **hata:** sözdizimi hatası (koşullar ve gövdeler sunucunun Lua ayrıştırıcısından, `hyunasf_lua`, geçer), `set_state(x)` ile
  tanımsız bir state'e geçiş, yapı hataları (`expecting 'state'`, eksik `end` …), bozuk `define`;
- **uyarı:** ne sunucunun (`quest_functions`) ne de quest'in kendisinin tanımladığı fonksiyon çağrıları, yok sayılan
  `define` satırları, state numarası çakışması.

Satır numaraları kaynak dosyanınkidir (`define` satırları silinmiş olsa da). Orijinal ilk hatada dururdu; burada her
kaynak ayrı derlenir, bütün hatalar bir arada listelenir.

`--compare` sonucu quest klasöründeki derlenmiş `object/` ile karşılaştırır. Kaynak değiştirildikten sonra "depodaki ağaç
güncel mi?" sorusunun cevabıdır.

```
$ hyunasf-tools quest-compile check --compare
kaynak                                            quest                       state  dosya  define
------------------------------------------------  --------------------------  -----  -----  ------
dungeons/SufferingSouls/Sufferingsouls_zone.lua   suffering_souls_zone        1      25     0
dungeons/SufferingSouls/Sufferingsouls_enter.lua  suffering_souls_enter       1      4      0
...
71 kaynak derlendi, 2959 dosya üretildi; 0 hata, 0 uyarı

sol: derlenen
sağ: .../data/server/locale/quest/object
sonuç: bayt bayt aynı (2959 aynı, 0 farklı, 0 yalnız solda, 0 yalnız sağda)
```

Hata örneği:

```
seviye  yer        açıklama
------  ---------  -----------------------------------------------------
hata    t.quest:5  state name not found : nope
hata    u.quest:1  syntax error : start:1: unexpected symbol near 'then'
```

### `quest-compile build`

Derleyip ağacı yazar. Varsayılan çıktı `build/quest-compile/object`. Depodaki ağacı güncellemek için çıktı açıkça
verilir: `-o data/server/locale/quest/object --clean`. Bir kaynak bile derlenemezse hiçbir şey yazılmaz. `--clean` önce
çıktı klasörünü siler (pre_qc.py gibi); verilmezse aynı adlı dosyaların üzerine yazılır, diğerleri kalır.

### `quest-compile diff`

İki ağacı dosya dosya karşılaştırır: yalnız bir tarafta olanlar, içeriği farklı olanlar (fark yalnız boşluksa
"yalnız boşluk" diye ayrılır) ve ilk farklı satır. Eşdeğer değilse çıkış kodu 1. `--all` listeleri kısaltmaz.

### Derleme kuralları (orijinalle aynı)

- **pre_qc:** `quest` satırından önceki `define ad değer` ve `define group ad [a, b]` satırları silinir; sonraki her tam
  sözcük (`\t , = [ ] { } - < > ~ ! . ( ) + * /` ve satır sonu ayırır) değiştirilir; çift tırnak içi (aynı satırda)
  değişmez. Grup `{a,b}` olur. `define` içeren dosyalarda `\r\n` → `\n` (Python metin kipi). Tek fark: değeri önceki bir
  `define` adı olan tanımda orijinal çöker, burada önceki tanımın değeri kullanılır.
- **Lexer:** sunucunun değiştirilmiş Lua 5.0 lexer'ı birebir. `begin` ve `do` aynı token'dır ve ikisi de `begin`
  diye yazılır. `!` yerine `not`, `!=` yerine `~=` yazılır. Kaçış dizileri çözülür (`"\n"` gerçek satır sonu olur). Metin
  içinde yüksek bitli bir bayt sonraki baytı da alır (çift baytlı kod sayfası); kapanış tırnağı da olsa alır. Sayılar C++
  `ostream` gibi yazılır (`%g`, 6 hane): `1000000` → `1e+06`, `123456789` → `1.23457e+08` (orijinaldeki hane kaybı aynen).
- **Gövde metni:** token'lar arasında boşluk vardır; token yeni bir satırdaysa araya satır sonu girer. Bir `.`'dan sonraki
  ileri okuma (fonksiyon çağrısı tespiti) satır sayacını erken ilerletir, satır sonları da buna göre düşer.
- **State'ler:** `set_state` / `setstate` / `newstate` argümanı metne çevrilir (`set_state ( "use" )`). State numarası
  adın CRC-32'sidir (işaretli 32 bit, `use` → `-1800287157`). Çakışmada numara boş bulana kadar artırılır.
- **Dosyalar:** `state/<quest>` (`q={["start"]=0,["a"]=<crc>,…<fonksiyonlar>}`), `begin_condition/<quest>`,
  `notarget/<olay>/<quest>.<state>`, `<npc>/<olay>/<quest>.<state>`; argümanlı olaylar (`chat."metin"`, `target`)
  `<quest>.<state>.<n>.script|.when|.arg`. Olay adı küçük harfe çevrilir, NPC klasörünün yazımı korunur. Koşullu argümansız
  gövdeler `if <koşul> then <gövde> return end ` olarak aynı dosyada birleştirilir. `when a or b` gövdeyi her olaya yazar.
  Aynı adlı iki quest'te (ör. iki `change_empire`) sonraki öncekinin aynı yoldaki dosyalarını ezer.

Kod: `src/quest/compiler/` (`preprocessor`, `lexer`, `parser`, `output_tree`, `tree_diff`, `lua_check`), komut
`src/commands/quest_compile/`.

## `data-check` (veri dosyası denetimi)

`data/server/locale` altındaki sunucu verisini satır satır denetler. Her bulgu `dosya:satır` gösterir ve sunucunun o satırla
ne yaptığını söyler: açılmaz, satırı atlar ya da yazarın büyük olasılıkla kastetmediği bir şeyi okur. Bir hata varsa çıkış
kodu 1. Kural kaynağı:

- Rust sunucusunun okuduğu dosyalarda **Rust sunucusunun kuralları** geçerlidir: `drop_tables`, `spawn_rules` /
  `spawn_planner`, `map_regions`, quest motoru. Yani "atlanır" demek, *bizim* sunucumuz atlar demektir.
- Diğer dosyalarda orijinal C++ yükleyicisi otoritedir. Her modülün başında hangi `.cpp` olduğu yazar.

```
data-check [DENETİM]... [--all] [--list]
```

| Denetim | Dosyalar | Kuralların kaynağı |
|---|---|---|
| `drops` | `mob_drop_item.txt`, `etc_drop_item.txt` (+ `drop_item_group.txt`, `common_drop_item.txt` doluysa not) | `DropTables::parse` |
| `groups` | `group.txt`, `group_group.txt` + bütün `Group` dosyalarının ortak söz dizimi | `MobGroups`; söz dizimi `CTextFileLoader` |
| `special-items` | `special_item_group.txt` | `ReadSpecialDropItemFile` |
| `shops` | `shop_table_ex.txt` | `ReadShopTableEx` |
| `crafting` | `cube.txt`, `blend.txt` | `cuberenewal.cpp`, `blend_item.cpp` |
| `fishing` | `fishing.txt` (yalnız eşya sütunları; orijinal `fishing.cpp` kaynakta yok) | — |
| `skill-power` | `skill_power.txt` (oyun sunucusu okumaz, yalnız biçim) | — |
| `locale-strings` | `locale_string.txt`, `eng_string.txt` | `locale_init` |
| `translate` | `translate.lua` + quest scriptleri | quest motoru |
| `maps` | `map/index`, her haritanın `Setting.txt`, `Town.txt`, `regen/npc/boss/stone.txt` | `MapRegions::load`, `parse_spawn_file` |

Öne çıkan denetimler:

- **Çapraz kontrol:** her eşya / canavar / grup numarası `item_proto`, `mob_proto`, `group.txt` ve `group_group.txt`'te var
  mı? Eşya alanı sunucular gibi çözülür: numara (aralıklı satırlar dahil) ya da proto'daki iç ad. Grup, ancak sunucunun
  yüklediği biçimdeyse (`Vnum` + `Leader <ad> <vnum>`) "var" sayılır.
- **Haritalar:** index satırları ve tekrar eden harita numaraları kontrol edilir. Klasörde `Setting.txt` / `Town.txt`
  olmalı; yazım birebir aranır, `setting.txt` yetmez. `MapSize` ve `CellScale` 0 olmamalı. Dünya bölgesi çakışan iki
  haritada sunucu çakışan yerde öncekini seçer. Spawn satırının merkezi harita dışındaysa uyarı, yalnız alanı taşıyorsa
  bilgi verilir. `e` / `s` türleri bilgi olarak raporlanır, çünkü Rust sunucusu bunları henüz doğurmuyor.
- **translate.lua:** dosya sunucunun Lua'sında çalıştırılır; hata verirse quest motoru açılmaz. Quest ağacı, `questlib.lua`
  ve `libraries/` içinde kullanılan her `gameforge.a.b` için dosyada bir atama aranır. Tanımsız anahtar oyunda `nil` metin
  olur.
- **Sunucu metinleri:** kaynaktaki `printf` yer tutucularının sayısı (`%s`, `%d`; `%%` sayılmaz) `[LS;n;…]` karşılığındaki
  alan sayısıyla karşılaştırılır.
- **Orijinalin sessiz davranışları:** `Group` adında boşluk olursa orijinal açılmaz (`exit(1)`). Tekrarlanan anahtarda
  yalnız ilki sayılır. Sandık olasılığı `strtol` ile okunur, `2.5` → 2. Dükkan satırları metin sırasıyla dizilir (`10`,
  `2`'den önce gelir). `cube.txt` satır tamponu 255 bayttır.
- **Efsun tipleri** (`special_item_group.txt` `attr` grupları, `blend.txt`): orijinalin ad listesi ve 1..118 numaraları,
  bilinçli sapma olarak da HyunaSF'nin eklediği tipler (`hyunasf_protocol::apply_types`: 214, 239..244; numarayla ya da
  `APPLY_` öneksiz adla, ör. `HIT_PCT`). Aradaki adsız numaralar (119..213, 215..238) geçersizdir.

Mevcut veride (2026-12) 1004 hata çıkıyor. Yaklaşık 990'ı tek haritadan geliyor: `metin2_map_sungzi_desert_01`'in
kullandığı 6179–6199 grupları ve bazı canavarları (4136, 9331, …) yok. Kalanlar:

- `group.txt`'te `mob_proto`'da olmayan 15 lider / üye;
- `mob_drop_item.txt`'te aynı canavar için ikinci `limit` grubu (3 kez);
- 3 `npc.txt` satırı.

Uyarılar:

- `special_item_group.txt`'te ondalıklı olasılıklar (40);
- aynı `Vnum`'lu gruplar (orijinal sunucu gibi Rust sunucusu da yalnız ilkini kullanır; sonraki tanım ölü veridir);
- iki harita bölgesi çakışması;
- `eng_string.txt:32` yer tutucu farkı.

```
$ hyunasf-tools data-check groups drops
seviye  konum                 açıklama
------  --------------------  ------------------------------------------------------------------------------------------
hata    group.txt:3809        lider 2316 mob_proto'da yok; doğmaz
...
uyarı   group.txt:2917        Vnum 2409 2909. satırdaki grupta da var; yalnız ilki kullanılır, bu tanım yok sayılır
```

Veritabanı gerektiren denetimler yapılmaz: dükkan vnum'unun veritabanındaki bir dükkanla çakışması ve NPC'nin hem
veritabanı hem `shop_table_ex` dükkanı olması. Eşya boyutu bilinmediği için 5 x 9 dükkan ızgarasının taşması da
denetlenmez.

ToolKit'in **Denetimler** sayfası aynı denetimleri "Veri dosyaları" ve "Haritalar" bölümleri olarak çalıştırır.

Kod: `src/data_check/` (`mod.rs` trait + kayıt defteri, `loader.rs` tek G/Ç, dosya ailesi başına bir modül),
komut `src/commands/data_check.rs`.

## `map-info`

Bir haritanın özetini verir. Harita, `map/` altındaki klasör adıyla ya da index'teki numarasıyla seçilir. Özette şunlar
var: index numaraları, `Setting.txt` değerleri ve metre cinsinden boyut, şehir konumları, `server_attr` boyutu, dosya ve tür
başına spawn kuralı sayısı, `m` satırlarıyla doğan canavarlar (adlarıyla) ve `maps` denetiminin bu haritaya ait bulguları.

```
$ hyunasf-tools map-info 1
harita          : metin2_map_a1
harita numarası : 1
boyut           : 4 x 5 blok, CellScale 200 (1024 x 1280 m)
taban konumu    : 409600, 896000
şehir konumları : (597, 682) (597, 682) (80, 601) (80, 601)
server_attr     : 336480 bayt

dosya      m   g  r    e  s
---------  --  -  ---  -  -
boss.txt   16  8  0    0  0
npc.txt    48  1  0    0  1
regen.txt  0   0  945  0  0
stone.txt  74  0  20   0  0
...
```

`server_attr` (sunucunun ikili hücre özellik haritası) yalnız boyutuyla gösterilir; okuyucusu yok.

## `packet-table` (paket başlık tablosu)

Bir yönün başlık tablosu: numara, hex, ad, uzunluk kuralı ve alan alan çözümde kullanılan üretilmiş tip
(`hyunasf-protocol`). `generate client-packet-table`'ın oyuna yazdığı bilginin listesi.

```
$ hyunasf-tools packet-table gc chat
oyun -> istemci (GC): 2 başlık, 1 tanesi alan alan çözülebilir
başlık  hex   ad         uzunluk    çözüm türü
------  ----  ---------  ---------  --------------------
4       0x04  Chat       u16 boyut  game_to_client::Chat
223     0xdf  VoiceChat  u16 boyut  -
```

- Yön: `cg` / `client` (istemci -> oyun, varsayılan), `gc` / `server` (oyun -> istemci).
- Süzgeç: sayı (`10`, `0x0a`) tam başlık eşler; değilse adın içinde aranır (büyük/küçük harf duyarsız).
- Uzunluk: sayı = sabit (başlık dahil); `N+?` = en az N bayt, içeriğe (alt başlık, adet) bağlı ek veri gelebilir;
  `u16 boyut` / `i32 boyut` = başlıktan sonraki alan paketin **toplam** uzunluğu.

Kaynaklar (kopya tutulmaz, crate'ler salt okunur kullanılır):

| Yön | Uzunluk | Başlık -> tip eşlemesi |
|---|---|---|
| CG (86 başlık, 84'ü çözülür) | oyunun `client_packet_table` (orijinal `packet_info.cpp`'den üretilmiş) | aynı kaynak; `Chat`, `Whisper`, `SyncPosition`, `GuildSymbolUpload` toplam uzunluğu `u16` alanında taşır (orijinal `input_main.cpp` / `input_login.cpp`) |
| GC (133 başlık, 110'u çözülür) | Rust istemcinin `server_packets` (orijinal istemcinin `CMainPacketHeaderMap`) | orijinal oyun kaynağında başlığın gönderildiği yapı (`TPacketGC... p; p.header = HEADER_GC_...`) + istemci tablosundaki adla çapraz kontrol |

Testler her eşlemenin tel boyutunu çerçeve tablosuyla karşılaştırır (sabit paket = tam boyut) ve her çözücünün
sıfırlarla dolu bir paketi adlı alanlara ayırabildiğini doğrular. Çözülmeyen GC başlıkları (boyutu tutmayan
`MainCharacter`, `SkillLevel`, `RefineInformation` ... ya da yapısı üretilmemiş olanlar) çerçevelenir, ham bayt gösterilir.

## `packet-dump` (paket çözücü)

Paket baytlarını paketlere böler ve her paketi üretilmiş protokol yapısıyla alan alan gösterir.
Yapıdan sonraki baytlar (sohbet metni, dükkan eşyaları) `ek veri` olarak hex verilir.

```
$ hyunasf-tools packet-dump -d gc "04 14 00 01 2a 00 00 00 02 00 00 00 00 6d 65 72 68 61 62 61" "87 2a 00 00 00 01 dc 05 00 00"
oyun -> istemci (GC): 30 bayt, 2 paket

#1 @0  başlık 4 (0x04) Chat [game_to_client::Chat]  20 bayt  tamam
alan        değer
----------  -----
header      4
size        20
kind        1
id          42
empire      2
can_format  false
country     ""
ek veri (7 bayt): 6d 65 72 68 61 62 61

#2 @20  başlık 135 (0x87) DamageInfo [game_to_client::DamageInfo]  10 bayt  tamam
...
```

| Seçenek | Anlamı |
|---|---|
| `-d, --direction cg\|gc` | Baytları kim gönderdi (zorunlu); `client` / `server` da kabul edilir |
| `HEX...` | Komut satırında hex: `01 02 0a`, `01020a`, `01:02:0a`, `0x01,0x02`, `\x01\x02` |
| `--file DOSYA` | Hex metni dosyası (`-` = standart girdi). Satır başı ofsetleri (`0010:` + boşluk) ve `#` yorumları atlanır |
| `--binary DOSYA` | Ham bayt dosyası |
| `--single` | Girdinin tamamı tek paket: yapıdan sonraki her şey ek veri |
| `--shared-secret-file DOSYA` | Bağlantının ortak anahtarı (hex metni dosyası); girdi önce çözülür |
| `--encrypted-from OFSET` | Şifreli kısmın başladığı bayt (varsayılanı kendiliğinden bulunur) |

- Bilinmeyen başlıkta, yarım pakette ya da imkânsız boyut alanında durur (sonraki sınırlar tahmin olurdu); çıkış kodu `1`.
  Hatalı hex metni satır/sütunla raporlanır.
- İstemci paketlerinin çoğu (`N+?`) içeriğe bağlı ek veri taşıyabilir; akışta bundan sonra bilinmeyen başlık gelirse not
  bunu söyler. Tek paket çözülüyorsa `--single` kullanın.
- `--format json`: her paket için `offset`, `header`, `name`, `status`, `decoded_as`, `fields` (`name` / `value`, değer
  Rust `Debug` metni), `extra`, `raw`, `notes`.
- **Şifreli yakalama** (`--shared-secret-file`): girdi bir bağlantının tek yönü olabilir (ör. Wireshark "TCP akışını
  izle" -> tek yön -> ham kaydet). Bağlantı açık el sıkışmayla başlar; şifre oyun -> istemci yönünde
  `KEY_AGREEMENT_COMPLETED`, istemci -> oyun yönünde `KEY_AGREEMENT` paketinden sonra başlar. Açık kısım girdideyse araç
  şifreli kısmın başını kendisi bulur, yoksa girdinin tamamını şifreli sayar; `--encrypted-from` ile elle verilir.
  Rapor nereden itibaren çözdüğünü yazar (JSON: `decryption.encrypted_from`, `decryption.source`).
- Ortak anahtar Diffie-Hellman ile her bağlantıda yeniden üretilir; yakalanan baytlardan **çıkarılamaz**. Şu an sunucu
  da client da anahtarı dışarı vermiyor (istek: `docs/progress/tools-requests.md`). Anahtar komut satırından değil
  dosyadan okunur (kabuk geçmişine ve süreç listesine düşmesin).

Kod: `src/packets/` (`catalog.rs` tablo, `decoders.rs` başlık -> tip, `dump.rs` çerçeveleme + çözme, `debug_fields.rs`,
`hex_text.rs`, `stream_cipher.rs` şifreli yakalamayı çözer), komutlar `src/commands/packet_table.rs`, `src/commands/packet_dump.rs`. Entegrasyon testi
(`tests/packet_tools.rs`) oyun sunucusunun kendi paket fonksiyonlarının (`chat_packet`, `damage_info_packet` ...)
ürettiği akışı ve aynı akışın şifreli yakalamasını çözer.

## `generate` (türetilmiş kaynak dosyaları)

Orijinal C++ kaynağından ya da dosya ağacından türetilen, elle düzenlenmeyen dosyaları üretir. Silinen eski `tools/gen-*.py`
betiklerinin Rust karşılığı; her üretici betiğin çıktısını **bayt bayt aynen** verdi (depodaki dosyalarla doğrulandı,
`tests/generators_real_data.rs` da denetler).

| Hedef | Girdi | Üretilen dosya | Eski betik (silindi) |
|---|---|---|---|
| `experience-table` | `constants.cpp` → `exp_table_common` | `src/game/src/generated/experience_table.rs` | `gen-experience-table.py` |
| `client-packet-table` | `packet_info.cpp` → `CPacketInfoCG` + üretilmiş protokol tipleri | `src/game/src/client_packet_table.rs` | `gen-client-packet-table.py` |
| `tests-manifest` | `tests/` altındaki dosyalar | `tests/Cargo.toml` `[[test]]` girdileri | `gen-tests-manifest.py` |

```
$ hyunasf-tools generate experience-table --check
src/game/src/generated/experience_table.rs: güncel (31 satır, üretilen çıktı ile aynı)
$ hyunasf-tools generate tests-manifest --write        # tests/ altına dosya ekleyip silince
```

- Seçeneksiz: standart çıktıya yazar. `--check`: hedefle karşılaştırır (farklıysa ilk farklı satır, çıkış kodu `1`).
  `--write`: hedefin üzerine yazar. `-o DOSYA`: başka dosyaya yazar.
- Hedefler başka sahiplerin klasörlerinde (`src/game`, `tests/`); araç oraya yalnız `--write` ile, istenince yazar.
- Üretilen dosyaların ilk satırı onları üreten komutu (`hyunasf-tools generate ...`) gösterir. Python betikleri
  Rust karşılıklarının aynı çıktıyı verdiği doğrulandıktan sonra silindi (2026-12-13).

Kod: `src/generators/` (`SourceGenerator` trait'i + kayıt defteri, hedef başına bir modül; ayrıştırma ve yazdırma saf),
komut `src/commands/generate.rs`.

## `protocol-gen` (paket tipleri)

Ortak protokol crate'inin paket tiplerini (`src/shared/protocol/src/generated`) ve yerleşim testlerini
(`tests/unit/shared/protocol/generated`: `layout_tests.rs`, `golden_vectors.txt`) orijinal C++ başlıklarından
(`common/*.h`, `game/src/packet.h`) üretir. İşi `tools/protocol-gen` crate'i yapar; araç onu **kütüphane olarak** kullanır
(kod kopyası yok). `clang++` ayrı program olarak çalıştırılır (C++ bağlanmaz); PATH'te olmalı ve `-m32` üretebilmeli.

```
$ hyunasf-tools protocol-gen                 # yalnız karşılaştırır; güncel değilse çıkış kodu 1
clang: 432 yapı, 138 enum, 574 yerleşim; 1988 sabit doğrulandı
dosya                                                    durum   ilk farklı satır
src/shared/protocol/src/generated/client_to_game.rs      güncel
...
tests/unit/shared/protocol/generated/layout_tests.rs     güncel
$ hyunasf-tools protocol-gen --write         # başlıklar ya da üretici kuralları değişince
```

- Durumlar: `güncel`, `farklı` (ilk farklı satırla), `yok` (üretiliyor ama depoda yok), `artık üretilmiyor` (klasörde
  kalmış eski dosya; elle silinmeli), `yazıldı`.
- Hedefler sunucu tarafının klasörleri; araç oraya yalnız `--write` ile yazar.
- **Ek tanımlar:** özgün başlıkta olmayan alan ve yapılar `tools/protocol-gen/extensions/*.txt` dosyalarındadır
  (`[declare after <yapı>]`, `[fields <yapı> after <alan>]` bölümleri; C++ gövdesi). Üretici bunları başlıkların kendi
  çalışma kopyasına ekler, sonra clang'ı çalıştırır; yerleşim, sabit ve golden doğrulaması eklenenleri de kapsar.
  Hedef yapı ya da çapa alan bulunamazsa, birden çok kez geçerse ya da ekleme etkin olmayan bir `#ifdef` dalına
  düşerse üretim dosya:satırla durur. Biçim ve bugünkü tanımlar (rastgele temel efsun, AR4; hedefin elementleri, F4.28): `docs/architecture/protocol.md`
  "Ek tanımlar". Bir tanım dosyası değişince `protocol-gen --write` ile yeniden üretilir ve bütün workspace derlenir:
  yapıyı alan alan kuran sunucu / client kodu yeni alanı ister, client'ın çerçeveleme tablosunda sabit boylar vardır.
- Eski çağrı da çalışır: `cargo run -p hyunasf-protocol-gen -- <src/Server> <çıktı> <test çıktısı>` (`src/` içinden).
- Testler: `tests/protocol_gen_real_data.rs` üretilen dosyaların depodakilerle bayt bayt aynı olduğunu denetler
  (orijinal kaynak ya da `clang++` yoksa atlanır).

Kod: `tools/protocol-gen/src/lib.rs` (`generate_protocol` bellekte üretir, `write_protocol` yazar),
`tools/protocol-gen/src/extensions.rs` (ek tanımlar), komut
`src/commands/protocol_gen.rs` (karşılaştırma saf: `compare_folder`).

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
| `info` | Paketler `Index`'teki sırayla: dosya sayısı, boyut, saklama türleri |
| `list [PAKET] [--filter KALIP] [--limit N]` | Bir paketin ya da hepsinin dosyaları; `*` ve `?` kalıbı, büyük/küçük harf ayırmaz. Client'ın okumadığı kopyanın yanında "(başka paket öncelikli)" yazar |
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

- **`Index`**: ilk satır `PACK` / `FILE`, sonra (klasör öneki, paket adı) satır çiftleri. Listedeki sıra paketlerin
  kaydedilme sırasıdır, **öncelik sırası değildir**: aynı yol birden çok pakette varsa özgün client'ın Boost
  `unordered_multimap` sırasının seçtiği kopya okunur. Bu çoğu zaman listede önce gelen pakettir ama her zaman değil
  (yinelenen dosyaların yaklaşık dörtte biri sonraki bir paketten gelir). Kural ve doğrulaması: `docs/client/formats.md`,
  "Aynı dosya birden çok pakette". Bir yolun hangi paketten okunduğunu `pack list --filter <yol>` gösterir.
  **Tuzak:** `Index`'e paket ya da bir pakete dosya eklemek, eklenenle ilgisi olmayan yinelenen dosyalarda da kazananı
  değiştirebilir; ekledikten sonra yinelenen dosyaların kazananını önceki hâliyle karşılaştır.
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

### `hyunasf_ui` paketini yenilemek

`tools/client-ui/pack/` altındaki dosyalar (betik, Türkçe metin, demircinin dokusu) pakete olduğu gibi girer; `ymir work/...`
klasörü pakette `d:/ymir work/...` olur. Paketi henüz araç değil, `tools/install-client-ui-pack.sh` (Wine + PackMakerLite) yazar.

1. Değiştirmeden önce: `hyunasf-tools pack list --format json > ../build/tmp/before.json`.
2. `tools/install-client-ui-pack.sh` paketi kurup özgün client'ın klasörüne koyar. `HYUNASF_CLIENT_DIR` ile geçici bir klasör
   verilirse (içinde `pack/PackMakerLite.exe`, `.json` ve `Index`) gerçek client'a dokunmadan denenir.
3. Çıkan `hyunasf_ui.nid` / `.nidx` depodaki `data/client/pack/` kopyasının yerine geçer. Client açıkken üzerine yazma; yanına
   kopyalayıp `mv` ile değiştir (açık client eski dosyayı okumayı sürdürür, yenisini yeniden başlayınca görür).
4. Listeyi yeniden al ve iki listeyi karşılaştır: `overridden` değeri `false` olan kopya okunandır. Yalnız eklenen yolların kazananı
   değişmiş olmalıdır (yukarıdaki tuzak).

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

## `uiscript-dump` (arayüz yerleşimlerinin dökümü)

`hyunasf-tools uiscript-dump`: orijinal client'ın arayüz yerleşim betiklerini (`uiscript/*.py`,
`locale/common/ui/*.py`, `locale/<dil>/ui/*.py`) bir kez değerlendirip dosya başına nötr bir JSON yazar. Rust
client'ın klasik teması bu dökümden üretilir (`classic-theme`, `docs/client/ui.md` T1 / T2). Kaynak dosyalar veri
değil Python kodudur (`SCREEN_WIDTH - 176`, `if app.ENABLE_X:`, yardımcı işlevler, `"btn{}".format(i)`); araç onları
kendi içindeki küçük bir Python yorumlayıcısıyla çalıştırır, Python kurulumu gerekmez. Paketleri doğrudan okur.

Eski `tools/client-ui/dump-uiscript.py` betiğinin Rust karşılığıdır (kod: `tools/hyunasf-tools/src/uiscript_dump/`; betik silindi).
Çıktısı, rapor başlığındaki üretici adı dışında betiğinkiyle bayt bayt aynıdır: gerçek paketlerdeki 165 betiğin
dökümü, `_index.json` ve `_report.md`; `--define`, `--no-client-source`, `--source-dir`, `--include` ve `tr` / `en` /
`br` / `ae` dilleriyle de karşılaştırıldı. Tek çalıştırma ~1 sn (debug), betik ~8 sn sürüyordu.

```sh
# (src/ içinde)
cargo run --release -p hyunasf-tools -- uiscript-dump                       # hepsi -> build/uiscript-dump
cargo run --release -p hyunasf-tools -- uiscript-dump -o ../build/baska-klasor
cargo run --release -p hyunasf-tools -- uiscript-dump --include "uiscript/inventory*.py"
cargo run --release -p hyunasf-tools -- uiscript-dump --define app.ENABLE_WOLFMAN_CHARACTER=0 --define SCREEN_WIDTH=800
cargo test -p hyunasf-tools uiscript                                        # birim testleri
cargo test -p hyunasf-tools --test uiscript_dump_real_data                  # gerçek paketlerle
```

| Seçenek | Ne yapar |
|---|---|
| `-o`, `--output KLASÖR` | Çıktı klasörü (varsayılan `build/uiscript-dump`; `extern/` altı olamaz) |
| `--include KALIP` | Paket yolu kalıbı, birden çok verilebilir (büyük/küçük harf ayırmaz) |
| `--locale DİL` | Dil klasörü (varsayılan `tr`) |
| `--define AD=DEĞER` | Koşullarda kullanılacak bilinen değer (tamsayı, ondalık ya da metin); dökümdeki ifadeler yine sembolik kalır |
| `--client-source KLASÖR` | Bayrakların okunduğu client kaynağı (varsayılan `extern/Source/Gelismis_Nidavelir2/Client Src/Client Src/Client/UserInterface`) |
| `--no-client-source` | Bayrakları client kaynağından okuma, bütün sembolik koşulları doğru say |
| `--pack-dir KLASÖR` | Paket klasörü (varsayılan `data/client/pack`) |
| `--source-dir KLASÖR` | Paket yerine önceden çıkarılmış dosyalar (paketteki yollarla aynı düzen) |
| `--keep-sources KLASÖR` | Okunan betikleri ve dil dosyalarını bu klasöre de yaz |
| `--quiet` | Özet satırlarını yazma |

```
165 betik: 164 değerlendirildi, 1 değerlendirilemedi
  değerlendirilemedi: uiscript/costumewindow1.py: IndentationError: unindent does not match any outer indentation level
döküm: .../build/uiscript-dump
rapor: .../build/uiscript-dump/_report.md
```

Çıktı: `uiscript/x.py` -> `<çıktı>/x.json`, diğer klasörler kendi yollarıyla (`<çıktı>/locale/common/ui/x.json`);
`_report.md` (insan için özet: hatalar, `type` sayımları, semboller, dallar, eksik locale anahtarları) ve
`_index.json` (aynı bilgi makine için). Önceki çalıştırmanın artık üretilmeyen dosyaları silinir.

```json
"x": {"expression": "SCREEN_WIDTH - 176 - 200", "operator": "-", "operands": [...],
      "linear": {"terms": {"SCREEN_WIDTH": 1}, "constant": -376}},
"text": {"locale": "INVENTORY_PAGE_BUTTON_TOOLTIP_2", "module": "uiScriptLocale"},
"slot": [{"index": {"symbol": "item.EQUIPMENT_BODY"}, "x": 39, "y": 37, "width": 32, "height": 64}]
```

### Değerlendirme kuralları

- `SCREEN_WIDTH` / `SCREEN_HEIGHT` sembolik kalır; üzerlerindeki işlemler ifade ağacı + doğrusal biçim olarak yazılır.
- `uiScriptLocale.X` / `localeInfo.X` metne çevrilmez, anahtar olarak kalır; yol sabitleri (`LOCALE_UISCRIPT_PATH` ...)
  seçilen dile göre çözülür.
- C++ modüllerinin (`app`, `item`, `player`, `grp` ...) öznitelik ve çağrıları sembolik kalır; betiğin kendi atadığı
  sabit (`app.X = 0`) kullanılır ve raporlanır. `utils.py`'nin yardımcı işlevleri gerçekten çalışır.
- Sembol içeren bir koşul önce `--define`, sonra client kaynağındaki bayraklar (`Locale_inc.h` +
  `PythonApplicationModule.cpp`, küçük bir ön işlemci geçişiyle) ile karar verilir; bilinmiyorsa doğru sayılır. Her karar
  dayanağıyla rapora yazılır.
- Python 2: `/` iki tamsayıda aşağı yuvarlar, `has_key` desteklenir, `except X, e:` her zaman düzeltilir; karışık
  sekme/boşluk, `print x`, `raise X, "..."`, `<>`, `10L` yalnız dosya ayrışmazsa sırayla düzeltilir ve rapora yazılır.
  Ayrışma hataları CPython'un iletileriyle verilir (`IndentationError`, `TabError`, `SyntaxError`).
- Kaynak kodlaması: UTF-8, değilse Korece (cp949, sonuç tümüyle Hangul ise), değilse cp1254, son çare Latin-1.

### Python yorumlayıcısının kapsamı

`tools/hyunasf-tools/src/uiscript_dump/python/`: betiklerin kullandığı alt küme. İfadeler (bütün öncelik düzeyleri,
zincirli karşılaştırma, koşullu ifade, `lambda`, liste/üreteç kavrayışı, dilim), deyimler (`if`/`while`/`for`/`def`/
`try`/`import`/`global`, zincirli ve demet atama, `del`), kapanışlar, işlev öznitelikleri (`setattr(f, ...)`),
`%` ve `str.format` biçimlendirme, `str` / `list` / `dict` / `tuple` yöntemleri ve yaygın yerleşik işlevler.
Gerçek veride ve 21 sentetik betikte (biçimlendirme, kapanışlar, hata iletileri, dilimler, sembolik koşullar)
CPython'la aynı sonucu verir. Bilinçli farklar (gerçek betiklerde hiç geçmez):

- `class`, dekoratör, `with`, `yield`, f-string desteklenmez; dosya `NotImplementedError` ile raporlanır.
- `dict.keys()/values()/items()` liste, `b"..."` metin döner (Python 2 anlamı; eski araç Python 3 ile çalıştığından
  bunları "JSON'a çevrilemeyen değer" olarak yazıyordu).
- Tamsayılar 64 bittir (taşma `OverflowError`).

## `classic-theme` (klasik tema üretimi: `uiscript` dökümü -> `.ui` + `.css`)

`hyunasf-tools classic-theme`: `uiscript-dump` dökümündeki her ekranı Rust client'ın tema biçimine
(`docs/client/ui.md`) çevirir: ekran başına yapı (`<ekran>.ui`) + stil (`<ekran>.css`), tema başına bir ortak stil
dosyası (`common.css`). Kaynak `uiscript/` ve `locale/common/ui/` dökümleridir (aynı adlı ekranda ikincisi geçerli; ad
tablosundaki `source` bunu ekran başına değiştirir).
Çıktı incelenmek üzere `build/classic-theme/` altına yazılır; oyunun kullandığı `src/client/app/themes/` klasörüne araç
dokunmaz.

Eski `tools/client-ui/generate-classic-theme.py` betiğinin Rust karşılığıdır (kod: `tools/hyunasf-tools/src/classic_theme/`; betik silindi).
Çıktısı, dosya başlıklarındaki üretici adı dışında betiğinkiyle bayt bayt aynıdır: 136 ekranın hepsi, `common.css` ve
`--verify` dahil `_report.md` karşılaştırıldı. Depodaki üretilmiş tema dosyaları (`src/client/app/themes/classic/`) da
entegrasyon testinde karşılaştırılır: test paketleri `uiscript-dump` ile döker, temayı bu dökümden üretir (paket ->
döküm -> tema zincirinin tamamı). Resim boylarını paketlerden doğrudan okur (betik her resim
için ayrı bir `pack extract` süreci açıyordu), önbellek dosyası aynı biçimdedir, iki araç onu paylaşabilir.

```sh
# (src/ içinde) gerekirse önce: cargo run --release -p hyunasf-tools -- uiscript-dump
cargo run --release -p hyunasf-tools -- classic-theme                      # hepsi -> build/classic-theme
cargo run --release -p hyunasf-tools -- classic-theme --include "inventory*"
cargo run --release -p hyunasf-tools -- classic-theme --verify             # her ekranı interface_viewer ile de çizer
cargo test -p hyunasf-tools classic_theme                                  # testler
```

```
136 ekran + common.css yazıldı -> build/classic-theme
yardımcı parça: 224 kabartma çizgisi, 3 kutu çerçevesi, 6 dolgu
karşılığı olmayan türde parça: 81, bulunamayan resim: 18
rapor: build/classic-theme/_report.md
```

| Seçenek | Anlamı |
|---|---|
| `--dump KLASÖR` | Döküm klasörü (varsayılan `build/uiscript-dump`) |
| `--output KLASÖR`, `-o` | Tema dosyalarının klasörü (varsayılan `build/classic-theme`; `extern/` altı olamaz) |
| `--include KALIP` | Yalnız adı (döküm adı ya da ad tablosundaki dosya adı) kalıba uyan ekranları yazar (`"inventory*"`); yinelenebilir. Rapor yalnız bu ekranları anlatır. `common.css` yine bütün ekranlardan üretilir |
| `--names DOSYA` | Ad tablosu (varsayılan `tools/client-ui/classic-theme-names.json`) |
| `--verify` | Her ekranı `interface_viewer` ile 1024 x 768 yüzeye çizer (`common.css` ile birlikte, aynı anda 4 ekran); sonucu (temiz / uyarılı / ayrışmadı) ve uyarıların üreticinin bulamadığı resimlerle karşılaştırmasını rapora yazar |
| `--viewer DOSYA` | `interface_viewer` ikilisi (varsayılan `build/release/interface_viewer`) |
| `--preview KLASÖR` | `--verify` çizimlerinin klasörü (varsayılan `build/classic-theme-preview`) |
| `--pack-dir KLASÖR` | Resim boylarının okunduğu paket klasörü (varsayılan `data/client/pack`) |
| `--picture-cache DOSYA` | Okunan resim boylarının saklandığı dosya (varsayılan `build/classic-theme-picture-sizes.json`) |
| `--quiet` | Özet satırlarını yazma (`--format json` özeti JSON olarak verir) |

Çıkış kodu: 0 başarılı; 1 yazılamayan ekran ya da `--verify` ile ayrışmayan ekran varsa. Ad tablosu ekranlara uymuyorsa
hiçbir dosya yazılmaz ve hata `hata: ad tablosu (<dosya>): ...` biçiminde verilir.

Çıktı: `common.css`, ekran başına `<ekran>.ui` + `<ekran>.css` ve `_report.md` (sayılar, yardımcı parça sayıları,
doğrulama sonucu, ortak dosyaya taşınan düğme görünümleri ve sınıf adı çakışmaları, ad tablosunun yaptıkları, biçimin
karşılayamadığı türler ve özellikler, yok sayılan anahtarlar, yaklaşık yazılan konumlar, bulunamayan resimler, kimlik
çakışmaları). Tam koşu (`--include` olmadan), çıktı klasöründe önceki koşudan kalan ve bu koşuda yazılmayan
**üretilmiş** dosyaları siler (ilk satırında `ÜRETİLMİŞ DOSYA` yazanlar; elle yazılmış dosyaya dokunmaz). Önbellek
boşken bile koşu 1 saniyenin altındadır (betikte ilk koşu ~10 saniyeydi).

Modüller (`src/classic_theme/`): `python_values` (çıktının bağlı olduğu Python davranışları: `round`, `//`, `%`,
`repr`, doğruluk değeri, `fnmatch`), `screen_length` (ekran boyuna bağlı uzunluklar), `formatting` (sayı, pay, renk,
kimlik), `rules` (ortak kurallar, tür tabloları), `pictures` (resim boyları + önbellek), `part`, `translator` (bir
ekran), `render` (dosyalar, `common.css`), `names` (ad tablosu), `verify` (`interface_viewer`), `report` (`_report.md`).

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
| `source` | Aynı adlı betik iki klasörde de varsa hangisinden üretileceği: `uiscript` ya da `locale/common/ui` (yazılmazsa ikincisi). Client'ın hangisini açtığı pencerenin Python sınıfındaki `LoadScriptFile` satırından okunur; ilk kullanan `dragonsoulwindow` |
| `identifiers` | Üretilen kimlik -> yeni kimlik. Tabloda olmayan her kimlik üreticinin kuralıyla kalır |
| `additional_parts` | Betikte olmayan, ekran mantığının istediği parçalar: `parent` (yeni adıyla üst parça), `kind`, isteğe bağlı `identifier`, `classes`, `text`. Üst parçanın son alt parçası olarak eklenir |
| `state_rules` | Ekranın `.css` dosyasının sonuna eklenen kurallar: `selector` + `declarations`. Parçanın duruma göre görünümü ve `additional_parts` ile eklenen parçanın yeri / resimleri (ör. `special-inventory-button`, `wardrobe-button`) burada yazılır |
| `tooltip_texts` | (Yeni) kimlik -> o parçanın betikteki ipucunun yerine geçen yazı (`{ "sort-button": "Otomatik düzenle" }`). Betikteki metin anahtarının Türkçesi yoksa kullanılır; parçanın yazılı bir ipucu olmalı |
| `texts` | (Yeni) kimlik -> parçanın betikteki kendi yazısının yerine geçen yazı (`{ "str-owner-gem": "@GEM_SYSTEM_NAME" }`). Betik bir sözcüğü metin anahtarı yerine düz yazmışsa kullanılır; parçanın kendi yazısı olmalı |
| `centered` | `true`: pencere betikteki konumu yerine ekranın ortasında açılır (orijinalde pencerenin Python sınıfı `SetCenterPosition` çağırır, döküm bunu görmez); eni ve boyu sabit olmalı. Soru / bilgi pencereleri böyledir |

Üretim şu durumlarda hata verir ve hiçbir dosya yazmaz: tablodaki ekran dökümde yok, `source` klasöründe o ekran yok, tablodaki kaynak kimlik ekranda
yok, `tooltip_texts` kimliği ekranda yok ya da yazılı ipucu taşımıyor, `texts` kimliği ekranda yok ya da kendi yazısı yok, yeni ad başka bir kimlikle çakışıyor, iki ekran aynı dosya adına düşüyor, ek parçanın üst parçası yok ya da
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
| `item <vnum>` | Düşüren canavarlar (şansla), içinden çıktığı sandıklar ve sandıksa içindekiler (şansla), üretim tarifleri, görevler, satan NPC'ler, yükseltme zinciri, olası efsunlar |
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
| Sandıklar | `special_item_group.txt` | `hyunasf_game_service::treasure_chests` (`TreasureChests::parse`, `ChestGroup::roll`) | açılış başına yüzde |
| Üretim, karışım, balık | `cube.txt`, `blend.txt`, `fishing.txt` | **yok** (Rust sunucusu bu dosyaları henüz okumuyor) | sayılar yorumlanmadan, "dosyadaki değer" olarak |

Düşürme şansı (`game_data/drops.rs`; öldüren canavarla aynı seviyedeyken seviye farkı çarpanı %100'dür):

- `drop` grubu: her satır ayrı zar; şans = dosyadaki sayı x 10 000 / 4 000 000 (dosyada 100 yazan satır %25'tir).
- `limit` grubu: yalnızca `level_limit` ve üstü seviyedeki öldürene; şans = sayı x 10 000 / 1 000 000, seviye çarpanı yok.
- `kill` grubu: öldürme başına `40 000 / kill_drop` bir `drop` satırı gibi atılır, tutarsa satırlardan biri payına göre seçilir.
- `etc_drop_item.txt`: canavarın `DROP_ITEM` sütunundaki eşya, dosyadaki şansla, `drop` satırı gibi.

Sandık şansı (`game_data/chests.rs`; satırları sunucunun okuyucusu verir, F4.38a):

- Türsüz grup: satırlardan **biri** çıkar; şans = değer / grubun değerlerinin toplamı.
- `pct` grubu: her satır **ayrı ayrı** çıkar; şans = değer (bugünkü dosyada hepsi 100).
- Sunucunun saymadığı satırlar (değeri 0, tekrarlanan ya da eksik sıradan sonrakiler) gösterilmez; okuyamadığı satır `summary`'de
  "okunamadı" diye yazar (bugün yok).
- Sandık, grubun numarasını taşıyan eşyanın türü `ITEM_GIFTBOX` ise sandıktır. Anahtarla açılan kutu (`ITEM_TREASURE_BOX`, bugün
  yalnız 50012) da gösterilir ama sunucunun onu henüz açmadığı yazılır. Başka türden bir eşyayla numarası çakışan gruplar
  (10000-10030 arasındaki zırh türü eşyalar, 50300, 70201) sandık sayılmaz; komut onları "aynı numaralı grup" diye dosyadaki sayılarla verir.

Bir birim testi sunucunun `roll` zarını 200 000 kez atıp yüzdelerin tuttuğunu doğrular. JSON'da `chest` ve `in_chests` şansları
taşır; `opens_groups` ve `in_groups` eskisi gibi dosyanın yorumsuz hâlidir.

`DropTables` gruplarını dışarı açmadığı için araç aynı dosyaları sunucunun blok okuyucusuyla (`text_blocks::blocks`)
okur; bir birim testi sunucunun kendi `roll_items` zarlarını 200 000 kez atıp yüzdelerin tuttuğunu doğrular. Sunucudan
istenenler `docs/progress/tools-requests.md` dosyasındadır (cube / blend / fishing okuyucuları, `DropTables`
erişimi, yükseltme ve efsun kuralları).

Henüz Rust'ta tanımlı olmayanlar: `refine_proto.prob` ve `item_attr.prob` yorumlanmaz; bir eşyanın efsun kümesi giyim
bayrağının adından çıkarılır (`WEAR_BODY` -> `body` sütunu).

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

## `manage` (oyun ve oyuncu yönetimi)

Çalışan oyuna bakar ve karakterlere dokunur. Değişiklikleri, açıksa **yönetim kanalından** çalışan sunucuya yaptırır
(`docs/architecture/management-channel.md`); okuduklarını veritabanından alır. Bağlantı bilgisi `tools/docker/config/db.conf`
ve `src/.env` içindedir (`MARIADB_HOST_PORT`, `MANAGEMENT_HOST_PORT`, `MANAGEMENT_KEY`); parola ve anahtar hiçbir çıktıda
görünmez. Servislerin durumu ve günlüğü `docker` komutundan okunur.

| Alt komut | Ne yapar |
|---|---|
| `server` | Servisler (çalışıyor mu, ne zaman başladı, kaç kez yeniden başladı), yönetim kanalı açık mı, nüfus, oranlar, yetkililer |
| `online` | Şu an oyundaki karakterler: hesap, kanal, çekirdek, harita (kanal gerekir) |
| `players [METİN] [--online]` | Karakter listesi: ad, hesap ya da lonca ile arama |
| `player <KARAKTER>` | Bir karakterin değerleri ve üstündeki / deposundaki bütün eşyalar |
| `logs [TABLO] [--character --text --type --days --limit]` | Oyun kayıtları (`hyn_log` ve eski sunucunun `srv1_log`'u); tablosuz: tablolar ve kayıt sayıları |
| `server-log [SERVİS] [--level --text --limit]` | Çalışan servislerin yazdıkları |
| `give-item <KARAKTER> <VNUM> [--count --bonus TÜR=DEĞER --stone]` | Karaktere yeni bir eşya verir |
| `remove-item`, `set-money --yang / --won` | Eşya silme, para |
| `edit-item <KARAKTER> <EŞYA_NO> [--count --bonus \| --no-bonus --stone]` | Var olan eşyanın adedini, efsunlarını ya da taşlarını değiştirir; verilmeyen özellik olduğu gibi kalır |
| `change-cash <KARAKTER> --add N \| --set N` | Hesaba EP (nesne market parası) ekler, düşer ya da miktarını belirler |
| `set-biologist <KARAKTER> [--mission --collected --end-wait]` | Biyolog görevlerindeki yeri |
| `account-status block\|open` | Hesap engeli; bir sonraki girişte uygulanır, oyundakini atmaz |
| `kick <KARAKTER>` | Karakteri kaydedip oyundan atar (kanal gerekir) |
| `announce <METİN>` | Bütün kanallarda oyundaki herkese bir satır duyuru (kanal gerekir) |

```sh
hyunasf-tools manage give-item Anna 19 --bonus MAX_HP=2000           # yalnız gösterir
hyunasf-tools manage give-item Anna 19 --bonus MAX_HP=2000 --write   # yapar
```

```
iKaze: verildi (yönetim kanalı): 5 x Red Potion (S) (27001), eşya no 50000046
```

Değiştiren komutlar `--write` verilmeden hiçbir şey yapmaz, ne yapacaklarını gösterir.

**Değişikliği kim yapar?** Araç her değişiklikte kanala bakar; sonuç hangi yoldan gittiğini söyler (JSON'da `route`:
`channel` / `database`):

| Kanal | Ne olur |
|---|---|
| **Açık** | Çalışan sunucu yapar. Oyundaki karakter hemen görür. Sunucunun reddettiği iş veritabanından denenmez |
| **Kapalı** (`MANAGEMENT_KEY` yok ya da 32 karakterden kısa, portu dinleyen yok) | Aşağıdaki korumayla veritabanına yazılır; `kick`, `announce` ve `online` çalışmaz. Komut kanalın neden kapalı olduğunu söyler |
| **Var ama konuşulamıyor** (anahtar farklı, başka sürüm, bağlantı hemen kapandı) | Hiçbir şey yazılmaz: arkasında açık kanallı bir sunucu olabilir |

- Sunucu yanıtı zamanında gelmezse ya da bağlantı işin ortasında koparsa sonuç **bilinmiyordur**: araç işi yinelemez, önce
  karaktere bakılmasını söyler.
- **Veritabanı yolunun koruması:** db servisi oyundaki (ve çıkalı ≈10 dakika olmamış) hesabın satırlarını bellekte tutar ve
  sonra üstüne yazar. Var olan satırı değiştiren işler (para, eşya silme) bu sürede reddedilir. Yeni eşya satırı
  güvenlidir, ama ancak oyundan çıkıp ≈11 dakika sonra girince görünür. Bu yolla verilen eşyanın numarası
  `hyunasf_protocol::item_id_space::TOOL_ITEM_IDS` aralığındandır; sunucu o aralıktan numara vermez.
- **Hesap engeli, EP, depo eşyası silme, eşya düzenleme ve biyolog** kanalda yoktur, her zaman veritabanından yapılır. Depo
  eşyası silme, eşya düzenleme ve biyolog aynı korumayla, yalnız hesap oyunda değilken yapılır; kanal açıksa hesabın oyunda olup
  olmadığı ayrıca sunucuya sorulur. Bunların oyundaki karaktere de uygulanması `docs/progress/tools-requests.md`'de istendi.
- **EP** (`account.cash`) her an değiştirilebilir: hiçbir servis bellekte tutmaz. Sınır 0 - 2 000 000 000. Nesne market oyun
  çekirdeğine henüz taşınmadı, bu yüzden EP şimdilik oyunda görünmez.
- **Eşya düzenleme** yeni eşyanın kurallarını kullanır (yığın en çok 200, 7 efsun, yalnız taş takılır). Yuva sayısı eşya tablosundaki
  ile eşyanın kendi dolu yuvalarından büyük olanıdır.
- **Biyolog** (`player.biolog_*`, `biolog_missions`): başka göreve geçince teslim sayısı ve bekleme sıfırlanır (orijinal
  `ResetMission`). Teslim sayısı gerekenin en çok bir eksiği olabilir; tam sayıya ulaşmış görev orijinalde hiç tamamlanamaz.
  Atlanan görevlerin kalıcı bonusları verilmez. Sistem oyun çekirdeğine henüz taşınmadı: ilerleme saklanır, oyunda etkisi yoktur.
- **İz:** kanaldan geçen işi sunucu, veritabanına doğrudan yapılanı araç `hyn_log.management_action` tablosuna yazar
  (reddedilenler dahil, her iş bir kez). `hyn_log` kurulu değilse başarılı değişiklikler eski `srv1_log.log` tablosuna
  `TOOLKIT_*` adıyla düşer.
- **Kayıtlar:** `game_event`, `chat_message` ve `management_action` bugünkü sunucunun, ötekiler eski C++ sunucusunun
  tablolarıdır; saatler UTC. `--type` (ör. `ITEM_DROP`) ve `--days` yalnız yeni tablolarda işe yarar. Yalnız metin aranırsa son 7
  güne bakılır, çünkü metin aramasının dizini yoktur. `hyn_log` kurulu değilse komut bunu ve kurulum komutunu yazar.
- Yazma testleri (`tests/management_database.rs`) yalnız `HYUNASF_TEST_DB_PORT` ile gösterilen geçici veritabanında koşar,
  3306'yı reddeder. Çıkış kodları: 0 başarılı, 2 hata (karakter yok, sınır dışı değer, sunucunun ya da korumanın reddettiği iş).

## HyunaSF ToolKit (arayüz)

`hyunasf-toolkit`, sunucu verilerine son kullanıcı gözüyle bakan masaüstü uygulamasıdır: eşya ve canavar galerileri
(simgeler ve 3D modellerle), görevler, tek tıkla veri denetimi, oyun ve oyuncu yönetimi; ayrıca komut satırı araçlarının tamamı "Gelişmiş"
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

### Görünüm

Arayüz oyunun `modern` temasının dilindedir: düz siyah zemin (temanın taş dokusu kullanıcı isteğiyle kullanılmaz, 2026-12-25), bronz köşe ve çizgiler, kan kırmızısı seçim, keskin köşeler.
Renkler temanın `common.css` dosyasından, süsler `assets/` resimlerinden **derlerken** okunur (`ui/theme.rs`,
`ui/ornaments.rs`); tema değişirse ToolKit yeniden derlenince onu izler. Açık tema aynı süslerin parşömen üstündeki hâlidir.
Sayfa menüsü soldadır. Üst çubuğun en solundaki ☰ düğmesi (ya da `Ctrl+B`) onu genişletir (simge + ad) ya da daraltır
(yalnız simge; ad üzerine gelince yazar). Seçim ayar dosyasında (`menu_expanded`) saklanır; seçim yapılana kadar 1100
pikselden dar pencerede dar, genişte geniş açılır.

### Sayfalar

| Sayfa | İçerik |
|---|---|
| **Ana sayfa** | Sunucu ve oyuncu kutuları, eşya / canavar / görev sayıları ve veri sağlığı kutuları (yeşil / sarı / kırmızı), eşya ve canavarlarda hızlı arama, son bakılanlar |
| **Sunucu** | Servislerin ve yönetim kanalının durumu, nüfus, oyundaki karakterler (kanal kapalıysa yalnız bağlı hesaplar), yetkililer, oranlar; 15 saniyede bir yenilenir. İş: **Duyuru yap** |
| **Oyuncular** | Karakter listesi (arama; Hepsi / Oyunda / Yetkili / Engelli). Karakter sayfası: *Genel* (değerler, hesap), *Eşyalar* (oyundaki gibi giyilenler / kostüm / simya, çanta I-IV, depo ve özel çanta sayfaları, seçili eşyanın efsun ve taşları; **Düzenle**: adet, efsun, taş), *Geçmiş* (oyun kayıtları), *Biyolog* (görevler, ilerleme; **Düzenle**). İşler: **Eşya ver** (karakter listesi aranabilir: ad, hesap, lonca; Enter ilkini seçer), **Parayı değiştir**, **EP ver**, **Hesabı engelle**, **Oyundan at**, eşyayı **Sil** |
| **Günlükler** | *Oyun kayıtları* (tablo, olay türü ve dönem seçimi, arama; karakter ve eşya bağlantıları; yeni günlük veritabanı kurulu değilse uyarı ve eski kayıtlar) ve *Canlı sunucu günlüğü* (servis, önem ve metin süzgeci) |
| **Eşyalar** | Simgeli galeri (≈11 600 eşya; sadece ekrandaki kartlar çizilir), isim / numara araması, tür ve alt tür süzgeçleri, sıralama. Karta tıklayınca ayrıntı: büyük simge, okunur özellikler (saldırı değeri, gereken seviye, fiyat, bonuslar, kullanabilen sınıflar, yükseltme zinciri), katlanır **Teknik ayrıntılar** (ham sütunlar) ve modeli varsa **3D modeli göster** |
| **Canavarlar** | Aynı düzen: tür ve güç (rank) süzgeçleri; ayrıntıda can, hasar, tecrübe, Yang, özellik rozetleri, 3D model |
| **Görevler** | Her görev için adımlar, ilgili karakterler (canavar sayfasına bağlantı), tetikleyiciler; üstte "görevlerin ihtiyaç duyduğu sunucu işlevleri" ilerleme çubuğu ve eksik işlevler. Arama görevin oyundaki yazılarında da arar. Karta tıklayınca görevin sayfası açılır: istediği ve verdiği eşyalar, *Adımlar* (konuşmalar, seçenekler, koşullar, alınan / verilen, sonraki adıma bağlantı; `quest-inspect show` ile aynı okuyucu), *Betik* (yazarın `.quest` dosyası, satır numaralı, kopyalanabilir) |
| **Denetimler** | **Verileri denetle**: `proto validate` ve `quest-inspect check` ile aynı denetimler; alan başına durum, hata / uyarı / not sayıları, aynı şeyi söyleyen bulgular gruplanmış, ayrıntılar açılır |
| **Gelişmiş** | Otomatik üretilen komut çalıştırıcı (aşağıda) |

**Yönetim** `manage` komutlarının kurallarını kullanır (yukarıda). Yönetim kanalı açıkken oyundaki karakterde de her iş
yapılır ve hemen görünür; kapalıyken oyundaki karakterde para ve silme düğmeleri kapalıdır, nedeni üzerine gelince yazar. Depo
eşyası hesap oyundayken hiçbir zaman silinmez; eşya ve biyolog düzenleme de yalnız oyuncu oyunda değilken açıktır. Sunucunun yaptığı
ama veritabanına henüz yazmadığı para ve silme değişikliklerini sayfa hemen gösterir (`catalog/pending.rs`). Silme ve engel onay ister. Eşya sayfasındaki **Bir oyuncuya ver** aynı pencereyi o eşyayla açar.

**Ayrıntı sayfaları** iki sekmelidir: *Genel* ve *Çeviriler* (17 dildeki ad, her biri kopyalanabilir). Genel sekmesi
ilişki dizinini gösterir; eşya ya da canavar adı geçen her satır o kaydın sayfasını açar:

- Eşya: **Sandık içeriği** (simge ızgarası; adet ve çıkma şansı; biri mi hepsi mi çıkar), **Nereden elde edilir** (düşüren canavarlar şans ve
  "yaklaşık N öldürmede bir" ile, Boss rozeti; sandıklar şansla; üretim tarifleri; satan NPC'ler ve fiyat; görev ödülleri; balık),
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
yerde arama penceresini açar (eşya, canavar, oyuncu, görev; ↑ ↓ ve Enter). `Alt+←` / `Alt+→` ve farenin yan düğmeleri geri /
ileri gider; üst çubukta aynı düğmeler vardır. Açılan pencereler `Esc` ile, × ile ya da karartılmış arka plana
tıklanarak kapanır. Tıklanabilen her şeyin üzerine gelme, basılı, klavye odağı (Tab; Enter / boşluk) ve devre dışı
görünümü tek yerden gelir (`ui/widgets.rs`: `Interaction`).

Menüde açık sayfaya tekrar tıklamak ayrıntıdan galeriye döner.
Veriler açılışta arka planda yüklenir (ilk kare hemen gelir, sayfalar yüklenene kadar iskelet gösterir). Dostça
sayfalar veriyi `hyunasf-tools` kütüphanesinden doğrudan okur (`proto`, `quest`, `client_assets` modülleri).

Kod düzeni: saf mantık `src/catalog/` (kayıtlar, Türkçe etiketler, arama / sıralama, `filters` filtre modeli,
`localized` dil uygulama, `players`, `gift`, `item_edit` ve `pending` yönetim sayfaları, `relations` şans / fiyat metinleri, görev özeti, denetim özeti), `src/gallery_layout.rs`
(sanal ızgara hesabı), `src/navigation_history.rs` (geri / ileri), `src/orbit_camera.rs` (kamera matrisleri); çizen her
şey `src/ui/` (`theme`, `ornaments`, `widgets`, `management` (yükleme ve değişiklikler), `item_slots`, `item_form`, `gift_dialog`, `character_windows`, `icons`, `navigation`, `filter_panel`, `relations`, `translations`,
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

Üst çubuğun sağındaki **Ayarlar**: tercih edilen dil (varsayılan Türkçe; eşya ve canavar adları ile eşya açıklamaları bu dilde
gösterilir, değişiklik anında uygulanır), depo kökü (boşsa komut satırı programı gibi bulunulan klasörden yukarı doğru aranır, bulunamazsa
derlemedeki depo kullanılır; değişince veriler yeniden yüklenir), tema (Koyu / Açık / Sistem; masaüstü açıkça açık tema
istemedikçe koyu), hatırlanan argümanlar. Ayarlar, son açık sayfa, son bakılanlar ve her
komutun son argümanları `$XDG_CONFIG_HOME/hyunasf-toolkit/settings.json` dosyasında (yoksa
`~/.config/hyunasf-toolkit/settings.json`) saklanır. Adı parola / token olan argümanlar ekranda gizlenir ve dosyaya
yazılmaz; `db-diff` parolayı zaten `db.conf`'tan okur ve hiçbir çıktıda göstermez.

Duman testi için ortam değişkenleri:

| Değişken | Etkisi |
|---|---|
| `HYUNASF_TOOLKIT_START_PAGE` | Açılış sayfası: `home`, `server`, `players`, `logs`, `items`, `mobs`, `quests`, `checks` (denetimi de başlatır), `advanced`, `player:<id>`, `player:<id>:cash` / `:biologist` / `:item:<eşya no>` (o pencere açık), `gift:<vnum>` (eşya verme penceresi), `announce` (duyuru penceresi), `item:<vnum>`, `mob:<vnum>`, `quest:<ad>`, `model:item:<vnum>`, `model:mob:<vnum>` |
| `HYUNASF_TOOLKIT_START_TAB` | Ayrıntı sayfasının açılış sekmesi (0 = Genel, 1 = Çeviriler; oyuncuda 1 = Eşyalar, 2 = Geçmiş, 3 = Biyolog; günlüklerde 1 = Canlı) |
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
