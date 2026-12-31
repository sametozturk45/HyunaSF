# Arayüz (Rust client)

Durum: **U1-U5 bitti (2026-12-02); envanter penceresi oyunda açılıyor (`I`), tema oyun açıkken değişiyor (`F6`), eşya ipucu renkli ve çok satırlı (soket taşları, kalan süre, türlerin kendi satırları dahil), eşya yere atılıyor / yok ediliyor (ilk soru penceresi), metin kutusu + klavye odağı var, yığın bölme ve yeni eşya işareti çalışıyor, taş takma çalışıyor (eşyayı eşyaya kullanmanın diğer türleri sunucuda yok, bkz. U6d); modern tema ve ayar dosyası var (U7, 2026-12-06), karakter penceresinin durum ve beceri sayfaları var (U8a, U8b, 2026-12-06), beceri sayfadan sağ tıkla kullanılıyor (U8c-1, 2026-12-06), görev çubuğu, hedef tahtası, mini harita ve büyük harita var (U8e-U8g, 2026-12-06), beceri ipucu seviyenin sayılarını gösteriyor ve dinlenen beceri sayfada da kararıyor (U8c-2a, 2026-12-08), özel envanter penceresi var (U8h, 2026-12-08), açık beceri işaretleniyor (U8c-2b-1, 2026-12-11), duygu sayfası çalışıyor (U8d-1, 2026-12-11), ikili duygular oynuyor ve hedef tahtasında duygu izni düğmesi var (U8d-1b, 2026-12-14), arayüz kitinde liste + kaydırma var ve görev sayfası görevleri gösteriyor (U8d-2a/b, 2026-12-14), görev konuşma penceresi çalışıyor ve NPC'ye tıklayınca konuşma açılıyor (U8d-2c, 2026-12-15); sırada haritaların kalanı (U8g-3b) ya da görev penceresinin kalanları (resimler, eşya seçimi, mektuplar).** Bu belge kararların ve görevlerin tek kaynağıdır; yeni sohbet
buradan devam eder.

## Kararlar (kullanıcı, 2026-12-01)

| Konu | Karar |
|---|---|
| Kütüphane | Hazır GUI kütüphanesi (egui vb.) yok; kendi renderer'ımızın üstünde kendi arayüz katmanımız |
| Temalar | İki tema baştan: **klasik** (orijinal client ile birebir) ve **modern** (kullanıcının tasarımı). Oyun içinden anlık değiştirilir |
| Ayrım | Ekran mantığı (Rust) görünümü bilmez; parçaları adla tanır. Yerleşim + görünüm temadadır (tema yalnız renk değil, yerleşimin kendisi) |
| Tema dosyaları | Ekran başına iki dosya: yapı (`.ui`) + CSS benzeri stil (`.css`); tema başına klasör |
| Yerleşim motoru | `taffy` (crates.io'da 0.16.1 var; kullanmadan önce API'si doğrulanacak). Klasik tema mutlak konum, modern tema flex / grid |
| Klasik temanın kaynağı | Tek seferlik çevirici: `uiscript/*.py` gerçek Python ile değerlendirilir, bizim biçimimize yazılır. Client'a Python girmez |
| Modern temanın görselleri | Hem resimli hem resimsiz parçalar desteklenir (düz renk, yuvarlak köşe, gölge çizim katmanında olacak). *Varsayım: kullanıcı ikisini de isteyebilir diye; kesin tasarım modern tema yazılırken konuşulacak* |
| Arayüz ölçeği | Temadan bağımsız ölçek ayarı (1x, 1,5x, 2x...) baştan var |
| Geliştirme | Tema dosyası değişince arayüz kendini yeniler (geliştirme modu) |

## Katmanlar

| Katman | İşi | Yer |
|---|---|---|
| Çizim | Dörtgen (resim / alt resim, 9 parçalı çerçeve, düz renk, yuvarlak köşe, gölge), kırpma, yazı; hepsi verilen sırada | `src/client/render` (`interface_pass`) |
| Parçalar | Pencere, panel, resim, düğme, yazı, slot ızgarası, çubuk, kaydırma, metin kutusu; fare / klavye yönlendirme, odak, sürükle-bırak, ipucu | yeni crate `src/client/ui` (`hyunasf-ui`) |
| Yerleşim | `taffy` ağacı; ölçek burada uygulanır | `src/client/ui` |
| Tema | `.ui` + `.css` okuma, doğrulama, çalışırken değiştirme, dosya izleme | `src/client/ui` |
| Ekranlar | Envanter, karakter, dükkân...: yalnız mantık + ihtiyaç duyduğu parça adları | `src/client/app/src/game/screens/` |

Tema değişince ekranın durumu (açık mı, konumu, sayfası, içeriği) ekran mantığında kalır; yalnız görünüm ağacı yeniden
kurulur.

## Tema dosyaları (kesin; `src/client/ui`)

Yer: `src/client/app/themes/<tema>/<ekran>.ui` ve `.css` (paket dışı, düz dosya). Temada `common.css` varsa her ekranın
stil dosyasından önce yüklenir: ekranın kendi kuralları eşit özgüllükte ortak kuralları ezer, ortak dosyadaki
değişkenler ekran dosyalarında kullanılabilir (`common` bu yüzden ekran adı olamaz). Her iki dosyada `//` ve `/* */` yorumdur;
hatalar satır numarasıyla bildirilir.

### Yapı (`.ui`)

```
window#inventory {
    panel#board.framed {
        text#title "@INVENTORY_TITLE"
        slots#bag
    }
}
```

* Parça: `tür`, isteğe bağlı `#kimlik`, istenen kadar `.sınıf`, isteğe bağlı tırnaklı yazı, isteğe bağlı `{ alt parçalar }`.
* Davranışı olan türler (`kinds.rs`): `text` (yazısını gösterir, boyu yazıdan), `button` (tıklanır), `input` (klavye
  ondayken kullanıcının yazdığı tek satır; boyu stilden), `slot` (tek hücre)
  ve `slots` (hücre ızgarası; eşya tutar), `tooltip` (üst parçasının üzerine gelinince imlecin yanında görünür; yerleşimde
  yer tutmaz), `slider` (sürgü; ilk alt parçası tutamağıdır, bkz. "Girdi ve davranış"). Başka her kelime (`window`, `panel`, `image`...) yalnız görünüm taşıyan düz bir kutudur.
* `tooltip`, en yakın üst parçanın alt parçası olarak yazılır ve o parçanın içindeki her şeye hizmet eder
  (`image#equipment { slot#a slot#b tooltip#hint }`). İmleç bir eşyanın üzerindeyse yazı eşyadan gelir.
* Kimliği `close` olan düğme penceresini kapatır (ekran mantığına sorulmaz).
* Kimlik dosyada tektir (ekran mantığı parçayı onunla bulur). `@` ile başlayan yazı çeviri tablosu anahtarıdır.
* `list`, satırlarını ekran mantığının verdiği parçadır; içine yazılanlar parça değil **satır şablonudur**
  (bkz. "Listeler ve kaydırma").
* Ekran mantığı ihtiyaç duyduğu kimlikleri ilan eder (`ScreenContract`); eksiği olan tema yüklenirken reddedilir
  (`load_checked_screen_view`), her tema x her ekran bir testle denetlenir (bkz. "Tema yöneticisi").

### Stil (`.css`)

```css
$gold: #ffd76a;                         /* değişken; değer olarak $gold */
* { position: absolute; }               /* her parça */
#inventory { right: 200; bottom: 37; width: 176; height: 565; }
window button.small:hover text { text-color: $gold; }
slot, .cell { width: 32; height: 32; }
```

* Seçici parçası: tür (ya da `*`), `#kimlik`, `.sınıf`, `:durum` (`hover`, `pressed`, `disabled`, `selected`, `focus`) herhangi
  bir birleşimde; boşlukla ayrılan parçalar "içinde bir yerde" demektir; virgülle birden çok seçici.
* Değerler: sayı (ölçek 1'de piksel; `px` yazılabilir), yüzde, renk (`#rgb`, `#rrggbb`, `#rrggbbaa`), tırnaklı metin,
  kelime. Bir özellik birden çok değer alabilir (`padding: 4 8`).
* Öncelik CSS gibi: kimlik > sınıf / durum > tür; eşitlikte sonra yazılan. **Kalıtım yok.** İç içe blok, `@` kuralı,
  animasyon yok.
* Bilinmeyen özellik adı hatadır (yazım hatasını yakalar); liste `style.rs` içinde `KNOWN_PROPERTIES`.

Yerleşim özellikleri (`layout.rs`):

| Özellik | Değerler |
|---|---|
| `display` | `flex` (varsayılan), `grid`, `none` |
| `position` | `flow` (varsayılan), `absolute` |
| `left` `top` `right` `bottom` | uzunluk, yüzde (mutlak parçalarda üst parçanın kenarından) |
| `width` `height`, `min-…`, `max-…` | uzunluk, yüzde, `auto` |
| `margin`, `padding` | 1, 2 ya da 4 uzunluk |
| `direction` | `row` (varsayılan), `column` |
| `wrap` | `wrap`, `nowrap` |
| `gap` | 1 ya da 2 uzunluk (satır, sütun) |
| `align`, `align-self` | `start` `end` `center` `stretch` |
| `justify` | `start` `end` `center` `between` `around` `evenly` |
| `grow` `shrink` `basis` | sayı / uzunluk |
| `columns` `rows` | ızgarada eşit parça sayısı |
| `font-size` | yazı parçasının harf yüksekliği (parçanın boyunu belirler) |
| `image` | `width` / `height` yazılmamışsa parça resmi kadardır |
| `cell-size` | 1 ya da 2 uzunluk; `width` / `height` yazılmamış slot parçası hücreleri kadardır (`columns` x `rows`, arada `gap`) |

Görünüm özellikleri (`paint.rs`; bir parçada çizim sırası da budur):

| Özellik | Değerler | Anlamı |
|---|---|---|
| `shadow` | renk, bulanıklık, isteğe bağlı x ve y kayması | parçanın arkasında yumuşak leke |
| `background` | 1 ya da 2 renk | dikdörtgeni doldurur; iki renkte üstten alta geçiş yapar |
| `border-color` | 1, 2 ya da 4 renk (üst sağ alt sol) | kenarların iç yanında çizgi (köşeler düz) |
| `border-width` | 1, 2 ya da 4 uzunluk (yoksa 1) | o çizgilerin kalınlığı |
| `radius` | uzunluk | zeminin ve gölgenin köşelerini yuvarlar |
| `frame-corners` | 4 resim ya da `none` (sol üst, sağ üst, sağ alt, sol alt) | köşelerde, kendi boyunda |
| `frame-edges` | 4 resim ya da `none` (üst, sağ, alt, sol) | köşelerin arasında kenar boyunca döşenir |
| `frame-fill` | resim ya da renk | köşe ve kenarların bıraktığı alana döşenir (renkse doldurulur) |
| `image` | resim yolu | dikdörtgene gerilir |
| `image-fit` | `stretch` (varsayılan), `cover`, `tile`, `tile-up` | `tile`: resim kendi boyunda, sol üst köşeden döşenir; `tile-up`: sol alt köşeden yukarı doğru (alttan dolan gösterge); `cover`: resim oranını koruyarak parçayı bütünüyle kaplar, taşan kenarları eşit kesilir (tam ekran arka plan) |
| `content` | bir ad (`mini-map`, `area-map`, `character-preview`) | parçanın içini oyun çizer (zeminin ve resmin üstüne, parçanın çerçevesine kesilerek); bkz. "Mini harita (U8g)". Stil en / boy vermezse (ya da `auto` derse) parça, mantığın bildirdiği içerik boyunu alır (`ScreenView::set_content_size`); bkz. "Büyük harita (U8g-3)" |
| `frame` | 4 sayı (sol üst sağ alt, resmin pikseliyle) | `image` tek resimden dokuz parçalı çerçevedir; kenarlar arayüz ölçeğiyle büyür |
| `color` | renk | resimle çarpılır |
| `opacity` | 0..1 | parçanın kendi çizdiklerini soldurur |
| `text-color` | renk | yazı rengi (yoksa beyaz) |
| `text-align` | `start` `center` `end`; bir (yatay) ya da iki (yatay, dikey) kez | yazının parça içindeki yeri (`padding` düşülerek). Genişliği 0 olan parçada `center`, yazıyı o noktaya ortalar |
| `cell-background` | renk | `slots` ızgarasındaki her hücrenin zemini |
| `cell-border-color` | renk | `slots` ızgarasındaki her hücrenin kenarlığı |
| `cell-border-width` | uzunluk | hücre kenarlığının kalınlığı (yazılmazsa 1) |
| `cell-radius` | uzunluk | `slots` ızgarasındaki hücrelerin köşe yuvarlaklığı |
| `cell-lock` | renk ya da resim | `slots` ızgarasında mantığın kapattığı hücrelerin üstüne serilir (`ScreenView::set_usable_cell_count`: baştan kaç hücre eşya alır; yazılmadıysa hiçbiri kapalı değildir) |
| `cell-highlight` | renk | slot parçasında imlecin altındaki hücrenin üstüne serilir |
| `item-mark` | renk ya da resim | slot parçasında işaretli eşyanın (yeni gelen, açık olan) üstüne serilir |
| `item-dim` | renk | slot parçasında soluk eşyanın (orada duran ama şu an geçerli olmayan) üstüne serilir |
| `item-rest` | renk | slot parçasında dinlenen eşyanın (bekleme süresi dolmamış beceri) kalan payı kadar üstüne, üstten serilir (`SlotItem::rest_share`) |
| `item-filter` | `linear` (varsayılan), `nearest` | eşya resimleri büyütülürken yumuşak ya da keskin örnekleme kullanır |
| `item-fit` | `natural` (varsayılan), `cells` | eşya resmini doğal oranında bırakır ya da kapladığı hücrelere sığdırır |
| `fill-axis` | `horizontal` (varsayılan), `vertical` | mantığın "dolu değil" dediği parçanın (`ScreenView::set_filled_share`, gösterge) hangi yönde küçüleceği: yatayda sol ucu, dikeyde alt ucu yerinde kalır; `image-fit: tile` resmi sıkıştırmaz, keser |
| `caret-color` | renk | `input` parçasında yazma yerini gösteren çizgi (yoksa `text-color`) |
| `line-height` | uzunluk | satır aralığı: ipucunda (bkz. "Eşya ipucu") ve `text-wrap: wrap` olan yazıda |
| `text-wrap` | `nowrap` (varsayılan), `wrap` | `text` ve `input` parçasında sığmayan yazı boşluktan alt satıra geçer (sığmayan tek sözcük harften bölünür); yazının boyu satır sayısıyla büyür, metin kutusunda imleç kendi satırındadır (2026-12-28, `text_wrap.rs`) |

`frame-*` üçlüsü orijinal client'ın ayrı resimlerden kurduğu parçalar içindir: pencere tahtası (4 köşe + 4 kenar +
dolgu), başlık çubuğu ve yatay çubuklar (sol ve sağ kenar + dolgu). Slot parçası eşyalarını kendi görünümünün üstüne
çizer: ikon hücre genişliğinde ve kendi oranında, adet sağ alt köşede parçanın `font-size` / `text-color` değeriyle.
`tooltip` parçası yerinde çizilmez: yazısı + `padding` kadar bir kutu olarak imleçten `left` / `top` kadar ötede
çizilir, ekrandan taşacaksa içeri alınır.

Fare özellikleri (`desktop.rs`):

| Özellik | Değerler | Anlamı |
|---|---|---|
| `pointer` | `auto` (varsayılan), `none` | `none`: fare parçanın içinden arkadakine geçer |
| `pointer-image` | resim | ekran mantığı imlece bu parçanın görünümünü verdiği sürece (`Desktop::set_pointer_look`; ör. gardırobun kerpeteni) imlecin yerine çizilir, sistem imleci gizlenir. Parçada yoksa imleç değişmez |
| `pointer-hotspot` | iki uzunluk (sağa, aşağı) | o resmin gösteren noktası; verilmezse sol üst köşesi |
| `drag` | `none` (varsayılan), `window`, `part` | `window`: parçaya basıp sürüklemek bütün ekranı taşır; `part`: hiçbir şey taşınmaz, ekran mantığı sürüklenen yolu öğrenir (`InterfaceEvent::PartDragged`; ör. sohbetin boy tutamağı) |

## Girdi ve davranış (`src/client/ui/src/desktop.rs`, `view.rs`)

* `ScreenView`: bir ekranın şu anki hâli. Ekran mantığı parçalara kimlikle yazar (`set_text`, `set_selected`,
  `set_disabled`, `set_slot_items`, `set_hidden`, `set_class`); `set_class` parçaya stil dosyasının gördüğü bir sınıf verir
  ya da alır (mantık bir parçanın görünümleri arasında böyle seçer: resim ve konum temada kalır); çok sayfalı pencerelerde açık olmayan sayfaları `set_hidden` ile
  ekran mantığı gizler, temada "sayfa" kavramı yoktur; temada olmayan kimlik sessizce yok sayılır (eksikler yüklenirken denetlenir).
  Kullanıcının sürüklediği uzaklık (`offset`, tema pikseli) burada durur. Yerleşim ancak bir şey değişince yeniden
  hesaplanır; `revision` her görünüm değişiminde artar.
* `Desktop`: açık ekranlar (arkadan öne), imlecin altındaki parça, basılı tuşun ne yaptığı. Oyun fareyi önce buna
  verir; `pointer_button_changed` / `holds_pointer` "bu girdi arayüzündü" derse oyun dünyası ona dokunmaz. Bir ekranda
  başlayan basış, bırakılışı dünyanın üstünde olsa da arayüzündür.
* Üzerine gelinen parça ve onu içeren bütün parçalar `:hover` olur; basılı düğme `:pressed`.
* Düğme: üstünde basılıp üstünde bırakılırsa tıklanmıştır (`ButtonClicked`); `:disabled` düğme tıklanmaz.
* Pencere (`ScreenRole::Window`): basılınca öne gelir, `Esc` en üstteki pencereyi kapatır (`ScreenHidden`);
  `ScreenRole::Fixture` (çubuklar) ne öne gelir ne `Esc` ile kapanır.
* Eşya: sol tıkla alınır ve imleçte taşınır, sonraki tıkla bırakılır; ya da basılı tutup sürüklenir (4 pikselden
  sonra) ve bırakıldığı yere konur. Hücreye bırakma `ItemMoved`, ekranların dışına bırakma `ItemDroppedOutside`,
  hücre olmayan bir yere bırakma / sağ tık / `Esc` vazgeçmedir. Sağ tık `ItemUsed`. Yüksek eşyalar üst hücreleriyle
  adreslenir.
* Eşya taşınırken düğme: tıkla alınmış eşya imleçteyken bir düğmeye basmak eşyayı bırakmaz, düğmeyi tıklar
  (`ButtonClicked`); eşya imleçte kalır. Sayfa düğmesi böyle çevrilir ve eşya başka sayfaya bırakılır. Tıklanamayan
  (`:disabled`) düğme hücre olmayan yer gibidir (vazgeçme).
* Sayfalı slot parçası: `ScreenView::set_first_shown_cell(id, hücre)` parçanın sol üst köşesinde hangi hücrenin
  durduğunu söyler (`columns`'un katı). Parça bütün sayfaların eşyalarını tutar, yalnız açık sayfanınkileri çizer
  ve gösterir; hücre numaraları (`SlotItem::cell`, `CellAddress::cell`) sayfadan bağımsızdır. Bu yüzden taşınan
  eşya sayfa çevrilince aynı eşya kalır (`CarriedItem::from` değişmez) ve başka sayfada aynı yere bırakmak
  "geri koydum" sayılmaz.
* Yığın bölme: bölme tuşu (Shift) basılıyken eşyaya tıklamak eşyayı almaz, `ItemSplitRequested` verir. Ekran mantığı
  adedi sorup `Desktop::carry_item(hücre, adet)` ile o kadarını imlece verir; `ItemMoved` / `ItemDroppedOutside`
  taşınan adedi (`count`; yığının tamamı için `None`) taşır.
* Metin kutusu (`input`): üstüne basılınca ya da mantık verince (`Desktop::focus_input`) klavyeyi alır (`:focus`);
  başka yere basılınca ya da ekranı gizlenince bırakır. Klavye ondayken (`holds_keyboard`) yazılanlar
  (`text_typed`), düzenleme tuşları (`edit_key_pressed`: sil, geri sil, sol, sağ, baş, son) ve Enter
  (`enter_pressed` -> `InputAccepted`) onundur; oyun o sırada tuşlara bakmaz (yürüme dahil), `Esc` penceresini
  kapatır. Ne yazılabileceğini mantık söyler (`ScreenView::set_input_rule`: en çok harf, yalnız rakam, `is_secret`: kutu yazılanı `*` gösterir); `Tab` aynı ekranın
  sonraki kutusuna geçer (`Desktop::focus_next_input`); imleç
  yarım saniyede bir yanıp söner (`set_caret_shown`). **Yok:** seçim, kopyala / yapıştır, kutudan taşan yazıyı
  kaydırma. Çok satır `text-wrap: wrap` iledir.
* Sürgü (`slider`, 2026-12-30): tutamak (ilk alt parça) yolun solundan sağına sürüklenir; yolun boş yerine basmak tutamağı imlecin altına getirir. Mantık
  0..1 arası payı `SliderMoved` ile öğrenir ve `ScreenView::set_slider_share` ile yazar. Tutamağın `left` değeri yok sayılır, yolu `slider` parçasının
  enidir. `:disabled` sürgü oynamaz. **Yok:** dikey sürgü, liste satırında sürgü, tekerlek ve klavye.
* İçine bakma tuşu (Ctrl) basılıyken eşyaya sağ tık `ItemUsed` yerine `ItemLookRequested` verir (`Desktop::set_look_key_held`). İçine bakılacak bir şey
  değilse oyun onu düz sağ tık sayar.
* `Desktop::show_at_pointer`: ekranı imlecin üstünde, ortalı ve yüzeyin içinde açar (adet penceresi).
* `Desktop::hovered_item_cell`: imlecin altındaki eşya (yeni eşya işaretini kaldırmak için sorulur).
* Çeviri anahtarları: `@ANAHTAR` yazıları ekran açılırken çevrilir (`InterfaceHost::open_screen`); tablo
  `hyunasf_assets::formats::interface_texts` (`locale/tr/locale_interface.txt`, sonra `locale_game.txt`; aynı
  anahtarda ilki geçerli). Bilinmeyen anahtar olduğu gibi görünür.
* Oyun tarafı: `app/src/interface_host.rs` (`InterfaceHost`: `Desktop` + çizime hazırlık; ekran ancak `revision`
  değişince yeniden hazırlanır), `app/src/game/screens/` (ekran mantıkları), `game_client.rs` (fare, `Esc`, `I`).
  Tema klasörü: `HYUNASF_THEMES_DIR` ya da `<depo>/src/client/app/themes`; başlangıç teması `classic` (`--theme <ad>`).
* Arayüz ölçeği: `--interface-scale <n>`; verilmezse ekranın ölçeği. Oyunda `Ctrl +` / `Ctrl -` 0,25'lik adımlarla
  (0,5 .. 4) değiştirir, `Ctrl 0` ekranın ölçeğine döner. Seçim ayar dosyasına yazılır (bkz. "Modern tema ve ayar dosyası (U7)"); ayar penceresi henüz yok.

## Listeler ve kaydırma (U8d-2b, 2026-12-14; `src/client/ui/src/list.rs`)

Satır sayısı veriye bağlı olan her şey (görev listesi; ileride sohbet, dükkan, lonca) `list` parçasıdır.

```text
list#quest-list {
    button#quest-category-row.category { text.title }
    button#quest-row.quest { text.title  text.counter  text.clock }
}
```

* **Şablonlar.** `list` içine yazılan her parça bir satır şablonudur: kendisi hiç gösterilmez, yer kaplamaz,
  **ilk sınıfı** adıdır. Şablonun kimliği olabilir (üretici tablosu üst parçayı kimlikle bulur); kopyalarının
  kimliği olmaz.
* **Satırlar.** Mantık listeye satırlarını verir (`ScreenView::set_list_rows(id, Vec<ListRow>)`;
  `ListRow::new("quest").with_text("title", ...).with_class("open", true)`): hangi şablon, hangi alt parçada
  (sınıfıyla) hangi yazı, satırda hangi ek sınıflar. Her satır şablonunun gerçek bir kopyası olur; stil dosyası
  onu her parça gibi biçimler (`#quest-list .quest.with-counter .clock`, `:hover`), düğme olan satır tıklanır.
  Adı verilmeyen alt parça şablonundaki yazıyı (çevrilmiş hâliyle) korur; listede olmayan bir şablonu
  isteyen satır atlanır. Aynı türde satırlar aynı sırada kalıp yalnız yazıları değişirse parçalar yerinde
  güncellenir (imleç / basılı düğme durumu bozulmaz); yoksa satır parçaları yeniden kurulur.
* **Satırın kendi yazı rengi.** İçerik rengini kendisi taşıyorsa (görev konuşmasının satırları) mantık satırın bir
  parçasına renk verir (`ListRow::with_text_color("line", [r, g, b, a])`); bu renk parçanın stilindeki
  `text-color` değerinin yerine geçer. Renk verilmeyen parça stilindeki renktedir.
* **Satırda gösterge ve gizli parça** (2026-12-28): `ListRow::with_filled_percent("health", 45)` satırın o sınıflı parçasını
  gösterge gibi doldurur; `ListRow::without_part("orders", true)` parçayı o satırda hiç göstermez (yer de tutmaz).
* **Tıklama.** Satır düğmeyse `ButtonClicked` gelir; hangi satır olduğu `ScreenView::list_row_of(parça)` ile
  (liste kimliği, satır numarası), satırın neresine basıldığı `is_inside_class` ile öğrenilir.
* **Düzen.** Liste satırlarını hep alt alta dizer ve hiç sıkıştırmaz; satırın kendi içi stil dosyasına aittir.
  Listenin boyu stilinden gelir (sabit yükseklik ya da `grow`); satırlar sığmazsa kutunun dışına taşar.
* **Kırpma ve kaydırma.** Taşan satırlar listenin kutusunda kesilir (`PaintCommand::clip`; çizimde GPU kesme
  dikdörtgeni), kutunun dışındaki satır tıklanamaz. Liste tekerlekle (`Desktop::scrolled`; adım 30 tema pikseli)
  ve mantığın bağladığı kaydırma çubuğuyla kayar. Ne kadar kaydığı: `ScreenView::list_scroll(id)`.
* **Kaydırma çubuğu.** Mantık çubuğun parçalarını kimlikleriyle listeye bağlar
  (`bind_scroll_bar(liste, ScrollBarParts { bar, handle, up_button, down_button })`); gerisi kitindir: tutamak
  iki düğmenin (yoksa çubuğun uçlarının) arasında listenin konumunu gösterir ve sürüklenir, düğmeler bir adım
  kaydırır (ekran mantığına olay gitmez), her şey sığıyorsa çubuk hiç gösterilmez. Tutamağın boyu stilden
  gelir (orijinaldeki gibi içerikle orantılı değildir). Çubuğu olmayan temada liste tekerlekle kayar.
* **Bilinen sınırlar:** satır parçaları dosyadaki bütün parçalardan sonra çizilir (listeyle üst üste binen,
  dosyada listeden sonra yazılmış bir parça satırların altında kalır); satır içinde `input` ve eşya hücresi
  denenmedi; yatay liste yok; klavyeyle kaydırma yok.

**Sona bağlı liste** (sohbet, 2026-12-22): `ScreenView::anchor_list_to_end(id)` satırları alta dizer ve yeni satır gelince
sonda kalır; yukarı kaydırılmışsa yerini korur. `scroll_list_to_end(id)` sona götürür. `set_content_height(id, boy)`
mantığın bir parçanın boyunu vermesidir (`None` temanınkine döner).

## Tema yöneticisi (U5)

| Parça | İşi | Yer |
|---|---|---|
| `ThemeLibrary` | Tema klasörü: temaların adları (alt klasörler), bir temanın klasörü, sıradaki tema | `app/src/interface_theme.rs` |
| `ScreenContract` | Bir ekranın adı + mantığının vazgeçemeyeceği kimlikler; her ekran `contract()` ile verir | aynı dosya; liste `game/screens/mod.rs` `screen_contracts()` |
| `load_checked_screen_view` | Ekranı okur, sözleşmedeki bir kimlik yoksa temayı adıyla reddeder | aynı dosya |
| `ThemeFilesStamp` | Temanın `.ui` / `.css` dosyalarının yazılma zamanı + boyu; değişimi dosyaları okumadan anlar | aynı dosya |
| `InterfaceHost::set_theme_directory` / `reload_theme` | Açılmış bütün ekranları yeni temadan okur ve görünümlerini yerinde değiştirir | `app/src/interface_host.rs` |
| `Desktop::replace_view` | Ekranın görünümünü değiştirir; tutamak, sıra, açık / kapalı ve sürüklenen konum kalır | `ui/src/desktop.rs` |
| `ThemedScreen::refresh` | Ekran mantığı bildiği her şeyi (sayfa, yazı, eşya) yeni parçalara yeniden yazar | `game/screens/mod.rs` |

* **Ya hep ya hiç:** yeni temanın bir ekranı okunamıyor ya da sözleşmeyi bozuyorsa hiçbir ekran değişmez, eski tema
  kalır, neden ekranda (`Arayüz: ...` satırı) ve terminalde yazar.
* **Ödünç alınan ekran (2026-12-22):** temada `<ekran>.ui` hiç yoksa ekran `modern` temadan okunur
  (`InterfaceHost::borrowed_screens`), oyuncu yeni ekranı o temada da görür. Dosyası olan tema sözleşmeyi tutmak
  zorundadır. Depodaki her tema x her ekran testi ödünç almayı saymaz: eksik ekranı olan tema testte kırmızıdır.
* **Değişimde kalanlar:** ekranın açık olup olmadığı, sırası, kullanıcının sürüklediği uzaklık (`offset`), mantığın
  durumu. **Bırakılanlar:** farenin o ekranla yaptığı iş (basılı düğme, taşınan eşya) ve henüz işlenmemiş olayları;
  eski görünüm için hazırlanmış çizim ve eski temanın resim uyarıları.
* **Yeni ekran eklerken:** ekran `contract()` verir, `ThemedScreen` uygular, `screen_contracts()` listesine ve
  `GameClient::theme_was_read` içine eklenir; durumunu görünümde değil kendinde tutar.
* **Oyunda:** `F6` tema klasöründeki sıradaki temaya geçer (ada göre, sondan başa döner).
* **Geliştirme modu:** `--watch-theme` ile açılan oyun kullanılan temanın dosyalarına yarım saniyede bir bakar;
  değişince arayüzü yeniler. Yarım kalmış bir düzenleme (ayrıştırma hatası, eksik kimlik) bir kez bildirilir, eski
  görünüm bir sonraki kayda kadar durur. İzleme dosya sistemi bildirimi değil, yazılma zamanı + boy yoklamasıdır
  (bağımlılık yok; tema başına birkaç dosya).
* **Başsız doğrulama:** `--theme <ad>` ile başlangıç teması, `--next-theme` ile bir kare çizdikten sonra sıradaki
  temaya geçiş (`--screenshot` kipinde); çıktıdaki `arayüz: tema ...` satırı kullanılan temayı yazar.

## Envanter mantığı (U6)

| Halka | İşi | Yer |
|---|---|---|
| Paketler | `ITEM_SET` (21), `ITEM_DEL` (20, `ItemDelDeprecated`), `ITEM_UPDATE` (25) -> `ServerEvent::ItemPlaced` / `ItemRemoved` / `ItemChanged`; `ItemPlace` (pencere + hücre), `ItemProperties` (adet, taşlar, efsunlar) | `client/src/events.rs` |
| Komutlar | `send_item_use`, `send_item_move` (adet 0 = bütün yığın) -> `NetworkCommand::UseItem` / `MoveItem` | `client/src/session.rs`, `app/src/game/network.rs` |
| Durum | `WorldState::owned_items` + `owned_items_revision` (her değişimde artar, karakter değişse de geri gitmez) | `app/src/game/world_state.rs` |
| Çözümleme | `GameScene::inventory_items`: ikon (`item_list.txt`), boy (`item_proto` `bSize`), ad; ikonu olmayan eşya gösterilmez, uyarı yazılır | `app/src/game/game_scene.rs` |
| Ekran | `InventoryScreen::set_items`, `handle_event` -> `InventoryAction` (`UseItem` / `MoveItem`) | `app/src/game/screens/inventory_screen.rs` |
| Bağlantı | `GameClient::show_owned_items` (yalnız `revision` değişince), `act_on_inventory` | `app/src/game/game_client.rs` |

* **Hücreler:** envanter penceresinin (`INVENTORY` = 1) hücreleri. Çanta sayfası 45 hücre (5 x 9), 4 sayfa; giyilen
  eşyalar taşınanların arkasında: `1080 + WEAR_*` (`c_Equipment_Start` = `INVENTORY_MAX_NUM`; sunucu da böyle adresler,
  veritabanında ise `EQUIPMENT` penceresindedir). Giyim yeri -> kimlik tablosu `WORN_SLOTS`.
* **Ekran hiçbir şeyi kendisi değiştirmez:** kullanıcının yaptığı sunucuya sorulur, sunucunun cevabı (eşya paketleri)
  durumu, durum da ekranı değiştirir.
* **Eylemler:** sağ tık = kullan (giy / çıkar / iç); çantadan giyim slotuna bırakma = kullan (yerini sunucu bilir;
  `uiinventory.py` `__DropSrcItemToDestItemInInventory`); çanta içinde ya da giyimden çantaya bırakma = taşı;
  giyimden giyime bırakma hiçbir şey yapmaz; ekranların dışına bırakma yere atma sorusunu açar (bkz. "Yere atma ve
  soru pencereleri").
* **Başsız doğrulama:** çıktıdaki `envanter: N eşya · pencere:hücre = vnum xadet` satırı; `--use-item <hücre>` sürenin
  yarısında o hücredeki eşyayı kullanır.
* **Yan değişiklik:** `ClientItemDetails::size` (`item_proto` içinden `bSize`).
* **Dikkat (test):** db servisi çıkış yapan karakteri 10 dakika önbellekte tutar; veritabanına elle eklenen eşya
  ancak karakter 10 dakika hiç girmezse görünür.

## Eşya ipucu (U6b)

**Biçim (`src/client/ui`).** İpucu artık satırlardan oluşur (`TooltipLine { text, class }`); `SlotItem::tooltip` satır
listesidir, düz yazılı ipuçları satır sonlarından bölünür.

* Mantık her satıra bir **sınıf** verir (başlık, bonus, karşılanmayan şart...), görünümünü tema verir: ipucu
  parçasının o sınıftaki `text` alt parçası satıra yazı rengini ve harf boyunu ödünç verir
  (`tooltip#item-tooltip { text.title text.positive }`, stilde `.item-tooltip .title { text-color: ...; }`). Sınıfsız
  ya da temanın bilmediği sınıftaki satır ipucunun kendi stiliyle çizilir. İpucunun alt parçaları kendi başına
  çizilmez, yer tutmaz.
* İpucu özellikleri: `min-width` (en az genişlik), `line-height` (satır aralığı; yoksa harf yüksekliği), `gap`
  (boş satırın yüksekliği; yoksa 5), `text-align` (satırların yatay yeri), `padding`.
* Boş satır (`TooltipLine::gap()`) satır grupları arasındaki boşluktur (orijinalde `AppendSpace(5)`).
* **Girdi** (`TooltipLine::entry`, `TooltipEntry`): resmi ve kendi alt satırları olan satır (soket: taşın resmi, adı,
  verdikleri). Tek satır yüksekliği kaplayan bir bloktur; yerleşimini sınıfının stili verir: `image` (çerçeve resmi,
  kendi boyunda, satırın köşesinden `left` / `top` kadar ötede), girdinin resmi çerçevenin ortasına (çerçeve yoksa
  o yere) çizilir; yazılar `padding` içinde, `line-height` arayla alt alta, `text-align` ile; blok en az `height`
  yüksekliğindedir. Alt satırlar rengini kendi sınıfından alır.

**İçerik (`app/src/game/item_tooltip.rs`,** kaynak `uitooltip.py` `AddItemData`**).** Sırayla: ad (eklenmiş efsunu
varsa `special-title`), açıklama ve özet (`itemdesc.txt`; 35 harfte ve `|` işaretinde bölünür), seviye şartı
(karşılanmıyorsa `disabled`), silahta saldırı / büyülü saldırı değeri (yelpazede önce büyü), zırhta savunma / büyü
savunması, eşyanın kendi bonusları, sunucunun bu eşyaya attığı rastgele temel efsunlar (`random-bonus`), bu eşyaya
eklenmiş efsunlar (6. ve 7. `rare-bonus`), giyebilen sınıflar ve cinsiyet.

**Kalan satırlar (U6b-2).** Dosyalar: `item_tooltip.rs` (hangi tür neyi gösterir: `kind_lines`),
`item_tooltip/values.rs` (saldırı / savunma, iksir, olta / kazma, taş, ejderha taşı), `item_tooltip/sockets.rs`
(soketler), `item_tooltip/durations.rs` (kalan süre). İpucunun eşya dışında bildikleri: bakan karakter
(`TooltipViewer`: seviye, ırk, şimdiki zaman) ve tablolar (`TooltipCatalog`: başka eşya, canavar adı).

| Konu | Ne gösterir |
|---|---|
| Giyilemeyen eşya | Silah / zırhı karakter giyemiyorsa (sınıf, cinsiyet, seviye) bütün satırlar `disabled` (`CanEquip`); soket girdileri hariç |
| Soketler (silah, zırh) | İlk 3 soket (`ITEM_STONES_MAX_NUM`): taşın resmi, adı, bonusları; boş soket "Boş"; hiç taş yoksa hiçbir şey. Kırık taş (28960) "Efekt yok." |
| Takı / kemer mücevherleri | Bilezik, kolye, küpe, kemer: takılı mücevherler + boş yerler; her mücevherin eşyanın bonuslarına kattığı pay (%10 / %20 / %40), son mücevherin kalan süresi |
| Görünüm değiştirme | `look` (eşya paketinden; `ItemProperties::look`): `[ Yansıtma ]` + o eşyanın adı (cinsiyetiyle) |
| Kuşak | Emdiği eşyanın (soket 1) saldırı / savunma ve bonusları ile kendi efsunları, emme oranında (soket 0; `CalcAcceValue`) |
| İksirler | HP / SP (sayı, yüzde), iyileştirme; hız iksirinde miktar + süre; karışım iksirinde soketlerdeki bonus + süre; otomatik iksirde etkin mi + kalan yüzde; sayılı kullanımda kalan hak |
| Olta / kazma | Seviye, puan; puan dolduysa kime götürüleceği |
| Taş (eşya olarak) | Bonusları + takılabildiği yerler (`wear_flags`) |
| Balık, piyango, ejderha taşı | Uzunluk; numaralar; saflık + seviye (vnum'dan) |
| Dönüşüm küresi | Başlıkta canavarın adı |
| Kalan süre | Gerçek zamanlı eşya (`LIMIT_REAL_TIME`, soket 0), eşsiz eşya (son soket: dakika ya da bitiş anı), ilk kullanımda başlayan süre, giyiliyken işleyen süre ("Onu kullanamazsın." bittiğinde); gün / saat / dakika (`SecondToDHM`) |

* Türlerin sırası ve boşlukları orijinaldeki gibidir (örn. seviye şartı silahta en üstte, taşta hiç yok).
* Kalan süreler dakikada bir yeniden yazılır (`GameClient::show_owned_items`, `SECONDS_PER_TOOLTIP_REFRESH`).
  **Zaman bu makinenin saatidir**; orijinal sunucu saatinden sayar (`app.GetGlobalTimeStamp`), client'a sunucu
  saati henüz bildirilmiyor.
* Yeni veriler: `ClientItemDetails::flags` / `wear_flags`, `ItemProperties::look`, `PlayerRace::is_male`,
  `TextArgument::Decimal` + `%.2f` biçimi.
* **Taşınmadı:** beceri kitapları (beceri adı gerekir), altın külçesinin (50026) başlıktaki değeri, arındırma
  iksirlerinin ve buffi parşömeninin kendi metinleri, büyüyen evcil hayvan, ışınlanma parşömeninin hatırladığı yer,
  saç önizleme resmi; başka sistemlerin ipuçları (yığın bölme tuşları, wiki, önizleme) o sistemlerle.
* **GM satırları (U8i, `game_master_lines`;** kaynak `AdditionalTips`**).** Ana karakter GM ise (`TooltipViewer::game_master`:
  ana karakterin `AFFECT_YMIR` biti, `affect_bit::GAME_MASTER`; `chr.IsGameMaster(0)`) ipucunun en sonuna, her biri
  bir boşlukla: `VNUM: <vnum>`, `TYPE: <tür> SUBTYPE <alt tür>`, `SOCKET: <6 soketin değeri virgülle>`. Orijinal
  soket satırını eşyanın soket listesi varken yazar; elimizdeki her eşyanın listesi olduğu için satır, bütün
  soketler 0 olsa da çıkar (`SOCKET: 0,0,0,0,0,0`). Giyilemeyen eşyada bu satırlar da `disabled` olur (orijinalde
  de `AppendTextLine` rengi ezer). **Farklar:** orijinaldeki boşluklar 5 ve 3 nokta, bizde ikisi de temanın `gap`
  değeri.

| Sınıf | Anlamı | Klasik renk |
|---|---|---|
| `title` / `special-title` | ad / efsunlu eşyanın adı | `#f2e7c1` / `#ffc800` |
| `description` / `condition` | açıklama / özet | `#c2c2c2` / `#beb47d` |
| `normal` | şart, giyebilenler | `#c2c2c2` |
| `positive` / `negative` | yararlı / zararlı değer | `#8ab98e` / `#e67976` |
| `bonus` / `rare-bonus` | eklenmiş efsun / nadir efsun; bütün temalarda aynı iki renk. Orijinalden bilinçli sapma (kullanıcı isteği, 2026-12-27): oradaki `#b0dfb4` / `#e1fae1` temel efsunun yeşilinden zor ayrılıyordu | `#8fb8ff` / `#d3a4ff` |
| `random-bonus` | rastgele temel efsun (Yılan / Yohara eşyaları, AR5); eksi değerde de aynı renk | `#7af6d4` (Owsap'taki sabit; klasikte henüz yok, bkz. AR5) |
| `disabled` | karşılanmayan şart; giyilemeyen eşyanın her satırı | `#e67976` |
| `look-title` / `look-name` | görünüm değiştirme başlığı / o eşyanın adı | `#a3b5d9` / `#c6d874` |
| `socket` / `gold-socket` | soket girdisi (çerçeve resmi `metin_slot_silver.sub` / `metin_slot_gold.sub`) | `#c2c2c2` |
| `game-master-vnum` / `game-master-kind` / `game-master-sockets` | yalnız GM'nin gördüğü VNUM / TYPE / SOCKET satırları | `#f863ff` / `#00cfb6` / `#00b6d6` (klasikte henüz yok, bkz. U8i) |

* **Efsun renkleri (kullanıcı isteği, 2026-12-27):** klasik dışındaki temalarda temel efsun yeşil, sonradan eklenen (`bonus`)
  `#8fb8ff` mavi, nadir (`rare-bonus`) `#d3a4ff` mor, rastgele temel (`random-bonus`) `#7af6d4`. `neo` ve `obsidian`da `common.css`
  ayırır (temel: `#8fdbab` / `#82d9a4`). İki temanın envanter, özel envanter ve görev çubuğu ipuçlarında `random-bonus` ile
  `game-master-*` satır şablonları eksikti (o satırlar düz renkte çiziliyordu); eklendi.
* Bonus metinleri: `app/src/game/item_bonus_texts.rs` (orijinaldeki `AFFECT_DICT`, 111 satır: `APPLY_*` ->
  `locale_game.txt` anahtarı). Projenin eklediği efsunlar (`hyunasf_protocol::apply_types`: metin taşına karşı güç, isabet,
  SungMa) `ADDED_BONUS_TEXT_KEYS` içinde, `locale_game.txt`'nin zaten taşıdığı resmi anahtarlarla (`TOOLTIP_ATTBONUS_STONE`,
  `TOOLTIP_HIT_PCT`, `TOOLTIP_SUNGMA_STR` ...). Biçim metinleri `InterfaceTexts::format` ile doldurulur (`%d`, `%s`, `%%`).
* Yeni veriler: `ClientItemDetails::limits` / `applies` (`item_proto`), `ItemEntry::description` / `summary`.
* Klasik görünüm üreticidedir (`item-tooltip` ortak kuralı + ad tablosundaki ek parçalar): ince tahta, en az 190
  genişlik, ortalı satırlar, satır aralığı 17.
* İpucu karakterin seviyesi değişince de yeniden yazılır. Başsız bakmak için `--pointer <x>,<y>`.

## Yere atma ve soru pencereleri (U6c)

**Genel pencere (`game/screens/dialog_screen.rs`).** Bir mesaj gösterip cevap bekleyen küçük pencerelerin hepsi tek
ekran mantığıdır (`DialogScreen`); türü bir `DialogKind` belirler: tema dosyasının adı + hangi düğmenin hangi cevap
olduğu (`DialogAnswer`: `Accept`, `Destroy`, `Cancel`). Şimdiki türler:

| Tür | Tema ekranı | Kaynak betik | Düğmeler |
|---|---|---|---|
| `ITEM_QUESTION` | `item-question` | `questiondialogitem.py` | `accept` (yere at), `destroy` (yok et), `cancel` |
| `POPUP` | `popup` | `popupdialog.py` | `accept` (tamam) |

* Mesaj parçası her türde `message`. Sözleşme: `message` + türün düğmeleri (`DIALOG_KINDS` üzerinden
  `screen_contracts()` içinde).
* `ask` pencereyi mesajla açar, öne getirir ve temanın koyduğu yere (ekranın ortası) geri alır: orijinal de her
  açılışta ortalar (`SetCenterPosition`), kullanıcı en son nereye sürüklemiş olursa olsun.
* Cevap: düğmeye tıklama o düğmenin cevabıdır, `Esc` `Cancel` sayılır; pencere cevapla birlikte kapanır. Neyin
  sorulduğunu pencere bilmez, soran taraf tutar.
* Yeni bir soru türü (evet / hayır, sayı girişi...) eklemek: `DialogKind` sabiti + `DIALOG_KINDS` + ad tablosunda
  ekran (`"centered": true`), sonra üretilen dosyaları canlı temaya kopyalamak.

**Yere atma (`game/screens/item_drop_question.rs`,** kaynak `game.py` `__DropItem` / `RequestDropItem` /
`RequestDestroyItem`**).**

| Halka | İşi | Yer |
|---|---|---|
| İstek | `ItemDroppedOutside` -> `InventoryRequest::ConfirmDrop { cell }` (taşınan eşya) ya da `RefuseWornDrop` (giyili eşya); sunucuya hemen sorulabilenler `InventoryRequest::Act(InventoryAction)` | `inventory_screen.rs` |
| Soru | `ItemDropQuestion::ask` (eşya + adı), `answer` / `handle_event` -> `InventoryAction::DropItem { cell, count }` / `DestroyItem { cell }` / hiçbir şey | `item_drop_question.rs` |
| Bağlantı | `GameClient::ask_to_drop_item`, `answer_item_drop`, `show_popup`, `withdraw_outdated_item_question` | `game_client.rs` |
| Komutlar | `send_item_drop` (`ITEM_DROP2`, 20; adet 0 = bütün yığın, altın 0), `send_item_destroy` (`ITEM_DESTROY`, 21) -> `NetworkCommand::DropItem` / `DestroyItem` | `client/core/src/session.rs`, `app/src/game/network.rs` |

* Soru metni: tek eşyada `HOW_MANY_ITEM_DO_YOU_DROP1` (ad), yığında `HOW_MANY_ITEM_DO_YOU_DROP2` (ad, adet). Yığının
  tamamı atılır (bölerek atma U6d ile gelir).
* Giyili eşya atılamaz: `DROP_ITEM_FAILURE_EQUIP_ITEM` metniyle `popup` açılır.
* Cevap verilene kadar sunucuya hiçbir şey gitmez. Soru açıkken o hücredeki eşya değişirse (kullanıldı, taşındı,
  adedi değişti) soru geri çekilir: cevap o hücrede artık duran başka bir eşyaya gitmesin diye.
* Yeni soru açık olanın yerini alır (orijinaldeki gibi tek soru vardır).
* Atılamayan eşyayı (`ITEM_ANTIFLAG_DROP` / `GIVE`) sunucu reddeder ve sohbet satırıyla söyler.
* **Başsız doğrulama:** `--drop-item <hücre>` sürenin yarısında soruyu açar (cevapsız bırakılırsa görüntüde durur),
  `--drop-answer drop|destroy|cancel` dörtte üçünde cevaplar; çıktıda `yere atma:`, `eşya:` ve `envanter:` satırları.
* **Bilinen sunucu davranışı:** oyuncunun attığı eşya yerde 5 saniye kalır (`PLAYER_DROP_LIFETIME_MS`,
  `game/src/ground_items.rs`), sonra yok olur.
* **Yapılmadı:** yang / won atma (para panelinden sürükleme yok), özel dükkân kurarken
  atmanın engellenmesi (dükkân yok), ses (`money.wav` vb.).

## Yığın bölme, eşyayı eşyaya kullanma, yeni eşya (U6d)

| Halka | İşi | Yer |
|---|---|---|
| Adet penceresi | `CountDialog` (tema ekranı `item-count`, kaynak `picketcdialog.py`): imlecin üstünde açılır, kutusunda 1, klavye onda; Enter / Tamam -> `CountAnswer::Count` (en çok sınır), İptal / kapat / `Esc` / sayı değil -> `Cancel` | `game/screens/count_dialog.rs` |
| Bölme sorusu | `ItemSplitQuestion`: sorulan yığın + tıklanan hücre; cevap -> `StackPart` (yığının tamamı seçilirse `count: None`) | `game/screens/item_split_question.rs` |
| Onay sorusu | `ItemUseQuestion` (genel evet / hayır penceresi `QUESTION` = tema ekranı `question`, kaynak `questiondialog.py`): taş takma (`ATTACH_METIN_INFO`), taşları çıkarma (`REFINE_DO_YOU_SEPARATE_METIN`) | `game/screens/item_use_question.rs` |
| Kurallar | `effect_on_items(eşya)` -> `EffectOnItems` (`None`, `Refines`, `SetsStone`, `RemovesStones`, `Applies`); kaynak `__DropSrcItemToDestItemInInventory` | `game/item_on_item.rs` |
| Envanter | `request_of_move` / `request_of_split`, `InventoryRequest::ConfirmUseOnItem` / `AskStackPart`, `InventoryAction::MoveItem { count }` / `UseItemOnItem`; `mark_new_item`, `pointer_is_on_item` | `inventory_screen.rs` |
| Komutlar | `send_item_move(adet)`, `send_item_use_to_item` (`ITEM_USE_TO_ITEM`, 60) -> `NetworkCommand::MoveItem { count }` / `UseItemOnItem` | `client/core/src/session.rs`, `app/src/game/network.rs` |
| Yeni eşya | `ITEM_SET` paketinin `highlight` alanı -> `ServerEvent::ItemPlaced { is_new }` -> `WorldState::take_new_item_places` -> `GameClient::mark_new_items` | `events.rs`, `world_state.rs`, `game_client.rs` |

* **Bölme:** Shift + sol tık, taşınan ve adedi 1'den çok olan yığında adet penceresini açar. Seçilen kadar imlece
  gelir; boş hücreye bırakılınca o kadar taşınır, başka bir eşyanın üstüne bırakılınca yığının tamamı gider
  (orijinal de öyle), pencerelerin dışına bırakılınca atma sorusu o adedi söyler ve atar.
* **Eşyayı eşyanın üstüne bırakma:** bırakılan eşyaya göre: geliştirme kâğıdı (`USE_TUNING`) kullanılır, kendi
  türünden kâğıdın üstüne ise yığılır; taş ve taş çıkarma kâğıdı önce sorar; anahtar, efsun / soket kâğıtları,
  takı mücevheri, kostüm efsunları, `ITEM_FLAG_APPLICABLE` bayraklı eşyalar ve görünüm aktarma (72325) doğrudan
  kullanılır; diğer her şey eskisi gibi taşınır. Hedef, eşyanın neresine bırakılırsa bırakılsın üst hücresiyle
  adreslenir; giyili eşya da hedef olabilir.
* **Sunucuya bırakılanlar:** orijinal client hedefin uygun olup olmadığına (geliştirilebilir mi, boş soket var mı...)
  sormadan önce kendisi bakar; burada bakılmaz, sunucu reddeder.
* **Yeni eşya:** işaret (`item-mark`; klasikte `slotactiveeffect/00.sub`, orijinaldeki animasyonun ilk karesi) imleç
  eşyanın üstüne gelene kadar durur; eşya hücresinden ayrılınca işaret de gider. Açık otomatik iksir de işaretlidir.
* Soru açıkken ilgili eşyalardan biri değişirse soru geri çekilir (`withdraw_outdated_item_questions`).
* **Başsız doğrulama:** `--input "<adımlar>"` (`game/scripted_input.rs`): sürenin yarısında gerçek fare / klavye
  adımları, `;` ile ayrılır: `move:x,y`, `click:x,y`, `right-click:x,y`, `shift-click:x,y`, `type:metin`,
  `key:enter|escape|backspace`. Tema önizlemede `mark=kimlik:hücre`.
* **Sunucu tarafı (2026-12-02, yayında):** `PlayerCharacter::move_item` artık adedi alır (`shift` ->
  `split_stack` / `merge_stacks`, `game/src/player_character.rs`): yığının bir parçası boş hücreye yeni bir eşya
  kimliğiyle ayrılır; aynı türden (vnum, soketler, efsunlar aynı) yığının üstüne bırakılan yığın, o yığında yer
  olduğu kadar (`STACK_LIMIT` 200) eklenir, biten yığın silinir; yığılamayan eşya (`ITEM_ANTIFLAG_STACK`) bütün
  taşınır. Karaktere yeni gelen eşyanın paketi `highlight` ile gider (`inventory::new_item_set_packet`,
  `receive_item`: yerden alma, satın alma, görev / komutla verme). Doğrulama: `hyunasf-game-service` 223 test;
  canlıda 20'lik iksir 7 + 13 bölündü, geri birleşti; yere atılıp alınan eşya işaretli geldi.
* **Taş takma (sunucu, 2026-12-02, yayında):** `ITEM_USE_TO_ITEM` artık işleniyor
  (`Connection::on_item_use_to_item` -> `PlayerCharacter::use_item_on_item` -> `set_stone`; kurallar
  `game/src/stone_setting.rs`). Taşınan taş, taşınan silah / gövde zırhının ilk boş soketine (1 ya da 2) girer ve
  harcanır: %30 tutar (`SUCCESS_PERCENT`), tutmazsa sokette kırık taş (28960) kalır. Reddedilenler sohbet
  satırıyla söylenir, taş harcanmaz: aynı türden taş zaten takılı (`value5` aynı; 426), taş bu eşyaya göre değil
  (427, 428), boş soket yok (431). Giyili eşyaya takılmaz (sessizce). İlk 3 soket taş soketidir
  (`ITEM_STONES_MAX_NUM`). **Varsayım (onaylanmadı):** %30 ve kırık taş kuralı genel oyun bilgisinden; bu sunucunun
  oranı farklıysa sabit değiştirilir. **Yok:** takılı taşların bonuslarının karakter puanlarına işlemesi.
* **SUNUCUDA EKSİK:** taş dışındaki her şey: geliştirme kâğıdı, taş çıkarma, efsun ekleme / değiştirme, soket
  ekleme, takı mücevheri, kostüm efsunları, anahtar. Client isteği gönderir, sunucu hiçbir şey yapmaz.
* **Sunucunun numaralı mesajları:** sohbet satırlarındaki `[LS;429]` işaretleri artık metne çevriliyor
  (`hyunasf_assets::formats::server_texts`, `locale/tr/locale_string.txt`; `GameScene::handle_server_event`).
  **Veri sorunu:** paketteki Türkçe dosya bozuk (Türkçe harfler yanlış ASCII harflere dönmüş: "Zihin tabyny
  babaryyla taktyn") ve birkaç yüz satırı eksik; orijinal client da aynı dosyayı gösterir.
* **Özel envanter:** envanter penceresi yalnız 4 çanta sayfasını (hücre 0-179) gösterir; arkasındaki hücreler
  (180-1079) özel envanter penceresindedir (U8h, aşağıda "Özel envanter").
* **Taşınmadı:** taş takma penceresinin kendisi (`attachstonedialog`: taşın ve eşyanın resmi; yerine düz soru),
  kullanılabilir hedeflerin taşırken vurgulanması (`SetUseMode` / `SetUsableItem`), evcil hayvan eşyalarının
  kendi soruları, kuşakta taş çıkarma uyarısı, işaretin animasyonu (animasyonlu resim yok), sesler.

## Özel envanter (U8h, 2026-12-08)

Kaynak: `uiextendinventory.py` (`CustomInventoryWindow`: `__LoadWindow`, `SelectCategory`, `SetInventoryPage`,
`__InventoryLocalSlotPosToGlobalSlotPos`), `uiscript/custominventorywindow.py`. Ekran `special-inventory`
(`game/screens/special_inventory_screen.rs`), `Window` rolünde.

* **Ne gösterir:** çantanın arkasındaki taşınan hücreler, altı kategoride, kategori başına 4 sayfa x 45 hücre:
  kitaplar 180, taşlar 360, yükseltme eşyaları 540, sandıklar 720, efsun nesneleri 900
  (`SpecialInventoryCategory`, sınırlar `INVENTORY_BOOK_START` ...). Pencere bir kategorinin bir sayfasını gösterir;
  her kategori bırakıldığı sayfayı hatırlar.
* **Sayfalar arası taşıma (2026-12-08):** çantanın `bag` parçası 180 hücrenin, özel envanterinki 900 hücrenin
  hepsini tutar (`ItemPart::first_shown_cell` açık sayfayı söyler); tıkla alınan eşya sayfa ya da kategori
  düğmesine basınca imleçte kalır ve açılan sayfaya bırakılır ("Eşya taşınırken düğme", "Sayfalı slot parçası").
* **Kategori yalnız kendi türünü alır (sunucu, 2026-12-08):** `game/src/special_inventory.rs`
  (`SpecialInventoryKind::of_cell` / `takes`, `cell_takes`); kaynak `length.h` `IsBookInventory` ...,
  `item.cpp` `IsItemBook` ..., `char_item.cpp` `MoveItem`. Kitap: `ITEM_SKILLBOOK` + 23 vnum; taş: `ITEM_METIN` /
  `METIN_NORMAL`; yükseltme: `ITEM_MATERIAL` / `MATERIAL_LEATHER` + 8 vnum; sandık: `ITEM_GIFTBOX` + 2 vnum; efsun:
  `ITEM_USE` / `USE_CHANGE_ATTRIBUTE`, `USE_ADD_ATTRIBUTE`, `USE_ADD_ATTRIBUTE2`, `USE_RESET_COSTUME_ATTR`,
  `USE_CHANGE_COSTUME_ATTR`. `PlayerCharacter::move_item` yanlış türü sessizce reddeder (orijinal gibi): boş
  hücreye taşıma, yığın bölme, yer değiştirme (iki eşya da karşı hücreye uygun olmalı), giyili eşyayı doğrudan özel
  hücreye çıkarma (`@fixme22`). İstemci ayrıca denetlemez; reddedilen eşya yerinde kalır.
* **Yeni eşya kendi kategorisine düşer (sunucu, 2026-12-08):** `Inventory::first_free_cell_for` (orijinal
  `GetEmptyInventory(LPITEM)`); `PlayerCharacter::receive_item` bunu kullanır, yani yerden alma, dükkândan satın
  alma, görev ödülü ve GM komutu aynı kurala uyar. Aynı türden yeri olan yığın nerede olursa olsun önce o dolar.
  Kategorinin 4 sayfası doluysa eşya alınmaz ("Not enough inventory space."), normal sayfalar boş olsa bile:
  orijinal `ENABLE_CAN_RECEIVE_INVITEM_` olmadan derlenmiş. Takas sunucuda henüz yok; taşındığında
  `receive_item` üzerinden gelirse kural kendiliğinden geçerli olur.
* **Nasıl açılır (kullanıcı kararı 2026-12-18):** `K` tuşu ya da envanter penceresindeki kendi düğmesi
  `special-inventory-button` (ipucu "Özel Envanter"). Orijinalde `J` tuşu ve market deposu düğmesiydi
  (`ClickMallButton`); orijinalin `K` tuşu üretim penceresiydi, bu client'ta üretim penceresi yok. `J` artık hiçbir
  şey yapmaz; market deposu düğmesi (`mall-button`) 2026-12-29'dan beri nesne market deposunu açar (U17). Klasik temada düğme pencerenin solunda, ekipman sekmelerinin altında (`storage_button_01..03.tga`,
  32 x 32; ad tablosunda `additional_parts` + `state_rules`), modern temada başlıktaki düğmelerin başında (aynı
  resim 22 x 22). Başsız: `--input "key:k"`; çıktıda `özel envanter açık (kategori, sayfa N)`.
* **Eşyalar çantadakilerle aynıdır:** kullanma, taşıma, bölme, yere atma, eşyayı eşyaya kullanma, yeni eşya
  işareti. İki pencere arasında eşya taşınır (çantadan özel envantere ve geri; özel envanterdeki taş çantadaki
  kılıca takılır).
* **Ortak mantık `game/screens/item_cells.rs`:** `InventoryItem` / `InventoryAction` / `InventoryRequest`
  (envanter ekranından buraya taşındı, eski yoldan da erişilir), `ItemPart` (bir slot parçası + ilk hücresi),
  `ShownItems` (bir pencerenin eşyaları + yeni eşya işaretleri), `ItemWindow` (eşya gösteren pencere) ve
  `ItemWindows` (pencereler birlikte: bir hücre adresinin sunucudaki hücresi, eşyayla yapılan işin anlamı).
  Her pencere yalnız kendi düğmelerine bakar (`handle_own_event`); eşya olaylarını `GameClient`
  `ItemWindows::request_of` ile iki pencere üzerinden çözer. Her pencere eşya listesinden kendi hücrelerini alır
  (`set_items(&[InventoryItem])`).
* **Temalar:** klasik üretilmiş (ad tablosunda `custominventorywindow` -> `special-inventory`; sayfa ve kategori
  düğmeleri orijinalde Python'da kurulduğu için `additional_parts`, yerleri ve resimleri `state_rules`; pencere
  orijinaldeki gibi 34 piksel uzatılır), modern elle yazılmış (envanterin solunda), `neo` ve `obsidian` kendi
  tasarımlarıyla.
* **`neo` ve `obsidian`: kostüm kategorisi ve aktarma düğmesi (2026-12-27, F4.29).** Altıncı kategori düğmesi
  `category-costumes` ötekilerle aynı satırdadır, simgesi temanın kendi çizimidir
  (`assets/icon-cat-costumes-{normal,hover,selected}.png`). `collect-button` ("Envanterden aktar") sekmelerden ayrı, çantanın
  altında tam genişlikte bir eylem düğmesidir. Altı düğme sığsın diye pencere genişledi (`neo` 214 -> 222, `obsidian`
  224 -> 248); soldaki iki simya penceresi aradaki boşluk kadar sola kaydı, 1280 genişlikte dördü yine yan yana sığar.
* **Klasik: kostüm kategorisi ve aktarma düğmesi (2026-12-27).** `category-costumes` ikinci satırda, resmi görev çubuğunun kostüm
  düğmesidir (`ui/game/taskbar/costume_button_01/02.tga`, 32 x 32); `special_storage/btn_costume_*` adına rağmen sandık çizimidir
  ve sandıklarda kalır. Kıyafetli düğmenin altın çerçeveli hâli olmadığı için seçili görünümü `color` ile verilen altın tonudur.
  `collect-button` ikinci satırın sağında, `special_storage/btn-stack-{1,2,3}.png`.
* **Kostümler (U12, 2026-12-27, kullanıcı kararı; HyunaSF'ye özgü, sunucu F4.29):** altıncı kategori
  (`SpecialInventoryCategory::Costumes`, düğme `category-costumes`), hücreler 1170-1349
  (`hyunasf_protocol::carried_cells`; client'ta yeniden tanımlanmaz). Bu hücreler giyili ve kemer hücrelerinin (1080-1157)
  **arkasındadır**: "1080'den büyükse giyilidir" artık yanlıştır, `item_cells::is_worn_cell` / `carried_cells::is_carried_cell`
  sorulur. Kostüm sayfasındaki eşya taşınan eşyadır: sağ tık giyer, sürüklenir, dünyaya bırakılınca atma sorusu gelir;
  giyili kostüm doğrudan sayfaya sürüklenebilir. `bag` hâlâ tek parçadır (180'den 1350'ye); aradaki giyili hücrelere hiçbir
  sayfa açılmaz.
* **Aktarma düğmesi (U12, 2026-12-27, kullanıcı kararı):** `collect-button` (ipucu "Envanterdeki eşyaları aktar") sohbet komutu
  `/collect_special_items` gönderir (`COLLECT_COMMAND`, `InventoryRequest::CollectSpecialItems`). Neyin nereye gideceği
  sunucunun kuralıdır; client yalnız gelen eşya paketlerini gösterir.
* **Yok:** depo ve nesne market deposu (orijinalde aynı pencerenin iki kategorisi daha), sıralama / yığma
  düğmeleri (klasikte gizli), fare tekerleğiyle sayfa çevirme, hızlı erişim çubuğuna özel envanterden eşya
  (slot hücreyi tek baytla tutar; orijinalde de böyle).
* **Sunucu bulgusu (karar bekliyor):** sunucu özel hücrelere her eşyayı kabul ediyor (canlıda kırmızı iksir
  180. hücreye taşındı) ve yerden alınan / verilen eşyayı kendiliğinden özel envantere koymuyor
  (`game/src/inventory.rs`, `NORMAL_CELL_COUNT` notu). Orijinalde her kategori yalnız kendi türünü alır ve yeni eşya
  türüne göre oraya düşer.

## Ejderha taşı ve arındırma (U9, 2026-12-23)

Simyanın iki penceresi; özgünü `uidragonsoul.py` + `uiscript/dragonsoulwindow.py`, `dragonsoulrefinewindow.py`.
**Sunucu tarafı henüz yok:** pencereler açılıyor, istekler gidiyor, ama taş takma, etkinleştirme ve arındırma sunucuda
yazılana kadar bir sonuç doğurmaz.

**Taş penceresi (`dragon-soul`)**, `O` ya da envanterdeki ejderha taşı düğmesi:

* 6 tür x 6 sınıf = 36 kutu, her biri 8 x 4 hücre (pencere `DRAGON_SOUL_INVENTORY`, kutu başı `tür * 192 + sınıf * 32`).
  Taşın türü, sınıfı, saflığı ve seviyesi vnum'undadır (`DragonStone::from_vnum`).
* İki deste, destede altı yuva (envanter penceresi, hücre `1112 + deste * 6 + tür`). Sağ tık ya da sürükleme takar ve
  çıkarır; ikisi de önce sorar (`DRAGON_SOUL_EQUIP_WARNING*`, `DRAGON_SOUL_UNEQUIP_WARNING*`). Süresi bitmiş taş takılmaz.
  Sorulan taş yerinden kalkarsa soru geri çekilir.
* Etkinleştirme (`Ctrl + O` ya da düğme) `/dragon_soul activate <deste>` / `/dragon_soul deactivate` sohbet satırıdır.
  Hangi destenin çalıştığını **yalnız sunucunun etkisi** söyler (`GC_AFFECT_ADD` / `REMOVE`, 541 ve 542). Destede süresi
  olan taş yoksa istek gönderilmez. Öbür desteye geçmek çalışanı kapatır.
* Envanterden bir taşın üstüne: çıkarıcı, süre doldurucu, efsun değiştirici (71097) "eşyayı eşyaya kullan" isteğidir.

**Arındırma penceresi (`dragon-soul-refine`)**, sunucunun "aç" yanıtıyla (paket 209) açılır:

* Sınıf: aynı tür ve sınıftan 2 taş; saflık: ayrıca aynı saflık; seviye: 1 taş + 1 malzeme. Hücrelerin kaçının dolacağı
  `cell-lock` ile görünür. Ücretler ve seviye sınırları özgün client'ın tablosudur (`dragon_soul_refinement.rs`);
  sunucu yine kendi tablosuna bakar.
* Taş eklemek: pencere açıkken taş penceresinde ya da envanterde sağ tık, ya da sürükleme. Çıkarmak: sağ tık ya da dışarı bırakma.
* Yanıtlar: başarılı / başarısız (sonuç hücresinde çıkan taş), ret (taşlar yerinde kalır). Sonuç eşyasının paketi yanıttan **önce** gelmelidir.
* Otomatik geliştirme: açık kutudaki taşları ikişer ikişer arındırır, her partide yanıtı bekler (en çok 5 sn), ret
  gelince durur; ilk üç sınıfın üstünde çalışmaz (`SIMYA_REFINE_UYARI`).

**Özgünden bilinçli farklar:** arındırmaya konan taş taş penceresinde soluk görünür; ipucu resimleri (boş hücrede ne
beklendiği) gölge yerine soluk eşyadır; otomatik geliştirme süreyle değil yanıtla ilerler; taş taşın üstüne
bırakılınca istek gitmez (sunucu zaten bir şey yapmıyor).

**Düzeltilen hata:** eşya tablosunda bir satır bir vnum aralığını (taşın bütün seviyeleri) temsil edebilir; ipucu
seviyeyi satırın vnum'undan okuduğu için hep "+0" yazardı. Artık eşyanın kendi vnum'undan okunur.

**Düzeltilen hata (2026-12-30, kullanıcı bildirdi):** takılı taşlar envanterin "Buffi" sekmesinde de görünüyordu. Özgün
numaralamada buffi'nin giyim yerleri (`WEAR_BUFFI_*`, 33..39) destelerin hücrelerinin (1112..1123, giyim yeri 32..43)
üstüne düşer. Envanter penceresi bu hücreleri artık göstermez, yeni diye vurgulamaz ve `buffi-*` yuvalarıyla yapılan
hiçbir şeyi (sağ tık, sürükleme, üstüne bırakma) isteğe çevirmez: taş oradan sorusuz sökülebiliyordu. Taş yalnız taş
penceresinden, sorarak çıkar. Sunucuya yardımcı (buffi) gelirse eşyalarına başka hücreler gerekir.

Kod: saf `game/dragon_soul.rs`, `game/dragon_soul_refinement.rs`; ekranlar `screens/dragon_soul_screen.rs`,
`dragon_soul_refine_screen.rs`, `dragon_soul_question.rs`, `alchemy_items.rs`; paketler `core/src/session.rs`
(`send_dragon_soul_refine`), `core/src/events.rs` (`DragonSoulRefineAnswer`).

Temalar: dört temada da iki ekranın dosyaları var, tema x ekran testi yeşil (2026-12-23). `modern` elle yazıldı;
`classic` üretilir (Tool Developer).

* **`classic`:** `dragon-soul`, client'ın gerçekten açtığı `uiscript/dragonsoulwindow.py`den üretilir (6 sınıf; aynı adlı
  `locale/common/ui/` betiği 5 sınıflı eski düzendir, `uidragonsoul.py` onu `ENABLE_DS_GRADE_MYTH` açıkken okumaz). Seçili
  türün sekme resmi `kind-N:selected` ile gelir. Soluk taş özgündeki gibi kırmızı örtülüdür (`DisableSlot`, %30); arındırmanın
  boş hücre ipuçlarında örtü siyahtır. `result` betikte 2 x 3 hücredir, sözleşmeye uyarak tek hücreye indirildi (özgün de
  yalnız ilkini kullanır). `automatic-button` özgündeki onay kutusudur. Pencerenin sağ kenarı betikteki gibi envanterin
  sol kenarındaki sayfa düğmelerinin üstüne biner (yaklaşık 23 piksel); pencere sürüklenebilir.
* **`neo`:** takılı taşlar tunç bir çarkın çemberinde (`assets/alchemy-wheel.png`), desteler ve etkinleştirme sağında;
  çalışan deste düğmeyi kor rengine çevirir. Pencere hedef tahtasının altından başlar.
* **`obsidian`:** taşlar bir kristalin köşelerinde (`assets/alchemy-crystal.png`), etkinleştirme ortasında, desteler iki
  yanında; türler çantanın solunda iki sütun. Pencere görev çubuğunun üstünde durur.
* **Yerleşim:** arayüz genişliği 1280 iken envanter, özel envanter, taş ve arındırma pencereleri yan yana sığar. `modern`de
  taş penceresi özel envanterin tam üstüne açılıyordu; iki simya penceresi sola alındı. O genişlikte arındırma, soldaki
  karakter penceresiyle çakışır (dört pencere bütün eni kaplar); geniş ekranda yer vardır.
* `neo` ve `obsidian` `common.css`: `cell-lock`, ipucunun `random-bonus` ve `game-master-*` renkleri; `neo`da ayrıca
  `item-dim` ve `.gold-frame` (ince altın çerçeve).

## Wiki penceresi (U10, 2026-12-23)

Ekran `wiki`, mantık `game/screens/wiki_screen.rs`. Envanterdeki `wiki-button` açıp kapatır (özgünde `ClickWiki`), `Esc` ve
çarpı kapatır; tuşu yoktur. İlk ve şimdilik tek sayfası **Kısayol Tuşları**dır (kullanıcı isteği): solda tuş, sağda ne
yaptığı. Metinler `game/shortcuts.rs` `SHORTCUTS` listesindedir. Oyun ekranının sol üstündeki kısayol
ipucu satırı kalktı (kullanıcı kararı, 2026-12-23): kısayolların tek yeri bu penceredir. `game_client.rs` içinde bir tuş değişirse liste de değişmelidir. Özgün wiki (`uiwikipedia.py`: eşya,
canavar, sandık, harita, rehber ansiklopedisi) taşınmadı; bu sayfa onda yoktur, bu yüzden klasikte de **elle yazılmıştır**.
Modern envanterde düğme başlıkta, çarpının solundadır.

`neo` ve `obsidian` (2026-12-23, Arayüz Tasarımcısı): tuşlar tuş kapağı görünümünde (`text.keys`, `panel.key-column` içinde; en
uzun metin sığar), pano 16 satır alır, fazlası kayar. Envanter düğmesi iki temada da başlıkta, sıralama düğmesiyle çarpının
arasındadır: `neo` özgün `inv_wiki_00..02.png` resimlerini, `obsidian` kendi `assets/icon-wiki-{normal,hover,pressed}.png`
çizimini kullanır. `neo`da başlık çizgisi `.heading-line` ejderha taşı ekranından `common.css`'e taşındı.

## Dükkân penceresi: temalar (2026-12-27)

Ekran `shop` (NPC dükkânı), kaynak `uiscript/shopdialog.py` (184 x 328). Kimlikler "Kimlik sözleşmesi"nde. Al ve Sat, açılıp kapanan
kiplerdir; açık olanı mantık `:selected` yapar.

* **`neo` ve `obsidian` (Arayüz Tasarımcısı):** 5 x 8 hücre (32 piksel, 2 aralık), altında yan yana iki kip düğmesi. `neo`da açık kip
  alırken kızıl, satarken bronz; `obsidian`da altın düğme ve ışıma. Pencere envanterin hemen solunda açılır, üstüne binmez: `neo`da
  üst, `obsidian`da alt kenarları hizalıdır. Bu yer özel envanterin de açılış yeridir; ikisi birlikte açıksa üst üste gelir,
  sürükleyerek ayrılır.
* `slots` parçası kendi `padding`ini hücrelere uygulamaz: çevresinde çerçeve ya da karo zemin isteyen ızgara bir kutuya konur
  (`items-frame`, `items-tiles`).
* `inventory` ekranında `sort-button` ipucu bu iki temada "Otomatik düzenle" oldu.

## Dükkân: mantık (U13, 2026-12-27)

Satıcıya tıklanınca sunucu `GC_SHOP` (38) yollar; pencere açılır, envanter kapalıysa onunla birlikte açılır.

| Parça | Yer |
|---|---|
| Paket çözücü (`ShopNotice`: `Opened`, `Closed`, `Bought`, `Refused`) | `client/core/src/shop.rs`, `ServerEvent::ShopNoticed` |
| İstekler: `send_shop_buy`, `send_shop_sell` (`SELL_RENEWAL`, 228), `send_shop_end` | `client/core/src/session.rs` |
| Fiyat, hata satırı, uzaklaşma (saf) | `app/src/game/shop.rs` |
| Pencere, soru | `screens/shop_screen.rs`, `screens/shop_question.rs` |

* **Satın alma:** "Satın Al" kipinde sol tık ya da her zaman sağ tık. Mantık adı, adedi ve fiyatı söyleyip sorar. Fiyat, kalemin ipucunun altındadır.
* **Satma:** "Sat" kipinde çantadaki eşyaya tık ya da eşyayı dükkânın üstüne sürüklemek. Her satış sorulur (kullanıcı isteği; özgün client ucuz
  eşyayı sormadan satar). Dükkân açıkken çantadaki eşyanın ipucu satış fiyatıyla başlar: `item_proto` satış fiyatının beşte biri. Giyili eşya ve
  satılamayan eşya (`ANTI_SELL`) reddedilir.
* **Kapanış:** sunucu, client `END` diyene kadar dükkânı açık sayar ve yenisini yollamaz. Düğme, `Esc`, 10 metreden (eksen başına 1000 birim) fazla
  uzaklaşma ve ekranın okunamaması `END` yollar. Işınlanma ve oturum sonunda pencere yalnız kapanır.
* **Sunucunun reddi** (para yetmez, çanta dolu, tükendi, geçersiz yer) bilgi penceresinde özgün metniyle çıkar.
* **Kit:** `Desktop::let_go_of_carried_item` eklendi: al / sat kipinde tıklanan eşya imlece alınmaz.
* **Özgünden farklar:** imleç görünümü değişmez, açık kip düğmenin `:selected` hâlidir; fiyat tek renktedir (`condition`; özgünde üç ton); `Ctrl` ile
  hızlı satış, sekmeli dükkânlar ve oyuncu dükkânları yok; ejderha taşı satılmaz (sunucu yalnız envanterden alır).

## Modern tema ve ayar dosyası (U7)

**Modern tema** (`src/client/app/themes/modern/`, **elle yazılmış**, üretici dokunmaz). İlk hâli (2026-12-06) yalnız
sistemin çalıştığını gösteriyordu; kullanıcı isteğiyle (2026-12-22: "silip baştan, Diablo 4'teki gibi modern") 15 ekranın
hepsi sıfırdan yazıldı.

* **Görünüm:** sıcak siyah taş zemin, kemik rengi yazı, kan kırmızısı vurgu, ince bronz çizgi, keskin köşe. Kırmızı yalnız
  "seçili / asıl eylem / can" demektir. Palet ve ortak sınıflar `common.css` başındadır (`.window`, `.header`, `.divider`,
  `.section`, `.chip` + `.primary`, `.tab`, `.side-tab`, `.icon-button`, `.action`, `.key-tag`, `.scroll-bar`).
* **Yerleşim:** can ve enerji, görev çubuğunun iki ucunda alttan dolan küredir (`image-fit: tile-up` + `fill-axis:
  vertical`); solunda fare düğmeleri, sağında pencere düğmeleri. Çubuğun ölçüsü sabittir (588 x 104); `mouse-buttons.css` ve
  `chat.css` yerini ona göre alır. Çanta sayfaları çantanın solunda dik durur. Statüler simgeyle değil adıyla yazılır.
  Giyili eşyalar orijinal dizilimdedir (kullanıcı kararı, 2026-12-06).
* **Resimler:** `assets/` içindeki 38 küçük PNG (toplam ~180 KB) bu tema için çizildi; başka bir oyundan resim alınmadı.
  Simgeler beyazdır, rengini stil verir (`color`): durum başına ayrı resim yoktur. Çizgi, düğme ve hücreler stille çizilir.
* **Adı değişmedi:** kendi ekranı olmayan tema onu `modern`den ödünç alır (`LENDING_THEME_NAME`) ve ayar dosyaları bu adı tutar.
* Sözleşmenin istediği ama temanın göstermediği `equipment-page-4` `display: none` alır. Tek hücreli `slot` parçasında
  `cell-background` çizilmez (yalnız `slots`); zemini `background` ile verilir.
* **Kitte eksik:** tekli `slot` için `cell-background`; küre içindeki sıvının 2x çözünürlükte resmi (`tile-up` resmi kendi
  boyunda çizer, bu yüzden 2x'te büyütülür).

Yeni bir ekran eklenince her temaya dosyaları yazılmalıdır (tema x sözleşme testi eksik olanı yakalar).

**Ayar dosyası** (`app/src/client_settings.rs`: `ClientSettings`, `SettingsFile`). `anahtar = değer` satırları, `#`
yorum; anahtarlar `theme`, `interface-scale`, `left-mouse-button`, `right-mouse-button` (`move-and-attack`,
`automatic-attack`, `camera`) ve `frame-rate-limit` (saniyede en çok kaç kare; satır yoksa ya da `0` ise sınır yok), `channel` (giriş ekranında seçilen kanalın numarası). Yer: `HYUNASF_SETTINGS_FILE`, yoksa
`$XDG_CONFIG_HOME/hyunasf/client.conf` (`~/.config/hyunasf/client.conf`). Tema (`F6`) ya da ölçek (`Ctrl +` / `-` /
`0`) her değiştiğinde yazılır (yanına yazılıp üzerine taşınır). Okuma hoşgörülüdür: bilinmeyen anahtar ve okunamayan
değer atlanır. Öncelik: komut satırı (`--theme`, `--interface-scale`) > ayar dosyası > varsayılan (`classic`, ekranın
ölçeği); hatırlanan tema artık yoksa varsayılana dönülür. Ekran görüntüsü kipi ayar okumaz ve yazmaz (betikli
çalıştırmalar oyuncunun seçimine bağlı olmasın, onu ezmesin); yalnız `--settings <dosya>` verilirse o dosyayı kullanır.

## Karakter penceresi (U8a)

Kaynak: `uicharacternew.py` + `uiscript/CharacterWindow.py` (client `ENABLE_CONQUEROR_UI` ile derlendiği için kullanılan
pencere budur, `uicharacter.py` değil). Mantık `game/screens/character_screen.rs` (`CharacterScreen`), oyunda `C` tuşu,
başsız `--character`; çıktıda `karakter: <ad> · seviye ...` satırı.

* **Sayfalar:** durum, beceri, duygu, görev (`CharacterPage`). Düğmesine basılan sayfa açılır, diğerleri gizlenir
  (`SetState`). Durum sayfası aşağıda; beceri sayfası "Beceri sayfası (U8b)", duygu sayfası "Duygu sayfası (U8d-1)"
  başlığında. Görev sayfası temanın çizdiğini gösterir.
* **Durum sayfası** (`RefreshStatus`, `RefreshCharacter`): ad, yüz, seviye, tecrübe ve kalan tecrübe (işaretsiz 32
  bit okunur), dört statü, HP / SP, saldırı, savunma, büyü saldırısı / savunması, hareket / saldırı / büyü hızı,
  kaçınma. Gösterilenler `CharacterSheet` içinde gelir (`GameScene::character_sheet`).
* **Client'ın kendi hesapladıkları** (`game/character_status.rs`, saf; kaynak `PythonPlayer.cpp`
  `__UpdateBattleStatus`): saldırı aralığı (seviye + statü + eldeki silahın değerleri, isabet oranıyla), büyü
  saldırısı, kaçınma. Silahın gücü giyili silahın `alValues[1..5]` değerleridir (`__SetWeaponPower`). Bunlar yalnız
  gösterim içindir; vuruşun sonucunu sunucu belirler. Yeni puan türleri `world_state.rs` `point_type` içinde.
* **Statü puanı:** dağıtılmamış puan varken sayısı ve dört `+` düğmesi görünür; tıklama `CharacterRequest::RaiseStat`
  olur ve sunucuya `/stat st|ht|dx|iq` sohbet komutu gider (orijinal de komutla ister). Sunucu yeni puanları yollar.
* **Mantığın verdiği sınıflar** (yeni çekirdek özelliği, `ScreenView::set_class`): yüz parçası ırkın sınıfını alır
  (`sura-male`...), isim kutusu lonca yokken `without-guild` alır. Resim ve konum temada kalır
  (`#face.sura-male { image: ... }`). Klasik temada bu kurallar ad tablosunun yeni `state_rules` anahtarından üretilir.

**Taşınmadı:** `-` düğmeleri (statü geri alma; puanı client'a gelmiyor, hep gizli), `Ctrl` + tık ile 10 puan
(`/stat_val`, sunucuda yok), lonca adı (lonca paketleri client'ta yok; isim kutusu hep loncasız yerinde), derece
(alignment) ve meslek ipuçları, seviye / tecrübe / statü ipuçları, ayrıntı penceresi (`ENABLE_DETAILS_UI`), eski /
yeni seviye düğmesi (`change-base-button`, yalnız resim).

## Beceri sayfası (U8b)

Kaynak: `uicharacternew.py` (`RefreshSkill`, `__RefreshSkillPage`, `__RefreshSkillPlusButton`, `__SelectSkillGroup`),
`playersettingmodule.py` (`SKILL_INDEX_DICT`), client `PythonSkill.cpp`. Mantık
`game/screens/character_skill_page.rs`; karakter ekranı (`character_screen.rs`) onu sayfalarından biri olarak kullanır.

* **Veri:** sunucu beceri seviyelerini (`SKILL_LEVEL`, 255 beceri, sıra = vnum) ve beceri grubunu (`MAIN_CHARACTER`
  içinde, değişince `SKILL_GROUP`) yollar: `ServerEvent::SkillRanks` / `SkillGroupChanged`, `WorldState::skill_rank` /
  `skill_group`. Yeni puanlar: `POINT_SKILL` (28), `POINT_SUB_SKILL` (27), `POINT_HORSE_SKILL` (113).
* **Beceri kataloğu** (`hyunasf_assets::formats::skill_catalog`): `locale/<dil>/skilldesc.txt` (ad x 3 kademe, açıklama,
  koşul satırları, tür, ikon adı, `CANNOT_LEVEL_UP`) ve `skilltable.txt` (yalnız en yüksek seviye; yoksa 20). İkon
  yolu `d:/ymir work/ui/skill/<meslek klasörü>/<ad>_0N.sub` (aktif beceriler ve binicilik kademe başına bir resim,
  diğerleri tek resim).
* **Hangi beceri nerede** (`game/skill_book.rs`, saf): mesleğin her grubunun altı becerisi satır satır
  (`job_skill_vnums`), gösterilen destek becerileri ve hücreleri (`SUPPORT_SKILL_CELLS`), sunucunun seviyesinden
  gösterilen kademe + seviye (`ShownSkillRank`: 0-19 normal, 20-29 usta `m1..`, 30-39 büyük usta `g1..`, 40 kusursuz
  `p1`), puan harcanabilir mi (`can_spend_point_on`: normal kademede, en yüksek seviyenin altında).
* **Gösterim:** her beceri üç kademesinin ikonuyla yan yana durur; karakterin bulunduğu kademe geçerlidir ve seviyeyi
  taşır, diğerleri soluktur. Beceri grubu seçilmemişken iki grup düğmeyle gezilebilir, hiçbir şey geçerli değildir
  (hepsi soluk, düğme yok). Beceri puanı varken harcanabilecek her becerinin yanında `+` düğmesi çıkar; tıklama
  `CharacterRequest::RaiseSkill` olur, sunucuya `/skillup <vnum>` gider.
* **İpucu:** kademedeki ad, açıklama (25 karakterde kırılır), koşul satırları, ardından seviyenin sayıları
  (U8c-2a, aşağıda); seviyeye göre söyleyecek bir şeyi olmayan beceride (destek becerileri) yalnız
  `Güncel Seviye: x (Max. y)`.

Bu iş için çekirdeğe gelenler: slot parçasında **soluk eşya** (`SlotItem::is_dimmed`, stil özelliği `item-dim`: rengi
eşyanın üstüne serilir); **tıklama kuralı**: üst parçasının dışına taşan parça taştığı yerde fareyi tutmaz (orijinalde
`CWindow::PickWindow` de böyledir; üretilen klasik temada durum sayfasının bir kutusu sekme düğmelerinin üstüne
taşıyordu). Ekranın kökü bu kuralın dışındadır (yalnız yer belirler).

**Taşınmadı:** at / buffi sayfaları (grubu olan karakterde orijinalin ikinci ve üçüncü grup düğmesi; burada yalnız
grubun adı yazar), açık beceri işareti, seviye sınırı (bu client'ın tablolarında hiçbir beceride yok), destek
becerilerinde puan düğmesi (orijinalde de gizli), grup bonusu düğmeleri (gizli), dil ve lonca becerileri, becerinin
ön koşulları (client tablolarında hiç tanımlı değil).

### İpucundaki sayılar ve bekleme örtüsü (U8c-2a, 2026-12-08)

Kaynak: `uitooltip.py` `SkillToolTip` (`SetSkillNew`, `AppendSkillDataNew`, `AppendSkillLevelDescriptionNew`),
`PythonSkill.cpp` (`RegisterSkillDesc` etki sütunları, `RegisterSkillTable` içindeki `OVERWRITE_SKILLPROTO_POLY`,
`GetAffectDescription`, `ProcessFormula`, `GetDuration`, `GetNeedSP`, `GetContinuationSP`, `ms_StatusNameMap`).
Mantık `game/skill_tooltip.rs` (saf); beceri sayfası ve hızlı erişim çubuğu aynı ipucunu kullanır.

* **Ne gösterir:** usta kademelerinde adın altında kademe satırı (`%s Master`); sonra iki blok: karakterin
  seviyesi (`Güncel Seviye: n`, kademenin son seviyesinde `(Master)`; kusursuz ustada başlık yok) ve sonraki seviye
  (`Sonraki Seviye: n (Max. 20 / 10)`, henüz olmayanın renginde). Her blokta: etki satırları, `Süre`,
  `Yükleme Süresi`, `Gereken SP` / `Gereken HP` (bedeli -1 olan beceride `Gereken SP: Max.`) ve açık kalan beceride
  saniye başına bedel. Seviye kademe içinde sayılır (usta 1-10), güç ise sunucunun saydığı toplam seviyeden gelir.
* **Etki satırları** (`SkillEntry::effect_lines`, `skill_catalog.rs`): `skilldesc.txt` içinde beceri başına en çok
  dört satır, her biri bir metin (`%.0f`, `%.1f`, `%.2f`) ve iki formül. İlk satırın formüllerini `skilltable.txt`
  içindeki etki formülü ezer (ipucu sunucunun yaptığını göstersin diye): `atk` / `mwep` / `number(a,b)` geçen
  formül alt ve üst uç için iki kez yazılır (`minatk` / `maxatk`, `minmwep` / `maxmwep`, `min` / `max`), diğerleri
  tek sayıdır. İstisnalar orijinaldeki gibi: 34 ve 151-157 kendi formüllerini korur, 1 numaralı beceri üç vuruşu
  için 3 ile çarpılır. Sayılar işaretsiz yazılır; `%.0f` olan satırda küsurat atılır (yuvarlanmaz).
* **Formüllerin değişkenleri** (`skill_use::SkillFormulaValues`, `evaluate_formula_for`): karakterin puanları
  orijinaldeki adlarıyla (`lv`, `str`, `iq`, `minatk`, `maxatk`, `minmwep`, `ar`, `odef`, ...); saldırı ve silah
  değerleri client'ın kendi hesabıdır (`character_status::skill_formula_values`; eşya / grup eklemeleri hariç, orijinaldeki
  `POINT_MIN_ATK` gibi). Puanların tanımadığı ad 0 sayılır (`horselv`, `skilllv`, `chain`).
* **Tema:** ipucu satır sınıflarına `positive` (kademe satırı) ve `disabled` (sonraki seviye) eklendi; üç temanın
  `character.ui` dosyasındaki `skill-tooltip` parçası bu iki satırı da tanımlar (klasikte ad tablosundan üretilir).
* **Bekleme örtüsü:** dinlenen becerinin ikonu sayfada da kalan pay kadar kararır (`ShownSkill::rest_share`; yalnız
  karakterin bulunduğu kademede ve destek becerilerinde), hızlı erişim çubuğuyla aynı pay ve aynı 64 adım
  (`GameScene::skill_rest_share`).
* **Bilinen farklar:** kademe satırının rengi orijinalde `0xff8EC292`, burada temanın `positive` rengi (klasikte
  `#8ab98e`); liderlik (parti bonusu tablosu), at çağırma ve lonca becerilerinin kendilerine özel ipuçları yok
  (seviyelerini söylerler); kullanım denetimindeki bedel formülü (`check_usable`) hâlâ yalnız beceri gücünü bilir
  (bugünkü tablolarda bedel formülleri başka değişken kullanmıyor).

### Açık beceri işareti (U8c-2b-1, 2026-12-11)

Kaynak: `PythonPlayerSkill.cpp` (`SetAffect`, `ResetAffect`, `__UseSkill` içindeki `IsToggleSkill` + `IsSkillActive`),
`PythonPlayer.cpp` (`m_kMap_dwAffectIndexToSkillIndex`), `uicharacternew.py` (`OnActivateSkill`, `ActivateSlot`).

* **Nereden bilinir:** ayrı bir paket yok. Sunucu açık beceriyi karakterin görünür etki bitleriyle
  (`affect_flag`, `CHARACTER_ADD` / `CHARACTER_UPDATE`) gösterir; client hangi bitin hangi beceri olduğunu kendi
  tablosundan bilir (`skill_book::SKILL_OF_AFFECT_BIT`, 19 satır). Yalnız aç / kapa becerisi (`TOGGLE`) "açık"
  olabilir (`skill_book::is_skill_switched_on`); süreli güçlendirmeler işaret almaz (orijinaldeki gibi). Bugünkü
  tablolarda aç / kapa olanlar: 63, 78, 79, 174.
* **Gösterim:** açık becerinin ikonu, karakterin bulunduğu kademede, slot parçasının `item-mark` resmiyle
  işaretlenir (`ShownSkill::is_switched_on`); hızlı erişim çubuğundaki slotu da aynı işareti alır.
* **Kapatma:** açık beceriyi yeniden kullanmak yalnız sunucuya `USE_SKILL` yollar: hareket, bedel denetimi ve
  bekleme yok (`GameScene::try_use_skill`); sunucu etkiyi kaldırır, bit düşer, işaret kalkar.
* **Bilinen farklar:** yardımcı (buffi) becerilerinin bitleri tabloda yok (sunucuda yardımcı yok); kurt adam
  bitleri (47, 48) client'ın sırasından alındı, canlıda denenmedi; kombo (122) ve liderlik (121) işaretleri yok
  (etki bitinden gelmezler).

Başsız girdi betiğine bu iş için `wait:saniye` adımı eklendi (`scripted_input.rs`): iki adım arasında sunucunun
cevabı gelsin diye oyun o kadar süre çalışır.

## Duygu sayfası (U8d-1, 2026-12-11)

Kaynak: `uicharacternew.py` (`__SetEmotionSlot`, `__ClickEmotionSlot`, `__OverInEmotion`), `emotion.py`
(`EMOTION_DICT`, `ICON_DICT`; client `EMOTION_VERSION = 2` ile derli), `PythonNetworkStreamCommand.cpp`
(`ServerCommand` içindeki duygu satırları), `InstanceBaseMotion.cpp` (`ActEmotion`), sunucuda `cmd_emotion.cpp`.

* **Akış:** client sohbet komutu yollar (`/clap`, `/dance1`, `/kiss <ad>`), sunucu izin verirse karakteri gören
  herkese kendi komut satırını yayar (`clap <vid> <hedef vid>`, sohbet türü `COMMAND`), her client hareketi o
  karakterde bir kez oynatır. Karar sunucunundur; client yalnız ister ve gösterir.
* **Duygular** (`game/emotions.rs`, saf): 21 duygu, numaralarıyla (1-18 tek başına, 51-53 bir oyuncuyla: öpücük,
  Fransız öpücüğü, tokat). Numara hem sayfadaki hücreyi hem hızlı erişim slotunun gösterdiğini adlandırır
  (orijinalle aynı numaralar: Wine client'ta kurulan slot burada da doğru görünür). Ad `locale_game.txt`
  (`EMOTION_*`), ikon `icon/action/*.tga` ya da `ui/game/windows/emotion_*.sub`.
* **Sayfa** (`game/screens/character_emotion_page.rs`): iki ızgara. `solo-emotion-slot` (6 x 3; hücre = numara - 1)
  ve `dual-emotion-slot` (6 x 1; hücre = numara - 51). İmleç duygunun adını söyler, **sağ tık** duyguyu ister
  (`CharacterRequest::ShowEmotion`), ikon hızlı erişim çubuğuna taşınabilir.
* **Bir oyuncuyla gösterilen duygu** seçili oyuncuyla istenir (komuta adı eklenir); seçili kimse yoksa ya da
  seçilen oyuncu değilse `Bir hedef seç.` bilgi satırı düşer, sunucuya bir şey gitmez (`GameScene::ask_for_emotion`).
* **Hızlı erişim:** slot duyguyu gösterir (`QuickSlotContent::Emotion`, sunucuda tür 3), tuşu ya da sağ tık
  sayfadaki sağ tıkla aynı işi yapar.
* **Hareket:** sunucunun satırı `WorldState::apply` içinde okunur (`emotions::shown_emotion`), karakter bir
  duygu işareti alır (`Actor::emotion_cue`), canlandırıcı hareketi bir kez oynatır (`MotionKind::Emotion`).
  Duygu ölüme, saldırıya, vuruş almaya ve yürümeye yer verir; savurma sürerken gelen duygu oynamaz. Hareketler
  oyuncu görünümüyle yüklenir (`ActorMotions::emotions`; genel hareket kümesinden, silah tutarken de).
* **Sunucu** (`game/src/emotions.rs`, komutlar `commands.rs` `ActEmotion` / `AllowEmotion`): 21 komut +
  `/emotion_allow <vid>`. Kurallar orijinaldeki gibi: duygu maskesi şartı ayardan (`EMOTION_MASK_REQUIRE`; bizim
  ayarda 0, şart yok; 1 ise 71011 / 71033 takılı olmalı), bir oyuncuyla gösterilen duyguda hedef görüş alanında,
  10-500 birim uzakta, (öpücüklerde) karşı cinsten olmalı ve önceden izin vermiş olmalı; gösteren de böylece izin
  vermiş sayılır. Retler orijinalin satırlarıyla (`[LS;414]` ...) bilgi olarak gelir.
* **Başsız doğrulama.** `--input` içinde `key:c`; duygu sayfası düğmesi klasik temada (1600x1080) `184,730`, ilk
  duygu hücresi `55,421`, ilk ikili hücre `55,566`; çıktı satırı `duygu: N istendi · N hedefsiz · karakter N
  duygu gösterdi` (`--say "/dance3"` ile de).

### İkili duygular (U8d-1b, 2026-12-14)

Kaynak: `InstanceBaseMotion.cpp` (`ActDualEmotion`), `InstanceBase.cpp` (`StateProcess` içinde `FUNC_EMOTION`,
`__ProcessFunctionEmotion`, `__IsEnableTCPProcess`), `PythonPlayer.cpp` (`StartEmotionProcess`), `uitarget.py`
(`emoButton`).

* **İzin.** Sunucu ikili duyguyu ancak hedef önceden izin verdiyse yayar. İzin hedef tahtasındaki duygu düğmesiyle
  verilir (bkz. "Hedef tahtası"): öpülecek / tokatlanacak oyuncu, isteyen oyuncuyu seçip düğmeye basar.
* **Buluşma** (`game/emotions.rs`: `MeetingForEmotion`, `meeting_place`, `motions_for_two`; `world_state.rs`:
  `begin_meeting_for_emotion`, `advance_meetings`, `show_emotion_for_two`). Sunucunun satırı (`kiss <vid> <hedef
  vid>`) gelince ikisi de durur; yarım saniye sonra (`MEETING_DELAY_SECONDS`) isteyen, hedefin 100 birim önündeki
  noktaya (`MEETING_DISTANCE`, geldiği taraftan) koşar; noktaya 100 birimden yakınsa doğrudan oraya konur. Varınca
  ikisi birbirine döner ve her biri **ötekinin mesleğine göre** hareketini oynar (`ilk hareket + meslek numarası`):
  öpücüklerde ikisi de aynı kümeyi, tokatta isteyen `SLAP_HIT`, hedef `SLAP_HURT` kümesini. Hareketler oyuncu
  görünümüyle yüklenir (`actor_catalog.rs`, `is_emotion_motion`).
* **Kilit.** Buluşma sürerken ikisi de sunucunun yürüme paketlerini dinlemez (`is_meeting_for_emotion`); oynanan
  karakter ikisinden biriyse girdisi yok sayılır, peşine düştüğü rakip ve almaya gittiği eşya bırakılır
  (`GameScene::intent_while_meeting`). Oynanan karakteri de dünya durumu yürütür; `PlayerMovement` her karede ondan
  beslenir (`place`). Biri görüşten çıkar ya da ölürse buluşma hareketsiz biter; buluşması süren biriyle ikinci
  bir buluşma başlamaz.
* **Orijinalden fark (bilerek):** oynanan karakter buluşma başlarken yürüyorsa sunucuya durduğunu, hareket
  başlayınca da durduğu yeri bildirir (`PlayerMovement::stop` / `standing_report`). Orijinal client hiçbir şey
  bildirmez; sunucu karakterin yerini bir sonraki yürüyüşe kadar eski yerinde sanar.
* **Başsız doğrulama.** Çıktı satırı `duygu: N istendi · N hedefsiz · N izin verildi · karakter N duygu gösterdi`;
  `hedef tahtası:` satırı oyuncu seçiliyken `· fısıltı ve duygu izni düğmesi` yazar.

**Taşınmadı / bilinen farklar:** öpüşürken yeni duygu istememe (`IsActingEmotion`, yalnız öpücük hareketlerine bakar); `Ctrl` + tık ile boş slota
ekleme; üçüncü ızgara (`special-emotion-slot`; orijinalde de hep boş); duygu sesleri ve efektleri (hareket
olayları çalınmıyor); evli çiftin izinsiz öpüşmesi ve düğün haritası istisnası (sunucuda evlilik yok). Binekteyken
sunucu duyguyu reddeder, metni sohbette görünür (2026-12-22; `game.md` "Binekler").

## Görev sayfası (U8d-2, 2026-12-14)

Kaynak: `uicharacternew.py` (`ENABLE_QUEST_RENEWAL`: `__LoadQuestCategory`, `LoadCategory`, `ToggleCategory`,
`GetQuestProperties`), `PythonQuest.cpp`, `RecvQuestInfoPacket`.

* **Veri.** Sunucunun `GC_QUEST_INFO` paketi (`hyunasf-client` `quest_notice.rs`) -> `game/quest_log.rs`
  (`QuestLog`, saf) -> `QuestSheet::of` (sayfanın gösterdiği: başlık, sayaç `ad: değer`, saat metni).
* **Sayfa** (`game/screens/character_quest_page.rs`): tek liste (`quest-list`). Sekiz kategori için birer satır
  (`category` şablonu; `Ad (görev sayısı)`), açık kategorinin altında görevleri (`quest` şablonu: `title`,
  `counter`, `clock`). Kategoriye tıklamak onu açar, açık olanı kapatır (aynı anda yalnız biri açıktır; görevi
  olmayan kategori açılmaz). Görev satırına tıklamak `CharacterRequest::OpenQuest(numara)` verir: sunucuya
  görevin ne olduğu sorulur (`CG_SCRIPT_BUTTON`, en üst bit açık; sunucuda görevin `info` olayı) ve yanıtı görev
  penceresinde açılır ("Görev penceresi (U8d-2c)"). Başlık, saat adı ve sayaç adı sunucudan numaralı gelebilir
  (`[LC;38]`); client kendi dilindeki metni yazar.
* **Satır sınıfları:** kategori satırında `category-0` ... `category-7`, `open`, `empty`; görev satırında
  `with-counter`, `last` (kategorisinin son görevi: ayırıcı çizgi yok) ve başlığın rengi `blue` / `green` /
  `golden` (başlığın başındaki `*` / `&` / `~` işareti; işaret gösterilmez).
* **Saat metni:** saati olmayan görev `QUEST_UNLIMITED_TIME`; süresi dolan `QUEST_TIMEOVER`; yoksa
  `<saat adı> : 2Dk. 5Sn.` (sıfır olan birim yazılmaz). Saat saniyede bir yenilenir (karakter sayfası her
  karede hesaplanır, değişince yazılır).
* **Kaydırma:** satırlar sığmazsa liste kayar; çubuk `quest-scroll-bar` (+ `-handle`, `-up`, `-down`).
* **Temalar:** klasik temada parçalar ve kuralları üretici tablosundadır
  (`tools/client-ui/classic-theme-names.json`, `character` ekranı: `additional_parts` + `state_rules`; resimler
  `ui/quest_re/`); modern temada elle yazıldı; `neo` temada liste yok.
* **Başsız / önizleme.** Oyunda çıktı satırı `görevler: N · [kategori] başlık (sayaç: değer)`. Önizleme:
  `interface_viewer <tema> character out.png 420 520 1 hide=status-page hide=skill-page hide=emotion-page
  selected=page-button-4 "row=quest-list:category:category-0,open:title=Genel (1)"
  "row=quest-list:quest:with-counter:title=Kurt Avı;counter=Kurt: 3;clock=Zaman sınırı yok."` (önizlemede ekran
  mantığı yoktur: kaydırma çubuğu bağlanmaz, hep görünür).
* **Taşınmadı / bilinen farklar:** soldaki görev mektubu simgeleri ve yeni görev
  işareti (`quest_new.tga`); kategori satırındaki aç / kapa oku; tıklanmış görevin işaretli kalması
  (`questClicked`); orijinaldeki sabit satır ölçüleri yerine ölçüler temadan gelir.

## Görev penceresi (U8d-2c, 2026-12-15)

Kaynak: `PythonEventManager.cpp` (`ProcessEventSet`), `EterLib/parser.cpp` (`script::Group`), `uiquest.py`
(`QuestDialog`), `PythonLocale.cpp` (`FormatString`), `RecvScriptPacket`; NPC tıklaması `PythonPlayerInput.cpp`
(`__OnPressActor`, `__ReserveProcess_ClickActor`).

* **Paket.** Sunucunun `GC_SCRIPT` paketi (`hyunasf-client` `quest_script.rs`): görünüm numarası (`skin`: 0 penceresiz,
  1 normal, 2 sinema, 3 parşömen) + sayfanın metni. Metin baytları burada çözülmez; `GameScene::read_quest_talk`
  UTF-8 değilse dilin kod sayfasıyla (`tr`: windows-1254) çözer.
* **Numaralı metinler.** Sayfa ayrıştırılmadan **önce** sunucunun numarayla yazdıkları yazılır (metinler sayfa
  işaretlerini kendileri taşır): `[MN;vnum]` canavar adı, `[IN;vnum]` eşya adı (`quest_dialogue::write_out_names`),
  `[LS;no]` `locale_string.txt`, `[LC;no]` `locale_quest.txt` (`hyunasf_assets` `server_texts.rs`:
  `ServerTexts::translate`, genel yardımcı `replace_marks`). Bilinmeyen numara olduğu gibi kalır. Aynı çeviri
  sohbet satırlarına ve görev listesinin başlık / saat / sayaç adlarına da uygulanır.
* **Ayrıştırma** (`quest_script::parse_script`): sayfa harf dizileri ve `[AD arg;değer|arg;değer]` komutları
  olarak okunur; `/` ile başlayan ad bitiş komutudur. Orijinalin sınırları korunur (etiket 1024, argüman adı 32,
  değeri 64 harf; kapanmayan etiket): sınırı aşan sayfa orijinaldeki gibi **hiç gösterilmez**.
* **Sayfa** (`game/quest_dialogue.rs`, saf; `DialoguePage::read`): satırlar (yazı, renk, ortalı mı), düğme
  (`[NEXT]` ileri, `[DONE]` tamam, `[CONFIRM_WAIT]` iptal), seçenekler (`[QUESTION]`), metin isteği (`[INPUT]`).
  Satır `[ENTER]` ile ya da 60. harfte (parşömende 36.) biter; satırın rengi **son yazılan harfin** rengidir
  (`[COLOR]` / `[COLOR256]`; `say_title` böyle çalışır), `[ITEM value;vnum]` eşya adını kırmızı, `[MOB value;vnum]`
  canavar adını satırın renginde yazar. Yanıtın sunucuya ne dediği de buradadır (`replies_to`): seçenek ->
  `CG_SCRIPT_ANSWER` sıra numarası (0'dan), ileri / iptal -> 254, tamam -> hiçbir şey; metin isteyen sayfa
  kapanırken yazılanı (en çok 30 harf) `CG_QUEST_INPUT_STRING` ile yollar; pencereyi kapatmak (`Esc`) düğmeye
  basmaktır, düğme yoksa **son seçeneği** seçer (orijinaldeki gibi).
* **Pencere** (`game/screens/quest_dialog_screen.rs`, ekran `quest-dialog`): tek liste (`dialogue`); satır şablonları
  `line` (metin satırı; ortalıysa `centered` sınıfı, görev renklendirdiyse kendi yazı rengi) ve `choice` (düğme,
  `title` yazısı). Liste satırlardan sonra seçenekleri taşır. Düğmeler `next` `done` `cancel` (sayfanınki
  görünür), metin kutusu `answer-input` (isteğe bağlı sarmalayıcı `answer-input-slot`; yalnız metin isteyen
  sayfada görünür ve klavyeyi alır), kaydırma çubuğu `dialogue-scroll-bar` (+ `-handle`, `-up`, `-down`). Her
  yanıt pencereyi kapatır; konuşma sürüyorsa sunucu sonraki sayfayı yollar ve pencere yeniden açılır. `Enter`,
  seçeneği olmayan sayfanın düğmesine basar (sohbet satırını açmadan önce). Yeni sayfa açık sayfanın yerini alır;
  ışınlanmada pencere yanıtsız kapanır.
* **NPC ile konuşma.** NPC'ye tıklamak onu hedef yapar ve karakteri yanına yürütür; 500 birim içine girince sunucuya
  `CG_ON_CLICK` gider (`GameScene::advance_actor_click`; başka emir, dövüş ya da yerden eşya alma işi iptal eder).
  Sunucu NPC'nin görevlerini (sohbet menüsü) ya da dükkânını yanıtlar.
* **Sunucu.** `CG_SCRIPT_BUTTON` numarasının en üst biti açıksa görevin `info` olayı çalışır
  (`quest::runtime::QuestRuntime::info`, orijinal `CQuestManager::QuestInfo`): süren bir konuşmanın yerini almaz ve
  yalnız oyuncunun içinde olduğu görev yanıtlar.
* **Temalar:** klasik temada parçalar ve kuralları üretici tablosundadır (`questdialog` ekranı: `additional_parts`
  + `state_rules`; ölçüler orijinalden: tahta 350 x 300, satır aralığı 16, seçenek 200 x 26, düğme 100 x 26, çubuk
  düğme renkleri); modern ve neo temada elle yazıldı.
* **Başsız / önizleme.** Girdi adımları `talk:<ırk>` (o ırktan en yakın NPC'ye tıkla), `answer:<n>` (n. seçenek,
  1'den), `answer:button`, `answer:close`. Çıktı satırı `görev konuşması: N sayfa gösterildi · N penceresiz ·
  N okunamadı · N yanıt · pencere açık: <sayfa> · son sayfa: <sayfa> · N NPC tıklaması`. Önizleme:
  `interface_viewer <tema> quest-dialog out.png 820 470 1 hide=next hide=cancel hide=answer-input-slot
  "row=dialogue:line::line=Selam" "row=dialogue:choice::title=Kapat"`.

**Taşınmadı / bilinen farklar:** yazının harf harf gelmesi (`[DELAY]`, `[SLEEP]`, `[WAIT]`; sayfa bütün gösterilir);
resimler (`[IMAGE]`, `[INSERT_IMAGE]` yalnız altındaki yazıyı gösterir, `[LEFTIMAGE]` `[TOPIMAGE]` `[BGIMAGE]`
`[TITLE_IMAGE]`); `[WINDOW_SIZE]` (sayfada okunur, pencere boyu temadan gelir); sinema ve parşömen görünümleri
(normal pencerede gösterilir), perde ve kararma (`[FADE_*]`, `[WHITE_*]`), kamera komutları, harita işaretleri
(`[ADDMAPSIGNAL]`...), zindan sonucu; onay bekleme sayacı (`[CONFIRM_WAIT]` yalnız iptal düğmesi) ve
`GC_QUEST_CONFIRM`; eşya seçme penceresi (`[SELECT_ITEM]`) ve görev mektubu simgeleri (`[QUESTBUTTON]`; ikisi de
sayfanın etkileri olarak okunur, gösterilmez); seçeneklerde sekizerli sayfalama (liste kaydırılır) ve ok tuşlarıyla
seçim; pencere açıkken diğer pencerelerin gizlenmesi ve arayüzün kilitlenmesi; düğme son satırın hemen altında
değil temanın koyduğu yerdedir; `[SN;]` beceri adı ve `[LOX;]` bilgi yarışması metinleri; NPC'ye dönüp bakma.
`locale/tr/locale_quest.txt` paketin içinde Türkçe harfleri bozuk taşıyor ("falcy", "syfyrla"): veri sorunu,
client olduğu gibi gösterir.

## Beceriyi kullanma (U8c-1)

Kaynak: `PythonPlayerSkill.cpp` (`ClickSkillSlot`, `__UseSkill`, `__CheckSkillUsable`, `__RunCoolTime`,
`__ProcessEnemySkillTargetRange`), `PythonSkill.cpp` (`RegisterSkillDesc` / `RegisterSkillTable`, `SSkillData`),
`InstanceBaseBattle.cpp` (`NEW_UseSkill`), `PythonPlayerEventHandler.cpp` (`OnUseSkill`, `OnHit`). Orijinalde olduğu
gibi kararı client verir, sunucu yeniden denetler; bedeli ve hasarı sunucu belirler.

* **Nasıl kullanılır:** beceri sayfasında becerinin geçerli kademesindeki ikona **sağ tık**
  (`CharacterRequest::UseSkill`; soluk kademeler ve grubu seçilmemiş karakter hiçbir şey yapmaz). Başsız:
  `--use-skill <vnum>` (sürenin yarısında; seçili kimse yoksa en yakın canavarı seçer), çıktıda `beceri:` satırı.
  Hızlı erişim çubuğu ve tuşlar henüz yok.
* **Beceri tablosundan okunanlar** (`skill_catalog.rs`): nitelik kelimeleri (`SkillAttributes`), silah kelimeleri
  (`SkillWeapons`), hareket numarası ve kaç kademenin kendi hareketi olduğu (`motion_index_at`: kademe x 25 eklenir),
  `skilltable.txt` içinden bedel ve bekleme formülleri ile hedef menzili (`target_range`: yakın dövüş / hücum
  becerisinde hep 170 cm).
* **Kullanılabilir mi** (`game/skill_use.rs`, saf; `check_usable`, orijinalin sırasıyla): pasif beceri (sessizce
  olmaz), öğrenilmemiş, yanlış silah, bekleme süresi, yetersiz HP (`USE_HP`), yetersiz SP. Formüller `hyunasf-poly`
  ile hesaplanır; `k` / `SkillPoint` = becerinin gücü (`skill_power`: seviye -> yüzde tablosu, `Locale.cpp`). Ret
  sebebi orijinalin cümlesiyle sohbete bilgi satırı olarak düşer (`CANNOT_SKILL_*`, `locale_game.txt`).
* **Kime** (`choose_aim`): hedef istemeyen beceri kimseye; hedef isteyen beceri seçili canlıya (ceset isteyen ölüye);
  yalnız dost içinse dost oyuncuya ya da (`CAN_USE_FOR_ME`) karakterin kendisine. Hedef menzil dışındaysa beceri
  **ayrılır** (`ReservedSkill`): karakter hedefe yürür, menzile girince beceri kullanılır; başka bir emir (yürüme,
  saldırı, başka canavara tık) ya da hedefin yok olması ayrılanı düşürür.
* **Kullanım** (`game_scene.rs` `try_use_skill`, durum `game/player_skill.rs`): karakter hedefe döner, durur,
  kademesinin beceri hareketini oynar (hareket hep kendi hızında, saldırı hızından bağımsız), sürmekte olan
  savurma kesilir, hareket bitene kadar yürümez / saldırmaz (`MOVING_SKILL` hariç). Sunucuya sırayla: hareketin
  duyurusu (`MOVE`, işlev `FUNC_SKILL | hareket numarası`), `USE_SKILL` (vnum, hedef). Bekleme süresi client'ta da
  başlar (`SkillCooldowns`; büyü hızı kısaltır).
* **Vuruş:** saldırı becerisinin etkisi hareket betiğindeki her vuruş anında bildirilir: vuruş pencereleri ve
  olaylardaki ek vuruşlar (`SpecialAttacking`; beceri hareketlerinin çoğu vuruşunu böyle tanımlar), hiçbiri yoksa
  hareketin %40'ında bir kez. Hedefli beceride karakterin önündeki yay (`swing_connects`), hedefsizde çevresindeki
  herkes -> kurban başına `ATTACK` (tür = beceri numarası). Hareketi yalnız uçan nesne fırlatan (`Fly` olayı)
  hedefli saldırı becerisi atıştır: o anda `FLY_TARGETING` + `SHOOT`.
* **Başkalarının becerisi:** `MOVE` paketinde `FUNC_SKILL` bayrağı gelince o oyuncu beceri hareketini oynar
  (`AttackMotion::Skill`). Beceri hareketleri oyuncu görünümüyle birlikte yüklenir (`ActorMotions::skills`).

**Bilerek sadeleştirilen / taşınmayan:** silahın süpürdüğü yol yerine yay / çember (düz vuruşlardaki gibi); uçan
nesnenin ve beceri efektlerinin çizimi yok (atış anında isabet eder); güvenli bölge, balık tutma,
şişe / ok koşulları; hedefi kendisi arayan beceriler (`SEARCH_TARGET`); çok hedefli atışlar (`ADD_FLY_TARGETING`);
döngülü hareketler (`MotionLoopCount`); lonca ve parti becerileri.

## Görev çubuğu ve hızlı erişim (U8e, 2026-12-06)

Ekran `task-bar` (`game/screens/task_bar_screen.rs`; orijinali `uitaskbar.py` + `TaskBar.py`), `Fixture` rolünde, oyun
boyunca açık. Klasik tema üretilmiş (ad tablosunda `taskbar` -> `task-bar`), modern tema elle yazılmış (alt ortada
iki küreli çubuk).

* **Hızlı erişim slotları.** Sayfa başına 8 slot (4 + 4), 4 sayfa; slotun sunucu tablosundaki yeri
  `sayfa * 8 + slot` (`game/quick_slots.rs`, saf). Slot yalnızca bir şeyi *gösterir*: envanter hücresini
  (`QuickSlotContent::Item { cell }`) ya da karakterin beceri tablosundaki slotu (`Skill { skill_slot }`; grubun
  becerileri 1..6, destek becerileri 101.., `skill_book::skill_vnum_in_slot` / `skill_slot_of`; orijinal client ile
  aynı numaralar, yani Wine client'ta kurulan çubuk burada da doğru görünür). Client kendi başına hiçbir şeyi
  değiştirmez: sunucuya sorar (`QUICKSLOT_ADD` / `DEL` / `SWAP`), slotlar sunucunun cevabıyla dolar
  (`ServerEvent::QuickSlotSet` / `QuickSlotCleared` / `QuickSlotsSwapped` -> `WorldState::quick_slots`).
* **Kullanıcı ne yapar.** Envanterden bir eşyayı ya da beceri sayfasından (geçerli kademedeki) bir beceriyi
  slota taşır: slot onu gösterir. Slota sağ tık ya da tuşu: kullanır (eşya = envanterde sağ tık, beceri = beceri
  sayfasında sağ tık). Slottan slota taşıma: ikisi yer değiştirir. Slottaki şeyi pencerelerin dışına bırakma:
  slot boşalır. Sayfa düğmeleri ve `Shift` + `1`..`4`: sayfa değiştirir (uçlardan döner).
* **Tuşlar** (`game_client.rs`, orijinalin varsayılanları): `1` `2` `3` `4` ilk grup, `F1` `F2` `F3` `F4` ikinci grup.
* **Bekleme süresi.** Dinlenen becerinin ikonu kalan pay kadar üstten kararır (`item-rest`; orijinalde saat
  yönünde açılan pasta dilimi, bizde dikey örtü: çizim katmanı yalnız dörtgen çizer). Görünüm her karede değil,
  64 adımda yenilenir.
* **Göstergeler.** Can ve enerji: mantık doluluk payını verir (`TaskBarGauges`, `set_filled_share`), tema neye
  benzediğini (klasikte orijinal resimler kesilerek, modernde alttan dolan küre).
* **Pencere düğmeleri.** `character-button` ve `inventory-button` pencerelerini açıp kapatır.
* **Başsız doğrulama.** `--input` içinde `key:1`..`key:4`, `key:f1`..`key:f4`, `press:shift`; çıktı satırı
  `hızlı erişim: sayfa N · <slot>: ...`; `beceri:` satırı artık `--use-skill` olmadan da (bir beceri kullanıldıysa)
  yazılır. 1600x1080 klasik temada slot merkezleri: ilk grup x = 730 + 32n, ikinci grup x = 872 + 32n, y = 1062.
  Tema önizlemede `rest=kimlik:hücre:pay`.
* **Çekirdeğe gelenler.** `SlotItem::rest_share` + `item-rest`; `ScreenView::set_filled_share` + `fill-axis`;
  gösterilmeyen (`display: none`) parçanın resmi artık hiç sorulmaz (pakette olmayan resimli parça temadan
  gizlenebilir: klasikte `antiexp-button`, resimleri paketlerde yok).
* **Yok / bilinen farklar:** (tecrübe göstergesi U8f ile geldi, aşağıda) dayanıklılık göstergesi (hep dolu çizilir; client dayanıklılık puanını tutmuyor), can /
  enerji yenilenme çubukları, fare düğmesi kipleri, sohbet / arkadaş / sistem / pet düğmeleri (çizilir, işi yok),
  slot ipucunda kısayol tuşu (duygu slotları U8d-1 ile geldi). **Sunucu eksiği:** envanterde yeri değişen ya da biten eşyanın
  hızlı erişim slotu güncellenmiyor (orijinalde `SyncQuickslot`); slot eski hücreyi göstermeye devam eder (2026-12-06 akşamı düzeltildi ve yayına alındı, bkz. görev listesi).

## Sohbet (U8j, 2026-12-22)

Kaynak `uichat.py`; ekran `chat`, mantık `game/screens/chat_screen.rs`, kurallar (saf)
`game/chat_window.rs`. Klasik ve modern temada **elle yazılmış** (özgün client pencereyi betikten değil koddan çizer).

* **Kapalıyken** son satırlar dünyanın üstünde görünür ve soluklaşarak kaybolur. **`Enter`** pencereyi açar: bütün
  satırlar (tekerlek ve kaydırma çubuğuyla), yazma kutusu, kip düğmesi, gönder düğmesi; üst kenardaki tutamak boyunu
  değiştirir. Gönderince pencere açık kalır; boş satırda `Enter` ya da `Esc` kapatır.
* **Yazma:** `←` `→` `Home` `End` imleci taşır, yazı ve silme imlecin yerindedir; `↑` `↓` gönderilen satırlar. En çok 76 harf.
* **Kipler:** normal, grup, lonca, bağırma. Kip düğmesi sırayla değiştirir ve kutuya işaretini yazar. İki bağırma arasında 15
  saniye. Grup sohbeti (tür 3) 2026-12-28'den beri çalışır: satır, öteki çekirdekteki üyeden gelse de (konuşanın vid'i 0) grup
  renginde görünür. **Lonca ve bağırma satırlarını sunucu henüz işlemez:** yollanır, kimseye ulaşmaz.
* **Fısıltı** (2026-12-28): `/w <ad> [mesaj]` ve isteğe bağlı `chat-whisper` düğmesi fısıltı penceresini açar, bkz. "Fısıltı (U14)".
* **Yok:** sohbet kaydı penceresi (`L`), dil / imparatorluk süzgeci, otomatik sohbet, açık pencerede üst
  satırların soluklaşması.
* **`neo` ve `obsidian`** (2026-12-22): kendi dosyaları var; panel görev çubuğunun üstünde ortadadır, yukarı / aşağı
  kaydırma düğmeleri konmadı (çubuk ve tekerlek yeter).

## Fısıltı (U14, 2026-12-28)

Kaynak `uiwhisper.py`, `uiscript/whisperdialog.py` ve `interfacemodule.py`; sunucu tarafı F4.34a. Paketler `core/src/whisper.rs`
(`WhisperNotice`) ve `session.rs` `send_whisper`; konuşmalar (saf) `game/whispers.rs`; ekranlar `game/screens/whisper_screen.rs`
(`whisper`), `whisper_letters_screen.rs` (`whisper-letters`), ikisini yürüten `whisper_windows.rs`. **Fısıltılar kaydedilmez** (karar,
kullanıcı, 12-28): konuşma yalnız bellektedir, client diske yazmaz.

* **Açma:** sohbette `/w <ad> [mesaj]`; `/w`, `Shift+Enter` ya da sohbetin `chat-whisper` düğmesi ad soran pencereyi açar; seçili
  oyuncunun hedef tahtasındaki `whisper-button`; ekranın sağındaki mektup. Pencere açılınca klavyeyi alır: `/w ad mesaj` yazan
  oyuncunun sonraki satırı da aynı kişiye gider, genel sohbete düşmez.
* **Kişi başına bir pencere** (büyük / küçük harf ayrılmaz), 280 x 200; başlığından taşınır, `whisper-grip` ile 280 x 170 ile 800 x 600
  arasında boyutlanır. Her yeni pencere 30 piksel kayık açılır (beşte bir başa döner).
* **Gelen fısıltı** pencere açmaz: sağda gönderenin adıyla bir mektup belirir, okunana kadar yanıp söner, sohbete haber satırı düşer. Pencere
  zaten açıksa satır oraya yazılır.
* **Küçültmek ve `Esc`** konuşmayı mektup olarak saklar; **kapatmak** siler. Işınlanmada konuşmalar kalır; başka karaktere geçince ve
  oturum bitince silinir.
* **Ret satırları** konuşmanın içindedir: oyunda değil, o engellemiş, siz engellemişsiniz (metinler client'ın dil dosyasından). Sunucu
  yalnız aynı çekirdekteki oyuncuya ulaştırır: başka çekirdekteki oyuncu da "bağlı değil" görünür (F4.34b bekliyor).
* **Özgünden bilinçli farklar:** ret, "mesaj gönderdi" haberi vermez; konuşma en yeni 200 satırı tutar; 6 saniyede 9 fısıltıdan
  sonrası gönderilmez (sunucu bağlantıyı keserdi), pencerede bir uyarı satırı çıkar; mektuplar tek sütundur ve kayar; kendine ve
  var olamayacak bir ada fısıldanmaz; metindeki renk / bağlantı işaretleri (`|c..|H..|h`) ayıklanır; `/w` komutu özgünde yoktur.
* **Yok:** eşya bağlantısı, pencereden engelleme ve şikâyet düğmeleri (klasikte gizli).
* **Tema:** `modern` elle yazıldı. `classic` içinde `whisper.*` **üretilmiştir** (ad tablosunda `whisperdialog` -> `whisper`, 2026-12-28;
  elle yazılmış ilk hâliyle piksel piksel aynı), `whisper-letters.*` betikte karşılığı olmadığı için elle yazılmıştır. `neo` ve `obsidian`
  (2026-12-28, Arayüz Tasarımcısı) kendi dosyalarıyla: mektup, ekranın sağ kenarında ad levhası ile zarftır ve uzun ad sola büyür. `neo`da
  okunmamış mektup mum mühürlü, okunmuş olan açıktır; `obsidian`da okunmamış altın, okunmuş çelik yuvadadır. İkisinde de `chat-whisper` ve
  `whisper-button` vardır. **Sınır:** kit yazıyı kutusuna kırpmaz; 280 genişlikte 24 geniş harfli (`WWWW...`) ad düğmelerin altına taşar.
* **Başsız doğrulama:** çıktı satırı `fısıltı: pencere <ad>: N satır, son "..." · mektup <adlar>`.

## Takas penceresi (U15, 2026-12-28)

İki oyuncu eşya, yang, won ve gaya değiştirir. Kaynak `uiexchange.py` ve `UIScript/exchangedialog_new.py` (özgün client bunu yükler,
`exchangedialog.py`yi değil); sunucu tarafı ve kuralları F4.35.

| Parça | Yer |
|---|---|
| Paket çözücü (`TradeNotice`) ve istekler (`TradeRequest`, `Currency`) | `client/core/src/trade.rs`, `ServerEvent::TradeNoticed`, `session.rs` `send_trade` |
| Masa ve kuralları (saf): `Trade`, `Offer`, `LayingRefusal`, `is_within_reach`, metinler | `app/src/game/trade.rs` |
| Pencere, para sorusu | `screens/trade_screen.rs`, `screens/trade_money_question.rs` (adet penceresini kullanır, kendi tema ekranı yok) |

* **Açılış:** oyuncu seçiliyken hedef tahtasındaki `trade-button`. Pencere iki tarafta da sunucunun `START`'ıyla açılır; önceden onay
  sorulmaz. Düğme, `Esc` ve sunucunun `END`'i kapatır; ışınlanma ve oturum sonunda pencere yalnız kapanır.
* **Eşya:** taraf başına 4 x 3 masa, uzun eşya aşağı yer kaplar. Çantadan sürüklenerek konur; masadaki kendi eşyası tıklanınca ya da
  masadan sürüklenince geri alınır. Masadaki eşya envanterde ve özel envanterde soluktur; onunla başka bir istek yollanmaz, sohbet nedenini söyler.
* **Para:** yang, won ve gaya düğmeleri miktarı sorar; soru elindekiyle sınırlıdır. Her tür bir takasta bir kez konur.
* **Kabul:** iki ışık (`:selected`). Masa değişince iki kabulün düştüğünü sunucu bildirir. Karşı taraf kabul ettiyse masa değişmez.
* **Uyarılar:** oyuncu başkasıyla takastaysa (`ALREADY`) ve para yetmezse (`LESS_*`) bilgi penceresi; öteki retler sohbet satırıdır.
* **Uzaklık:** 1000 cm'den uzaktaki oyuncuya istek yollanmaz, "yaklaş" denir. Takas sırasında uzaklaşınca bitiren sunucudur.
* **Özgünden farklar:** masadan geri alma var; para türleri ayrı ayrı sorulur (özgün client üçünü tek pencerede sorar); yığının bir kısmı
  konmaz (sunucu bütün yığını koyar, client önce ayırmayı söyler); özgün client'ın sessiz kaldığı retlerin metni var; özgün client düğmeyi
  3000 cm'den uzakta gizler, burada düğme durur.
* **Tema:** `modern` elle yazıldı. `classic` için `trade.*` araçla üretilir (Tool Developer).
  `neo` ve `obsidian` (2026-12-28, Arayüz Tasarımcısı) kendi dosyalarıyla: solda soluk çerçeveli "Karşı taraf", sağda (envanterin yanında)
  altın kenarlı ve sıcak zeminli "Senin masan"; kendi para satırların düğme, karşı tarafınkiler düz yazı görünür. Kabul ışığı "Bekliyor"
  yazar, `:selected` olunca yeşil lamba ve "Kabul etti" / "Kabul ettin" (iki yazıdan hangisinin görüneceğini stil seçer). Uzun adlı oyuncuda
  başlık ikinci satıra iner. 1280 x 720'de `neo` hedef tahtasının altından başlar, `obsidian` hedef tahtası ile sohbet kutusunun arasında
  durur; ikisi de envantere değmez. `trade-button` dört temanın hedef tahtasında var; `neo` ve `obsidian` tahtası uzun adla genişler
  (300 / 340 en az genişliktir), düğmeler dışarı taşmaz.
* **Klasik tema:** `classic/trade.*` **üretilmiştir** (ad tablosunda `exchangedialog_new` -> `trade`, 2026-12-28). Pencere ekranın ortasında açılır
  (özgün `interfacemodule.py` `SetCenterPosition` çağırır). Işıklar yalnız `:selected` olunca yanar ve fareyi tutmaz (özgünde `Disable()`);
  kabul edilince `accept-button` basılı resminde kalır. "Gaya" yazısı `@GEM_SYSTEM_NAME` anahtarından gelir. **Sınır:** tutar kutusu 59
  genişliktedir (betikteki ölçü); milyar basamaklı yang sola taşar, okunur ama pencerenin çerçevesini biraz geçer.
* **Başsız doğrulama:** çıktı satırı `takas: <ad> ile ticaret · ben [...] · karşı [...]`.

## Parti (U16, 2026-12-28)

Ekranın sol kenarında grup üyeleri, hedef tahtasında davet düğmeleri, haritalarda üye işaretleri. Kaynak `uiparty.py`, `uitarget.py`,
`PythonPlayer.cpp`; sunucu tarafı ve paketler F4.36.

| Parça | Yer |
|---|---|
| Paket çözücü (`PartyNotice`) ve istekler (`PartyRequest`, `PartyRole`, `ExperienceSharing`) | `client/core/src/party.rs`, `ServerEvent::PartyNoticed`, `session.rs` `send_party` |
| Grup ve kuralları (saf): `Party`, `MemberOrder`, `PartyChoice` | `app/src/game/party.rs` |
| Panel | `screens/party_screen.rs` (`party`, `Fixture`; grup yokken gizli) |
| Davet ve istek soruları | `screens/party_question.rs` (`question` penceresini kullanır, kendi tema ekranı yok) |

* **Üye satırı:** rol, ad, can, bonuslar (ipucunda değeri). Karta tıklamak üyeyi seçer. Bu çekirdekte olmayan üye soluktur ve canı
  görünmez; oyunda olmayan `[Çevrimdışı]` yazar.
* **Lider:** rol düğmesi o üyenin emirlerini açar: rol verme, rolü geri alma, yanına çağırma, atma. Hangisinin göründüğü liderlik
  becerisine bağlıdır.
* **Menü:** tecrübe paylaşımı (seviyeye göre / eşit) ve ayrılma (liderde "Grubu sil"). Paylaşımı yalnız liderin tıklaması değiştirir.
  Sunucu her üyeye izin veriyor; **karar bekliyor (kullanıcı):** kural sunucuda da yalnız lidere mi bağlansın.
* **Hedef tahtası:** gruptaki lider ya da grupsuz oyuncu davet eder; grupsuz oyuncu gruptaki birine katılma isteği yollar; liderini
  seçen üye ayrılır; lider seçtiği üyeyi atar.
* **Sorular:** tek pencere vardır, 10 saniye sonra kendiliğinden kapanır (sunucu da daveti o zaman düşürür). Yeni soru eskisini "hayır" ile
  kapatır. Davet eden ekranda yoksa soru sorulmaz (özgünle aynı); 50 m'den uzaktaysa kabul yollanmaz, sohbet "yaklaş" der.
* **Kendi oyuncu numarası** client'a söylenmez; kendi karakterine bağlanan üyeden (`PartyLink`) öğrenilir.
* **Özgünden farklar:** yanına çağırma düğmesi açık (özgünde kapatılmış; sunucu liderlik 20'den itibaren izin verir); yeri dolu rol verilmez
  (özgün yine yollar ve üye eski rolünü yitirir); bonus simgeleri yan yanadır (özgünde üst üste biner); sorular 10 saniyede kapanır; rol
  düğmesine basan lider üyeyi ayrıca seçmez; başka imparatorluğun oyuncusunda davet düğmesi gizlenmez (client imparatorluğu tutmuyor, sunucu
  reddeder); gruptan atma düğmesinin yazısı "Gruptan çıkar"dır (özgün metin "Reddetmek").
* **Bulgular (veri):** `PARTY_BONUS_SKILL_MASTER` metni HP'den söz eder, değer SP'dir; `TARGET_BUTTON_EXCLUDE` metni "Reddetmek".
* **Tema:** `classic` ve `modern` **elle yazıldı**. Klasikte de öyledir, çünkü betikteki tek üyelik tahta (`partymemberinfoboard`) liste
  satırına uymaz. Klasikte uzun ad, özgün ölçülerdeki kartın dışına biraz taşar. `neo` ve `obsidian` kendi
  simgeleriyle yazıldı (Arayüz Tasarımcısı, 2026-12-28): simgeler tek renk beyaz çizimdir, rengi stil verir. İki temada emirler açılınca o
  satırın bonus simgeleri gizlenir; böylece emir kutusu 1280 genişlikte hedef tahtasının solunda biter.
* **Başsız doğrulama:** çıktı satırı `grup: ...` (grup yokken `grup yok`; açık soru satırın sonunda).

## Depo ve nesne market deposu (U17, 2026-12-29)

Hesabın iki deposu, ikisinin şifre sorusu ve şifre değiştirme penceresi. Kaynak `uisafebox.py`, `interfacemodule.py`, `PythonSafeBox.cpp`; sunucu
tarafı, paketler ve kurallar F4.37 (`docs/game/phase4-game-service.md`).

| Parça | Yer |
|---|---|
| Paket çözücü (`StorageNotice`) ve istekler (`StorageRequest`) | `client/core/src/storage.rs`, `ServerEvent::StorageNoticed`, `session.rs` `send_storage` |
| Depo, sunucuya giden sohbet satırları, sunucudan gelen komutlar, şifre kuralları (saf) | `app/src/game/storage.rs` |
| Depo penceresi | `screens/storage_screen.rs` (`storage`; aynı tema ekranı iki kez açılır: depo ve market) |
| Şifre pencereleri | `screens/storage_password_dialog.rs` (`storage-password`, `storage-password-change`) |
| Dördü birlikte | `screens/storage_windows.rs` (`StorageWindows`; dışarıda yapılacak iş `StorageOrder`) |

* **Açılma:** depoyu Depocu (9005) ya da `/safebox_open` açar, marketi envanterdeki `mall-button` ya da `/mall_open`. Sunucu şifre isterse soru
  penceresi çıkar. Pencere, sunucu "açıldı" deyince görünür ve envanteri de açar. İki pencere birden açık olabilir.
* **Kapanma:** `Esc`, kapatma düğmesi, market düğmesine ikinci basış ya da açıldığı yerden 1000 cm uzaklaşma; client sunucuya söyler. Sunucu da
  kapatabilir (ölüm). Kapanan depo 10 saniye yeniden açılmaz; o satırı sunucu yazar.
* **Eşya:** envanterden, üstünden ya da ejderha taşı envanterinden depoya; depodan envantere; depo içinde. Eşya sunucu söyleyince yer değiştirir. Markete
  bir şey bırakılırsa istek gitmez, sohbet "Nesne Marketi Deposu'na eşya konmaz." der.
* **Şifre:** kutular yazılanı `*` gösterir, `Tab` sonraki kutuya geçer, `Enter` onaylar. Yeni şifre 1-6 ASCII harf ya da rakamdır.
* **Özgünden farklar:** markette üç sayfa düğmesi var (özgün client üç sayfalık marketin yalnız ilkini gösterir); market düğmesi `/click_mall` yerine
  `/mall_open` yollar (şifresiz hesapta sorusuz açılır); boş yeni şifre kabul edilmez; dolu hücreye bırakma sunucuya sorulur (özgün sessizce vazgeçer); boş
  şifreyle onaylamak soruyu kapatmaz. Depoda yığın bölünmez (özgündeki gibi).
* **Bulgu (sunucu, özgünle aynı kural):** Depocu'dan hiç depo almamış hesapta `/safebox_open` boş depoyu yine açar, ama veritabanında satırı olmadığı için
  şifre değiştirme `000000` ile de "Yanlış şifre girdin." der. Depo satın alınınca düzelir. `/safebox_open`'ın satın almamış hesaba açılıp açılmayacağı
  kullanıcının kararıdır.
* **Tema:** `modern` elle yazıldı. `classic` araçla üretilir (Tool Developer).
  `neo` ve `obsidian` (2026-12-29, Arayüz Tasarımcısı) kendi dosyalarıyla: "SAYFA" satırında sabit genişlikli sekmeler (tek sayfalı depoda kalan
  sekme satırı doldurmaz), altta "Şifre Değiştir" ve "Kapat" (`close-button`; markette yalnız o kalır). Depo envanterin solunda, market deponun
  solundadır; `neo`da ikisi hedef tahtasının altından (`top: 72`), `obsidian`da takasla aynı tabandan (`bottom: 164`) başlar. 1280 x 720'de
  depo, market ve envanter birbirine binmez; açık sohbet yazma kutusu depo pencerelerinin altında kalır.
* **Klasik tema:** üretildi (Tool Developer, 2026-12-29; ad tablosunda `safeboxwindow`, `passworddialog`, `changepassworddialog`).
  Hücreler, sayfa düğmeleri ve 418'lik boy `uisafebox.py`'nin çalışırken kurduklarıdır; market penceresi deponun sağında açılır. Şifre sorusunun
  başlığı betikteki "Şifre Kaydetme" değil, özgünün açarken yazdığı "Depo Şifresi"dir; market için sorulurken de öyle kalır (özgünde "Şifre";
  mantık başlığı yazmaz).
* **Başsız doğrulama:** çıktı satırı `depo: ...` (açık sayfa, eşyalar, açık şifre sorusu).

## Sandık penceresi (U18, 2026-12-30)

Sandığın içinde ne olduğunu gösterir ve yığından birden çok sandık açar. Kaynak `uichestdrop.py`, `uiinventory.py` `__UseItem`; sunucu tarafı, paketler ve kurallar F4.38b
(`docs/game/phase4-game-service.md`).

| Parça | Yer |
|---|---|
| Paket çözücü (`ChestContents`) ve istekler (`ChestRequest`) | `client/core/src/chest.rs`, `ServerEvent::ChestContentsShown`, `session.rs` `send_chest` |
| Bakılan sandık, sayfa, açılacak adet (saf) | `app/src/game/chest.rs` (`ChestLook`) |
| Pencere | `screens/chest_screen.rs` (`chest`) |

* **Açılma:** envanterde ya da özel envanterde sandığa **Ctrl + sağ tık**. Düz sağ tık eskisi gibi bir sandık açar (görev tanımı, 12-29). Ctrl tuşu bir **varsayımdır**: özgün
  client pencereyi düz sağ tıkla açar. Sandık olmayan eşyada Ctrl + sağ tık düz sağ tıkla aynıdır.
* **İçerik:** 15 x 5 hücre, en çok 5 sayfa; 1 olan adet yazılmaz, eşyanın üstünde ipucu çıkar. Sayfa düğmeleri yalnız birden çok sayfa varken görünür. İçindekiler
  imlece alınamaz. İçeriği tanımsız sandıkta pencere kapanır, sohbet "Bu sandığın içeriği tanımlı değil." der.
* **Adet:** sürgünün payı x o hücredeki yığın, aşağı yuvarlanır, en az 1 (özgün formül: yığının tamamı ancak sürgü en sağdayken seçilir); en çok 850. "N adet aç" isteği yollar ve
  pencere kapanır. Takas masasındaki sandık açılmaz, sohbet nedenini söyler.
* **Özgünden farklar:** sandık yerinden giderse pencere kapanır, yığın değişirse adet onu izler (özgün eski değerde kalır); açıkken başka sandığa bakılabilir; sürgünün yoluna basmak da
  çalışır; düğme yazısı "%d sandik açar." (veride bozuk Türkçe) yerine "N adet aç", boş sandık satırı betiğe gömülü Rumence cümle yerine Türkçedir.
* **Tema:** `modern` elle yazıldı. `classic` araçla üretildi (2026-12-30, Tool Developer; ad tablosunda `chestdropwindow` -> `chest`): özgündeki gibi ekranın ortasında; özgünün aynı
  yerdeki iki açma düğmesi tek düğmedir, `several-pages` sınıfı resmini değiştirir, ikincisi (`open-chest-button-multiple`) gizlidir. `neo` ve `obsidian` yazıldı (2026-12-30, Arayüz Tasarımcısı): iki temada da pencere düşeyde
  ortada, yatayda ise özgündeki gibi ortada değil, envanter ile özel envanterin solunda durur (`right: 600` / `512`); 1280 x 720'de ortada kalsa özel envantere binerdi. Olukla
  tutamak ayrı parçalardır: tıklanan yer (22 piksel) görünen oluktan yüksektir. Sayfa düğmeleri tek sayfada yer tutmaz, sürgü uzar.
* **Başsız doğrulama:** çıktı satırı `sandık: ...`; adım `press:control;right-click:x,y;release:control`. Önizlemede sürgü: `slide=amount-slider:0.5`.

## Giriş ekranı (U19, 2026-12-30)

Hesap ve şifre, kanal seçimi, kayıtlı hesaplar. Kaynak `intrologin.py` ve `uiscript/loginwindow.py`. Oyunun arayüzünden ayrı bir `InterfaceHost`'ta yaşar: biri görünürken öbürü ne çizilir ne girdi alır.

| Parça | Yer |
|---|---|
| Ekran | `app/src/game/screens/login_screen.rs` (`login`) |
| Kanallar, hesaplar, silme sorusu, tuşlar | `app/src/game/menu_interface.rs` (`MenuInterface`) |
| Sunucu / kanal listesi | `app/src/game/server_list.rs`, liste `src/client/app/servers.conf` |
| Kanal yoklaması | `app/src/game/channel_status.rs` (`ChannelProbe`) |
| Kayıtlı hesaplar ve dosyası | `app/src/saved_accounts.rs`, `app/src/file_replacement.rs` |

* **Kanallar:** `servers.conf` ikiliye gömülüdür; ayar dosyasının yanına konan `servers.conf` onun yerine geçer (biçim dosyanın başında). Hatalı dosya ekranda söylenir ve gömülü liste kullanılır.
  Seçilen kanal ayar dosyasında (`channel`) kalır. `--host`, `--auth-port`, `--channel-port` listeyi ezer; listede olmayan kapı "Port N" adıyla eklenir.
* **Açık / kapalı:** 15 saniyede bir her kanala bağlanılır ve el sıkışmanın ilk paketi beklenir (3 saniye). Yalnız kapıya bakmak yetmez: Docker, çekirdek daha açılmadan bağlantıyı kabul eder. Özgün
  client'ın ayrı durum sorgusunu (`STATE_CHECKER`) sunucu işlemiyor; doluluk bu yüzden gösterilmez. Kapalı kanala giriş engellenmez.
* **Kayıtlı hesaplar:** özgündeki gibi altı yer. Boş yerin düğmesi yazılı hesabı kaydeder, satıra tıklamak ya da `F1`-`F4` onunla girer, silme önce sorar. Dosya ayar dosyasının yanındaki
  `accounts.conf`; `HYUNASF_SETTINGS_FILE` / `--settings` onun yerini de değiştirir. **Şifreler düz metindir** (özgün client da kayıt defterinde öyle tutar); dosyayı yalnız sahibi okuyabilir (0600).
  Okunamayan dosyanın üzerine yazılmaz: o açılışta kaydedilenler yalnız bellekte kalır ve ekran bunu söyler.
* **Bağlanırken** yalnız vazgeçme (`Esc` ya da düğme) ve çıkış çalışır. Oturum koparsa ya da giriş reddedilirse ekran nedenini yazar ve kanallar yeniden yoklanır.
* **Özgünden farklar:** dil bayrakları yok; kayıtlı hesap kanal tutmaz, o an seçili kanala girer; yukarı / aşağı ok kanal değiştirir; vazgeçme düğmesi ve kanalın yanıt süresi eklendi.
* **Tema:** `classic` elle yazıldı, yerleşim ve resimler özgün (arka plan ve logo dışında, aşağıda); resme gömülü yazılar İngilizcedir ("SELECT ACCOUNT" kanalların üstünde de yazar), boş yerin tik işareti özgünün kendi "ekle" resmidir. `modern` elle
  yazıldı; logo ayın altında ayrı bir parçadır (`logo`), `server-name` panonun başlığı olarak kalır. `classic` ve `modern` 940 pikselden dar pencerede yan panelleri keser.
  `neo` (Arayüz Tasarımcısı): tek ahşap pano, solda kayıtlı hesaplar, ortada giriş, sağda kanallar; 880 piksel geniştir. `obsidian` (Arayüz Tasarımcısı): solda giriş camı, sağda üst üste kanallar ve kayıtlı
  hesaplar, ikişer sütun (`list` üstünde `display: grid; columns: 2`); 770 piksel geniştir. İkisi de altı kanala yer bırakır, `server-name` koymaz: adı logo söyler.
* **Logo (karar, kullanıcı, 2026-12-30: Nidavelir adı ve logosu kalkıyor, sunucunun adı Hyuna):** `themes/{neo,obsidian,modern}/assets/logo.png`, turuncu HYUNA yazısı, arkasında dövme demir plaka; yıldırım yazıda değil plakanın kenarındadır (karar, kullanıcı, 2026-12-30). 760x360, 380x180 çizilir (2x'te keskin). Yazı ve plaka
  yerel ComfyUI'de Flux.1 Schnell ile üretildi (iki varyasyondan kullanıcının seçtiği), arka planı silindi, kenar yıldırımı çizilerek eklendi. `classic` aynı dosyayı `modern`den okur, kendi kopyası yoktur
  (araçların klasik tema testi `themes/classic` altında alt klasör beklemez). `classic`in özgün giriş resmi eski logoyu gömülü taşıdığından yerine özgün client'ın karakter seçme ekranının resmi kondu
  (`select_interface/select_bg.png`: aynı manzara, logosuz ve savaşçısız); özgünden bilinçli farktır (kullanıcı kararı). `servers.conf` içindeki ad `Hyuna`dır; yalnız `modern` gösterir (`server-name`).
* **Giriş görselleri:** `themes/{neo,obsidian,modern}/assets/login-background.jpg`, 1920x1080, yerel ComfyUI'de Flux.1 Schnell ile üretildi (`obsidian` ve `modern` 1344x768 üretilip büyütüldü): `neo` demirhane salonu, `obsidian` obsidyen mağara ve ışık halkası (logo halkanın
  üstüne oturur), `modern` gece kalesi. PNG değil JPEG'dirler: tema resmi okuyucusu ikisini de alır, JPEG depoda çok daha az yer tutar. Bellekte her biri 8 MB'dir, yalnız seçili temanınki yüklenir.
* **Başsız doğrulama:** `--login`, `--password`, `--slot` verilmeden `--screenshot` giriş ekranını çizer; çıktı satırları `menü: ...` (o an duran ekranın özeti; şifre yazılmaz) ve `ekran: ...`.

## Karakter seçme ve yükleme ekranları (U20, 2026-12-30)

Kaynak `introselect.py` + `root/uiscript/selectcharacterwindow.py` ve `introloading.py` + `uiscript/loadingwindow.py`. İkisi de giriş ekranıyla aynı `InterfaceHost`'ta (`MenuInterface`) yaşar; üçünden biri görünür (`MenuStage`).

| Parça | Yer |
|---|---|
| Karakter seçme ekranı | `app/src/game/screens/character_select_screen.rs` (`character-select`) |
| Yükleme ekranı | `app/src/game/screens/loading_screen.rs` (`loading`) |
| Ekranlar arası geçiş, tuşlar | `app/src/game/menu_interface.rs` |
| Karakterin durduğu sahne | `app/src/game/character_stage.rs`, `GameScene::stage_pieces`; kendi resmine çizim `Renderer::render_picture` (`PictureTarget`) |
| Haritayı arka planda yükleme | `MapWorld::prepare_focus` / `prepared_share`, `GameScene::prepare_world` / `enter_world` |
| Haritanın adı | `app/src/game/map_names.rs` (özgün `MINIMAP_ZONE_NAME_DICT`, 26 harita; adı olmayan haritada yazı boş kalır) |

* **Yerler:** özgündeki gibi dört (sunucu beşincisini de tutabilir, gösterilmez). İlk dolu yer seçili gelir. Boş yer de seçilebilir; karakter oluşturma ekranı henüz olmadığını söyler. Karaktersiz hesap artık
  geri çevrilmez, dört boş yer görür.
* **Karakter:** oyun, `content: character-preview` isteyen parçaya karakteri zırhı, saçı, silahı ve kuşağıyla çizer; zemini saydamdır, arkasında temanın resmi görünür. Parçanın boyundan 2,5 metre görünür. Kostüm,
  gizlediği parçanın önüne geçer. Kostüm silahı yoksa seçim ekranının kendi bekleyişini, varsa o silahın bekleyişini oynar. Binek ve evcil hayvan özgünde de gizlidir. Silah parıltısı çizilmez.
* **Başla:** karakter "seçildi" hareketini oynar, 1 saniye sonra yükleme ekranı gelir (özgündeki süre). `--slot` beklemeden girer.
* **Silme:** silme kodu (hesabın sosyal kimliğinin son 7 karakteri) aynı ekranda sorulur, yıldızla görünür ve gönderilince ekrandan silinir. Karakteri listeden yalnız sunucunun yanıtı kaldırır. Sunucu yanlış kod ile
  uygun olmayan seviyeye aynı yanıtı verir, ekran ikisini birlikte söyler.
* **Yükleme:** çubuk gerçektir: karakterin çevresindeki harita bloklarından yüklenenlerin payı. Bloklar arka planda yüklenir, ekran donmaz; o sırada gelen sunucu olayları karakter dünyaya girene kadar bekler.
  Işınlanmada da bu ekran gelir. `Esc` giriş ekranına döner. Her yüklemede `background` parçası sıradaki `picture-1..4` sınıfını alır (özgünde dört resimden rastgele biri).
* **Özgünden farklar:** mesajlar ayrı pencerede değil ekranda yazar; ok tuşları dört yeri de dolaşır; `1`-`4` (özgünde 1-3); oynama süresi dakika yerine "2 saat 5 dakika"; özgünün her yerdeki küçük silme
  düğmesi yok (alttaki düğme seçili karakteri siler); ad değiştirme yok (sunucuda yok).
* **Tema:** `modern` ve `classic` elle yazıldı. `classic` seçme ekranı özgün yerleşim ve resimlerdir (resme gömülü yazılar İngilizce). `classic` yükleme ekranı bilinçli farktır: özgün dört resim Metin2 logosu ve telif
  satırı, boş gösterge resmi Nidavelir adı taşır; yerlerine giriş ekranındaki manzara, Hyuna logosu ve dolu göstergenin karartılmışı kondu.
  `neo` (Arayüz Tasarımcısı): solda karakter panosu, sağda bilgi levhası; yükleme ekranında ortada kor dolgulu gösterge. `obsidian` (Arayüz Tasarımcısı): dört yer altta yan yana, bilgi camı sağ üstte; yükleme
  ekranında harita adı solda, yüzde sağda, gösterge ekran boyunca. İkisinde de `details` panonun kendisidir (boş yerde boş çerçeve kalmaz), silme sorusu devre dışı kalan başlama düğmesinin üstüne açılır,
  bildirim üstte ortadadır ve zemini yalnız `told` ile gelir. Lycan'ın portresi olmadığından karakter penceresindeki yüzü (`icon/face/wolfman_m.tga`) kullanılır.
* **Görseller:** `themes/{neo,obsidian,modern}/assets/select-background.jpg` ve `loading-1..4.jpg`, 1920x1080, yerel ComfyUI'de Flux.1 Schnell ile üretildi, renkleri giriş görsellerine yaklaştırıldı. `neo` ve
  `obsidian`da karakter resimdeki kürsüye basar: `character-preview`in alt payı bu yüzden yüzdedir (`12.5%`, `24%`); resim ya da pay değişirse öbürü de ayarlanmalıdır.
* **Bilinen eksik (sunucu):** seçme ekranındaki kostüm, karakter oluşturulurken seçilendir; oyunda giyilen kostüm listeye yansımaz. Özgün sunucu giyilen kostümü karaktere yazar (`char_item.cpp` 2378-2394,
  `SetPlayerCostumeArmor` / `Hair` / `Weapon`), Rust sunucu yazmıyor. Files Geliştirici'ye devredildi; client'ta değişiklik gerekmez.
* **Başsız doğrulama:** giriş ekranı gibi, `--input` içinde hesap yazılıp `key:enter;wait:3` ile seçme ekranına gelinir; `menü:` satırı yerleri, seçimi ve bildirimi yazar. `--login` ile koşu bu ekranda durmaz.

## Gardırop (U22, 2026-12-31)

Kostüm kırıp görünümünü saklama, saklananı yalnız görüntü olarak kuşanma, şablonlar (en çok 20). Gardırop karakterindir: karakter silinince ve cinsiyet değişince boşalır. Özgün client'ta yoktur. Sunucu dilimi F4.42'dir. Kurallar, varsayımlar ve sunucu sözleşmesi: [../plans/wardrobe-system.md](../plans/wardrobe-system.md).

| Parça | Yer |
|---|---|
| Model (satırlar, yuvalar, sayfalama, şablonlar) | `app/src/game/wardrobe.rs` |
| Pencere | `app/src/game/screens/wardrobe_screen.rs` (`wardrobe`) |
| Kırma sorusu (`question` temasıyla) | `app/src/game/screens/wardrobe_question.rs` |
| Kerpeten, kime ne sorulduğu | `app/src/game/game_client.rs` (`ask_to_break`, `update_wardrobe`) |

* **Açılış:** `U` tuşu ya da envanterdeki `wardrobe-button` (isteğe bağlı). Görünüme tıklamak kuşanır, kuşanılmışa ya da "Kuşanılan görünüm" yerine tıklamak çıkarır. Değişikliği sunucunun yanıtı yazar.
* **Kostüm Kır:** imleç kerpeten olur (`break-button` stilindeki `pointer-image`); iki envanter de kapalıysa açılır. O sırada eşyaya yapılan her şey (tıklama, sağ tık, taşıma) kullanmak yerine kırma sorusudur. `Esc`, sağ tık, düğme ya da
  pencerenin kapanması bitirir; soru açıkken `Esc` önce soruyu kapatır. Kostüm olmayan, takılı, takas masasındaki, zaten gardıropta olan ve başka cinsiyete ait eşya için soru açılmaz, nedeni söylenir
  (`Wardrobe::reason_not_to_break`). Başka sınıfın kostümü kırılabilir; yalnız kuşanılamaz. Son söz sunucunundur.
* **Eşya türleri:** client'ın `item_proto`su "buffi" türü olmadan yapılmıştır; 34'ten büyük türler sunucudakinden bir eksiktir (hayvan 35, sunucuda `ITEM_PET` 36). Client kodu bunları `hyunasf_assets` `item_catalog::item_type`tan alır, sunucu sabitinden değil.
* **Sunucu konuşmadıysa** istek yollanmaz: pencere "Gardırop bilgisi sunucudan bekleniyor." der.
* **Başsız:** `--input "key:u"`; çıktıda `gardırop: ...` satırı.
* **`neo` ve `obsidian` temaları** (2026-12-31, Arayüz Tasarımcısı): solda kategori sekmeleri, görünümler, sayfa satırı ve kırma satırı; sağda kuşanılanlar (silah üç, zırh iki hücre yüksek) ve şablonlar. Pencere soldan 24'te, 630 / 636 geniştir: 1280 x 720'de
  iki envantere de değmez. Kuşanılan görünümün işareti renktir (`item-mark: #f0b45058`), çünkü resim olan işaret eşyanın yalnız üst hücresine çizilir. Kerpeten her temanın kendi `assets/pointer-pincers.png` dosyasıdır (40 x 40, uç 5 5); envanterdeki
  askı `assets/icon-wardrobe.png` beyazdır, durum rengini stil verir. İkisi de vektör çizimdir: yerel Flux kerpetenin kesişen kollarını kuramadı. `question` penceresinde metin artık satır satır ortalanır (`text-wrap: wrap`).

## Fare düğmeleri (U8k, 2026-12-22)

Ekran `mouse-buttons`, mantık `game/screens/mouse_buttons_screen.rs`; tuşların ne yaptığı `docs/client/game.md` "Fare
düğmeleri". Düğmeye tıklamak seçeneklerini üstünde açar, bir daha tıklamak ya da seçmek kapatır; düğme seçili işin
resmini ve ipucunu gösterir. Seçim ayar dosyasında kalır. Özgün client'ta düğmeler görev çubuğunun parçasıdır; burada ayrı bir
ekrandır, çubuğunda yeri olmayan tema da gösterebilsin. Klasik temada aynı yerde durur (**elle yazılmış**);
üretilmiş `task-bar`'daki iki düğme gizli tutulur. Modern temada çubuğun solundadır.
`obsidian`da çubuğun solunda, onunla aynı boyda ve "SOL" / "SAĞ" yazılı kutudur. `neo`da çubuk dar olduğundan sohbet
kutunun üstüne uzanır: seçenekler orada düğmenin üstünde değil, kutunun solunda yan yana açılır. İki temada da seçili
seçeneği `choice-mark` parçasının kenarlığı gösterir.

## Hedef tahtası ve tecrübe göstergesi (U8f, 2026-12-06)

**Hedef tahtası.** Ekran `target` (`game/screens/target_screen.rs`; orijinali `root/uitarget.py`, `TargetBoard`),
`Fixture` rolünde; yalnızca biri seçiliyken görünür. Orijinal client bu pencereyi uiscript dosyasından değil kodla
kurduğu için klasik tema dosyaları (`themes/classic/target.*`) **elle yazılmıştır**, üretici dokunmaz; ölçüler
`uitarget.py` ve `ui.py` (`BoardNew`, `GaugeNew`) içindeki sayılardır.

* **Ad satırı** (`name`). Canavar / taş: `Lv.<seviye> (<kademe>) <ad>` (`monster_title`). Seviye ve kademe sunucudan
  gelmez, client'ın kendi tablosundan okunur (`locale/<dil>/mob_proto`, `bLevel` / `bRank`;
  `MonsterNameTable::standing`); kademe adları arayüz metinlerinden (`TARGET_LEVEL_PAWN` ... `TARGET_LEVEL_KING`).
  Oyuncu: `Lv.<seviye> <ad>` (`player_title`). NPC: yalnız adı.
* **Can** (`hp-gauge-board`, içinde `hp-gauge`, `hp-percent`, `hp-amount`). Sunucu seçili olanın canını ilk vuruştan
  sonra bildirir (yalnız canavar ve taş için); o ana kadar gösterge gizlidir. Hedef paketi yüzdeyle birlikte kalan
  ve toplam canı da taşır (`ServerEvent::TargetUpdated` -> `TargetHealth`), `hp-amount` bunu `HP: 1.250/4.000`
  biçiminde yazar. Can bilinince kök parça `with-health` sınıfını alır: klasik temada ad ortadan sola geçer
  (orijinaldeki gibi).
* **Elementler** (`element-icons` içinde `element-icon-1..6`, hepsi isteğe bağlı; F4.28, 2026-12-27, kullanıcı kararı). Canavarın
  gücü 0'dan büyük her elementi için bir simge, güçlüden zayıfa (`monster_elements.rs`; eşit güçte paketteki sırası sonra gelen
  öne geçer, başvurudaki gibi); elementsizde ve oyuncuda satır gizlidir. Kaynak Owsap v6.2.6 `uitarget.py` (`ShowElementImg`), veri
  `GC_TARGET` paketinin `elements` alanı: canavar seçilince ve her vuruşta gelir. Mantık simgeye elementin sınıfını verir
  (`electricity` `fire` `ice` `wind` `earth` `darkness`), resmi tema seçer (`ui/game/12zi/element/*.sub`, 39 x 39). Klasikte tahtanın
  altında, 0,8 ölçekle, 32 piksel arayla; modernde can yazılarının altında ortalı. `neo` ve
  `obsidian`da (2026-12-27) aynı yerde, simge sayısı kadar genişleyen bir yuvanın içinde, 28 piksel (`neo` oyuk ve bronz kenarlıklı,
  `obsidian` ortak `.well` camı); satır gizlenince tahta eski boyuna döner. Önizleme: `class=element-icon-1:ice`.
  Üzerine gelince elementin adı çıkar (U12, 2026-12-27): `element-tooltip-1..6`, metin arayüz metinlerinden
  (`SUNGMAHEE_GATE_MAP_ELEMENT_*`: Şimşek, Ateş, Buz, Rüzgar, Toprak, Karanlık), anahtar yoksa `MonsterElement::display_name`.
  Bu iki temada her simgenin içinde elementin adı için `element-tooltip-1..6` ipucu parçası var (2026-12-27; metni mantık yazar, boşken
  kutu çizilmez); yuva ve simgeler bu yüzden fareyi alır.
* **Kapatma düğmesi** (`close-button`): hedefi bırakır (`TargetRequest::ClearTarget`; `Esc` ile aynı).
* **Duygu izni düğmesi** (`emotion-allow-button`, isteğe bağlı; U8d-1b): yalnız başka bir oyuncu seçiliyken görünür
  (`ShownTarget::can_allow_emotion`), tıklanınca `/emotion_allow <vid>` gider (`TargetRequest::AllowEmotion`,
  `GameScene::emotion_allowance_line`; orijinalde `emoButton` / `__OnEmotionAllow`). Resimleri
  `ui/ingame/btn_emo_*.tga`, ipucu `TARGET_BUTTON_EMOTION_ALLOW`. Orijinalde düğme tahtanın altındaki oyuncu
  düğmeleri kutusunun sağ üstündedir; o kutu olmadığı için klasik temada tahtanın sağında, modern / `neo` temada
  ad satırında kapatma düğmesinin yanında durur.
* **Başsız doğrulama.** Çıktı satırı `hedef tahtası: <ad satırı> · can %N (kalan / toplam)`; `--attack` ile bir
  canavar seçilir. Tema önizleme: `interface_viewer <tema> target out.png 520 90 1 "text=name:..."`.
* **Fısıltı düğmesi** (`whisper-button`, isteğe bağlı; U14): yalnız başka bir oyuncu seçiliyken görünür, onunla konuşma
  penceresini açar (`TargetRequest::Whisper`). Klasikte tahtanın altında, özgün client'taki yerindedir.
* **Ticaret düğmesi** (`trade-button`, isteğe bağlı; U15): yalnız başka bir oyuncu seçiliyken görünür (`TargetRequest::Trade`).
* **Grup düğmeleri** (`party-invite-button`, `party-request-button`, `party-leave-button`, `party-expel-button`, isteğe bağlı;
  U16): aynı anda en çok biri görünür (`TargetRequest::Party`), kural "Parti (U16)" bölümünde.
* **Yok / bilinen farklar:** seçili oyuncunun öteki düğmeleri (düello, lonca...; o sistemlerin
  hiçbiri yok), canavar bilgi penceresi ve düğmesi, oyuncu adında imparatorluk (client gördüğü
  oyuncuların imparatorluğunu tutmuyor), yazı dış çizgisi, klasik tahtanın ortalanmış zemin resmi (`Board_bg.tga`;
  biçim resmi soldan kırpamıyor). Hata ayıklama yazısındaki `Hedef:` satırı ve canavarın başının üstündeki `%N`
  yazısı kaldırıldı (yerlerini tahta aldı; ikincisi kullanıcı kararı, 2026-12-06).

**Tecrübe göstergesi** (görev çubuğu, `exp-gauge-01` ... `exp-gauge-04`; temada bulunması isteğe bağlı). Orijinaldeki
gibi bir sonraki seviyeye giden yol dört parçadır ve parçalar sırayla dolar (`task_bar_screen::experience_shares`,
`TaskBar.SetExperience` ile aynı tam sayı hesabı). Klasikte dört top alttan dolar, modernde hızlı
erişim slotlarının altında dört parçalı ince çubuk soldan dolar.

* **Çekirdeğe gelen:** `image-fit: tile-up` (resim kendi boyunda, parçanın sol alt köşesinden yukarı doğru döşenir;
  `PaintContent::PictureTiledUpward`, çizimi `interface_view.rs` `TileOrigin`). `fill-axis: vertical` ile birlikte
  alttan dolan resimli gösterge böyle yapılır: parça alt ucunu korur, resmin de alt ucu görünür. Klasik temadaki
  kural üreticinin ad tablosundadır (`state_rules`).
* **Yok:** topların ipucu (`Deneyim : %12.34`; mantığın bir parçanın ipucunu değiştirmesi gerekir, çekirdekte yok).

## Mini harita (U8g, 2026-12-06)

Ekran `mini-map` (`game/screens/mini_map_screen.rs`; orijinali `uiscript/minimap.py` + `root/uiminimap.py` +
`UserInterface/PythonMiniMap.cpp`), `Fixture` rolünde. Klasik tema üretilmiş (ad tablosunda `minimap` ->
`mini-map`), modern tema elle yazılmış (sağ üstte yuvarlak harita, altında konum satırı).

* **Haritayı tema değil oyun çizer.** Tema, haritanın duracağı parçaya `content: mini-map` stil özelliğini verir
  (kullanıcı kararı 2026-12-06); parçanın yeri, boyu ve yuvarlaklığı (`radius`; kenarın yarısı = daire) temadan
  gelir, içini oyun her karede doldurur. Akış: `hyunasf-ui` boyama adımları arasına
  `PaintContent::Embedded { name, corner_radius }` koyar (parçanın zemini ve resminden sonra) -> `interface_view.rs`
  o adımda `InterfaceHost::set_embedded_content(name, parçalar)` ile verilmiş `EmbeddedPiece` listesini çizer.
  Parçaların yeri, hostun parçasının sol üst köşesinden ve o parçanın kendi biriminde (arayüz ölçeği 1'de piksel)
  söylenir: çizen taraf ne temanın parçayı nereye koyduğunu ne ölçeği bilir. Başka canlı görüntüler (büyük
  harita, karakter önizlemesi) aynı yoldan başka adlarla gelebilir.
* **Çizim katmanına gelenler** (`render`): `InterfaceQuad::rotation_radians` (ortası etrafında döndürme) ve
  `InterfaceQuad::cut` (`InterfaceCut`: dörtgen kendi çerçevesi yerine verilen yuvarlak köşeli çerçeveyle
  kesilir; gölgelendirici değişmedi, köşe hesabı zaten oradaydı). Yuvarlak pencere altında kayan harita böyle
  kesilir.
* **Hesap** (`game/mini_map.rs`, saf, orijinalin sayıları): ölçek 1'de 1 piksel = 200 cm (bir arazi hücresi),
  blok resmi 128 x ölçek piksel; ölçek 0,5 - 4 arası ikiye katlanır, başlangıç 2; işaretler karakterden 64 m'ye
  kadar (pencere yarıçapını aşmaz); canavar ve diğer oyuncu işaretleri yalnız ölçek >= 2 iken, NPC / taş / geçit
  her ölçekte. İşaret renkleri orijinalin ad renkleridir (`colorinfo.py`). Kuzey yukarıda, harita dönmez.
* **Resimler:** blok başına `<harita>/<xxxyyy>/minimap.dds` (256 x 256; olmayan blok bir kez sorulur), işaret
  `ui/minimap/whitemark_circle.tga` (bu client `ENABLE_MINIMAP_WHITEMARK_CIRCLE` ile derli; karakterin işareti
  beyaz, ortada).
* **Klasik temada sıra:** orijinal haritayı pencerenin kendi `OnRender` çağrısında, çocuklardan önce çizer, yani
  harita çerçeve resminin *altındadır* ve betikteki `mini-map-window` kutusundan 7 / 5 piksel kayıktır. Bu yüzden
  üretici `open-window` içine en alta `map-picture` parçasını ekler (ad tablosu: `additional_parts` +
  yeni anahtar `under_siblings: true`; kural `state_rules` içinde).
* **Ekran mantığı:** büyüt / küçült, gizle / göster düğmeleri (durum ekranın kendisinde), konum yazısı
  (`(x, y)` metre, haritanın köşesinden; kanal adı client'ta bilinmiyor) ve `FPS:` yazısı.
* **Başsız doğrulama.** Çıktı satırı `mini harita: açık · ölçek N · K blok resmi · M işaret · (x, y)`. 1600x1080
  modern temada: küçült düğmesi = 1456,176, gizle düğmesi = 1540,176.
* **Grup üyeleri** (U16): açık mavi, yanıp sönen işaret; haritanın dışındaki üye, bulunduğu yönde haritanın kenarında durur.
* **Yok / bilinen farklar:** U8g-3'ün kalanı (aşağıda); ayrıca sunucu adı satırı boş, seyirci sayısı ve battle
  pass düğmesi gizli. Büyük harita düğmesi (`atlas-show-button`, tema isterse koyar) büyük haritayı açar / kapatır.

## Büyük harita (U8g-3, 2026-12-06)

Ekran `area-map` (`game/screens/area_map_screen.rs`; orijinali `uiscript/atlaswindow.py` + `root/uiminimap.py`
`AtlasWindow` + `PythonMiniMap.cpp` atlas işlevleri), `Window` rolünde (taşınır, `Esc` ve kapatma düğmesi
kapatır). `M` tuşu ve mini haritadaki düğme açar / kapatır. Klasik tema üretilmiş (ad tablosunda `atlaswindow` ->
`area-map`), modern tema elle yazılmış, `neo` geçici.

* **Resmi yine oyun çizer:** tema, resmin duracağı parçaya (`area-map-picture`) `content: area-map` verir.
  Mini haritadan farkı: resim kaymaz, haritanın tamamını gösterir; haritadaki bir yer, resmin eninde ve boyunda
  haritadaki payı kadar ileridedir (`game/area_map.rs`, saf).
* **Pencere resim kadar büyür.** Resimlerin boyu haritadan haritaya değişir (c1: 171 x 214), orijinal tahtayı
  resme göre yeniden boyutlar (`resim + 15 x 38`). Bunun için çekirdeğe `ScreenView::set_content_size(kimlik,
  boy)` geldi: stil en / boy vermeyen parça, mantığın bildirdiği boyu alır (resimli parçanın resmin boyunu
  alması gibi). Klasik temada kural ad tablosundadır: tahta akışa alınır (`position: relative`, iç boşluk
  `30 8 8 7`), başlık çubuğu iki kenara bağlanır, böylece orijinalin ölçüleri her resimde tutar (test:
  `the_classic_board_keeps_the_old_margins_around_the_picture`).
* **Resim:** önce `<harita>/atlas.sub`, yoksa `d:/ymir work/ui/atlas/<harita>/atlas.sub`. Resmi olmayan
  haritada pencere açılmaz (orijinaldeki `IsAtlas`).
* **İşaretler:** `locale/tr/map/<harita>_point.txt` (`hyunasf_assets::formats::map_points`; bu client
  `ENABLE_GF_ATLAS_MARK_INFO` ile derli: satır `sıra x y vnum`). Ad ve tür canavar tablosundan gelir
  (`MonsterNameTable::actor_type` yeni): NPC yeşil, geçit mavi (adı ilk kelimesine kısaltılır), 20702-20706
  taşları NPC sayılır, gerisi işaretlenmez. Karakterin işareti `playermark.sub`, yarım saniyede bir yanıp söner
  ve baktığı yöne döner.
* **İmlecin altındaki yer:** çekirdeğe `Desktop::pointer_inside(ekran, kimlik)` geldi (imlecin parça içindeki
  yeri, parçanın kendi biriminde). Mantık oradaki yeri bulur (önce karakter, sonra NPC, sonra geçit; orijinalin
  yamuk erişimiyle: solda / üstte 2,5, sağda / altta 5 piksel) ve `ad(x, y)` yazısını resim parçasının ipucuna
  (`pointed-place`, tema isterse koyar) yazar.
* **Başsız doğrulama.** `--input "key:m"` pencereyi açar; çıktı satırı
  `büyük harita: açık · 51 işaretli yer · 52 parça çizildi · imleç: Satıcı(383, 693)`. 1600x1080'de `--pointer`
  için: klasik temada resmin köşesi 1290,30; modern temada 1207,64 ve `M` düğmesi 1512,176.
* **Grup üyeleri** (U16): işaretleri ve imlecin altında adları.
* **Yok / bilinen farklar:** ipucu yazısının işaret türüne göre rengi (hep beyaz), GM'in tıklayarak ışınlanması
  (`ENABLE_MINIMAP_TELEPORT_CLICK`, `/goto`), sunucunun gönderdiği zindan / patron işaretleri ve yeniden doğma
  süresi, yol noktaları, lonca arazileri; mini haritada işaretlerin fare altındaki adı, kameranın
  görmediği yönün karartılması, yumuşak ölçek geçişi.

## Görevler

Sıra bağlayıcıdır; her görev bitince buraya işlenir.

- [x] **U1 Çizim geçişi** (`render`, 2026-12-01): `render/src/interface_pass.rs` + `shaders/interface.wgsl`; eski yazı
      geçişinin yerini aldı. `DrawList::draw_interface` ile gelen adımlar (dörtgen ya da yazı) verilen sırada çizilir;
      resim / alt dikdörtgen, renk çarpanı, 9 parçalı çerçeve, yuvarlak köşe, yumuşak kenar (gölge), kırpma. Resimler
      `Renderer::create_interface_image` ile hazırlanır. `DrawList::texts` (isimler, HUD) arayüzün altında kalır.
      Doğrulama: birim testleri + offscreen piksel testi; `map_viewer` yazıları eskisi gibi.
- [x] **U2 Arayüz resimleri** (`app`, 2026-12-02): `app/src/interface_pictures.rs`, `ResourceManager::interface_picture`
      (düz resim ya da `.sub`; aynı sayfadan kesilen resimler tek yüklemeyi paylaşır, mip yok). Eşya ikonları aynı
      yoldan (`ItemEntry::icon_path`). Başsız bakmak için `interface_picture_viewer <çıktı.png> <resim yolu>...`.
      Yan düzeltme: sürüm 1.0 `.sub` dosyalarında resim adı `d:/ymir work/ui/` klasörüne göredir (`sub_image.rs`).
      Doğrulama: envanter tabanı, iki eşya ikonu ve kapatma düğmesi paketlerden çizildi.
- [x] **U3 `hyunasf-ui` çekirdeği** (2026-12-02): yeni crate `src/client/ui` (saf; GPU, pencere, dosya erişimi yok).
      `structure.rs` (`.ui`), `stylesheet.rs` (`.css`), `style.rs` (hangi kural hangi parçaya; özgüllük + sıra, durumlar),
      `layout.rs` (`taffy` 0.16 ile yerleşim, arayüz ölçeği, yazı ölçümü `TextMeasurer` ile). 10 test. Biçim aşağıda
      kesinleşti.
- [x] **U4 Parçalar + girdi** (2026-12-02). Boyama (`paint.rs`), ekran durumu (`view.rs`), fare yönlendirme
      (`desktop.rs`), slotlar (`slots.rs`), tür adları (`kinds.rs`); oyun tarafında `interface_host.rs`,
      `interface_view.rs`, `game/screens/inventory_screen.rs`. Yapılanlar: pencere taşıma / öne alma / kapatma
      (düğme + `Esc`), düğme, slot hücreleri + eşya ikonları + adet, ipucu, al-taşı-bırak ve sürükle-bırak, klasik
      pencere tahtası ve başlık çubuğu (`frame-*`), `frame` kenarlarının ölçekle büyümesi, `text-align`, `shadow`,
      çeviri anahtarı kancası. Oyunda `I` envanteri açar / kapatır (şimdilik boş; sekmeler ve taşıma çalışır).
      Araç: `interface_viewer <tema klasörü> <ekran> <çıktı.png> [en boy [ölçek [kelime ...]]]`; kelimeler
      `selected=` `disabled=` `hover=` `pressed=` `pointer=x,y` `text=kimlik:metin`
      `item=kimlik:hücre:yükseklik:ikon[:adet[:ipucu]]` `carry=kimlik:hücre`; 2026-12-14'ten beri ayrıca
      `hide=kimlik` `row=liste:şablon[:sınıf,sınıf[:parça=metin;parça=metin]]` `scroll=liste:uzaklık`; 2026-12-27'den beri
      `class=kimlik:sınıf`, 2026-12-28'den beri `size=kimlik:genişlik,yükseklik` (boyunu mantığın verdiği parça),
      `row=` içinde `parça%=yüzde` (dolu pay) ve `parça!=` (satırda gizli parça).
      Doğrulama: 32 birim testi (`hyunasf-ui`), `interface_viewer` çıktıları (çerçeve, sekme, eşya, ipucu, taşınan
      eşya, 1x ve 2x), başsız oyun görüntüsü (`--inventory`). **Doğrulanmadı:** gerçek pencerede fare (taşıma,
      tıklamanın dünyaya geçmemesi `game_client.rs` içindeki bağlantıyla; mantığı `desktop.rs` testlerinde).
      **Bilerek bırakılan:** metin kutusu + klavye odağı ve kaydırma (giriş / sohbet ekranları taşınırken, U8);
      renkli çok satırlı eşya ipucu (şimdilik düz çok satırlı yazı; U6); çeviri tablosunu okuma (U6); pencerenin
      ekran dışına sürüklenmesini sınırlama; kırpma (`clip`) özelliği.
- [x] **U5 Tema yöneticisi** (2026-12-02): tema klasörü (`ThemeLibrary`), ekran sözleşmeleri + eksik kimlik
      doğrulaması, oyun açıkken tema değiştirme (`F6`, `--theme`), dosya izleme (`--watch-theme`), oyun içi arayüz
      ölçeği (`Ctrl +` / `-` / `0`). Ayrıntı: "Tema yöneticisi".
      Doğrulama: `hyunasf-ui` 36 test, `hyunasf-app` 112 test (tema değişimi, reddedilen tema, izleme, depodaki her
      tema x her ekran sözleşmesi); başsız oyunda geçici ikinci bir temayla: klasikten canlı geçiş (envanter açık
      kaldı, sayfa durumu yeniden yazıldı), ikinci temayla açılış, izlenen dosyanın düzenlenmesi ve hatalı kayıt.
      **Doğrulanmadı:** gerçek pencerede `F6` ve `Ctrl` tuşları. **Bilerek bırakılan:** tema ve ölçek seçiminin
      kaydedilmesi (ayar dosyası yok); tema düğmesi / ayar penceresi (U7); depoda ikinci tema henüz yok (modern
      tema U7'de), `F6` şimdilik "başka tema yok" der.
- [ ] **U6 Klasik envanter**: ekran mantığı (eşya listesi, giyme / çıkarma / taşıma paketleri), çeviriciden gelen klasik
      tema dosyaları.
  - [x] **U6a Eşyalar ve eylemler** (2026-12-02). Ayrıntı: "Envanter mantığı (U6)".
  - [x] **U6b Eşya ipucu** (2026-12-02): renkli, çok satırlı. Ayrıntı: "Eşya ipucu (U6b)". Doğrulama: `hyunasf-ui`
        37, `hyunasf-app` 118, `hyunasf-assets` 214 test; başsız oyunda kılıç ve iksir üzerinde (`--pointer`).
  - [x] **U6b-2 İpucunun kalan satırları** (2026-12-02): soketlerdeki taşlar (resimli girdi), kalan süre, iksir /
        kostüm / özel türlerin kendi satırları, görünüm değiştirme (`look`), giyilemeyen eşyada bütün satırların
        kırmızı olması. Ayrıntı: "Eşya ipucu (U6b)" altında "Kalan satırlar". Doğrulama: `hyunasf-ui` 38,
        `hyunasf-app` 139, `hyunasf-assets` 214, `hyunasf-client` 11, üretici 56 test; başsız oyunda canlı: taşlı +
        yansıtmalı kılıç, mücevherli bilezik (kalan süreyle), giyilemeyen zırh (hepsi kırmızı), taş. Test eşyaları
        Cabbar'da duruyor (`srv1_player.item` 9000001, 9000004-9000006). **Doğrulanmadı:** gerçek pencerede;
        kuşak, kostüm, süreli eşyalar yalnız birim testinde (canlı örnek eşya yok).
  - [x] **U6c Yere atma / yok etme** (2026-12-02): soru penceresi + bilgi penceresi (`DialogScreen`), `ITEM_DROP2` /
        `ITEM_DESTROY`. Ayrıntı: "Yere atma ve soru pencereleri (U6c)". Doğrulama: `hyunasf-app` 126 test, üretici
        56 test; başsız oyunda canlı: soru görüntüsü, yere atma (eşya yerde göründü, envanterden çıktı), vazgeçme,
        yok etme. **Doğrulanmadı:** gerçek pencerede sürükleyip dışarı bırakma ve düğmelere tıklama, `Esc`.
  - [x] **U6d Yığın bölme, eşyayı eşyanın üstüne kullanma, yeni gelen eşyanın işareti** (2026-12-02, client
        tarafı). Bunun için arayüz çekirdeğine metin kutusu + klavye odağı geldi (U8'den öne alındı; kullanıcı
        kararı 2026-12-02). Ayrıntı: "Yığın bölme, eşyayı eşyaya kullanma, yeni eşya (U6d)" ve "Girdi ve
        davranış". Doğrulama: `hyunasf-ui` 42, `hyunasf-app` 153, `hyunasf-client` 11, üretici 56 test; başsız
        oyunda canlı (`--input`): Shift + tık adet penceresini imlecin üstünde açtı, yazılan sayı kutuya girdi,
        Enter ile parça imlece geldi ve bırakıldı; tema önizlemede işaretli eşya ve evet / hayır sorusu.
        Aynı gün sunucuya bölme / birleştirme ve yeni eşya bayrağı eklendi ve yayına alındı; canlıda ikisi de
        çalıştı. Sunucuya taş takma da eklendi. **Çalışmayan:** taş dışındaki eşyaların eşyaya kullanılması (sunucuda yok). **Doğrulanmadı:** gerçek
        pencerede.
- [x] **U7 Modern tema + ayar dosyası** (2026-12-06): sistemin kanıtı olarak ikinci tema (`themes/modern`, altı ekranın
      hepsi) ve seçilen tema ile ölçeğin hatırlanması. Ayrıntı: "Modern tema ve ayar dosyası (U7)". Doğrulama:
      `hyunasf-app` 160 test (tema x sözleşme testi modern temayı da denetler); başsız oyunda canlı: `--next-theme`
      ile klasikten moderne geçiş dosyaya yazıldı, sonraki çalıştırma `--theme` verilmeden modern temayla açıldı,
      eşyalar ve ipucu yerinde, 0 uyarı. **Doğrulanmadı:** gerçek pencerede. **Bilerek bırakılan:** tema düğmesi
      (kullanıcı kararı: `F6` yeter, ayarlar penceresi yapılınca oraya eklenir).
- [ ] **U8 Diğer pencereler** (karakter, hızlı erişim çubuğu, mini harita...): sıra kullanıcıyla belirlenir.
  - [x] **U8a Karakter penceresi, durum sayfası** (2026-12-06; kullanıcı "devam et" dedi, sırayı önerimle
        başlattım). Ayrıntı: "Karakter penceresi (U8a)". Doğrulama: `hyunasf-ui` 43, `hyunasf-app` 173, üretici 57
        test; başsız oyunda canlı (`--character`): iki temada da Cabbar'ın değerleri, 0 uyarı; statü puanı verilince `+` düğmeleri göründü,
        güç düğmesine tıklama (`--input "click:123,562"`) gücü 5 -> 6, boş puanı 3 -> 2, saldırıyı 9 -> 10 yaptı.
        Cabbar'da 2 boş puan duruyor. **Doğrulanmadı:**
        gerçek pencerede `C` tuşu ve düğmeler.
  - [x] **U8b Karakter penceresi, beceri sayfası (gösterim + puan harcama)** (2026-12-06). Ayrıntı: "Beceri sayfası
        (U8b)". Doğrulama: `hyunasf-ui` 45, `hyunasf-app` 181, `hyunasf-assets` 220, `hyunasf-client` 12, üretici 57
        test; başsız oyunda canlı: iki temada da sayfa, ikonlar, ipucu, 0 uyarı; Cabbar'a beceri grubu 1 ve
        3 beceri puanı verilince `+` düğmelerine tıklama (`--input "click:118,730;click:47,423;..."`) 61. beceriyi 2,
        62. beceriyi 1 yaptı, puan 0 oldu, seviyeler ikonlarda yazdı. Cabbar artık Silah grubunda. **Doğrulanmadı:**
        gerçek pencerede.
  - [x] **U8c-1 Beceriyi kullanma** (2026-12-06; kullanıcı "kaldığımız yerden devam" dedi, önerimle sürdürdüm).
        Ayrıntı: "Beceriyi kullanma (U8c-1)". Doğrulama: `hyunasf-app` 204, `hyunasf-assets` 224,
        `hyunasf-ui` 45, `hyunasf-client` 12 test; başsız oyunda canlı (Cabbar, `--use-skill`): 61 uzaktaki köpeğe
        ayrıldı, karakter yanına yürüdü, beceri başladı (SP 243 -> 205, client'ın hesabıyla aynı 38), 2 vuruş
        bildirildi, 2 hasar sayısı geldi; 62 hedefsiz başladı (SP -57, bekleme 15 sn), 7 kurban bildirildi.
        **Sunucu bulgusu (karar bekliyor):** sıçrayan (`SPLASH`) beceride client birden çok kurban bildirince
        sunucu her kurbanın çevresine yeniden sıçratıyor, aynı canavar bir kullanımda birden çok kez hasar alıyor
        (62'de 7 kurbana 12 hasar sayısı, `max_hit` sınırına kadar); `hit_with_skill` içinde çevredekiler kurban
        başına vuruş sayımından geçmiyor. **Doğrulanmadı:** gerçek pencerede sağ tık, hareketin görünümü
        (başsız görüntü hareket bittikten sonra alınıyor), atış yolu (Cabbar'da uçan beceri yok), başka oyuncunun
        becerisinin görünmesi. Cabbar şu an köpeklerin arasında (977236, 269054), ölü.
  - [x] **Arayüz dışı, aynı gün (2026-12-06, kullanıcı isteği):** saldırırken yön tuşlarıyla yön değiştirme,
        `Q` / `E` ile kamera, GM işareti (parçacık efektleri), kostümlerin giyilmesi (sunucu). Ayrıntı:
        `docs/client/game.md` "Kontroller", "Dövüş", "Efektler ve GM işareti";
        `docs/game/phase4-game-service.md` "F4.16". Envanterin kostüm sayfası değişmedi, çalışıyor.
        Sunucu aynı gün yayına alındı (canlıda Cabbar ile kostüm çıkarma denendi, GM listesi 4 kayıt).
        **Yok:** kuşağın çizimi.
  - [x] **U8e Görev çubuğu: hızlı erişim slotları, can / enerji göstergeleri, pencere düğmeleri** (2026-12-06;
        kullanıcı "devam edelim" dedi, önerdiğim sıradaki işle sürdürdüm). Ayrıntı: "Görev çubuğu ve hızlı erişim
        (U8e)". Doğrulama: `hyunasf-app` 245 (+1 kırmızı: aşağıda), `hyunasf-ui` 46 (+2 kırmızı: aşağıda),
        `hyunasf-client` 13, `hyunasf-assets` 224 test; başsız oyunda canlı (Cabbar): envanterden iksir 1. slota,
        beceri sayfasından 61 ve 62 `F1` / `F2` slotlarına taşındı (sunucu kaydetti, sonraki girişte geri geldi);
        `key:1` iksiri içti (5 -> 4, can arttı), `key:f1` hedefsiz reddedildi (`NeedsTarget`), `key:f2` 62'yi
        kullandı (SP 110 -> 53) ve ikonda bekleme örtüsü göründü; iki temada da göstergeler değerlere göre
        (can dolu, enerji 53 / 300), 0 uyarı. **Kırmızı testler benim işimden değil:** aynı anda çalışan Arayüz
        Tasarımcısı'nın `neo` temasında `task-bar` dosyaları yok (tema x sözleşme testi) ve onun `paint_items`
        değişikliği iki `paint` testini bozuyor; ikisi de ona devredildi. **Doğrulanmadı:** gerçek pencerede
        (sürükleme, sağ tık, tuşlar, Shift + sayı).
  - [x] **U8f Hedef tahtası + tecrübe göstergesi** (2026-12-06; kullanıcı "devam et" dedi, önerdiğim sıradaki işle
        sürdürdüm). Ayrıntı: "Hedef tahtası ve tecrübe göstergesi (U8f)". Doğrulama: `hyunasf-app` 256,
        `hyunasf-ui` 49, `hyunasf-assets` 226, `hyunasf-client` 13, üretici 57 test (hepsi yeşil); başsız oyunda
        canlı (Cabbar, `--attack`): iki temada da tahta seçilen canavarı gösterdi
        (`Lv.1 (1.Seviye) Yabani Köpek · can %100 (126 / 126)`), tecrübe topları / çubuğu karakterin tecrübesi
        kadar dolu, 0 uyarı. `neo` temasının `target.*` dosyaları sözleşme tutsun diye geçici yazıldı (modern
        temanın yapısıyla), görünümü Arayüz Tasarımcısı'na devredildi. **Doğrulanmadı:** gerçek pencerede
        (kapatma düğmesine tıklama), yarı canlı canavarda göstergenin görünümü (başsız görüntü canavar ölünce
        sıradakine geçtiği için hep %100 yakaladı; pay hesabı birim testinde).
  - [x] **U8f sonrası, aynı gün (kullanıcı kararları 2026-12-06):** baş üstü `%N` yazısı kaldırıldı; NPC adları
        client'ın kendi tablosundan (`world_state::translated_npc_name`; sunucu NPC'leri kendi dilinde, İngilizce
        adlandırıyordu, çok dilli orijinal client de böyle yapar: `@NPCNAME@` yer tutucusu ya da adın tamamı);
        sunucuda iki düzeltme yayına alındı: sıçrayan beceride çevredeki kurbanlar da kurban başına vuruş
        sayımından geçiyor (`connection.rs` `hit_with_skill`), hızlı erişim slotu eşyasını izliyor
        (`quickslots::sync_moved_item` / `forget_empty_item_cells`; eşya başka hücreye taşınınca slot onu gösterir,
        eşya bitince / gidince slot boşalır). Doğrulama: `hyunasf-game-service` 233, `hyunasf-app` 257 test;
        bütün çekirdekler yeni imajda. **Canlıda doğrulanmadı:** sıçrama düzeltmesi (başsız denemede beceri
        canavarlara varmadan kullanıldı, kurban bildirilmedi), slotun eşyayı izlemesi, NPC adları (Cabbar NPC'lerin
        yanında değil); üçü de yalnız birim testinde.
  - [x] **U8g-1 / U8g-2 Mini harita** (2026-12-06; kullanıcı `content: mini-map` önerisini onayladı). Ayrıntı:
        "Mini harita (U8g)". Doğrulama: `hyunasf-app` 270, `hyunasf-ui` 50, `hyunasf-render` 61, üretici 58 test
        (hepsi yeşil); başsız oyunda canlı (Cabbar): iki temada da harita, işaretler ve konum yazısı
        (`mini harita: açık · ölçek 2 · 2 blok resmi · 75 işaret · (567, 679)`), küçült düğmesi ölçeği 1 yaptı
        (4 blok resmi, yalnız NPC / taş işaretleri kaldı), gizle düğmesi haritayı kapattı, 0 uyarı.
        `neo` temasının `mini-map.*` dosyaları geçici (modern temanın yapısı), görünümü Arayüz Tasarımcısı'na
        devredildi. **Doğrulanmadı:** gerçek pencerede; yürürken haritanın akışı (başsız görüntü tek kare).
  - [x] **U8g-3a Büyük harita** (2026-12-06; kullanıcı "devam edelim" dedi, önerdiğim sıradaki işle sürdürdüm):
        pencere + `M` tuşu + mini harita düğmesi, NPC / geçit işaretleri, yanıp sönen karakter işareti, imlecin
        altındaki yerin adı. Ayrıntı: "Büyük harita (U8g-3)". Doğrulama: `hyunasf-app` 282, `hyunasf-ui` 53,
        `hyunasf-assets` 230, üretici 58 test (hepsi yeşil); başsız oyunda canlı (Cabbar, c1): iki temada da pencere
        resim kadar büyüdü, 51 işaret, karakter işareti köyün doğusunda, imleç altında `Satıcı(383, 693)` /
        `Sarhoş(323, 617)`, moderndeki `M` düğmesine tıklama pencereyi açtı, 0 uyarı. `neo` temasının `area-map.*`
        dosyaları geçici, görünümü Arayüz Tasarımcısı'na devredildi. **Doğrulanmadı:** gerçek pencerede (`M`,
        sürükleme, kapatma, fareyle gezinirken adın değişmesi); klasik temadaki düğmeye tıklama (canlıda yalnız modernde denendi;
        iki temada da birim testinde); c1 dışındaki haritalar.
  - [ ] **U8g-3b Haritaların kalanı**: mini haritada işaretlerin fare altındaki adı, kameranın görmediği yönün
        karartılması, yumuşak ölçek geçişi; büyük haritada ad rengi, GM tıkla-ışınlan, sunucudan gelen patron /
        zindan işaretleri, yol noktaları, lonca arazileri. (Grup üyeleri U16 ile geldi.)
  - [x] **U8c-2a İpucundaki sayılar + sayfada bekleme örtüsü** (2026-12-08; kullanıcı "kaldığımız yerden devam"
        dedi, 7 Aralık'ta önerdiğim sıradaki işle sürdürdüm). Ayrıntı: "İpucundaki sayılar ve bekleme örtüsü
        (U8c-2a)". Doğrulama: `hyunasf-app` 290, `hyunasf-ui` 53, `hyunasf-assets` 239 test, üretici çıktısı
        klasik temadaki dosyayla aynı; başsız oyunda canlı (Cabbar, klasik tema): 62'nin ipucu
        `Güncel Seviye: 1 · Saldırı değeri 187-191 · Yükleme Süresi: 15 · Gereken SP: 57` ve kırmızı sonraki seviye
        bloğunu gösterdi, sunucu aynı kullanımda 57 SP düştü (360 -> 303); eğitilmemiş 63 yalnız sonraki seviyeyi
        gösterdi (`Süre: 55 sn. · SP: 3 / Sn.`); `F2` ile kullanılan 62'nin ikonu sayfada karardı, 0 uyarı.
        **Doğrulanmadı:** gerçek pencerede; modern ve `neo` temada ipucunun görünümü (yalnız testlerde);
        usta kademesindeki kademe satırı (Cabbar'da usta beceri yok; birim testinde).
  - [x] **U8h Özel envanter penceresi** (2026-12-08; kullanıcı önerdiğim sırayı onayladı). Ayrıntı: "Özel
        envanter (U8h)". Doğrulama: `hyunasf-app` 295, `hyunasf-ui` 53 test, üretici 58 test; başsız oyunda canlı
        (Cabbar): klasik ve modern temada pencere `J` ile açıldı, kategori düğmesi kategoriyi değiştirdi
        (`Stones, sayfa 1`), çantadaki 26 kırmızı iksir özel envanterin ilk hücresine taşındı (sunucuda hücre
        12 -> 180), pencerede adediyle ve ipucuyla göründü, geri taşındı (180 -> 12), 0 uyarı. **Doğrulanmadı:**
        gerçek pencerede; `mall-button` tıklaması ve `neo` tema (yalnız testlerde); özel hücrelerinde gerçekten
        eşyası olan karakter (iKaze başka hesapta, o hesabın bilgisi `src/.env` içinde yok).
  - [x] **U8c-2b-1 Açık beceri işareti** (2026-12-11; kullanıcı "kaldığımız yerden devam" dedi, 8 Aralık'ta
        önerdiğim sıradaki işin ilk parçasıyla sürdürdüm). Ayrıntı: "Açık beceri işareti (U8c-2b-1)". Doğrulama:
        `hyunasf-app` 303 test; başsız oyunda canlı (Cabbar, klasik tema; 63'e bir beceri puanı verildi):
        sayfadaki ikona sağ tık 63'ü açtı (SP düştü, ikon işaretlendi), ikinci sağ tık kapattı (`1 kapatma`,
        hareket ve bedel yok, işaret kalktı), 0 uyarı. **Doğrulanmadı:** gerçek pencerede; hızlı erişim
        çubuğundaki işaret ve modern / `neo` tema (yalnız testlerde); 78, 79, 174 (Cabbar'da yok).
  - [ ] **U8c-2b-2 Beceri sayfasının kalanı** (karar bekliyor, aşağıda): at sayfası (137-140; binek kostümleri
        çiziliyor (2026-12-22) ama at sistemi sunucuda yok, yalnız gösterim olur), buffi sayfası (sunucuda yardımcı yok), grup bonusu düğmeleri, dil / lonca
        becerileri, liderlik / at çağırma / lonca ipuçları.
  - [x] **U8d-1 Duygu sayfası** (2026-12-11; kullanıcı "kaldığımız yerden devam" dedi, önerdiğim sıradaki işin
        ilk parçasıyla sürdürdüm). Ayrıntı: "Duygu sayfası (U8d-1)". Sunucuya duygu komutları eklendi ve yayına
        alındı (`docs/game/phase4-game-service.md` "F4.19"). Doğrulama: `cargo test --workspace` 1499 test (
        `hyunasf-app` 319, `hyunasf-game-service` 261), üretici 58 test, klasik tema üreticinin çıktısıyla aynı;
        başsız oyunda canlı (HyunaShaman, c1): klasik temada sayfadaki alkışa sağ tık (`1 istendi`, sunucu
        yanıtladı, `karakter 1 duygu gösterdi`), hedefsiz öpücük `Bir hedef seç.` (`1 hedefsiz`); alkış 3. hızlı
        erişim slotuna taşındı, `key:3` duyguyu gösterdi (slot sonra boşaltıldı); modern temada sayfa ve ipucu,
        `--say "/dance3"` ile dans; 0 uyarı. `neo` temada tek başına ve eşli duygular için altın çerçeveli iki
        grup ve envanterle eşleşen hücre görünümü eklendi. **Doğrulanmadı:** gerçek pencerede; başka oyuncunun
        duygusunun görünmesi ve ikili duyguların sunucu akışı (ikinci oyuncu gerekiyor; yalnız birim testlerinde).
  - [x] **U8d-1b İkili duyguların oynatılması** (2026-12-14; öpücük, tokat: iki karakter yaklaşır, birbirine
        döner, eşli hareketi oynar) + hedef tahtasında izin düğmesi (üç temada). Ayrıntı: "İkili duygular
        (U8d-1b)". Doğrulama: `cargo test --workspace` 1762 test (`hyunasf-app` 325), clippy temiz.
        Düğme üç temada `interface_viewer` ile görüldü. **Doğrulanmadı:** canlı oyunda ve gerçek pencerede
        (iki oyuncu gerekiyor; yalnız birim testlerinde).
  - [x] **U8d-2a Görev listesi verisi** (2026-12-14): client `GC_QUEST_INFO` paketini okuyor
        (`hyunasf-client` `quest_notice.rs`: bit kümesinin duyurduğu parçalar sırayla; `ServerEvent::QuestChanged`)
        ve görev listesini tutuyor (`game/quest_log.rs`, saf; `WorldState::quests`). Kurallar orijinaldeki gibi
        (`RecvQuestInfoPacket`, `CPythonQuest`): başlayan görev listenin sonuna yeniden yazılır, değişiklik yalnız
        söylenen parçaları değiştirir (boş yazı hiçbir şeyi değiştirmez), bilinmeyen görevin değişikliği onu
        listeye koyar, biten görev silinir; kategori 99 parşömen grubudur (6); saat ayarlandığı andan geriye
        sayar. **Bilerek fark:** orijinal, başlayan görevin kategorisini hiç atamaz (ilklenmemiş bellek); burada
        paketin kategorisi alınır. Başsız çıktı satırı: `görevler: N · [kategori] başlık (sayaç: değer) · ...`.
        Doğrulama: birim testleri (`hyunasf-client` 16, `hyunasf-app` 329). **Doğrulanmadı:** canlıda.
        Not: paket parça bitleri sunucuda (`game/src/quest/quest_info.rs`) ve client'ta ayrı ayrı tanımlı;
        ortak yeri `hyunasf-protocol` olabilir (öneri, karar kullanıcının).
  - [x] **U8d-2b Görev sayfası** (2026-12-14; kullanıcı kararı: kite genel liste parçası, seçenek A). Kite
        `list` türü, satır şablonları, kırpma, kaydırma ve kaydırma çubuğu geldi ("Listeler ve kaydırma");
        görev sayfası bunun ilk kullanıcısı ("Görev sayfası (U8d-2)"). Klasik (üretici tablosu üzerinden) ve
        modern temada var; `neo` temada liste yok (sayfa temanın çizdiğini gösterir; Arayüz Tasarımcısı'na
        devredildi). Önizleme aracına `hide=` `row=` `scroll=` kelimeleri eklendi. Doğrulama:
        `cargo test --workspace` 1779 test (`hyunasf-ui` 60, `hyunasf-app` 334), clippy temiz, klasik tema
        üreticinin çıktısıyla aynı, iki temada `interface_viewer` çıktısı. **Doğrulanmadı:** canlı oyunda ve
        gerçek pencerede (tekerlek, tutamak sürükleme yalnız testlerde). Görev satırına tıklamak henüz bir şey
        yapmaz (U8d-2c).
  - [x] **U8d-2c Görev penceresi** (2026-12-15): `GC_SCRIPT` konuşma penceresi üç temada; görev satırına
        tıklamak görevi sorar, NPC'ye tıklamak konuşmayı başlatır (`CG_ON_CLICK`), yanıtlar sunucuya gider
        (`CG_SCRIPT_ANSWER`, `CG_QUEST_INPUT_STRING`), numaralı metinler (`[LC;]`, `[LS;]`, `[MN;]`, `[IN;]`)
        yazılır. Kite satır başına yazı rengi geldi. Sunucuda `info` olayı eklendi. Ayrıntı: "Görev penceresi
        (U8d-2c)". Doğrulama: `cargo test --workspace` 1802 test, clippy temiz, klasik tema üreticinin çıktısıyla
        aynı, üç temada `interface_viewer` çıktısı; **canlı** (başsız, HyunaShaman, c1): Yaşlı Kadın'a (9006)
        `talk:9006` -> dört seçenekli pencere, `answer:1` -> başlıklı metin sayfası + tamam, `answer:3` ve `Esc`
        (son seçenek) sunucuya gitti. **Doğrulanmadı:** gerçek pencerede fareyle; metin isteyen sayfa (`[INPUT]`) ve
        görev listesinden `info` canlıda (denenen karakterin listesinde görev yok; yalnız birim testlerinde).
  - [x] **Özel envanter `K` tuşu ve kendi düğmesi** (2026-12-18; kullanıcı kararı). Ayrıntı: "Özel envanter
        (U8h)", "Nasıl açılır". `K` açar / kapatır, `J` boşa çıktı, envanterde yeni `special-inventory-button`
        (klasik ve modern), `mall-button` özel envanteri açmaz. Doğrulama: `cargo test --workspace` 1835 test,
        clippy sıfır uyarı, klasik tema üreticinin çıktısıyla aynı (`classic_theme_real_data`), iki temada
        `interface_viewer` çıktısı; başsız oyunda canlı (test hesabı): klasikte ve modernde `key:k` ve düğmeye
        `click` özel envanteri açtı, klasikte `mall-button` tıklaması açmadı, 0 uyarı. **Doğrulanmadı:** gerçek
        pencerede; `neo` / `obsidian` temada düğme (Arayüz Tasarımcısı'nın; o temalarda düğme yok, özel envanter
        yalnız `K` ile açılır).
  - [ ] **U8d-2d Görev penceresinin kalanları** (karar bekliyor, öncelik kullanıcının): resimler ve eşya
        simgeleri (`[INSERT_IMAGE]`), eşya seçme penceresi (`[SELECT_ITEM]`), görev mektubu simgeleri
        (`[QUESTBUTTON]`), onay sayacı, `[WINDOW_SIZE]`, harf harf yazım.
  - [ ] ~~U8d-2 Görev sayfası~~ (yukarıdaki üç parçaya bölündü; eski not: sunucu `QUEST_INFO` yolluyor; client paketi okumuyor, sayfa temanın çizdiğini
        gösteriyor; kaydırma çubuğu ve görev penceresi de gerekiyor).
  - [x] **AR5 İpucunda rastgele temel efsun** (2026-12-21; plan `docs/plans/apply-random.md`, **kararlar (kullanıcı,
        2026-12-21)** orada). Sunucu Yılan / Yohara eşyalarının `APPLY_RANDOM` satırları için efsun atıyor ve eşya
        paketlerinde (`ItemSet`, `ItemUpdate`: `apply_random`, AR4) yolluyor. Client: `events.rs` `ItemProperties::random_bonuses`
        (satır başına tür + değer; atışın "yolu" yalnız sunucunun işi); ipucunda (`item_tooltip.rs` `random_bonuses`)
        kendi bonuslardan hemen sonra, eklenmiş efsunlardan önce, sınıf `random-bonus` (Owsap'ın sırası ve rengi).
        Tablo satırının kendisi (`APPLY_RANDOM` + grup no) yazılmaz; atılmamış eski eşyada o satırlar boş geçer.
        Yeni altı efsunun metinleri `ADDED_BONUS_TEXT_KEYS`. Modern temada üç ipucuna `text.random-bonus` + renk.
        Doğrulama: birim testleri (`events.rs` paket -> özellik; ipucu sırası, sınıf, eksi değer, atılmamış eşya,
        metin anahtarları; kural bilerek bozulunca kırmızı), clippy sıfır uyarı. **Doğrulanmadı:** canlıda (sunucunun
        paketleri doldurması Files Geliştirici'de sürüyor), görüntüleyicide ve gerçek pencerede.
        **İstek (Tool Developer):** klasik temanın `item-tooltip` kuralına `.random-bonus { text-color: #7af6d4; }` ve ad
        tablosundaki ipucu ek parçalarına (`inventory`, `special-inventory`, `task-bar`) `text.random-bonus`.
        **Arayüz Tasarımcısı'na:** `neo` ve `obsidian` temalarında aynı sınıf (isteğe bağlı; yoksa satır varsayılan renkte).
  - [x] **U8i GM eşya ipucu satırları** (2026-12-20; devir: Files Geliştirici, 2026-12-20; **karar (kullanıcı, 2026-12-20):**
        orijinaldeki gibi üç satır da gelir). Orijinal: `root/uitooltip.py` `AdditionalTips` (paketten çıkmış kopya
        `build/tmp/t2/root/uitooltip.py:2043`). Ana karakter GM ise (`chr.IsGameMaster(0)` = ana karakterin
        `AFFECT_YMIR` biti, `InstanceBase.cpp:528`) ipucunun sonuna: 5 boşluk + `VNUM: <vnum>` (`0xFFf863ff`);
        3 boşluk + `TYPE: <tür> SUBTYPE <alt tür>` (`0xFF00cfb6`); soket varsa 3 boşluk +
        `SOCKET: <değerler virgülle>` (`0xFF00b6d6`). Sunucu tarafı hazır: bit GM seviyesi `LOW_WIZARD`'dan büyükse
        yollanıyor (`src/game/src/player_character.rs` `affect_flags`); client biti tanıyor
        (`world_state.rs` `affect_bit::GAME_MASTER`). Yapılacak: `TooltipViewer`'a (`item_tooltip.rs`) GM alanı,
        `game_scene.rs` `tooltip_viewer` içinde ana karakterin bitinden doldurulması, `item_tooltip_lines` sonunda
        satırlar; test `tests/unit/client/app/game/item_tooltip.rs` (GM'de var, oyuncuda yok, soketsiz eşyada
        `SOCKET` yok).
        **Yapıldı:** ayrıntı "Eşya ipucu" bölümünde "GM satırları". Karttaki "soketsiz eşyada `SOCKET` yok" ölçütü
        orijinale uymuyor: Python'daki `if metinSlot` her eşya için dolu bir liste görür, satır bütün soketler 0
        olsa da yazılır; orijinal izlendi, test bunu sabitliyor. Satır sınıfları: `game-master-vnum`,
        `game-master-kind`, `game-master-sockets`; modern temada `.ui` ipucu çocukları + renkler eklendi. Klasik ve
        neo / obsidian temalarında sınıflar yok, satırlar temanın varsayılan renginde çıkar (klasik: üreticinin
        `item-tooltip` kuralı ve ek parçaları, Tool Developer'a istek). Doğrulama: birim testleri (kural bozulunca
        kırmızı), clippy + workspace testleri, başsız canlı koşu (test hesabının GM karakteri, envanterde Kılıç+9 üstünde
        imleç: modern temada üç satır orijinal renklerde, klasikte gri). **Doğrulanmadı:** gerçek pencerede; GM
        olmayan bir karakterle canlıda (birim testinde sınandı).
  - [x] **U8j Sohbet penceresi** (2026-12-22, kullanıcı isteği): ayrıntı "Sohbet". Kite sona bağlı liste, iki renkli zemin,
        `drag: part`, ödünç alınan ekran eklendi. Doğrulama: birim testleri, başsız canlı koşu (klasik, modern, obsidian:
        yazma, imleçle ortaya yazma, silme). **Doğrulanmadı:** gerçek pencerede; tutamağı fareyle sürükleme.
  - [x] **U8k Fare düğmeleri** (2026-12-22, kullanıcı isteği): ayrıntı "Fare düğmeleri". Doğrulama: birim testleri, başsız
        canlı koşu (klasik, obsidian). **Doğrulanmadı:** gerçek pencerede, imleç kilidi. `neo` ve `obsidian` iki ekranın
        da kendi dosyalarını aldı (2026-12-22, Arayüz Tasarımcısı); tema x ekran testi yeşil. O dosyaların doğrulaması:
        önizleme 1x / 1,5x / 2x, `hyunasf-app` birim testleri, başsız canlı koşu (sohbet açık, sol seçenekler açık).
        **Doğrulanmadı:** bu iki temada gerçek pencerede fare, boy tutamağı ve seçenek seçme.
  - [ ] **U9 Ejderha taşı ve arındırma** (2026-12-23, kullanıcı isteği; client kısmı bitti): ayrıntı "Ejderha taşı ve
        arındırma". Kite `cell-lock` eklendi. Doğrulama: birim testleri (kurallar bilerek bozuldu, testler yakaladı),
        önizleme 1x / 2x, başsız canlı koşuda taş penceresi `modern` ve (ödünç) `classic` temada açıldı, 0 uyarı.
        **Kalan:** sunucu tarafı. ~~`neo`, `obsidian` dosyaları~~ (2026-12-23, Arayüz Tasarımcısı: sözleşme testi yeşil,
        önizleme 1x / 1,5x / 2x, başsız canlı koşuda boş taş penceresi iki temada, 0 uyarı; soluk taş (`item-dim`) ve
        arındırma penceresi canlıda görülmedi). `classic` dosyaları da geldi (2026-12-23, üretici,
        Tool Developer: önizleme 1x / 2x, kilitli hücreler dahil, 0 uyarı; canlıda görülmedi).
        **Doğrulanmadı:** sunucuyla uçtan uca takma, etkinleştirme, arındırma; canlıda dolu pencere; gerçek pencere;
        özgün client ile yan yana.
  - [x] **U10 Wiki penceresi, kısayol tuşları** (2026-12-23, kullanıcı isteği): ayrıntı "Wiki penceresi". Doğrulama: birim
        testleri (kurallar bilerek bozuldu, testler yakaladı), clippy sıfır uyarı, önizleme 1x / 2x, başsız canlı koşu
        (klasik ve modern: düğmeye tıklayınca açıldı; modern: ikinci tıklama ve `Esc` kapattı), 0 uyarı.
        `neo`, `obsidian` dosyaları ve envanter düğmeleri (2026-12-23, Arayüz Tasarımcısı): sözleşme testi yeşil, önizleme
        1x / 1,5x / 2x ve kayan uzun liste, başsız canlı koşuda düğme açtı; `neo`da ikinci tıklama, `obsidian`da `Esc` kapattı,
        0 uyarı. **Doğrulanmadı:** gerçek pencerede; kaydırma çubuğunun fareyle sürüklenmesi (bugünkü 15 satır sığıyor).
  - [x] **U11 Hedefin elementleri** (2026-12-27, kullanıcı kararı; F4.28): ayrıntı "Hedef tahtası". Doğrulama: birim testleri (kural
        bilerek bozuldu, testler yakaladı), clippy sıfır uyarı, önizleme 1x / 2x, başsız canlı koşu (401 rüzgâr klasikte, 1101 buz
        modernde, 301 simgesiz), 0 uyarı. `neo` ve `obsidian` aynı gün eklendi (Arayüz Tasarımcısı): önizleme 0 / 1 / 2 / 6 simgeyle 1x / 1,5x / 2x,
        başsız canlı koşu (401 iki temada, 1101 ve 301 `obsidian`da), 0 uyarı; element birim testleri bu iki temayı henüz sınamıyor.
        **Doğrulanmadı:** gerçek pencerede; canlıda birden çok elementli canavar ve seçili oyuncu (yalnız testte ve önizlemede).
  - [x] **U12 Kostüm kategorisi, aktarma düğmesi, element ipucu, modern `C` / `I` düğmeleri** (2026-12-27, kullanıcı isteği; sunucu
        F4.29). Ayrıntı: "Özel envanter", "Hedef tahtası", "Kimlik sözleşmesi". Doğrulama: `cargo test --workspace` 2537 geçti / 70
        atlandı (kurallar bilerek bozuldu, testler yakaladı), clippy sıfır uyarı, önizleme 1x / 2x; başsız canlı koşu (modern, 0
        uyarı): iki düğme pencerelerini açtı; aktarma 18 kostümü 1170+ hücrelere taşıdı ve yeniden girişte yerindeydiler; sağ tıkla
        giyme (eskisi boşalan hücreye), çıkarma, giyili saçı sayfaya sürükleme, dünyaya bırakınca atma sorusu; 1101 seçilince simgenin altında "Buz" ipucu.
        **Doğrulanmadı:** gerçek pencerede fare; yer kalmayınca gelen `[LS;1130]` satırı; canlıda rüzgâr ipucu (401 iki koşuda da seçilemedi, yakında başka canavar vardı); kostümü gerçekten yere atma.
        **Klasik tema** (2026-12-27, Tool Developer; ad tablosu `custominventorywindow`): `category-costumes` ve `collect-button` eklendi,
        ikisi de `board-category` kutusunun içinde. Doğrulama: önizleme 1x / 2x, başsız canlı koşuda kostüm sayfası tıklanarak açıldı ve
        aktarma düğmesinin ipucu çıktı, 0 uyarı. **Doğrulanmadı:** gerçek pencerede; klasikte aktarma düğmesine canlıda tıklama.
  - [x] **Dükkân görünümü, efsun renkleri, düzenleme ipucu: `neo` ve `obsidian`** (2026-12-27, Arayüz Tasarımcısı). Ayrıntı "Dükkân
        penceresi: temalar" ve "Eşya ipucu". Doğrulama: önizleme 1x / 1,5x / 2x (dolu, seçili, basılı, devre dışı, uzun başlık; envanterle yan yana 1280 x 720), 0 uyarı; renkler ipucu
        zemininde önizlendi; `cargo test -p hyunasf-app` 526 yeşil; başsız canlı koşuda envanter iki temada 0 uyarı, `neo`da temel efsun yeşil ve
        GM satırları renkli. **Doğrulanmadı:** `shop` canlıda (ekran mantığı henüz yok, sözleşme testi de bu yüzden `shop`a bakmıyor);
        mavi ve mor satır canlıda (bakılan eşyalarda eklenmiş efsun yoktu); gerçek pencerede fare.
- [x] **U7b Modern tema baştan** (2026-12-22, Arayüz Tasarımcısı): 15 ekran + `assets/`, bkz. "Modern tema ve ayar dosyası (U7)".
        Doğrulama: sözleşme testi yeşil; önizleme 1x / 1,5x / 2x; başsız canlı koşu 1x / 1,5x / 2x, 0 uyarı (enerji küresinin
        alttan boşalması dahil). Göstergenin yalnız enini ölçtüğü için kırmızıya dönen
        `the_gauges_are_as_full_as_the_characters_points` artık alanı (en x boy) ölçüyor: dolma yönü temanın seçimidir
        (2026-12-22, Client Geliştirici). `hyunasf-app` 407 test yeşil, clippy sıfır uyarı.
        **Doğrulanmadı:** gerçek pencerede fare, sürükleme, sohbetin boy tutamağı.
- [x] **U13 Dükkân, düzenleme düğmesi, efsun ayrımı** (2026-12-27, Client Geliştirici): "Dükkân: mantık (U13)"; envanterdeki `sort-button`
      `/sort_extra_inventory 0 0` yollar; eklenen efsunların ilk satırından önce boşluk (bütün temalarda) ve `modern`de ortak renkler.
      Doğrulama: birim testleri, `tests/in-game/shop.rs` (tipli olaylarla), başsız canlı koşu: 24 kalem, satın alma (5.760 yang), satma (72.000
      yang), `Esc` ve uzaklaşınca kapanma, yeniden açılma, çantanın dizilmesi, mavi efsun satırları.
      **Doğrulanmadı:** gerçek pencere; sürükleyerek satma; ret pencereleri canlıda.

- [x] **U14 Fısıltı** (2026-12-28, Client Geliştirici): ayrıntı "Fısıltı (U14)". Doğrulama: birim testleri, `tests/in-game/client_whisper.rs`
      (iki client), önizleme 1x / 2x, başsız canlı koşu (klasik, modern, neo): pencere, ret satırı, mektup, ad sorma, art arda iki
      satır; 0 uyarı. **Doğrulanmadı:** iki gerçek oyuncu; gerçek pencerede fare (taşıma, boyutlandırma, mektuba tıklama); özgün
      client ile karşılıklı fısıltı ve yan yana görünüm.
      `neo` ve `obsidian` dosyaları 2026-12-28'de yazıldı (Arayüz Tasarımcısı): sözleşme testi yeşil, önizleme 1x / 1,5x / 2x, başsız canlı koşu.

- [x] **U15 Takas** (2026-12-28, Client Geliştirici): ayrıntı "Takas penceresi (U15)". Doğrulama: birim testleri (dokuz kural bozuldu, testler
      yakaladı), `tests/in-game/client_trade.rs` (iki client), önizleme 1x / 2x, clippy sıfır uyarı; ayrı geçici sunucuda iki başsız
      client: kılıç + 250.000 yang, 3 won ile takas edildi (sahiplik, para ve `TRADE_*` kayıtları veritabanında doğru), eşyayı geri alma,
      soluk eşya ve reddi, ikinci yang girişinin reddi, kabul ışıkları, karşı taraf kabul edince masanın değişmemesi, taraf çıkınca ve
      uzaklaşınca kapanma. **Doğrulanmadı:** gerçek pencerede fare; tamamlanan takasta gayanın el değiştirmesi, kabulün düşmesi, ejderha
      taşı koyma, `ALREADY` ve `LESS_*` pencereleri canlıda; özgün client ile karşılıklı takas.
      **Kalan:** `trade.*` dosyaları `classic` (araçla, Tool Developer).
- [x] **U15 Takas: `neo` ve `obsidian`** (2026-12-28, Arayüz Tasarımcısı): `trade` ekranı ve `trade-button`. Doğrulama: sözleşme testi,
      önizleme 1x / 1,5x / 2x (boş, dolu, 2-3 hücrelik eşya, 24 harfli ad, 12 haneli yang, iki ışık, devre dışı / üzerinde / basılı düğme,
      eşya ipucu), 1280 x 720'de öbür ekranlarla üst üste; oyunda iki tema 0 uyarı. **Doğrulanmadı:** oyun içinde açık takas penceresi ve
      oyuncu seçiliyken hedef tahtası, gerçek pencerede fareyle sürükleme.
- [x] **U16 Parti** (2026-12-28, Client Geliştirici): ayrıntı "Parti (U16)". Doğrulama: birim testleri (altı kural bozuldu, testler yakaladı),
      `tests/in-game/client_party.rs` (iki client), önizleme (`classic`, `modern`; panel ve hedef tahtası), clippy sıfır uyarı, başsız oyunda
      grupsuz giriş (modern ve klasik, 0 uyarı). **Doğrulanmadı:** canlıda iki oyuncuyla grup; gerçek pencerede fare; canlıda harita işaretleri, üyeyi
      yanına çağırma ve başka çekirdekteki üyeyle grup sohbeti; özgün client ile ortak grup.
- [x] **U16 Parti: `neo` ve `obsidian`** (2026-12-28, Arayüz Tasarımcısı): `party` ekranı ve hedef tahtasının dört grup düğmesi. Doğrulama:
      sözleşme testi yeşil; önizleme 1x / 1,5x / 2x 0 uyarı (boş / bütün bonuslar, uzak ve çevrimdışı üye, açık emirler, dolu rol, 24 harfli ad,
      8 üye, menü, ipuçları); 1280 x 720'de öbür ekranlarla üst üste; oyunda grupsuz giriş, iki tema 0 uyarı. Bilinen: 24 geniş harfli (hep
      "W") ad karttan taşar; `obsidian`da 8 üye ve açık menüyle, açık sol fare düğmesi seçenekleri menünün altına biraz girer.
      **Doğrulanmadı:** oyunda gerçek grupla panel ve hedef düğmeleri, gerçek pencerede fare.
- [x] **U17 Depo ve nesne market deposu** (2026-12-29, Client Geliştirici): ayrıntı "Depo ve nesne market deposu (U17)". Doğrulama: birim testleri (on iki
      kural bozuldu, testler yakaladı), `tests/in-game/client_storage.rs`, önizleme (`modern`), clippy sıfır uyarı; canlıda test hesabıyla (`modern`, 0 uyarı):
      Depocu'dan satın alma, şifre sorusu, yanlış şifre, şifre değiştirme ve geri alma, eşya koyma / depo içinde taşıma / geri alma, market düğmesi,
      markete koyma reddi, `Esc`, uzaklaşınca kapanma, 10 saniye satırı. **Doğrulanmadı:** gerçek pencerede fare; içinde eşya olan market ve
      marketten alma; üç sayfalık depo; ölünce kapanma; ejderha taşı koyma. **Tema:** `storage.*`, `storage-password.*`, `storage-password-change.*` dosyaları
      yazıldı: `classic` araçla üretildi (2026-12-29, Tool Developer; önizleme 0 uyarı, oyunda denenmedi). `neo` ve `obsidian` yazıldı (2026-12-29, Arayüz Tasarımcısı): önizleme 1x, 1,5x ve 2x, 0 uyarı; oyunda
      başsız 1280 x 720, depo + market + envanter ve şifre değiştirme penceresi. **Doğrulanmadı (bu iki tema):** şifre sorusu oyunda çıkmadı (yalnız
      önizleme); gerçek pencerede fare.
- [x] **U18 Sandık penceresi** (2026-12-30, Client Geliştirici): ayrıntı "Sandık penceresi (U18)"; kite `slider` türü ve içine bakma tuşu geldi. Doğrulama: birim testleri
      (on bir kural bozuldu, testler yakaladı), `tests/in-game/client_chest.rs`, önizleme (`modern`, 1x / 2x), clippy sıfır uyarı; canlıda test hesabıyla (`modern`):
      50187 ve 50011'in içeriği ve ipucu, sürgüyle 4 sandıktan 2'sini açma, düz sağ tıkla bir sandık, içeriği tanımsız 30095, pencere açıkken `neo`ya geçiş.
      **Doğrulanmadı:** gerçek pencerede fare; birden çok sayfalı sandık, retler (`[LS;1013]`, `[LS;1014]`, takas) ve yüzlerce sandık canlıda.
      **Tema:** `neo` ve `obsidian` yazıldı (2026-12-30, Arayüz Tasarımcısı): önizleme 1x, 1,5x, 2x, 0 uyarı; oyunda başsız (50011): içerik ve ipucu iki temada, sürgü iki temada,
      3 sandıktan 2'sini açma `neo`da. **Doğrulanmadı (bu iki tema):** gerçek pencerede sürükleme; çok sayfalı sandık yalnız önizlemede.
      `classic` araçla üretildi (2026-12-30, Tool Developer): önizleme 1x ve 2x, tek ve çok sayfa, 0 uyarı; **doğrulanmadı:** oyunda ve gerçek pencerede.
- [x] **U19 Giriş ekranı** (2026-12-30, Client Geliştirici): ayrıntı "Giriş ekranı (U19)"; kite `image-fit: cover` geldi. Doğrulama: birim testleri (altı kural bozuldu, testler yakaladı), clippy sıfır uyarı;
      canlıda test hesabıyla, başsız: yanlış hesap, boş alanlar, kaydetme, `F1` ve tıklamayla giriş, oyuna giriş, vazgeçme, karakter listesinden `Esc` ile dönüş, silme sorusunun iki yanıtı, kanal seçiminin
      kalması, tema değişimi; `classic` ve `modern` 1x ve 2x. **Doğrulanmadı:** gerçek pencerede fare ve klavye; ikinci kanala giriş (kapalıydı); oturum koparken görünen neden.
      **Tema:** dört temada da var. `neo`, `obsidian` ve üç giriş görseli 2026-12-30 (Arayüz Tasarımcısı). Doğrulama: `cargo test -p hyunasf-app --lib` 667 test yeşil; önizleme ve oyunun kendisi başsız, canlı kanal
      durumuyla: 1280x720, 1600x1080, 2x (2560x1440), `obsidian` 800x600; altı kanal, iki satırlık bildirim, bağlanırken, uyarı yok. **Doğrulanmadı:** gerçek pencerede fare; silme sorusunun bu iki temada giriş ekranı
      üstündeki görünüşü.
      **`modern` kalanları** (2026-12-30, Client Geliştirici): iki listeye de altı satır sığıyor (altıncı kanal kesiliyordu), logo ayrı parça olarak eklendi (`image#logo`). Doğrulama: 667 test yeşil; önizleme altı
      kanal ve altı hesapla 1024x600, 1280x720 ve 2x, uyarı yok; oyunun kendisi başsız, canlı kanal durumuyla. **Doğrulanmadı:** gerçek pencerede fare.
- [x] **U20 Karakter seçme ve yükleme ekranları** (2026-12-30, Client Geliştirici): ayrıntı "Karakter seçme ve yükleme ekranları (U20)". Doğrulama: clippy sıfır uyarı; workspace testleri 3031 yeşil, 70 atlandı, 1 kırmızı (tema sözleşmesi, `neo` / `obsidian` dosyaları gelince yeşile döner); kurallar bozuldu, testler yakaladı;
      canlıda test hesabıyla, başsız (`modern`, `classic`): üç karakterli liste, seçim, boş yer, silme sorusunun açılması ve tema değişince kalması, `Esc` ile giriş ekranına dönüş, Başla → yükleme → oyun; başka haritaya ışınlanma (yükleme ekranı hedefin adıyla; aynı haritada açılmaz); önizleme
      1x ve 1,5x. **Doğrulanmadı:** gerçek pencerede fare ve klavye; canlıda karakter silme (yıkıcı, yalnız sahte sunucuyla test edildi); karaktersiz hesap.
      **Tema:** dört temada da var. `neo`, `obsidian` ve üç temanın görselleri 2026-12-30 (Arayüz Tasarımcısı). Doğrulama: `cargo test -p hyunasf-app --lib` 689 test yeşil; önizleme 1280x720, 1024x600, 800x600 ve 2x
      (silme sorusu, boş yer, on iki harflik adlar, dört yükleme görseli), 0 uyarı; oyunun kendisi başsız, 1600x1080: üç temada seçme ve yükleme, `neo`da silme sorusunun açılması. **Doğrulanmadı (bu iki tema):**
      gerçek pencerede fare; canlıda silme. `obsidian`da yalnız "W" gibi en geniş harflerden oluşan on iki harflik ad kartının kenarına değer.
      **Açık:** karakter oluşturma ve krallık seçme ekranları.
- [x] **U22 Gardırop, istemci** (2026-12-31, Client Geliştirici): ayrıntı "Gardırop (U22)". Doğrulama: clippy sıfır uyarı; workspace testleri 3059 yeşil, 70 atlandı, 1 kırmızı (tema sözleşmesi: `neo` / `obsidian` `wardrobe` dosyaları yok); beş kural bozuldu, testler yakaladı;
      canlıda test hesabıyla, başsız (`modern`): pencere, kerpeten, kırma sorusu, kostüm olmayan ve takılı eşyanın reddi, `Esc` ve sağ tıkla bitirme; `classic` canlıda yalnız pencerenin açılışı; `neo` ekranı `modern`den ödünç alıyor; önizleme iki temada 1x ve 2x. **Doğrulanmadı:** kırma, kuşanma ve şablonlar gerçek sunucuyla (F4.42 yok, yalnız birim testte);
      gerçek pencerede fare ve sistem imlecinin gizlenmesi.
      **Kapandı:** F4.42 (sunucu) ve klasik envanterde `wardrobe-button` (ikisi de 2026-12-31).
      **Kesinleşen kurallar** (2026-12-31, Client Geliştirici): başka cinsiyetin kostümü için kırma sorusu açılmaz ("Başka cinsiyetin kostümü kırılamaz."). Doğrulama: clippy sıfır uyarı, workspace testleri 3089 yeşil; canlıda test hesabıyla, başsız (`modern`): kadın karakterde erkek
      kıyafeti reddedildi, iki cinsiyete uygun kıyafette soru açıldı (onaylanmadı); 20 şablonun sonuncusuna dört temada tekerlekle inilip tıklandı (test) ve önizlemede görüldü. **Doğrulanmadı:** 20 şablon gerçek sunucuyla, başka sınıfın kostümü canlıda, gerçek pencerede fare.
      **`neo` / `obsidian`** (2026-12-31, Arayüz Tasarımcısı): `wardrobe` dosyaları, kerpeten, envanter düğmesi, `question` ortalaması yazıldı; `wiki` 16 satırı kesmeden gösteriyor, değişmedi. Doğrulama: `cargo test -p hyunasf-app --lib` 711 yeşil (yukarıdaki 1 kırmızı kapandı);
      önizleme 1x, 1,5x, 2x, dolu ve boş; canlıda test hesabıyla, başsız: pencere, kerpeten, kostüm olmayan eşyanın reddi. **Doğrulanmadı:** dolu gardırop gerçek sunucuyla, gerçek pencerede fare, oyunda açılan kırma sorusu (metni yalnız önizlemede).

Paralel (tool-developer-nu0s):

- [x] **T1 `uiscript` dökümü** (2026-12-02; 2026-12-13'ten beri Rust): `hyunasf-tools uiscript-dump` -> `build/uiscript-dump/`
      (165 betikten 164'ü; rapor `_report.md`). Biçim ve bulgular: `docs/progress/agent-notes/ui-uiscript-dump.md`.
- [x] **T2 Klasik tema üretimi** (2026-12-02, tool-developer-nu0s). `hyunasf-tools classic-theme` (2026-12-13'ten beri Rust) 136
      ekranı + `common.css` dosyasını `build/classic-theme/` altına yazıyor (127 temiz, 9'unda eksik resim uyarısı);
      ad tablosu `tools/client-ui/classic-theme-names.json`; not `docs/progress/agent-notes/ui-classic-theme.md`
      (sayfa tabloları dahil), rapor `build/classic-theme/_report.md`. **Canlı temada üretilmiş dosyalar:**
      `src/client/app/themes/classic/common.css`, `inventory.ui`, `inventory.css`, `task-bar.*`, `character.*`, `item-question.*`, `item-count.*`, `question.*`, `popup.*`, `mini-map.*`, `area-map.*`, `special-inventory.*`, `quest-dialog.*`, `dragon-soul.*`, `dragon-soul-refine.*`, `shop.*`, `trade.*`, `whisper.*`, `storage.*`, `storage-password.*`, `storage-password-change.*`, `chest.*` (elle düzenlenmez; üretici yeniden
      çalıştırılıp kopyalanır). Diğer ekranlar, ekran mantıkları yazıldıkça alınır.
      **Karar (kullanıcı, 2026-12-02):** envanter, client'ın gerçekten açtığı genişletilmiş düzenden
      (`InventoryWindowEx.py`) üretilir; ad tablosunda `inventorywindowex` -> `inventory`. Sade düzen
      `inventorywindow` adıyla üretilmeye devam eder, kullanılmaz.
      **Biçimin henüz karşılayamadıkları** (rapordan; ilgili ekran taşınırken yapılacak): ortalı metin kutusu
      (`editline_centered`; düz `editline` artık `input`), animasyonlu resim (35), ölçer (17), ~~sürgü (14)~~ (2026-12-30, U18), kaydırma çubuğu (14), liste kutusu (5), yazı dış çizgisi
      (63), ipucunun parçaya göre konumu (orijinalde düğme ipucu kutusuz, düğmenin üstünde ortalı yazıdır; bizde
      imleçte kutulu), yazı tipi ailesi, resmi soldan / üstten kırpma, aralıklı ızgarada hücre başına zemin.

## Kimlik sözleşmesi

Kimlikler ekran mantığı ile temalar arasındaki sözleşmedir; klasik ve modern tema aynı kimlikleri kullanır. Ekran
mantığının kullandığı kimlikler anlamlı adlardır (`weapon`, `bag`), üretilen klasik temada betikteki ad bunlara
üreticinin yeniden adlandırma tablosuyla çevrilir; mantığın kullanmadığı parçalar betikteki adın tireli hâliyle kalır.

Envanter (`inventory`, kaynak `inventorywindowex`): `close`, `title`, `sort-button`; ekipman sayfası düğmeleri
`equipment-page-1..4` ve gösterdikleri parçalar `equipment-panel`, `costume-panel`, `buffi-panel` (`pendants-panel`
orijinalde de hiç gösterilmez, dördüncü düğmenin işi yoktur); `equipment` içinde `body` `head` `shoes` `wrist` `weapon`
`neck` `ear` `unique-1` `unique-2` `arrow` `shield` `belt` `pendant` `glove`; `bag-page-1..4`, `bag`, `item-tooltip`,
`money`, `cheque`, `dragon-soul-button`, `mall-button`, `special-inventory-button` (isteğe bağlı; klasikte ad
tablosunun ek parçası); kostüm `costume-body` `costume-hair` `costume-mount`
`costume-sash` `costume-weapon`; parıltı `shining-weapon-1..3` `shining-armor-1..2`; buffi `buffi-body` `buffi-head`
`buffi-weapon` `buffi-sash` `buffi-ring-1..3`. Bütün eşya slotları sözleşmededir (eksik olan tema reddedilir).
`buffi-*` yuvaları hep boştur (2026-12-30): hücreleri takılı ejderha taşlarınındır (bkz. "Ejderha taşı ve arındırma").

`sort-button` ipucu klasikte "Otomatik düzenle"dir (ad tablosunun `tooltip_texts` alanı): betikteki `ORGANIZE_ITEMS_BUTTON`
anahtarı Türkçe metin dosyasında İngilizcedir (2026-12-27).

Giriş ekranı (`login`, kaynak `loginwindow`, 2026-12-30), zorunlu: `account` ve `password` (metin kutuları), `login-button`, `notice` (yazı; sorun anlatırken `problem` sınıfı),
`channels` (liste), `saved-accounts` (liste). `channels` satır şablonu `button.channel`: yazılar `.name` `.state` `.delay`; satır sınıfları `open` `closed` (ikisi de yoksa daha bilinmiyor) ve
`chosen`. `saved-accounts` hep altı satırdır, şablonları `saved-account` (yazılar `.name` `.key`, düğmeler `.use-account` `.delete-account`) ve `free-place` (`.key`, düğme `.save-account`); `.key` ilk dört satırda
`F1`-`F4`, sonrasında boş. Temanın bırakabilecekleri: `cancel-button` (yalnız bağlanırken görünür), `exit-button`, `server-name`. Silme sorusu `question` ekranıdır.

Karakter seçme ekranı (`character-select`, kaynak `selectcharacterwindow`, 2026-12-30), zorunlu: `characters` (liste), `name`, `level`, `notice` (yazılar; `notice` söyleyecek sözü varken `told`, sorun anlatırken ayrıca
`problem` sınıfı alır), `start-button`, `delete-button`, `delete-panel` (yalnız silme sorulurken görünür), içinde `delete-code` (metin kutusu), `delete-accept`, `delete-cancel`. `characters` hep dört satırdır, şablonları
düğmedir: `button.character` (yazılar `.name` `.level` `.key`; satır sınıfı `race-0`..`race-8`: 0 / 4 savaşçı erkek / kadın, 5 / 1 ninja, 2 / 6 sura, 7 / 3 şaman, 8 lycan; portre bu sınıftan seçilir) ve `button.free-slot`
(`.key`); seçili satırda `chosen`. Temanın bırakabilecekleri: `character-preview` (`content: character-preview`; karakteri oyun çizer, parçanın yüksekliği 2,5 metredir, geniş tutulmalı ki kanat ve silah kesilmesin,
`pointer: none`), `details` (boş yerde gizlenir), yazılar `job` `guild` `play-time` `empire` (`empire-1..3` sınıfı) `delete-question`, dört değerin yazısı `vitality` `intelligence` `strength` `dexterity` ve göstergesi
`...-gauge` (`fill-axis`; 90'da dolar), `exit-button` (giriş ekranına döner).

Yükleme ekranı (`loading`, kaynak `loadingwindow`, 2026-12-30), zorunlu: `progress` (`fill-axis`). Temanın bırakabilecekleri: `background` (`picture-1`..`picture-4` sınıflarından birini alır), yazılar `percent`
`character-name` `map-name` (boş olabilir) `status`.

Fısıltı penceresi (`whisper`, kaynak `whisperdialog`, 2026-12-28), zorunlu: `whisper-window` (en ve boy yazılmaz ya da `auto`: mantık
verir), `partner-name` (yazı), `address-input` (metin kutusu), `whisper-lines` (liste; satır şablonu `line`, `text-wrap: wrap`; satır rengini
mantık verir), `whisper-input`, `whisper-send`, `close-button`. Temanın bırakabilecekleri: `address-accept`, `minimize-button`,
`game-master-mark`, `whisper-grip` (`drag: part`), `whisper-scroll-bar` ve `-handle` `-up` `-down`. Mantığın köke verdiği sınıflar: `unaddressed`
(ad soruluyor), `game-master`.

Takas (`trade`, kaynak `exchangedialog_new`, klasikte üretilmiş, 2026-12-28), zorunlu: `own-items` ve `partner-items` (4 x 3 hücre), `own-gold` `own-cheque`
`own-gem` ve `partner-gold` `partner-cheque` `partner-gem` (yazılar), `own-accept-light` ve `partner-accept-light` (kabul edilince `:selected`),
`own-gold-button` `own-cheque-button` `own-gem-button`, `accept-button` (kabul edince `:disabled`). İsteğe bağlı: `title` (mantık "Ad (seviye) ile
ticaret" yazar), `close`, `item-tooltip` (eşya ipucunun sınıfları). `target` içinde isteğe bağlı `trade-button` (yalnız başka bir oyuncu seçiliyken görünür).

Depo (`storage`, 2026-12-29; aynı ekran depo ve market için iki kez açılır), zorunlu: `items` (5 x 9 hücre), `page-1..3`, `change-password-button`. Mantık olmayan
sayfaların düğmelerini, markette şifre düğmesini gizler. İsteğe bağlı: kök `storage-window` (markette `mall` sınıfını alır; iki pencere üst üste
binmesin diye tema onu yana kaydırır), `title` (mantık yazar), `close`, `close-button` (ikinci kapatma düğmesi), `item-tooltip`.

Sandık (`chest`, 2026-12-30), zorunlu: `contents` (15 x 5 hücre), `amount-slider` (tür `slider`; ilk alt parçası tutamak), `open-button`, `open-label` (yazısını mantık
verir: "4 adet aç"), `previous-page-button`, `next-page-button`. Tek sayfada mantık son ikisini ve `page-number-box`ı gizler. İsteğe bağlı: `chest-item` (tür `slot`; sandık ve
adedi), `page-number-box` ve içindeki `page-number`, kök `chest` (birden çok sayfada `several-pages` sınıfını alır; özgünde düğmenin resmi o zaman değişir), eşya ipucu, `close`.

Şifre sorusu (`storage-password`), zorunlu: `password` (metin kutusu), `accept`, `cancel`; isteğe bağlı `title`, `description` (mantık yazar), `close`. Şifre
değiştirme (`storage-password-change`), zorunlu: `old-password` `new-password` `new-password-again` (metin kutuları), `accept`, `cancel`; isteğe bağlı `close`.
`Tab` kutuları dosyadaki sırayla dolaşır.

Parti (`party`, elle yazılmış, 2026-12-28), zorunlu: `party-members` (liste) ve `leave-button`. İsteğe bağlı: `leave-text` (mantık ayrılma / "Grubu
sil" yazar), `menu-button` ile `party-menu` (menüyü hep gösteren tema ikisini de bırakır), `share-by-level-button` ve `share-equally-button`
(kullanılan `:selected`). `leave-button` liderde `break-up` sınıfını alır. Satır şablonu `member`; içindeki sınıflar:
* `role` ve `card` (düğme), `name` (yazı), `health-board` içinde `health` (canın payı kadar dolar; can bilinmezse kutu gizli);
* bonus resimleri `experience` `attack` `hit-points` `support` `spell-points` `attack-speed` `defense`, her birinin içinde `<ad>-text` ipucu;
* `orders` kutusu (kapalıyken gizli) ve düğmeleri `give-attacker` `give-haste` `give-tanker` `give-buffer` `give-skill-master`
  `give-defender` `take-role` `call` `expel`.

Satırın aldığı sınıflar: `role-normal` `role-leader` `role-attacker` `role-tanker` `role-buffer` `role-skill-master` `role-haste` `role-defender`; `away` (bu
çekirdekte değil), `open` (emirleri açık), `no-attacker` ... `no-defender` (o rolün yeri dolu; düğmesi soluk gösterilir). Parçaları gizleyen
mantıktır, tema bunun için kural yazmaz. `target` içinde isteğe bağlı: `party-invite-button`, `party-request-button`, `party-leave-button`, `party-expel-button`.

Mektuplar (`whisper-letters`, 2026-12-28), zorunlu: `whisper-letters` (liste; satır şablonu `letter` sınıflı `button`, içinde `name` yazısı). Satır
sınıfları: `unread`, `blink` (yarım saniyede bir), `game-master`. Düğmenin içindeki parçalar `pointer: none` olur, düğmenin kendisi olmaz.
Öteki ekranlarda isteğe bağlı: `chat` içinde `chat-whisper` (ipucu `@CHAT_SEND_MEMO`), `target` içinde `whisper-button` (`@TARGET_BUTTON_WHISPER`).

Dükkân (`shop`, kaynak `shopdialog`, klasikte üretilmiş, 2026-12-27): `items` (5 x 8 hücre), `buy-button`, `sell-button`
(orijinalde basılı kalan düğmeler; seçili olan `:selected`), `close`, `title`, `item-tooltip` (eşya ipucunun sınıfları).
Klasikte betiğin öbür kiplerinin parçaları da dosyadadır ama gizlidir (`display: none`), mantık onları kullanmaz:
`close-button` (oyuncunun kendi pazarı), `middle-tab1..2`, `small-tab1..3` (sekmeli dükkân).

Özel envanter (`special-inventory`, kaynak `custominventorywindow`, klasikte üretilmiş): `bag` (5 x 9 hücre), sayfa
düğmeleri `page-1..4`, kategori düğmeleri `category-books` `category-stones` `category-upgrade-items`
`category-chests` `category-changers`; bunlar sözleşmededir. İsteğe bağlı: `category-costumes` ve `collect-button`. Seçili sayfa ve kategori `:selected` olur. İpucu parçası
`item-tooltip` (eşya ipucunun sınıfları). Envanterdeki `special-inventory-button` (isteğe bağlı) bu pencereyi
açıp kapatır (2026-12-18'e kadar `mall-button` açıyordu; o 2026-12-29'dan beri nesne market deposunu açar).

Dükkân (`shop`, kaynak `shopdialog`): kök `shop`, `title`, `close`, `items` (5 x 8 hücre), `buy-button` ve `sell-button` (açık kip
`:selected`), `item-tooltip` (eşya ipucunun sınıfları).

Ejderha taşı (`dragon-soul`, kaynak `dragonsoulwindow`): tür düğmeleri `kind-1..6`, sınıf düğmeleri `grade-1..6`, `bag`
(8 x 4 hücre), yuvalar `stone-1..6`, deste düğmeleri `deck-1..2`, `activate-button` zorunlu; açık olan tür, sınıf ve
deste ile çalışan destede `activate-button` `:selected` olur. İsteğe bağlı: `kind-title` (yazı), `close`,
`item-tooltip` (eşya ipucunun sınıfları). `bag` için `item-dim` ve `item-mark` verilmelidir.

Arındırma (`dragon-soul-refine`, kaynak `dragonsoulrefinewindow`): `grade-mode` `step-mode` `strength-mode` (seçili olan
`:selected`), `materials` (5 x 3 hücre; `cell-lock` ve `item-dim`), `result` (tek hücre), `fee` (yazı), `refine-button`
zorunlu; `automatic-button` (çalışırken `:selected`), `close`, `item-tooltip` isteğe bağlı.

Dükkân (`shop`, kaynak `shopdialog`; `modern`de elle yazılmış): `items` (5 x 8 hücre), `buy-button`, `sell-button` (açık olan kip `:selected`)
zorunlu; `title`, `close`, `item-tooltip` (eşya ipucunun sınıfları) isteğe bağlı.

Wiki (`wiki`, elle yazılmış): liste `shortcut-list`, satır şablonu `shortcut` (`keys` ve `action-text` sınıflı iki yazı)
zorunlu; başlık "Kısayol Tuşları" temanın kendi yazısıdır. İsteğe bağlı: `close`, `shortcut-scroll-bar` ve `-handle` `-up`
`-down`. Envanterdeki `wiki-button` (isteğe bağlı) bu pencereyi açıp kapatır; temada yoksa pencere açılamaz (tuşu yok).

Mini harita (`mini-map`): `open-window`, `close-window`, `map-picture` (haritanın çizildiği parça,
`content: mini-map`), `scale-up-button`, `scale-down-button`, `mini-map-hide-button`, `mini-map-show-button`
zorunlu; `position-info`, `fps-info` isteğe bağlı.

Sohbet (`chat`, elle yazılmış): listeler `recent-lines` (kapalıyken görünen son satırlar) ve `chat-lines` (bütün
satırlar), ikisinde de satır şablonu `line`; `typing-panel` (yalnız yazarken görünür), `chat-input` (metin kutusu),
`chat-mode` (düğme), `chat-mode-name` (yazı) zorunlu. İsteğe bağlı: `chat-send`, `chat-grip` (`drag: part`),
`chat-scroll-bar` ve `-handle` `-up` `-down`. `chat-lines`ın boyunu mantık verir. Kök parça bütün yüzeyi kaplıyorsa
`pointer: none` olmalıdır.

Fare düğmeleri (`mouse-buttons`, elle yazılmış): `left-mouse-button`, `right-mouse-button`; seçenek kutuları
`left-choices`, `right-choices` (mantık gizler / gösterir); seçenekler `left-move-and-attack` `left-automatic-attack`
`left-camera` `right-move-and-attack` `right-camera`; hepsi zorunlu. İsteğe bağlı: düğmelerin ipuçları
`left-mouse-tooltip`, `right-mouse-tooltip`. Mantık iki düğmeye seçili işin adını sınıf olarak verir (`move-and-attack`,
`automatic-attack`, `camera`); seçili seçenek `:selected` olur.

Hedef tahtası (`target`, elle yazılmış): kök `target-board` (can bilinince `with-health` sınıfı), `name`,
`close-button` zorunlu; `hp-gauge-board`, `hp-gauge`, `hp-percent`, `hp-amount`, `emotion-allow-button`, `element-icons`, `element-icon-1..6` ve
içlerindeki `element-tooltip-1..6` (tür `tooltip`, metnini mantık yazar) isteğe bağlı.
Mantık görünen her `element-icon-N` parçasına bir element sınıfı verir (`electricity` `fire` `ice` `wind` `earth` `darkness`). Görev çubuğunda
isteğe bağlı tecrübe göstergeleri: `exp-gauge-01` ... `exp-gauge-04`.

**Para paneli (kullanıcı tasarımı, 2026-12-02).** Yang ve won envanterin içinde değil, ekranın sağ altında ayrı bir
panelde gösterilir (`money` ekranı: `src/client/app/themes/classic/money.ui` + `.css`, **elle yazılmış**, üretici dokunmaz;
mantık `game/screens/money_screen.rs`). Won kendi ikonuyla (`game/windows/cheque_icon.sub`) solda, yang
(`money_icon.sub`) sağında; kutular 999.999 won ve 999.999.999.999 yang sığacak genişlikte, sayılar üçer basamak
noktayla ayrılır. Panel envanterle birlikte açılır ve kapanır, `Fixture` rolündedir. Envanter kendi para / çek
kutularını gizler (`money-icon`, `money-slot`, `cheque-icon`, `cheque-slot`; orijinal de gizler,
`uiinventory.py:398-405`). Orijinaldeki birleşik para çubuğu (`expandedmoneytaskbar`, mücevher dahil) kullanılmaz.
Kimlikler: `money`, `cheque`. Won miktarı `POINT_CHEQUE` (145) ile gelir.

Görev çubuğu (`task-bar`, kaynak `taskbar`, üretilmiş): slot parçaları `quick-slot-1` `quick-slot-2` (dörder hücre),
`quick-page-up-button` `quick-page-down-button`, `quick-page-number` (yazısı sayfa numarası, sınıfı `page-1`..`page-4`),
`character-button`, `inventory-button`; bunlar sözleşmededir. **Üst kutusundan taşan parça tıklanamaz** (`ScreenView::hit_test`; kökün
kutusu sayılmaz): çubuğun yanına konan düğme gövdenin değil kökün çocuğu olmalıdır (modernde 2026-12-27'ye kadar bu yüzden
tıklanmıyordu; her temanın gösterdiği düğme bir testle denetlenir). Temanın bırakabilecekleri: göstergeler `hp-gauge`
`sp-gauge` (doluluk payını mantık verir), hep gizli tutulanlar `rampage-gauge` `rampage-gauge2`
`hp-recovery-gauge-bar` `sp-recovery-gauge-bar` `exp-gauge-01..04`. İpucu parçası kökte `item-tooltip` (eşya ipucunun
sınıfları). Klasik temada ad tablosunun `state_rules` girdileri: tuş resimleri `slot-1..8` fareyi tutmaz, sayfa
numarasının resmi, `antiexp-button` gizli, göstergeler `image-fit: tile`.

Karakter penceresi (`character`, kaynak `characterwindow`, üretilmiş): sayfa düğmeleri `page-button-1..4` ve sayfaları
`status-page` `skill-page` `emotion-page` `quest-page`; yazılar `character-name` `level` `experience`
`remaining-experience` `hit-points` `spell-points` `attack` `defence` `magic-attack` `magic-defence` `moving-speed`
`attack-speed` `casting-speed` `evade-rate` `stat-points`; statüler `vitality` `intelligence` `strength` `dexterity` ve
düğmeleri `…-plus`; `face`; duygu ızgaraları `solo-emotion-slot` `dual-emotion-slot` (ipuçları için sayfada bir
`tooltip` parçası: `emotion-tooltip`). Bunlar sözleşmededir. Görev sayfası (hepsi bırakılabilir; liste yoksa sayfa
temanın çizdiğini gösterir): liste `quest-list`, satır şablonları `category` (`title` yazısı) ve `quest` (`title`
`counter` `clock` yazıları), kaydırma çubuğu `quest-scroll-bar` `quest-scroll-bar-handle` `quest-scroll-bar-up`
`quest-scroll-bar-down`; satır sınıfları "Görev sayfası (U8d-2)" bölümünde. Temanın bırakabilecekleri: sayfa başına `page-tab-1..4` ve
`status-title-bar` `skill-title-bar` `emotion-title-bar` `quest-title-bar` (sayfasıyla görünür), ek kapatma düğmeleri
`skill-close` `emotion-close` `quest-close`, `guild-name` `guild-name-slot` `character-name-slot`, `stat-points-label`,
`…-minus` düğmeleri. Sınıflar: `face` üzerinde ırk (`warrior-male` ... `wolfman-male`), `character-name-slot` üzerinde
`without-guild`.

Görev penceresi (`quest-dialog`, kaynak `questdialog`, klasikte üretilmiş): liste `dialogue` (satır şablonları `line`
ve `choice`; `choice` içinde `title` yazısı), düğmeler `next` `done` `cancel`, metin kutusu `answer-input`; bunlar
sözleşmededir. Temanın bırakabilecekleri: `answer-input-slot`, kaydırma çubuğu `dialogue-scroll-bar`
`dialogue-scroll-bar-handle` `dialogue-scroll-bar-up` `dialogue-scroll-bar-down`. Satır sınıfı: `centered`.

Beceri sayfası (aynı ekranda, sözleşmede): satır başına üç kademe slotu `skill-1..6-normal` / `-master` /
`-grand-master` ve puan düğmesi `skill-1..6-raise`; `support-skills` (6 x 2 hücre), `skill-points`, grup düğmeleri
`skill-group-button-1..2` ve adları `skill-group-name-1..2`, seçilmiş grubun adı `skill-group-name`. Temanın
bırakabilecekleri (hep gizli): `skill-group-button-3`, `buffi-skill-page`, `party-bonus-page`,
`support-skill-point-value`. İpucu parçası sayfanın içinde bir `tooltip` (sınıflar `title` `description` `condition`
`normal` `positive` `disabled`). Klasik temada `+` düğmeleri ve ipucu ad tablosunun `additional_parts`, yerleri `state_rules` girdisidir.

Adet penceresi (`item-count`, kaynak `picketcdialog`, üretilmiş): `count` (metin kutusu), `count-limit`, `accept`,
`cancel`; başlık `title` (sözleşmede değil). Evet / hayır sorusu (`question`, kaynak `questiondialog`, üretilmiş,
`"centered": true`): `message`, `accept`, `cancel`.

Soru / bilgi pencereleri (`item-question`, kaynak `questiondialogitem`; `popup`, kaynak `popupdialog`; ikisi de
üretilmiş, ad tablosunda `"centered": true`): `message`, `accept`, `destroy` (yalnız `item-question`), `cancel`
(yalnız `item-question`). Kök kimlikleri betikteki gibi kaldı (`question-dialog`, `popup-dialog`); mantık kullanmaz.

Sunucu sınırları panelin taşıyabildiğinden küçüktür: `GOLD_MAX` = 2.000.000.000, `CHEQUE_MAX` = 1.000
(`shared/protocol/src/generated/constants.rs`). Sınırları büyütmek ayrı bir sunucu işidir (karar bekliyor).

Gardırop (`wardrobe`, U22; klasikte de elle yazılmış). Zorunlu: `category-body` `category-hair` `category-weapon` `category-sash` `category-mount` `category-pet` (düğme, açık olan `:selected`); aynı altı adla `look-*`
(tek hücreli `slot`; silah 3, zırh 2 hücre yüksek olabilir); `looks` (`slots`, **10 sütun x 6 satır**; `item-mark` kuşanılan, `item-dim` karakterin giyemediği); `previous-page-button`, `next-page-button` (tek sayfada gizlenir);
`break-button` (kırma kipinde `:selected`; stilinde `pointer-image` ve `pointer-hotspot` verilmelidir); `presets` (`list`, satır şablonu `button.preset { text.title  button.delete }`; kuşanılan şablonun satırı `shown` sınıfını alır);
`preset-name` (`input`, 16 harf); `save-preset-button`. Tema bırakabilir: `page-number`, `look-count`, `take-all-off-button`, `empty-text` (gösterilecek bir şey yokken; satır kaydırmalı), `break-hint` (yalnız kırma kipinde), `preset-scroll-bar`
ve `-handle` / `-up` / `-down`, `close`, `title`, `item-tooltip` (sınıflar `title` `normal` `positive` `negative` `description`). Pencere solda açılmalıdır: envanterler açıkta kalmalı. Envanterde isteğe bağlı `wardrobe-button`.
