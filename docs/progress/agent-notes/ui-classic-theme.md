# T2: klasik tema üretimi (`uiscript` dökümü -> `.ui` + `.css`)

Durum: **ikinci tur bitti (2026-12-02): `common.css`, ad tablosu, `frame-fill` rengi, `border-*`; çıktı
`build/classic-theme/` altında, incelenmeyi bekliyor.**
Araç: `hyunasf-tools classic-theme` (kod `tools/hyunasf-tools/src/classic_theme/`), ad tablosu
`tools/client-ui/classic-theme-names.json`. İlk sürümü Python betiğiydi (`tools/client-ui/generate-classic-theme.py`);
2026-12-13'te Rust'a taşındı (çıktı bayt bayt aynı, yalnız dosya başlığındaki üretici adı farklı) ve betik silindi.
Kullanım belgesi: `docs/setup/tools.md`, "`classic-theme`" bölümü. Biçim: `docs/client/ui.md`.

`src/` altında hiçbir şeye dokunulmadı, `src/client/app/themes/` altına yazılmadı, biçim genişletilmedi.

## İkinci turun özeti

| Karar | Yapılan |
|---|---|
| Ortak stil dosyası | `build/classic-theme/common.css`: `* { position: absolute; }`, hazır parça kuralları, slotların olağan boyu (32 x 32), 13 paylaşılan düğme görünümü. Ekran dosyalarında yalnız ekrana özgü olan kaldı (bütün `.css` dosyaları 8782 satırdan 5431 satıra indi) |
| `frame-fill` rengi | `thinboard` (17) ve `thinboard_circle` (12) dolgusu `frame-fill` oldu; `thinboard_gold` (6) yardımcı parçayla kaldı |
| `border-*` | `boxed_board` (1) `border-color` ile; `box` (3) tek yardımcı parçanın iç kenarlığıyla; slot çubuğu (46) ve kaydırma yuvası (10) dört çizgiyle **kaldı** (alt ve sağ çizgi dikdörtgenin dışında, aşağıda) |
| Yardımcı parça | çizgi 240 -> **224**, kutu çerçevesi 0 -> **3** (12 çizginin yerine), dolgu 35 -> **6** |
| Ad tablosu | `classic-theme-names.json`; ilk giriş envanter (`inventorywindow` -> `inventory`, 23 kimlik, 2 ek parça) |
| Sayfalar | Temada sayfa yok, bütün sayfalar görünür yazılıyor; hangi parçaların sayfa olduğu aşağıdaki tabloda |
| Görüntü | 136 ekranın önizlemesi tur öncesi / sonrası karşılaştırıldı: 133'ü bayt bayt aynı, 3'ü bilerek değişti (aşağıda) |

## Ne yapıldı

T1 dökümündeki (`build/uiscript-dump/`) her ekran iki dosyaya çevrilir: yapı (`<ekran>.ui`) ve stil (`<ekran>.css`).
Ekran adı döküm dosyasının adıdır (`inventorywindow`). Kaynak yalnız `uiscript/` ve `locale/common/ui/` dökümleri;
aynı adlı ekran ikisinde de varsa `locale/common/ui/` alınır (12 ekran). `locale/tr/ui/` kullanılmaz.

Çevirinin dayandığı kaynaklar:

* Paketteki `root/ui.py` (`hyunasf-tools pack extract ui.py` ile çıkarıldı): `PythonScriptLoader.LoadChildren` /
  `LoadElement*` (hangi tür hangi anahtarı okur) ve hazır parça sınıfları (`Board`, `BoardWithTitleBar`, `TitleBar`,
  `HorizontalBar`, `ThinBoard`, `ThinBoardGold`, `ThinBoardCircle`, `SlotBar`, `Gauge`, `ScrollBar`, `ThinScrollBar`,
  `SliderBar`, `Button.SetText` / `SetListText`).
* Client kaynağı `EterPythonLib/PythonWindow.cpp`: `CWindow::UpdateRect` (hizalama), `CButton::SetUpVisual` ve
  `CImageBox::LoadImage` (boy resimden), `CExpandedImageBox::SetScale` / `SetRenderingRect`, `CBar3D` (slot çubuğu
  renkleri), `CAniImageBox::AppendImage`; `PythonGridSlotWindow.cpp` `ArrangeGridSlot`;
  `EterLib/GrpExpandedImageInstance.cpp` (kırpma dikdörtgeninin anlamı).
* Resim boyları paketlerden okunur (`.sub`: left / top / right / bottom; `.tga`, `.dds`, `.png`, `.jpg`: başlık) ve
  `build/classic-theme-picture-sizes.json` içinde saklanır.

## Nasıl çalıştırılır

```sh
# (src/ içinde)
cargo run --release -p hyunasf-tools -- classic-theme                       # build/uiscript-dump -> build/classic-theme
cargo run --release -p hyunasf-tools -- classic-theme --include "inventory*"
cargo run --release -p hyunasf-tools -- classic-theme --verify              # her ekranı interface_viewer ile de çizer
cargo run --release -p hyunasf-tools -- classic-theme --verify --viewer ../build/agent-tool-developer/release/interface_viewer
cargo run --release -p hyunasf-tools -- classic-theme --names ../tools/client-ui/classic-theme-names.json   # varsayılan
cargo test -p hyunasf-tools classic_theme                                   # testler
```

Bütün koşu 1 saniyenin altında (resim boyları paketlerden doğrudan okunur);
`--verify` yaklaşık 4 saniye ekler. `--include` ile koşulduğunda `_report.md` yalnız o ekranları anlatır; `common.css`
yine bütün ekranlardan üretilir (ortak olan, yazılan ekran sayısına göre değişmesin diye). Tam koşu, çıktı klasöründe
artık üretilmeyen **üretilmiş** dosyaları siler (`inventorywindow.*` böyle gitti).

## Sayılar (2026-12-02, ikinci tur)

| | |
|---|---|
| Yazılan ekran | 136 + `common.css` (148 dökümden; 12'si iki klasörde de vardı) |
| Yazılamayan ekran | 0 |
| Kaynak parça | 3048 |
| Karşılığı olmayan türde parça | 137 (16 tür; `boxed_board` artık tam yazılıyor) |
| Paketlerde bulunamayan resim | 18 farklı yol |
| Yardımcı parça | 224 kabartma çizgisi (`line.edge-*`), 3 kutu çerçevesi (`panel.box-outline`), 6 dolgu (`panel.thin-board-gold-fill`) |
| `interface_viewer` (1024 x 768, `common.css` ile) | **127 temiz, 9 uyarılı, 0 ayrışmadı** |
| Aynı dosyada çakıştığı için sayı eklenen kimlik | 51 (20 ekranda) |
| Adsız parça | 0 (tek adsız kök `loadingwindow`, ekran adını aldı) |

Tam listeler `build/classic-theme/_report.md` içinde. Çizimler `build/classic-theme-preview/<ekran>.png`; ilk turun
çıktısı ve çizimleri karşılaştırma için `build/classic-theme-round1/` ve `build/classic-theme-preview-round1/` altında
(aynı, yeni görüntüleyiciyle çizildi).

### Uyarılar ile 18 eksik resim

Görüntüleyici artık okuyamadığı resmi `uyarı:` satırıyla bildiriyor; 9 ekranda 26 farklı resim için uyarı var.
"18 eksik resim tam olarak bunlar" **değil**, iki yönde de fark var:

| | Resim | |
|---|---|---|
| Üreticinin bulamadığı, görüntüleyicinin de uyardığı | 10 | `anti_exp_01.png` (4 görev çubuğu), `new_options/{close,ok,reload}_norm.tga`, `changelook/ingame_convert2.tga`, balık tutma kareleri (5) |
| Yalnız üreticide | 8 | `anti_exp_02/03.png`, `new_options/{close,ok,reload}_{hover,down}.tga`: hepsi düğmelerin `:hover` / `:pressed` resmi. **Doğrulanamadı:** bu düğmelerin olağan resmi de eksik, boyları resimden geldiği için alanları sıfır; `hover=` / `pressed=` ile çizdirince de görüntüleyici bu resimleri yüklemeye çalışmıyor |
| Yalnız görüntüleyicide | 16 | `gameoption/sky*d.dds` (12, `game_option_1_4`) ve `inventory/equipment_new_{base,buffi,costume,pendants}.dds` (`inventorywindowex`): **paketlerde var**, üretici boylarını okuyor (85 x 51, 180 x 187), görüntüleyici çözemiyor: `görseli çözülemedi: The Image's dimensions are either too small or too large` |

Son satır tema üretiminin değil resim yükleyicinin konusu (`src/` tarafı): eni ve boyu 4'ün katı olmayan DDS
dosyaları. Ortak noktalarının bu olduğu yalnız boylardan çıkarıldı, çözücünün kodu okunmadı.

## Tür eşlemesi

| Orijinal tür | Temada |
|---|---|
| kök, `window` | `window#...` (kök), `panel` (iç pencereler) |
| `text` | `text`; renk `text-color`, `fontsize: LARGE` -> `font-size: 14`, `fontname "Tahoma:16"` -> `font-size: 16` |
| `button`, `radio_button`, `toggle_button` | `button`; `over_image` -> `:hover`, `down_image` -> `:pressed` (seçilebilenlerde ayrıca `:selected`), `disable_image` -> `:disabled` |
| düğmenin `text` anahtarı | `text.button-label` alt parçası (ortada); `text_x` varsa `text#<düğme>-label.button-label-left` |
| `tooltip_text` | `tooltip "..."` alt parçası |
| `slot` | pencerenin kendisi yazılmaz; her girdi üst parçanın içinde ayrı bir `slot#...` |
| `grid_table` | `slots` (`columns`, `rows`, `cell-size`, `gap`; zemin `image` + `image-fit: tile`) |
| `image` | `image` (boy resimden) |
| `expanded_image` | `image`; ölçek -> `width` / `height` (resim gerilir); `rect` sağ / alt -> `width` / `height` + `image-fit: tile` (uzatma da kırpma da) |
| `board` | `panel.board` (`frame-corners` / `frame-edges` / `frame-fill`) |
| `board_with_titlebar`, `board_with_titlebar_without_button` | `panel.board` + `panel#<kimlik>-title-bar.title-bar` (8, 7; tahtadan 15 dar) + `text#<kimlik>-title` + kapatma düğmesi. İkisi de `BoardWithTitleBar` kurar, yani "without_button" türünde de düğme vardır |
| `titlebar` | `panel.title-bar` + `button#close.close-button { tooltip "@UI_CLOSE" }` |
| `horizontalbar` | `panel.horizontal-bar` (iki uç + döşenen orta) |
| `thinboard`, `thinboard_circle` | `panel.thin-board` / `.thin-board-circle`: çerçeve + `frame-fill: #00000082` / `#000000`. Dolgu (`Base`) tam olarak kenar resimlerinin bıraktığı alansa (içe çekme 16 / 4 = kenar resminin kalınlığı; üretici resim boylarından denetler); değilse `panel.thin-board...-fill` yardımcı parçası |
| `thinboard_gold` | `panel.thin-board-gold` (çerçeve) + `panel.thin-board-gold-fill` (0,8 saydamlıkta döşenen resim; `frame-fill` saydamlık taşımaz) |
| `slotbar` | `panel.slot-bar` (siyah zemin) + dört `line.edge-*` (üst ve sol `#333333`, alt ve sağ `#b3b3b3`) |
| `bar` | `panel` + `background` |
| `box` | `panel` + `panel.box-outline` (parçadan bir piksel geniş ve yüksek; rengi `#<kimlik> .box-outline { border-color }`) |
| `boxed_board` | `panel` + `background` + `border-color: #4d4d4d` (yardımcı parça yok) |
| `line` | `line` (1 piksel kalın, `background`); eğik çizgi yok |
| `gauge` | `gauge.gauge` (yuva) + `image#<kimlik>-fill.gauge-fill` (dolgu, tam dolu) |
| `scrollbar` | `scrollbar.scroll-bar` + yuva, `#<kimlik>-handle`, `button#<kimlik>-up`, `button#<kimlik>-down` |
| `thin_scrollbar` | `scrollbar` + üç düğme |
| `sliderbar` | `slider.slider` (zemin, tutamağın yolu) + `image#<kimlik>-cursor.slider-cursor` (tutamak: kit ilk alt parçayı yürütür, 2026-12-30) |
| `ani_image` | `image` (ilk kare); kare sayısı ve gecikme `.ui` içinde yorum olarak |
| `editline`, `editline_centered` | `input` (düz kutu); `input_limit`, `secret_flag`, `only_number`, `multi_line`, başlangıç metni `.ui` içinde yorum olarak |
| `listbox`, `listbox2`, `listboxex`, `candidate_list` | `list` (düz kutu) |
| `mark`, `checkbox_biolog`, `render_target`, `scrollbar_flat`, `new_scrollbar` | `mark`, `checkbox`, `viewport`, `scrollbar` (düz kutu, yalnız yer / boy) |
| `base_button`, `horizontal_separator` | **yazılmadı**: `LoadChildren` bu türler için dal içermez, orijinal de kurmaz (3 parça, `changelookwindow`) |

## Kimlik kuralı

1. Adlı parça: orijinal `name` küçük harfe çevrilir, alt çizgi / boşluk / nokta tireye döner, büyük harf sınırları da
   tireyle ayrılır: `Inventory_Tab_01` -> `inventory-tab-01`, `TitleBar` -> `title-bar`, `DSSButton` -> `dss-button`.
   Harfle başlamayan ad `part-` öneki alır.
2. Kök: aynı kural (`InventoryWindow` -> `window#inventory-window`); adsız kök ekran adını alır.
3. Adsız parça (`NONAME` / boş): `<üst parçanın kimliği>-<tür>`. Bu koşuda yok.
4. Çakışma: aynı dosyada ikinci kez geçen kimlik belge sırasıyla `-2`, `-3`... alır (51 kimlik; liste raporda).
   Çoğu, sayfaları aynı adları yineleyen ekranlarda (`characterwindow`, lonca sayfaları).
5. Slot: sembol indeksinden ad üretilir, modül atılır: `item.EQUIPMENT_BELT` -> `slot#equipment-belt`,
   `item.COSTUME_SLOT_START + 1` -> `slot#costume-slot-start-plus-1`. Sayısal indeks: `<slot penceresinin kimliği>-<indeks>`
   (kimlik `slot` ile bitmiyorsa araya `-slot` girer): `EquipmentSlot` + 4 -> `slot#equipment-slot-4`.
6. Üretilen parçalar: `<kimlik>-title-bar`, `<kimlik>-title`, `<kimlik>-label`, `<kimlik>-fill`, `<kimlik>-handle`,
   `<kimlik>-up`, `<kimlik>-down`, `<kimlik>-cursor`, `<kimlik>-anchor`.
7. Kapatma düğmesi: ekrandaki ilk başlık çubuğununki `close` olur (ekranı kapatan kimlik); sonrakiler
   `<başlık çubuğu>-close` (5 ekranda 12 düğme).
8. Yardımcı parçalar (kenar çizgileri, kutu çerçevesi, altın ince tahta dolgusu, ortadaki düğme yazısı, ipucu)
   kimliksizdir; yalnız sınıfla biçimlenir.
9. **Ad tablosu** bu kurallardan sonra uygulanır: tablodaki kimlikler yeni adını alır, tabloda olmayan her şey
   yukarıdaki kuralla kalır (aşağıda).

## Ad tablosu (`tools/client-ui/classic-theme-names.json`)

**Ek (2026-12-02, PO):** ekran girdisine `"centered": true` anahtarı eklendi: pencere betikteki konumu yerine ekranın
ortasında açılır (orijinalde pencerenin Python sınıfı `SetCenterPosition` çağırır; döküm bunu görmez). İlk
kullananlar `questiondialogitem` -> `item-question` ve `popupdialog` -> `popup` (betikteki x konumları ortayı
tutmuyordu: 340 genişlikte pencere ortanın 125 solundan başlıyordu). Test: `NameTableTests`, `RealDumpTests`.

Elle düzenlenen veri dosyası; üretici kodunda envantere özel hiçbir şey yok. Ekran başına üç alan: `screen` (dosya
adı), `identifiers` (üretilen -> yeni), `additional_parts` (betikte olmayan parçalar: `parent`, `kind`, isteğe bağlı
`identifier`, `classes`, `text`; üst parçanın sonuna eklenir). Hata durumları (`NameTableError`, hiçbir dosya
yazılmaz): tablodaki ekran dökümde yok; kaynak kimlik ekranda yok; yeni ad başka bir kimlikle (yeniden adlandırılmış
ya da adlandırılmamış) çakışıyor; iki ekran aynı dosya adına düşüyor ya da ad `common`; ek parçanın üst parçası yok /
kimliği zaten var; bilinmeyen anahtar; geçersiz ad.

İlk giriş envanter: `inventorywindow` -> `inventory`, verilen tablodaki 23 kimlik, iki ek parça
(`image#equipment` içine `tooltip#equipment-tooltip`, `slots#bag` içine `tooltip#bag-tooltip`; yazısız). `close`,
`board`, `title-bar`, `money`, `cheque`, `money-slot`, `cheque-slot`, `money-icon`, `cheque-icon`, `mall-button`,
`costume-button` tabloda yok, olduğu gibi kaldı. `#money` / `#cheque` yer tutucuları (`123456789`, `99`) dosyada.
Tabloda olmayıp üretilen adıyla kalanlar: sekme yazıları `equipment-tab-01-print`, `-02-print`,
`inventory-tab-01-print` ... `-04-print` (ekran mantığı kullanmıyor).

**İndeks -> ad eşlemesi kaynaktan doğrulandı, tabloyla aynı.** Betik (`locale/common/ui/inventorywindow.py`)
`EQUIPMENT_START_INDEX + 0 ... + 10` yazar; `GameLib/ItemData.h` `EWearPositions`: `WEAR_BODY` 0, `WEAR_HEAD` 1,
`WEAR_FOOTS` 2, `WEAR_WRIST` 3, `WEAR_WEAPON` 4, `WEAR_NECK` 5, `WEAR_EAR` 6, `WEAR_UNIQUE1` 7, `WEAR_UNIQUE2` 8,
`WEAR_ARROW` 9, `WEAR_SHIELD` 10; `UserInterface/GameType.h` `c_Equipment_Body = c_Equipment_Start + WEAR_BODY` ...
ve `PythonItemModule.cpp` bunları `item.EQUIPMENT_BODY` ... olarak verir (`EQUIPMENT_SHOES` = `WEAR_FOOTS`). Kemer:
`item.EQUIPMENT_BELT` = `c_Equipment_Start + WEAR_BELT`.

## Konum ve boy

* Her parça `position: absolute`; `left` / `top` üst parçaya göredir.
* Hizalama (`CWindow::UpdateRect`, `_USE_CPP_RTL_FLIP` tanımsız dalı): `right` -> `left = üst genişlik - x`;
  `bottom` -> `top = üst yükseklik - y`; yatay `center` -> `üst / 2 - kendi / 2 + x` (iki bölme ayrı ayrı aşağı
  yuvarlanır); dikey `center` -> `(üst - kendi) / 2 + y`. Üst parçanın boyu sabitse sonuç düz sayıdır.
* Ekran boyuna bağlı ifadeler üst parçanın payına çevrilir:
  * `SCREEN_WIDTH - 176`, genişlik 176 -> `right: 0`; `SCREEN_HEIGHT - 37 - 565`, yükseklik 565 -> `bottom: 37`.
  * `(SCREEN_WIDTH - 200) // 2` -> `left: 50%; margin: 0 0 0 -100`.
  * `SCREEN_HEIGHT * 156 // 600 - 84` -> `top: 26%; margin: -84 0 0 0`.
  * Genişlik `SCREEN_WIDTH` -> `width: 100%`; "üst parça kadar, eksi sabit" -> iki kenar birden
    (`left: 263; right: 0; width: auto`). `width: auto` gerekli: resmi olan parça, genişlik yazılmamışsa resminin
    genişliğini alır.
* **Yaklaşık olanlar:** aşağı yuvarlayan bölme gerçek bölme olarak yazıldı; fark en çok 1 piksel. 36 ekranda 199 konum.
* **Çevrilemeyen:** `56000 // SCREEN_HEIGHT` (`refinedialog` ve `refinedialog_old`, kök `y`): ekran boyuna bölme, pay
  olarak yazılamaz. 1024 x 768'e göre sabit sayı (72) yazıldı.
* Yazı: orijinalde yazı parçasının boyu 0'dır ve metin o noktaya hizalanır. `text_horizontal_align: center` ->
  `width: 0; text-align: center`; `right` -> `width: 0; text-align: end`; `text_vertical_align: center` ->
  `height: 0; text-align: <yatay> center`; `all_align` -> `left: x; top: y; width: 100%; height: 100%;
  text-align: center center`.
* Alt parçası olan yazı (49 parça, 8 ekran): tema biçiminde yazı yaprak olduğundan, yazının yerine boyu 0 olan
  `panel#<kimlik>-anchor` konur; yazı ve alt parçaları onun içindedir.

## Sürükleme ve fare

* Kökte `movable` varsa kök `drag: window` alır. `attach` bayraklı parça, üst parçası sürüklüyorsa o da sürükler
  (zincir). `titlebar` ve `horizontalbar` sınıfları `attach` bayrağını kendileri ekler. Sonuç dosya başına tek kural:
  `#inventory-window, #board, #title-bar { drag: window; }`.
* `not_pick` -> `pointer: none`. Bütün `text` parçaları da `pointer: none` (orijinalde boyları 0 olduğundan fareyi
  hiç tutmazlar; bizde boyu yazıdan gelir ve başlık çubuğunu sürüklemeyi engellerdi).
* `float`, `ltr` yok sayılır. `limit`, `animate`, `ignore_size` karşılıksız (birer kez).

## Stil dosyalarının düzeni

**`common.css`** (her ekranın dosyasından önce yüklenir): `* { position: absolute; }`; `SHARED_RULES` tablosundan en
az bir ekranın kullandığı kurallar (tahta, başlık çubuğu, kapatma düğmesi, yatay çubuk, ince tahtalar, kabartma
çizgileri, slot çubuğu, kutu çerçevesi, ölçer, kaydırma çubukları, sürgü, düğme yazıları, `text`, `slot`,
`tooltip`); temadaki slotların olağan boyu (`slot { width: 32; height: 32; }`); paylaşılan düğme görünümleri.
Değişken (`$ad`) kullanılmadı.

**`<ekran>.css`**: ekrandaki slotların olağan boyu ortak boydan farklıysa `slot { ... }` (3 ekran); ortak dosyaya
taşınmayan düğme görünümleri; sürükleme kuralı (`#inventory, #board, #title-bar { drag: window; }`); belge sırasıyla
kimlik kuralları. Bildirimlerde önce yer ve boy gelir.

**Düğme görünümü sınıfları.** Bir ekranda birden çok düğme aynı resimleri kullanıyorsa görünüm sınıf olur (ad ilk
resmin dosya adından: `tab_button_large_half_01.sub` -> `.tab-button-large-half`); tek düğmenin resimleri kendi kimlik
kuralında kalır. Taşıma kuralı: **aynı sınıf adı + aynı görünüm birden çok ekranda** -> `common.css`; tek ekranda ->
ekranda; aynı sınıf adı farklı görünümle -> çakışma, ekranlarda kalır ve raporlanır. Resim yolları büyük / küçük harf
ve eğik çizgi farkı gözetilmeden karşılaştırılır. Sınıf adı ortak kuralların sınıf adlarından birini alamaz.

İkinci turda eklenen ad kuralı: seçilebilen düğmelerin (`radio_button`, `toggle_button`) görünümü `-selectable` eki
alır. Nedeni: bu ek olmadan en sık altı sınıfın üçü (`.middle-button` 31 ekran, `.small-button` 15, `.large-button`
12) yalnız "bir ekranda düz düğme, öbüründe seçilebilen düğme" (kuralda `:selected` var / yok) yüzünden çakışıyor ve
ortak dosyaya çıkamıyordu.

| Ortak dosyaya taşınan (13) | |
|---|---|
| düz | `.accept-button`, `.large-button`, `.middle-button`, `.mouse-button-move`, `.parameter-slot-02`, `.small-button` |
| seçilebilen | `.check-0-selectable`, `.middle-button-selectable`, `.radio-unselected-selectable`, `.skill-tab-button-selectable`, `.small-button-selectable`, `.tab-button-large-half-selectable`, `.toggle-unselected-selectable` |

| Kalan çakışma (3) | Ekranlar | Fark |
|---|---|---|
| `.btn-minus` | `characterwindow`, `characterwindownewae` / `characterwindownew` | `windows/btn_minus_*.sub` / başka klasörden `btn_minus_*.tga` |
| `.btn-plus` | `characterwindow`, `characterwindownewae`, `createcharacterwindow` / `characterwindownew` | aynı (`.sub` / `.tga`) |
| `.x-large-button` | `selectcharacterwindow`, `skillpointresetdialog`, `systemdialog` (3 tür) / `restartdialog` | `restartdialog` ayrıca `disable_image` veriyor (`:disabled` kuralı) |

## Üretilen `inventory` ile elle yazılmış taslağın karşılaştırması (ikinci tur)

`build/classic-theme/inventory.*` + `common.css` ile `src/client/app/themes/classic/inventory.*` + `common.css`, ikisi de
1024 x 768 yüzeyde (`build/classic-theme-compare/inventory-handwritten.png`, `inventory-generated.png`; yan yana +
fark, 2 kat büyütülmüş: `inventory-side-by-side.png`). 4161 piksel farklı, hepsi pencerenin içinde, yedi bölgede:

| Bölge (pencereye göre) | Piksel | Neden |
|---|---|---|
| başlık (satır 13-24) | 993 | taslak "Envanter" yazıyor, üretilen `@INVENTORY_TITLE` (çeviri tablosu henüz okunmuyor); renk `#dadada` / beyaz |
| 88-119, 38-69 | 939 | kostüm düğmesi (`#costume-button`): taslakta yok |
| 124-161, 140-173 | 1100 | ejderha taşı düğmesi (`#dragon-soul-button`): taslakta yok |
| 128-159, 181-193 | 374 | market düğmesi (`#mall-button`): taslakta yok. Alt yarısı II. ekipman sekmesinin altında kalıyor (betikte sekmeler sonra gelir) |
| ekipman sekme yazıları (199-207) | 72 | yazı rengi: üretilen `#dadada` (`LoadElementText` varsayılanı), taslak beyaz |
| çanta sekme yazıları (229-237) | 207 | aynı |
| para / çek (543-552) | 476 | yer tutucu `123456789` / `99`, taslakta `0`; renk |

Tahta, başlık çubuğu, kapatma düğmesi, ekipman zemini, 12 slot, sekmeler, 5 x 9 ızgara, para / çek kutuları ve
ikonları piksel piksel aynı. **Kimlikler artık aynı:** taslaktaki her kimlik üretilende var,
`inventory_screen.rs` içindeki her tırnaklı ad üretilende var. Üretilende fazladan: `dragon-soul-button`,
`mall-button`, `costume-button` ve altı sekme yazısı (`equipment-tab-01-print` ...).

Görüntüye yansımayan farklar (taşırken bilinmeli):

* Taslağın `common.css` dosyası `.board` ve `.title-bar` kurallarına `drag: window` koyuyor; üretilen, betikteki
  `movable` / `attach` bayraklarından ekran başına kimlik kuralı yazıyor (`#inventory, #board, #title-bar`). Bayrağı
  olmayan tahtalar sürüklememeli, o yüzden sınıfa taşınmadı.
* Sekme sınıfları: taslak `.tab-small` / `.tab-half`, üretilen `.tab-button-small-selectable` (yalnız envanterde
  geçtiği için `inventory.css` içinde) / `.tab-button-large-half-selectable` (`common.css` içinde).
* Düğme yazısı: taslak `button text { ... }` ortak kuralı, üretilen betikteki `all_align` yazıları için kimlik
  kuralı (`#equipment-tab-01-print { ... text-align: center center; }`) ve `Button.SetText` yazıları için
  `.button-label`.
* İpucu yazıları: taslak "Kapat", "1. Envanter"; üretilen `@UI_CLOSE`, `@INVENTORY_PAGE_BUTTON_TOOLTIP_1`.
* Başlıkta sıra: üretilende önce `button#close`, sonra `text#title` (orijinalde başlık çubuğu düğmeyi kendi kurar).

## İkinci turdan önce / sonra önizleme karşılaştırması

İlk turun çıktısı aynı (yeni) görüntüleyiciyle yeniden çizildi (`build/classic-theme-preview-round1/`), ikinci turun
çizimleriyle (`build/classic-theme-preview/`) 136 ekran piksel piksel karşılaştırıldı (RGBA, dört kanal).
**133 ekran bayt bayt aynı**: ortak dosyaya ayırma, `frame-fill` rengi, sınıf adı değişiklikleri ve ad tablosu
görüntüyü değiştirmedi. Değişen 3 ekran, üçü de bilerek:

| Ekran | Piksel | Neden |
|---|---|---|
| `biologmanagerwindow` | 1316 | `boxed_board`: ilk turda dört çizgi slot çubuğu gibi yazılmıştı (alt ve sağ çizgi bir piksel dışarıda) ve rengi `#4c4c4c` idi. `ui.py` `BoxedBoard.UpdateBoard` dört `Bar`'ı tahtanın **içine** koyar; şimdi `border-color: #4d4d4d` (iç kenarlık). İlk turun hatası düzeldi |
| `fishingwindow` | 2 | iki `box`: sağ alt köşe pikseli. `RenderBox3d` alt çizgiyi `ex + 1`'e kadar çizer; ilk turda bu piksel eksikti |
| `fishinggamewindow` | 1 | bir `box`: aynı |

Renk farkının nedeni: 0..1 kanal değerleri ilk turda Python `round` ile bayta çevriliyordu (yarımlar çift sayıya:
0,3 -> 76). Client `D3DXCOLOR::operator DWORD` kullanır: tek duyarlıkta `(DWORD)(kanal * 255.0f + 0.5f)`, yani
0,3 -> 77, 0,7 -> 179. Üretici artık böyle hesaplıyor (`channel_byte`); bu dökümde etkilenen tek değer buydu.

## Yardımcı parçalar: neyin yerini ne aldı

| Orijinal | İlk tur | İkinci tur | Neden |
|---|---|---|---|
| `thinboard` (17), `thinboard_circle` (12) | 29 `...-fill` parçası | `frame-fill: <renk>` | `Base` (`CORNER_WIDTH`, `CORNER_HEIGHT`) konumunda ve `en - 2 x köşe` boyunda; kenar resimleri 16 / 4 kalın, yani `paint_frame`'in bıraktığı alanla aynı. Üretici bunu resim boylarından denetler |
| `thinboard_gold` (6) | 6 `...-fill` | 6 `...-fill` (kaldı) | dolgu 0,8 saydamlıkta resim; özellik yok |
| `boxed_board` (1) | 4 çizgi | `background` + `border-color` | dört `Bar` tahtanın iç kenarında, 1 piksel; taban onların içinde. Kenarlık saydam olmadığı için zemin + iç kenarlık aynı pikselleri verir |
| `box` (3) | 12 çizgi | 3 `panel.box-outline` | çizgiler parçanın değil, parçadan bir piksel geniş ve yüksek dikdörtgenin iç kenarlığına düşüyor; o boyda tek yardımcı parça (`right: -1; bottom: -1`) `border-color` taşıyor |
| `slotbar` (46), kaydırma yuvası (10) | 224 çizgi | 224 çizgi (kaldı) | alt ve sağ çizgi dikdörtgenin dışında (aşağıda) |

### Slot çubuğunun çizgileri: kaynaktan doğrulama

İlk turdaki varsayım ("alt ve sağ çizgi dikdörtgenin bir piksel dışına düşer") **client kaynağıyla doğrulandı,
ekran görüntüsüyle doğrulanmadı.**

* `ui.py` `SlotBar` yalnız `wndMgr.RegisterBar3D` çağırır; çizim `EterPythonLib/PythonWindow.cpp`
  `CBar3D::OnRender`: `RenderBar2d(left, top, right, bottom)`, sonra koyu renkle
  `RenderLine2d(left, top, right, top)` ve `(left, top, left, bottom)`, açık renkle
  `RenderLine2d(left, bottom, right, bottom)` ve `(right, top, right, bottom)`. `m_rect.right = left + genişlik`,
  `m_rect.bottom = top + yükseklik` (`CWindow::UpdateRect`).
* `EterLib/GrpScreen.cpp`: `RenderBar2d` -> `RenderBar3d`, dört köşesi bu koordinatlarda bir üçgen şeridi, yani
  `left <= x < right`, `top <= y < bottom` piksellerini doldurur. `RenderLine2d` -> `RenderLine3d`, aynı
  koordinatlarda `D3DPT_LINELIST`; izdüşüm `D3DXMatrixOrthoOffCenterRH(0, en, boy, 0)`, görüntü ve dünya matrisi
  birim (`CPythonGraphic::SetInterfaceRenderState`), yarım piksel kaydırma yok.
* Sonuç: üst çizgi `top` satırında, sol çizgi `left` sütununda (dolgunun ilk satırı / sütunu, içeride); alt çizgi
  `bottom` satırında, sağ çizgi `right` sütununda, yani dolgunun son satırından / sütunundan bir sonraki pikselde
  (dışarıda). Çizgiler son pikseli boyamaz (Direct3D çizgi kuralı): alt çizgi `left .. right - 1`. Bunu kaynağın
  kendisi de varsayıyor: `RenderBox3d` kutuyu kapatmak için alt çizgiyi `ex + 1.0f`'e kadar uzatır.
* Bu yüzden `border-color` (iç kenarlık) aynı pikselleri vermez; dört `line.edge-*` kaldı: `.edge-bottom { top: 100% }`,
  `.edge-right { left: 100% }`. Renkler `D3DXCOLOR(0.2)` = `#333333`, `D3DXCOLOR(0.7)` = `#b3b3b3`.
* **Doğrulanmayan:** ekran kartının çizgiyi gerçekten bu piksellere koyduğu. Direct3D 9 belgesindeki kurala ve
  kaynağa göre yazıldı; orijinal client'ın ekran görüntüsüyle karşılaştırılmadı.

Yarı yarıya bir seçenek var (uygulamadım, karar sizde): üst ve sol çizgi içeride olduğundan
`border-color: #333333; border-width: 1 0 0 1` ile yazılıp yalnız alt ve sağ çizgi yardımcı parça kalabilir
(224 -> 112). "Dışarı düşüyorsa yardımcı parçalar kalsın" dendiği için dördü de bırakıldı.

## Sayfa parçaları (ekran mantığı için)

Temada sayfa yok; bütün sayfalar görünür yazılır ve ekran mantığı açık olmayanları `ScreenView::set_hidden` ile gizler.
Aşağıdaki tablolar client'ın ekran kodundan (root paketi, `hyunasf-tools pack extract` ile `build/tmp/t2/root/*.py`)
çıkarıldı: hangi parçalar birbirinin seçeneği, hangi düğme hangisini açıyor, hangisi yüklenince gizleniyor. Kimlikler
üretilen `.ui` dosyalarındaki kimliklerdir. Taramayı bir alt ajan yaptı; kanıt satırlarından üçünü kendim denetledim
(`uicharacter.py:346`, `uiinventory.py:380`, `:500-506`), gerisinde satır numarası bir iki satır kayık olabilir.
"çıkarım" yazan satırlar koddan doğrulanmadı.

**Envanter için not:** bu client'ta hiçbir ekran kodu `inventorywindow.py` yüklemiyor; `uiinventory.py:380`
`UIScript/InventoryWindowEx.py` yüklüyor (üretilen `inventorywindowex`). Sözleşmedeki `inventory` klasik düzendir;
gerçek client'ın açtığı pencere değil. `inventorywindowex` içinde ekipman sekmeleri gerçek parça sayfalarıdır
(`equipment-window` / `costume-window` / `buffi-window`), para / çek parçaları yüklenince gizlenir.

### Önemli bulgu: dört giriş ekranının kodu temayla eşleşmiyor

`loginwindow`, `selectcharacterwindow`, `createcharacterwindow`, `selectempirewindow` için çıkarılan kod (`intrologin.py`, `introselect.py`, `introcreate.py`, `introempire.py`) özelleştirilmiş bir düzen bekliyor (`Board_Channel`, `btn_login`, `slot_%d`, `shinsoo_btn` ...). Temadaki `.ui` dosyaları ise klasik düzenden üretilmiş (`connect-board`, `login-board`, `server-board`, `empire-flag-a` ...). Kodun aradığı adların çoğu `.ui` içinde yok (login 1/7, select 4/21, create 0, empire 0). Bu dört ekranın sayfaları koddan doğrulanamadı; aşağıdaki satırları yalnızca parça adlarından yapılan çıkarımdır.

### Sayfa grupları

| Ekran | Grup | Sayfa parçaları (kimlik) | Değiştiren düğmeler | İlk açık olan | Kanıt | Doğrulandı mı |
|---|---|---|---|---|---|---|
| characterwindow | Ana sekmeler (sayfa) | `character-page`, `skill-page`, `emoticon-page`, `quest-page` | `tab-button-01`→character, `tab-button-02`→skill, `tab-button-03`→emoticon, `tab-button-04`→quest | `character-page` (STATUS) | uicharacter.py:346 (pageDict), :339 (tabButtonDict), :693, :788-813 (SetState), :744 (ilk durum) | evet |
| characterwindow | Sekme görseli (sayfayla birlikte değişir) | `tab-01`, `tab-02`, `tab-03`, `tab-04` | aynı düğmeler, aynı sıra | `tab-01` | uicharacter.py:332 (tabDict), :802-812 | evet |
| characterwindow | Başlık çubuğu (sayfayla birlikte değişir) | `character-title-bar`, `skill-title-bar`, `emoticon-title-bar`, `quest-title-bar` | aynı düğmeler, aynı sıra | `character-title-bar` | uicharacter.py:352 (titleBarDict), :808-811 | evet |
| characterwindow | Beceri grubu gösterimi (kip) | `active-skill-group-name` ile `skill-group-button-1`/`-2`/`-3` birbirinin seçeneği: grup yokken 1+2 görünür, ad ve 3 gizli; grup var + at becerisi varken 1+2+3 görünür, ad gizli; grup var + at yokken yalnız ad görünür | düğme değil, karakter durumu | duruma bağlı | uicharacter.py:1601-1634 | evet |
| characterwindownew | Ana sekmeler | `character-page`, `skill-page`, `emoticon-page`, `quest-page` + başlıklar `character-title-bar`, `skill-title-bar`, `emoticon-title-bar`, `quest-title-bar` | `tab-character`, `tab-skill`, `tab-emoticon`, `tab-quest` (bu dosyada `tab-01..04` / `tab-button-01..04` yok) | `character-page` | characterwindow ile aynı mantık varsayıldı | çıkarım: hiçbir kod `characterwindownew.py` yüklemiyor (`uicharacternew.py:724` de `CharacterWindow.py` yüklüyor); düğme eşleşmesi yalnızca kimlik adından |
| characterwindownewae | Ana sekmeler | sayfalar `character-page`, `skill-page`, `emoticon-page`, `quest-page`; görseller `tab-01..04`; başlıklar `character-title-bar`, `skill-title-bar`, `emoticon-title-bar`, `quest-title-bar` | `tab-button-01..04` aynı sırayla | `character-page` | characterwindow ile aynı kimlikler | çıkarım: bu dosyayı yükleyen kod yok; kimlikler characterwindow ile birebir aynı |
| guildwindow | Sayfalar (ayrı ekran dosyaları, pencereye sayfa olarak yüklenir) | GUILD_INFO=`guildwindow_guildinfopage_eu` (Avrupa/Arap/Vietnam dalı) veya `guildwindow_guildinfopage` (Japon dalı ve varsayılan dal), BOARD=`guildwindow_boardpage`, MEMBER=`guildwindow_memberpage`, BASE_INFO=`guildwindow_baseinfopage`, SKILL=`guildwindow_guildskillpage`, GRADE=`guildwindow_gradepage` | `tab-button-01`→GUILD_INFO, `-02`→BOARD, `-03`→MEMBER, `-04`→BASE_INFO (düğme yüklemede Disable edilir), `-05`→SKILL, `-06`→GRADE | GUILD_INFO | uiguild.py:937-981 (pageWindow), :984-985 (yükleme), :1012 (tabButtonDict), :1061-1062, :1064 (BASE_INFO Disable), :1544-1561 (SelectPage), :1071 (ilk sayfa) | evet |
| guildwindow | Sekme görseli | `tab-01` ... `tab-06` | aynı düğmeler, aynı sıra | `tab-01` | uiguild.py:1004 (tabDict), :1552-1556 | evet |
| guildwindow_guildinfopage_jp | (guildwindow sayfası olabilir) | bütün dosya tek sayfa | - | - | kodda adı geçmiyor; Japon dalı (uiguild.py:947-950) yerel yoldan `guildwindow_guildinfopage.py` yüklüyor | çıkarım: `_jp` dosyasına doğrudan başvuru yok |
| game_option_0_0 ... game_option_0_5, game_option_1_0 ... game_option_1_4, game_option_2_0 | Seçenek penceresi sayfaları (her dosya bir sayfa; pencere, sekme ve kategori düğmeleri kodda üretilir, `.ui` parçası değildir) | 12 dosyanın her biri: `game_option_<sekme>_<kategori>`; aynı anda yalnızca biri görünür | Kodda üretilen `titleBtn<sekme>` (0 Oyun, 1 Grafik, 2 Ses) ve `optionCategory<sekme><kategori>` radyo düğmeleri | `game_option_0_0` (SetOptionType(0) → SetCategoryType(0)) | uigameoptionnew.py:141-162 (tablo), :301-304 (dosya adı), :223-224, :226 (ilk), :259-274 (SetOptionType), :276-293 (SetCategoryType) | evet |
| helpwindow2 | Sayfalar | `page-1`, `page-2` | `page-1-button`→`page-1`, `page-2-button`→`page-2` | `page-1` | uihelp.py:53-62, :111-118. Not: `ENABLE_HELP_MULTIPAGE = 0` (uihelp.py:6) olduğu için bu istemcide tek sayfalı `helpwindow` yükleniyor | evet |
| petinformationwindow | Sayfalar | `pet-info-page` (MAIN), `pet-attr-change-page` (ATTR), `pet-revive-page` (REVIVE) | `.ui` içinde düğme yok: sekmeler kodda üretilen ayrı pencere (PetTabWindow, 3 radyo düğmesi, sırayla MAIN/ATTR/REVIVE) | `pet-info-page` | uipetsystem.py:335-339 (pageDict), :444-445 (ilk), :1121-1131 (SetTabState), :2146-2158 (sekme düğmeleri) | evet |
| dragonsoulwindow | Tür sekmesi görseli (içerik yuva verisidir, sayfa paneli yok) | `tab-01` ... `tab-06` | `tab-button-01`→`tab-01` ... `tab-button-06`→`tab-06` | `tab-01` (SetDSKindIndex(0)) | uidragonsoul.py:120-135, :141-142, :188, :692-706 | evet |
| dragonsoulwindow | Deste ve kademe sayfaları | (2026-12-23'ten beri `uiscript/` betiğinden, 6 kademe: `inventory-tab-01..06`; temada `dragon-soul`) parça değil, yuva içeriği: `deck1`/`deck2` ve `inventory-tab-01..05` yalnızca basılı durumu değişen düğmeler; hiçbir parça gizlenmez | `deck1`, `deck2`; `inventory-tab-01..05` | deste 1, kademe 1 | uidragonsoul.py:159-168, :184, :216-222, :710 | evet |
| dragonsoulwindowae | Tür sekmesi görseli | `tab-01` ... `tab-06` (ek olarak `inventory-tab-06` var; yuva içeriği) | `tab-button-01..06` aynı sırayla | `tab-01` | uidragonsoul.py:75 (Arapça dalı), gerisi dragonsoulwindow ile aynı | evet |
| dragonsoulwindowmÝtsÝ | Tür sekmesi görseli | `tab-01` ... `tab-06` | `tab-button-01..06` | `tab-01` | dragonsoulwindow ile aynı kimlikler | çıkarım: bu dosyayı yükleyen kod yok |
| inventorywindowex | Ekipman sayfaları (gerçek parça sayfaları) | `equipment-window` (0), `costume-window` (1), `buffi-window` (2) | `equipment-tab-01`→equipment, `equipment-tab-02`→costume, `equipment-tab-03`→buffi (koddaki `CostumeButton` da costume açar ama bu `.ui` içinde yok) | `equipment-window` | uiinventory.py:500-504 (inventoryCategoryObjects), :508-510, :564 (ilk), :719-727 (SetEquipmentPage), :777-778 | evet |
| inventorywindowex | Çanta sayfaları | parça değil, yuva içeriği: `inventory-tab-01..04` yalnızca basılı durumu değişir, sonra yuvalar yenilenir | `inventory-tab-01..04` | sayfa 1 | uiinventory.py:416-423, :494-498, :563, :711-717 | evet |
| inventory | Ekipman ve çanta sayfaları | parça değil, yuva içeriği olduğu varsayıldı: `equipment-page-1`/`-2` ve `bag-page-1..4` yalnızca düğme | `equipment-page-1`, `equipment-page-2`; `bag-page-1` ... `bag-page-4` | sayfa 1 | inventorywindowex kodundaki çanta mantığına benzetildi | çıkarım: hiçbir kod `inventorywindow.py` yüklemiyor (uiinventory.py:380 `InventoryWindowEx.py` yüklüyor) |
| costumewindow | - | sayfa yok; yalnızca yuva penceresi | - | - | uiinventory.py:79-94 | evet |
| beltinventorywindow | Açık / kapalı kip | `belt-inventory-layer` (açık) ile `expand-btn` (kapalı) birbirinin seçeneği | `expand-btn`→katmanı açar, `minimize-btn` (katmanın içinde)→kapatır | kapalı (`expand-btn` görünür); `Show(openBeltSlot=True)` ile açık | uiinventory.py:167-175, :183-192, :232-233 | evet |
| wonexchangewindow | Sat / Al | sekme görseli `tab-01` (SELL), `tab-02` (BUY); başlık `sell-won-title-bar`, `buy-won-title-bar`; sayfa paneli her iki sekmede aynı: `currency-converter-page` (hep görünür kalır) | `tab-button-01`→SELL, `tab-button-02`→BUY | SELL (`tab-01` + `sell-won-title-bar`) | uiwonexchange.py:67-85, :102, :131, :134-152 (aynısı uiwonexchange1.py) | evet |
| dungeoninfowindow | Bilgi / Puanlarım | Sekme 0: `required-item-background-img`, `box-button`, `information-thin-board`, `elemental-image`, `warp-button`; Sekme 1: `my-points-window` | `tab-button1`→sekme 0, `tab-button2`→sekme 1 (`tab-button-image` yalnız görsel değiştirir) | sekme 0 | uidungeoninfo.py:1037-1038, :1060-1061, :690 (ilk), :1456-1497, :1499-1529 | evet |
| dungeoninfowindow | Kutu penceresi (açılır) | `box-window` açılınca `information-thin-board`, `elemental-image`, `warp-button` gizlenir | `box-button` (aç/kapa) | kapalı | uidungeoninfo.py:1023-1024, :1084-1085, :1264-1286, :1288-1318 | evet |
| teleportpanel | Sekme görseli (liste içeriği kodda üretilir) | `tab-01` (EMPIRES), `tab-02` (NEUTRAL), `tab-03` (DUNGEON) | `tab-button-01`→EMPIRES, `-02`→NEUTRAL, `-03`→DUNGEON | `tab-01` | uiteleportpanel.py:216-226, :235, :195 (ilk), :248-264 | evet |
| antimultiplefarmwindow | Görüntüle / Düzenle | `view-window`, `edit-window` | `edit-button`→kipi değiştirir, `close-edit-button`→görüntüle, `save-edit-button`→kaydedip görüntüle | `view-window` (VIEW_MODE) | uiantimultiplefarm.py:127, :162-175, :209-211, :252-258 | evet |
| chestdropwindow | Tek / çok sayfa kipi | Tek: `open-chest-button-single`; Çok: `open-chest-button-multiple`, `prev-button`, `next-button`, `current-page-back` | düğme değil; sandığın 2. sayfası varsa çok sayfa | sandık verisine bağlı | uichestdrop.py:36-41, :173-187, :209-212 | evet |
| tabledungeon | Bilgi / Düşenler | `thinboard-info-dungeon`, `thinboard-info-dungeon-slot` | `drops` (aç/kapa) | `thinboard-info-dungeon` | uitabledungeon.py:103-104, :110-111, :144, :321-329 | evet |
| minimap | Açık / kapalı | `open-window` (harita açık), `close-window` (kapalı; içinde `mini-map-show-button`) | `mini-map-hide-button`→kapatır, `mini-map-show-button`→açar | `open-window` | uiminimap.py:414-420, :443-444, :451 (ilk), :643-662 | evet |
| shopdialog | Alt düğme / sekme kipi | (a) `buy-button`+`sell-button`; (b) `middle-tab1`, `middle-tab2`; (c) `small-tab1`, `small-tab2`, `small-tab3`. Sekme sayısı 1→a, 2→b, 3→c. Sekmeler yuva içeriğini değiştirir, parça gizlemez | sekme düğmelerinin kendisi | NPC dükkânına göre; yüklemede b ve c gizli | uishop.py:75-84, :110-111, :118-138, :196-211 | evet |
| shopdialog | Kendi pazarım kipi | `close-button` ile `buy-button`+`sell-button` birbirinin seçeneği (kendi özel dükkânında yalnız `close-button`) | - | başkasının dükkânı: `buy`/`sell` | uishop.py:176-189 | evet |
| whisperdialog | Hedefli / hedefsiz | Hedefli: `minimizebutton` görünür; `titlename-edit`, `acceptbutton`, `ignorebutton`, `gamemastermark` gizli. Hedefsiz: `titlename-edit`, `acceptbutton` görünür; `minimizebutton` gizli | düğme değil; pencerenin nasıl açıldığı (OpenWithTarget / OpenWithoutTarget) | açılışa bağlı | uiwhisper.py:214-228, :230-241 | evet |
| energybar | Enerji durumu | `energy-gauge-empty`, `energy-gauge-hungry`, `energy-gauge-full` (aynı anda biri) | düğme değil; kalan süre | veriye bağlı | uitaskbar.py:267-269, :293-302 | evet |
| loginwindow | Giriş panoları | `server-board` ile (`connect-board` + `login-board` + `virtual-keyboard`) birbirinin seçeneği gibi duruyor | muhtemelen `select-connect-button`→`server-board`, `server-select-button`→giriş panoları, `server-exit-button` | bilinmiyor | - | çıkarım: `intrologin.py` bu panoların hiçbirini tanımıyor (yalnızca `login-button` eşleşiyor); yalnızca parça adlarından |
| selectcharacterwindow | Bayrak ve sınıf adı | `empire-flag-a`, `empire-flag-b`, `empire-flag-c` (krallığa göre biri); `name-warrior`, `name-assassin`, `name-sura`, `name-shaman`, `name-wolfman` (seçili sınıfa göre biri) | `left-button`, `right-button` (karakter değiştirir) | bilinmiyor | - | çıkarım: `introselect.py` başka bir düzen bekliyor (4/21 ad eşleşiyor); yalnızca parça adlarından |
| createcharacterwindow | Sınıf adı | `name-warrior`, `name-assassin`, `name-sura`, `name-shaman`, `name-wolfman` (biri) | `left-button`, `right-button` | bilinmiyor | - | çıkarım: `introcreate.py:224-234` başka adlar arıyor (0 eşleşme) |
| selectempirewindow | Krallık alanı ve bayrak | `empire-area-a/b/c`, `empire-area-flag-a/b/c`, `empire-flag-a/b/c` (seçili krallığa göre) | `left-button`, `right-button` | bilinmiyor | - | çıkarım: `introempire.py:71-75` yalnızca `shinsoo_btn`/`chunjo_btn`/`jinno_btn` arıyor (0 eşleşme) |

#### Sayfası olmadığı kodda görülen adaylar

| Ekran | Durum | Kanıt |
|---|---|---|
| gameoptiondialog | Sayfa yok; yalnızca radyo düğmeleri. Show/Hide yalnız kodda üretilen parçalarda | uigameoption.py:66-100, :162-171 |
| systemoptiondialog | Sayfa yok; dil seçim penceresi kodda üretilir | uisystemoption.py:88-113, :383-392 |
| messengerwindow | `page-0-btn` ... `page-3-btn` parça gizlemez: `page-bg` görselini ve liste içeriğini değiştirir | uimessenger.py:442-443, :484-490 |
| questdialog | Tek parça `board`; düğmeler kodda üretilir | uiquest.py:327-333 |
| exchangedialog_new | Show/Hide yok (yalnız para girişi penceresi) | uiexchange.py:39, :87 |
| safeboxwindow, mallwindow | Sayfa düğmeleri kodda üretilir, yuva içeriği değişir | uisafebox.py:325-338, :241, :555 |
| cubewindow, cuberesultwindow | Parça gizleme yok | uicube.py:22, :101 |
| dragonsoulrefinewindow | `grade-button`/`step-button`/`strength-button` yalnızca kip düğmesi; parça gizlenmez | uidragonsoul.py:859-863, :895-912 |
| biologmanagerwindow, biologmanageralert | Show/Hide yok | uibiologmanager.py:44, :224 |
| taskbar (hızlı yuva sayfaları) | `quick-page-up-button`/`quick-page-down-button` yalnızca `quick-page-number` görselini ve yuva içeriğini değiştirir | uitaskbar.py:621-624 |
| expandedtaskbar | Pencerenin tamamı açılıp kapanır; içinde sayfa yok | uitaskbar.py:329-344 |
| custominventorywindow | Kategori ve sayfa düğmeleri kodda üretilir; kasa/market ızgarası başka pencereden ödünç alınır | uiextendinventory.py:187-195, :449-450, :1485-1542 |

### Yüklenince gizlenen parçalar

| Ekran | Parça | Ne zaman görünür | Kanıt |
|---|---|---|---|
| characterwindow | `support-skill-point-label` | hiç (yüklemede koşulsuz gizlenir) | uicharacter.py:489 |
| characterwindow | `buffi-skill-page`, `buffi-slot-hide-1` ... `-6` | her beceri yenilemesinde gizlenir; `buffi-skill-page` yalnız Buffi beceri grubu seçiliyken; `buffi-slot-hide-1..3` beceri 166 seviyesi 0 iken, `-4..6` beceri 167 seviyesi 0 iken | uicharacter.py:1322-1328, :1234-1243, :1291-1299 |
| characterwindow | `status-plus-label`, `hth-plus`, `int-plus`, `str-plus`, `dex-plus` | dağıtılacak durum puanı > 0 iken | uicharacter.py:885-898, :939-945 |
| characterwindow | `hth-minus`, `int-minus`, `str-minus`, `dex-minus` | koşula bağlı gösterilir/gizlenir | uicharacter.py:907-909, :931-937 |
| characterwindow | `guild-name-slot` | karakterin loncası varken | uicharacter.py:1557-1563 |
| characterwindow | `quest-scroll-bar` | görev sayısı listeye sığmayınca | uicharacter.py:1084-1086, :1755, :1774, :1800 |
| guildwindow_guildinfopage, guildwindow_guildinfopage_eu | `enemy-guild-cancel1` ... `enemy-guild-cancel6` | hiç (yüklemede gizlenir, sonra gösteren kod yok) | uiguild.py:1112-1117 |
| guildwindow_guildinfopage, guildwindow_guildinfopage_eu | `upload-guild-mark-button`, `declare-war-button`, `upload-guild-symbol-button` | yalnız lonca lideri için; sembol düğmesi ayrıca lonca arazisi varsa | uiguild.py:1601-1616 |
| guildwindow_memberpage | `scroll-bar` | üye sayısı listeye sığmayınca | uiguild.py:1685-1687 |
| declareguildwardialog, acceptguildwardialog | `game-type` | `GUILD_WAR_TYPE_SELECT_ENABLE` 0 değilse | uiguild.py:141-142, :388-389 |
| buildguildbuildingwindow | `list-scroll-bar` | bina sayısı listeye sığmayınca | uiguild.py:2745-2752 |
| game_option_0_3 | `filter-16`, `filter-19` | hiç | uigameoptionnew.py:441-442 |
| pickupfilterwindow | `filter-16`, `filter-19` | hiç | uipickupfilter.py:70-71 |
| petinformationwindow | `age-title01`, `age-value01`, `age-title02`, `age-value02` | canlandırma yuvasına evcil hayvan konunca | uipetsystem.py:419-422, :754-757, :829-832, :1106-1109 |
| petinformationwindow | `pet-determine-info-text` | özellik değiştirme sonucu gelince | uipetsystem.py:811, :1052, :1087 |
| petinformationwindow, petminiinformationwindow | `life-gauge` | evcil hayvanın kalan süresi > 0 iken | uipetsystem.py:536-540, :1316-1320 |
| petinformationwindow | `up-bringing-pet-exp-gauge-01` ... `-05` | tecrübe oranına göre tek tek | uipetsystem.py:351-357, :598-617 |
| inventorywindowex | `money-icon`, `money-slot`, `money`, `cheque-icon`, `cheque-slot`, `cheque` | hiç (para genişletilmiş para çubuğunda gösterilir) | uiinventory.py:398-405 |
| inventorywindowex | `equipment-tab-04` | hiç | uiinventory.py:430 |
| inventorywindowex | `pendants-window` | hiç ("kalıcı olarak gizle") | uiinventory.py:506 |
| custominventorywindow | `sort-button` | hiç (yüklemede gizlenir) | uiextendinventory.py:521, :532 |
| taskbar | `rampage-gauge2` | fare `rampage-gauge` üzerindeyken (o sırada `rampage-gauge` gizlenir); yalnız `IN_GAME_SHOP_ENABLE` açıksa | uitaskbar.py:669-676, :704-712 |
| taskbar | `hp-recovery-gauge-bar`, `sp-recovery-gauge-bar` | yenilenme puanı 0 değilken | uitaskbar.py:883-899, :907-913 |
| taskbar | `exp-gauge-01` ... `exp-gauge-04` | tecrübe çeyreklerine göre tek tek | uitaskbar.py:933-944 |
| rightmousebuttonwindow | `button-skill` | hiç (yüklemede gizlenir) | uitaskbar.py:645-646 |
| mousebuttonwindow, rightmousebuttonwindow | pencerenin tamamı | `left-mouse-button` / `right-mouse-button` tıklanınca açılır | uitaskbar.py:1217-1232, :1279, :1298 |
| gamewindow | `help-button` | hiç | uigamebutton.py:43, :96 |
| gamewindow | `status-plus-button` | durum puanı > 0 | uigamebutton.py:85-88 |
| gamewindow | `skill-plus-button` | beceri puanı > 0 | uigamebutton.py:90-93 |
| gamewindow | `build-guild-building` | lonca arazisindeyken (ShowBuildButton) | uigamebutton.py:70-74 |
| gamewindow | `exit-observer` | izleyici kipinde | uigamebutton.py:111-115 |
| gamewindow | `exit-camera-mode` | kamera kipinde (`GUILD_WAR_COUNTER`) | uigamebutton.py:38-40, :130-135 |
| gamewindow | bütün düğmeler | `__HideAllGameButton` ile topluca gizlenir | uigamebutton.py:51, :107-109 |
| minimap | `position-info` | `MINIMAP_POSITIONINFO_ENABLE` 0 değilse | uiminimap.py:437-438 |
| minimap | `observer-count` | izleyici sayısı > 0 | uiminimap.py:510-514 |
| characterdetailswindow | `stat-window` | hiç (`bonus-window` gösterilir, `stat-window` gizlenir) | uicharacterdetails.py:358, :554-555 |
| dungeoninfowindow | `preview-render`, `preview-render-zoom-in-button`, `preview-render-zoom-out-button` | zindan önizlemesi yüklenince (`preview-render` için görüldü) | uidungeoninfo.py:984-990, :873 |
| dungeoninfowindow | `box-window`, `my-points-window` | sayfa gruplarına bakın | uidungeoninfo.py:1023-1029 |
| dungeoninfowindow | `scroll-bar`, `scroll-button` | zindan sayısı listeye sığmayınca | uidungeoninfo.py:721-727 |
| tabledungeon | `bar-entrance`, `bar-total-finish`, `bar-time-finish` | yüklemede gizlenir; gösteren kod görülmedi | uitabledungeon.py:86-98 |
| teleportpanel | `info-layer` | bir harita seçilince | uiteleportpanel.py:196, :324 |
| teleportpanel | `item-icon` | seçilen haritanın eşya bedeli varsa | uiteleportpanel.py:358-361 |
| cuberenewalwindow | `qty-sub-button`, `qty-add-button` | hiç (yüklemede gizlenir) | uicuberenewal.py:396-399 |
| cuberenewalwindow | `yang-text`, `result-qty`, `material-qty-text-1` ... `-5` | bir tarif seçilince | uicuberenewal.py:483-486, :667, :692-697 |
| cuberenewalwindow | `cube-list-scroll-bar` | liste sığmayınca | uicuberenewal.py:620-626 |
| whisperdialog | `gamemastermark` | karşı taraf oyun yöneticisiyse | uiwhisper.py:98, :243-244 |
| whisperdialog | `ignorebutton` | hiç | uiwhisper.py:221, :237 |
| whisperdialog | `reportviolentwhisperbutton` | yalnız geliştirme aşamasında (`app.IsDevStage()`) | uiwhisper.py:222-225 |
| partymemberinfoboard | `experience-image`, `attacker-image`, `defender-image`, `buffer-image`, `skill-master-image`, `time-bonus-image`, `regen-bonus`, `increase-area150`, `increase-area200` | ilgili parti etkisi etkinken tek tek | uiparty.py:132-140, :146, :171-172, :331-333 |
| partymemberinfoboard | `gauge` | üye yakındayken (can bilgisi gelince) | uiparty.py:339-344 |
| loadingwindow | `error-message` | yükleme adımı hata verince | introloading.py:132, :293 |
| restartdialog | `restart-here-button` | harita yasaklı listede değilse | uirestart.py:67-71 |
| guildwar_static | `next-btn`, `back-btn` | sayfa sayısı > 1 | uiguildwar.py:521-526 |
| guildwar_static | `observer` | savaş bayraklarında izleyici biti varsa | uiguildwar.py:606-607 |
| moneyinputdialog_cheque | `input-slot-cheque`, `sell-info-text` (ve won metni) | `HideCheque()` çağrılınca gizlenir, `ShowCheque()` ile geri gelir | uicommon.py:610-618, :639-647 |
| shopdialog | `middle-tab1`, `middle-tab2`, `small-tab1`, `small-tab2`, `small-tab3` | sayfa gruplarına bakın | uishop.py:110-111 |
| helpwindow2 | `page-2` | sayfa gruplarına bakın | uihelp.py:62 |

Not: `gemshopwindow` kodu `icon_<n>` / `price_<n>` parçalarını gizliyor (uigem.py:123-131) ama bu adlar `gemshopwindow.ui` içinde yok; satır yazılmadı.

### Ekran kodu bulunamayan ekranlar

Yükleyen kod yok: characterwindownew, characterwindownewae, connectingdialog, costumewindow_old, dragonsoulwindowmÝtsÝ, empty_script, exchangedialog, exchangedialog_cheque, fishingwindow, guildwindow_guildinfopage_jp, inventory, messengerwindow_old, new_createcharacterwindow, new_selectcharacterwindow, pickmoneydialog, pickmoneydialog_cheque, refinedialog_old, skillpointresetdialog, systemdialog_formall, taskbar_coin, taskbar_egg, taskbar_heart, taskbar_pumpkin.

Kod var ama düzenle eşleşmiyor (sayfaları doğrulanamadı): loginwindow, selectcharacterwindow, createcharacterwindow, selectempirewindow.

## Gözle bakılan ekranlar

`inventorywindow`, `characterwindow`, `taskbar`, `systemdialog`, ayrıca `gameoptiondialog`, `loginwindow`,
`exchangedialog`, `shopdialog`. Gördüklerim:

* `taskbar`: alt kenarda, taban resmi 263'ten sağ kenara kadar döşeniyor, ölçerler ve düğmeler yerinde.
* `systemdialog`: ekranın ortasında, ince tahta + sekiz düğme, yazılar ortada.
* `characterwindow`, `loginwindow`: **bütün sayfalar üst üste çiziliyor** (karakter / beceri / duygu / görev
  sayfaları; giriş ekranında sunucu seçimi + giriş kutusu + sanal klavye). Betik hepsini görünür tanımlar, hangisinin
  görüneceğine orijinalde ekran kodu karar verir (`Hide()`). Karar (ikinci tur): temada sayfa kavramı yok, ekran
  mantığı `ScreenView::set_hidden` ile gizler; hangi parçaların sayfa olduğu "Sayfa parçaları" bölümünde.
* Çeviri anahtarları çevrilmeden göründüğü için (`@OPTION_...`) uzun yazılar taşıyor; bu beklenen.

**Orijinal client ile yan yana piksel karşılaştırması yapılmadı** (elimde orijinalin ekran görüntüsü yok). "Piksel
piksel aynı" iddiası yalnız yerleşim sayıları için, kaynaktan okunarak; çizimin kendisi için doğrulanmadı.

## Biçimin karşılayamadıkları (sonraki işlerin girdisi)

Tür olarak (hepsi yeriyle düz kutu olarak yazıldı):

| Tür | Ekran | Kez | Gereken |
|---|---|---|---|
| `editline` (+ `editline_centered`) | 25 (+1) | 42 (+1) | metin kutusu: odak, imleç, yazma, sınır, gizli giriş, yalnız sayı, çok satır |
| `ani_image` | 10 | 35 | animasyonlu resim (kare listesi + gecikme) |
| `gauge` | 5 | 17 | dolgunun genişliğini orana göre ayarlama |
| ~~`sliderbar`~~ | 9 | 14 | kitte var (`slider`, 2026-12-30); rapor artık saymaz |
| `scrollbar` (+ `thin_scrollbar` 2, `scrollbar_flat` 1, `new_scrollbar` 1) | 10 | 10 (+4) | kaydırma: tutamak, düğmeler, tekerlek; ayrıca içeriği kırpma |
| `mark` | 4 | 5 | çalışırken yüklenen resim (lonca işareti) |
| `listbox`, `listbox2`, `listboxex` | 4 | 5 | liste: satırlar, seçim, öğe pencereleri |
| `checkbox_biolog` | 1 | 2 | onay kutusu |
| `boxed_board` | 1 | 1 | kenar çizgili renkli kutu (dört çizgiyle yazıldı) |
| `candidate_list` | 1 | 1 | IME aday listesi |
| `render_target` | 1 | 1 | arayüz içinde 3B model görüntüsü |

Özellik olarak:

| Özellik | Ekran | Kez | Gereken |
|---|---|---|---|
| yazı dış çizgisi (`outline`) | 7 | 63 | yazıya dış çizgi özelliği |
| `tooltip_x` / `tooltip_y` | 6 | 30 | ipucunu imlece değil parçaya göre konumlama. Orijinalde düğme ipucu kutusuz, dış çizgili bir yazıdır ve düğmenin üstünde ortalanır (varsayılan y = -19); temadaki ipucu imleçte, kutulu çiziliyor (elle yazılmış taslaktaki kural kopyalandı) |
| `expanded_image` `rect` sol / üst | 2 | 14 | resmi soldan / üstten kırpma ya da başlangıcını kaydırma (yalnız sağ / alt yazılabildi) |
| slot ızgarasında hücre başına zemin | 4 | 14 | `gap` olan ızgarada ya da hücreden farklı boyda zemin resminde resmi her hücreye ayrı çizme (şu an bütün alana döşeniyor) |
| yazı tipi ailesi (`fontname`) | 2 | 9 | yazı tipi seçme (`Verdana`, `Comic Sans MS`); boyu yazıldı |
| hesaplanan yazı | 4 | 4 | `localeInfo.NumberToMoneyString(0)` gibi; boş bırakıldı, ekran mantığı yazmalı |
| eğik çizgi | 0 | 0 | bu dökümde yok |

Biçimde olmayıp yardımcı parçalarla çözülenler (ikinci turdan sonra kalanlar; ayrıntı "Yardımcı parçalar" bölümünde):

* **Dışarı taşan kabartma çizgisi:** slot çubuğu (46) ve kaydırma yuvası (10), dörder `line.edge-*` (224 parça).
* **Saydam resimli çerçeve dolgusu:** `thinboard_gold` (6 parça).
* **Kutu çerçevesi:** `box` (3 parça; parçadan bir piksel büyük yardımcı parçanın iç kenarlığı).

## Emin olmadığım varsayımlar

* **Çizgi pikselleri:** slot çubuğunun alt ve sağ çizgisinin dikdörtgenin bir piksel dışına düştüğü ikinci turda
  client kaynağından doğrulandı ("Slot çubuğunun çizgileri"); ekran kartının gerçekte boyadığı piksel orijinal
  client görüntüsüyle karşılaştırılmadı.
* **`-selectable` eki** (ikinci tur): seçilebilen düğmenin görünümünü düz düğmeninkinden ayırmak benim kararım;
  istenen taşıma kuralını değiştirmez, yalnız sınıf adını. İstenmezse tek satır (`button_look_class`).
* **Düz düğmede `:selected`:** ortak dosyadaki düz görünümlerde (`.middle-button`) `:selected` kuralı yok; ekran
  mantığı düz bir `button`'u seçili yaparsa görünümü değişmez.
* **Yazının dikey yeri ve boyu:** `Tahoma:12` -> `font-size` varsayılanı (12), `LARGE` -> 14 (`locale_game.txt`:
  `UI_DEF_FONT Tahoma:12`, `UI_DEF_FONT_LARGE Tahoma:14`). Orijinalin yazı tipi ölçüleriyle Rust client'ınkilerin
  aynı satır yüksekliğini verdiği doğrulanmadı.
* **Yazı renkleri:** betikten gelen yazı `#dadada`, düğme yazısı ve `BoardWithTitleBar` başlığı `#c7c7c7`
  (`CTextLine` C++ varsayılanı 0.78). Düğme yazısının gerçekten varsayılanda kaldığına `Button.SetText` okunarak
  karar verildi.
* **`@ANAHTAR` hangi tablodan:** `uiScriptLocale.X` da `localeInfo.X` de `@X` yazıldı. İlki `locale_interface.txt`,
  ikincisi `locale_game.txt` anahtarıdır (ör. `@UI_CLOSE` ikincisinde). Çeviri kodu ikisine de bakmalı.
* **`attach` anlamı:** "basış üst parçaya geçer" diye yorumlandı (pencere yöneticisinin kodu okunmadı, `ui.py`
  kullanımından çıkarıldı).
* **Seçili düğmenin üzerine gelince:** `:selected` kuralı `:hover` kuralından sonra yazıldı, yani seçili düğme
  üzerine gelinince de basılı görünür. Orijinalde `RadioButton` için böyle olduğunu doğrulamadım.
* **`:disabled`:** yalnız `disable_image` verilen düğmelerde kural var (10 ekranda 23 kural).
* **Bayraklar:** T1'deki varsayımlar aynen geçerli (dalların hangi `app.ENABLE_*` değeriyle alındığı).
* **Kök `image` anahtarı** (`beltinventorywindow`) ve `image` / `button` üzerindeki `alpha`, `image` /
  `expanded_image` üzerindeki `width` / `height`, `titlebar` `color`, `thinboard` `r g b a`, `text` `a`:
  `ui.py` yükleyicisi bunları okumuyor, o yüzden yazılmadı (liste raporda "Yok sayılan anahtarlar").
* **`sytle` yazım hatası** (2 ekran, ör. `loginwindow`): yükleyici yalnız `style` okur; bu köklerin `movable`
  bayrağı orijinalde de işlemez, temada da uygulanmadı.
* **`grid_table` / `slot` üzerindeki hizalama anahtarları** (2 parça): yükleyici bu iki türde hizalamayı okumaz.

## Öneriler (karar kullanıcıda)

İlk turun 1-4. önerileri karara bağlandı ve uygulandı (ortak dosya, kenarlık + dolgu rengi, sayfalar ekran
mantığında, ad tablosu). Yeni / kalan:

1. **Slot çubuğunda yarım kenarlık** (yukarıda): üst + sol `border-*`, alt + sağ yardımcı parça; 112 parça azalır.
2. **Dışa kenarlık** (ör. `outline-color`) eklenirse kalan 224 çizgi ve 3 kutu çerçevesi de kalkar; slot çubuğu için
   sağ alt köşe pikselinin boyanmaması ayrıca düşünülmeli (orijinalde o piksel boş).
3. **`frame-fill` saydamlığı** (ya da `frame-fill-opacity`): altın ince tahtanın 6 yardımcı parçasını kaldırır.
4. **DDS çözücü:** 16 resim paketlerde olduğu hâlde çizilemiyor (`game_option_1_4`, `inventorywindowex`); "Uyarılar
   ile 18 eksik resim" bölümünde.
5. **Sekme sınıflarının adı:** `tab-button-small-selectable` uzun; ad tablosuna "sınıf adları" alanı eklenip
   `tab-small` gibi adlar verilebilir (şimdilik sınıflar sözleşme değil, eklemedim).
6. `changelookwindow`, `dungeoninfowindow`, `dungeonrankingwindow` gerçek client'ta büyük olasılıkla yüklenemiyor
   (T1 notu); bunların tema dosyaları yine de üretildi, taşınırken atlanabilir.
