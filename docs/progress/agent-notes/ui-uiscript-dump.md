# T1: `uiscript` dökümü (arayüz yerleşimleri -> nötr JSON)

Durum: **bitti (2026-12-02).** Araç: `hyunasf-tools uiscript-dump` (kod `tools/hyunasf-tools/src/uiscript_dump/`).
İlk sürümü Python betiğiydi (`tools/client-ui/dump-uiscript.py`); 2026-12-13'te Rust'a taşındı (çıktı bayt bayt aynı,
yalnız rapor başlığındaki üretici adı farklı) ve betik silindi.
Kullanım belgesi: `docs/setup/tools.md`, "`uiscript-dump`" bölümü. Karar belgesi: `docs/client/ui.md` (T1).

## Ne yapıldı

Orijinal client'ın yerleşim betikleri (`window = {...}` tanımlayan Python dosyaları) geliştirme makinesinde bir kez
çalıştırılıyor (aracın içindeki küçük bir Python alt kümesi yorumlayıcısıyla; Python kurulumu gerekmez); sonuç dosya başına bir JSON olarak `build/uiscript-dump/` altına yazılıyor.
Paketler `hyunasf-tools`'un paket okuyucusuyla doğrudan okunur. `src/` altında hiçbir şeye
dokunulmadı, paylaşılan crate isteği doğmadı.

Betik, `root/ui.py` içindeki `PythonScriptLoader.LoadScriptFile` ile aynı sözlükle çalıştırılır
(`SCREEN_WIDTH`, `SCREEN_HEIGHT`, `PLAYER_NAME_MAX_LEN`, `DRAGON_SOUL_EQUIPMENT_SLOT_START`, `LOCALE_PATH`) ve
`window` değişkeni alınır. Modüller sahtedir:

| Kaynakta | Dökümde |
|---|---|
| `SCREEN_WIDTH - 176 - 200` | `{"expression": "SCREEN_WIDTH - 176 - 200", "operator": "-", "operands": [...], "linear": {"terms": {"SCREEN_WIDTH": 1}, "constant": -376}}` |
| `uiScriptLocale.X`, `localeInfo.X` | `{"locale": "X", "module": "uiScriptLocale"}` (metin değil anahtar) |
| `item.EQUIPMENT_BODY`, `app.VERSION` | `{"symbol": "item.EQUIPMENT_BODY"}` |
| `item.X + 1` | `{"expression": "item.X + 1", "operator": "+", "operands": [{"symbol": "item.X"}, 1], "linear": ...}` |
| `grp.GenerateColor(0.0, 0.0, 0.0, 0.5)` | `{"call": "grp.GenerateColor", "arguments": [0.0, 0.0, 0.0, 0.5], "expression": "..."}` |
| `uiScriptLocale.LOCALE_UISCRIPT_PATH + "a.sub"` | `"locale/common/ui/a.sub"` (yol sabitleri çeviri değildir, gerçek değeriyle yazılır) |
| yerel sabitler, işlevler, döngüler | normal Python olarak çalışır |
| demet / liste | JSON dizisi, sıra korunur; sözlük anahtarları olduğu gibi (yazım hatalı `sytle` dahil) |

`linear` alanı yalnız ifade doğrusal ise vardır (toplama, çıkarma, sabitle çarpma, sabite gerçek bölme); "sağdan
376" gibi kenara göre konum buradan okunur. Aşağı yuvarlayan bölmede (`(SCREEN_WIDTH - 200) // 2`) `linear` yoktur,
ifade ağacı kullanılır.

Dosya başına JSON'un üst düzeyi: `format`, `source` (yol, paket, kodlama, uygulanan ön dönüşümler), `window`,
`branches`, `loose_decisions`, `modules`, `symbols`, `locale_keys` (durumuyla), `path_constants`,
`module_assignments`, `warnings`. Ayrıca `_index.json` (makine için özet: sayılar, `type` / anahtar / sembol sayımları,
dosya başına durum) ve `_report.md` (insan için).

## Nasıl çalıştırılır

```sh
# (src/ içinde)
cargo run --release -p hyunasf-tools -- uiscript-dump                       # hepsi -> build/uiscript-dump
cargo run --release -p hyunasf-tools -- uiscript-dump -o ../build/baska-klasor
cargo run --release -p hyunasf-tools -- uiscript-dump --include "uiscript/inventory*.py"
cargo run --release -p hyunasf-tools -- uiscript-dump --define app.ENABLE_WOLFMAN_CHARACTER=0 --define SCREEN_WIDTH=800
cargo test -p hyunasf-tools uiscript                                        # testler
```

Bütün koşu release derlemede 1 saniyenin altında sürer (Python betiğiyle ~10 sn idi).

## Sayılar (2026-12-02 koşusu)

| | |
|---|---|
| Betik | 165 (`uiscript/` 128, `locale/common/ui/` 21, `locale/tr/ui/` 16) |
| Değerlendirilen | 164 |
| Değerlendirilemeyen | 1 |
| Ön dönüşüm gerektiren | 1 (aşağıdaki bozuk dosya); geri kalan 164 dosya Python 3 ile doğrudan ayrıştı |
| Farklı `type` değeri | 41; toplam 3778 parça. En sık: `text` 891, `button` 633, `image` 611, `expanded_image` 314, `radio_button` 289, `window` 234, `toggle_button` 116, `grid_table` 77, `titlebar` 56, `slotbar` 54, `board` 53 |
| Farklı sözlük anahtarı | 72 |
| Dökümde kalan sembol | 32: `SCREEN_WIDTH` (325 kez, 80 dosya), `SCREEN_HEIGHT` (274 kez, 86 dosya), `item.*` 25 ad, `player.DRAGON_SOUL_EQUIPMENT_SLOT_START`, `chr.CHARACTER_NAME_MAX_LEN`, `app.VERSION`, çağrı olarak `float` ve `localeInfo.NumberToMoneyString` |
| Modüller | `uiScriptLocale` 153 dosya, `app` 45, `localeInfo` 26, `item` 12, `constInfo` 4, `utils` 2, `player` 1 |
| Sembol içeren koşullu dal | 35 |
| Locale anahtarı | 604 kullanılıyor; 589 dil dosyasında var; **15 bulunamadı** |

Tam listeler `build/uiscript-dump/_report.md` içinde.

## Çözülemeyen dosya

* `uiscript/costumewindow1.py`: `IndentationError`, satır 171. Dosya sekme ve boşluğu karıştırıyor; Python 2
  kuralıyla (sekme = 8'in katı) açılınca `elif` gövdesi 12, ardından gelen `else:` 8 sütunda kalıyor ve hiçbir dış
  düzeyle eşleşmiyor. Bu Python 2'de de hatadır; orijinal client bu dosyayı yükleyemez. Yedek / kullanılmayan
  bir dosya görünümünde (`costumewindow.py` ve `costumewindow_old.py` sorunsuz değerlendi). Düzeltilmedi.

## Bayraklar ve varsayımlar

Bayrak değerleri uydurulmadı. Sıra: `--define`, sonra client kaynağı, yoksa "doğru say" ve rapora yaz.

* Client kaynağı: `Locale_inc.h` içindeki `#define`'lar + `PythonApplicationModule.cpp` içindeki
  `PyModule_AddIntConstant(poModule, "AD", ...)` satırları küçük bir önişlemci taklidiyle okunur (155 `app.*` sabiti).
  35 dalın 26'sı böyle kararlaştı. Örnek: `ENABLE_WOLFMAN_CHARACTER` = 1, `ENABLE_CONQUEROR_LEVEL` = 0,
  `ENABLE_AUTO_SYSTEM` = 0, `NEW_SELECT_CHARACTER` = 0, `ENABLE_ENVIRONMENT_EFFECT_OPTION` = 0.
  **Not:** bu, paketlerle birlikte duran kaynağın söylediğidir; çalışan `.exe` başka bayraklarla derlenmişse fark
  olabilir. `--no-client-source` ile kapatılır, `--define` ile tek tek ezilir.
* Doğru sayılanlar (9 ifade):
  * `SCREEN_WIDTH >= 1036` ve `SCREEN_HEIGHT >= 695` (`locale/common/ui/webwindow.py`, `locale/tr/ui/webwindow.py`):
    ekran boyutuna bağlı; büyük ekran dalı alındı. Küçük ekran dalı için `--define SCREEN_WIDTH=800`.
  * Client kaynağında **hiç olmayan** yedi `app` sabiti: `ENABLE_ADDITIONAL_EQUIPMENT_PAGE`
    (`locale/tr/ui/inventorywindow.py`), `ENABLE_DRAGON_GATE`, `ENABLE_MERCENARY_SYSTEM`, `ENABLE_SUNGMAHEE_GATE`
    (`locale/tr/ui/expandedtaskbar.py`), `ENABLE_SERVER_SELECT_RENEWAL` (`locale/tr/ui/loginwindow.py`),
    `ENABLE_ILLUMINA_INTERFACE`, `ENABLE_MULTILANGUAGE_SYSTEM` (`uiscript/changelookwindow.py`). Gerçek client'ta bu
    satırlar `AttributeError` verir, yani bu betikler orada yüklenemez. Beşi `locale/tr/ui/` altında; client
    `ENABLE_LOCALE_COMMON` açıkken o klasörü değil `locale/common/ui/` klasörünü kullanır (aşağıya bakın).

## T2 için bilinmesi gerekenler

* **Hangi klasör geçerli:** `ENABLE_LOCALE_COMMON` client kaynağında açık, bu yüzden
  `uiScriptLocale.LOCALE_UISCRIPT_PATH` = `locale/common/ui/`. Aynı adlı betik hem `locale/common/ui/` hem
  `locale/tr/ui/` altında varsa client ortak olanı yükler. `locale/tr/ui/` dökümü
  `build/uiscript-dump/locale/tr/ui/` altında yine de duruyor ama klasik temanın kaynağı olarak ortak klasör
  alınmalı. `uiscript/` dosyaları doğrudan `build/uiscript-dump/<ad>.json` olur.
* **Bulunamayan 15 locale anahtarı** iki dosyada: `uiscript/dungeoninfowindow.py` (10 anahtar, `DUNGEON_INFO_*` ve
  `DUNGEON_RANKING_TYPE_TOOL_TIP_0x`) ve `uiscript/dungeonrankingwindow.py` (5 anahtar, `DUNGEON_RANKING*`).
  Yüklenen dört `locale_interface` dosyasının hiçbirinde yoklar; gerçek client'ta bu iki betik büyük olasılıkla
  yüklenemiyor (denenmedi).
* **Bölme:** dosyalar Python 2 için yazılmış; `/` tamsayılarda aşağı yuvarlar. Dökümde iki taraf da tamsayıysa
  işleç `//`, bir taraf ondalıksa `/` yazılır. Türü belirsiz bölme çıkmadı (çıksaydı uyarı olurdu).
* **Kodlama:** 145 dosya UTF-8 (ASCII), 20 dosya Korece (cp949). Dökümdeki ASCII dışı metinlerin hepsi Korece
  yer tutucu (ör. `캐릭터 이름` = "karakter adı"); çalışırken üzerine yazılan metinlerdir. Liste raporun sonunda.
* **Yinelenen anahtar:** `uiscript/tabledungeon.py:344` aynı sözlükte `color` anahtarını iki kez veriyor;
  Python'daki gibi sonuncusu geçerli.
* `uiscript/characterwindow.py` kendi başında `app.SPECIAL_ACTION_START_INDEX = 0` atıyor; dökümde 0 yazıldı.
* `utils` modülü (`FindElementRef`, `ElementAddBefore` ...) sembolik değil: paketteki `root/utils.py` içindeki
  gerçek işlevler çalıştırılır (`Sandbox` sınıfı atılır). İki betik kullanıyor.
* `--source-dir` ile önceden çıkarılmış dosyalar kullanılacaksa klasörde betiklerin yanında `utils.py`,
  `uiscriptlocale.py`, `localeinfo.py` ve `locale/...` dil dosyaları da olmalı; yoksa `utils` sembolik kalır ve
  anahtarların hepsi "bulunamadı" görünür.

## Güvenlik notu

Betikler paketten gelen koddur. Araç `python3 -I` ile çalışır, betiklere `open`, `exec`, `eval`, `compile`
ve gerçek `import` verilmez (import yalnız sahte modül döndürür), betik başına 20 saniye sınırı vardır. Bu bir
kum havuzu güvencesi değildir; yalnız kendi client paketlerimiz için düşünülmüştür.

## Öneriler (karar kullanıcıda)

1. `uiscript/costumewindow1.py` dökümden bilerek dışarıda kalsın (bozuk ve kullanılmıyor görünüyor).
2. T2'de `locale/tr/ui/` dökümleri yok sayılsın, yalnız `uiscript/` + `locale/common/ui/` kullanılsın.
3. Rust client'ın `item.EQUIPMENT_*` gibi 25 sembolün sayısal değerine ihtiyacı olacak; bunlar T2'de client
   kaynağından (`item` modülünün sabitlerini kaydeden dosyadan) okunup tema dosyasına sayı olarak yazılabilir ya da adla bırakılıp Rust
   tarafında eşlenebilir.
