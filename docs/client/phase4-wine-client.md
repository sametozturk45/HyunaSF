# Faz 4 / F4.0 — Wine ile Windows client

## Sonuç

* **Client Wine altında açılıyor.** `wine-10.0-20260425 (CachyOS)`, ayrı prefix `~/.local/share/hyunasf/wineprefix`, `WINEDLLOVERRIDES=mscoree,mshtml=` (Mono/Gecko gerekmiyor). Sanal ekranda (Xvfb) 90 sn çalıştırıldı: Direct3D (wined3d, OpenGL/llvmpipe) başlıyor, `python27.dll` kütüphaneleri ve efektler yükleniyor, paketler (`pack/*.nid/.nidx`) client'ın kendi anahtarlarıyla okunuyor. `syserr.txt`'de yalnızca iki eksik efekt dosyası (`buff_item15_flower.mse`, `gm.mse`) çıktı, bunlar sunucu ile ilgisiz.
* Başlatma betiği: `tools/wine-client.sh` (`--headless` 60 sn duman testi). Gerçek ekranda DXVK (sistemde `dxvk-mingw-git` var) daha iyi performans verebilir; ilk bağlantı için gerekli değil.
* Pack açma aracı da Wine'da çalışıyor: `PackMakerLite.exe --nolog -u root` (kopya üzerinde, `/tmp`), client dizinini bozmaz.

## Sunucu adresi

Client'ın içindeki `root.nid` paketindeki `serverinfo.py` sabit adres kullanıyordu:

```python
SERVER_IP = "<original public address>" # live   (ENABLE_TEST_SERVER = True ise bir yerel ağ adresi)
SRV1 = { "auth": 30001, "channels": {1: 30003, 2: 30013, 3: 30023, 4: 30033, 5: 30043, 6: 30053} }
```

**Karar (kullanıcı):** client artık bizim docker ortamına bağlanır. Compose portları ana makineye yayınladığı için adres `127.0.0.1`. Client'ın `root` paketi yeniden üretildi (`SERVER_IP = "127.0.0.1"`):

```bash
tools/set-client-server-ip.sh 127.0.0.1     # ya da başka bir adres
tools/set-client-server-ip.sh --restore     # orijinal paketi geri koyar
```

* Betik, client'ın kendi pack aracını (`PackMakerLite.exe`, Wine'da) kullanır; her seferinde orijinal yedekten (`pack/root.nid.hyunasf-orig`, `root.nidx.hyunasf-orig`) başlar, değişiklikler üst üste binmez.
* Doğrulama: yeniden paketlenen `root` açıldığında yine 161 dosya var, **yalnız `serverinfo.py` farklı**; client değiştirilmiş paketle yine açılıyor (`syserr.txt` öncekiyle aynı, yalnız iki eksik efekt).
* Kanal 1 portu (30003) compose ile aynı. **Uyumsuzluk:** client kanal 2 için 30013 bekliyor, compose kanal 2 için 30201 yayınlıyor. Şimdilik yalnız kanal 1 kullanılacak; kanal 2 açılırken ya compose portları 30013'e ya da `serverinfo.py` kanal listesi compose'a uydurulacak.
* Auth ve kanallar için docker portları ana makinede: auth `30001`, kanal 1 çekirdek 1 `30003`.

## F2.4e (pack anahtarları) için not

Client paketleri kendi içinde çözüyor (`pack/Index` + exe), yani **client tarafında** anahtar sorunu yok. F2.4e yalnızca sunucunun client'a göndermesi gereken pack anahtar paketi (`ClientPackageCryptInfo`) ile ilgili; F4.2'de ilgili `GC` paketi okunurken netleşecek.

## Bilinen uyarılar

* Başlangıçta `ole`/`win32k`/`hid` hataları Wine'ın tipik gürültüsüdür, client'ı etkilemiyor.
* `CShield.dll` client dizininde ama sunucuda `ENABLE_CSHIELD` kapalı; client'ın CShield'i yoklayıp yoklamadığı F4.2'de login sırasında görülecek.

## Eksik ortam dosyası ve çökme (`tools/install-client-fix-pack.sh`)

İlk oyuna giriş denemesinde client harita yüklendikten hemen sonra çöktü (Wine logu: `EXCEPTION_ACCESS_VIOLATION`, `CMapOutdoor::SkyUtil`). Sebep sunucu değil: başkent haritaları (`metin2_map_a1`, `b1`, `c1`) `setting.txt` içinde ortam olarak `cerapus4.msenv` istiyor, ama client'ın 31 paketinin hiçbirinde bu dosya yok. Ortam verisi boş kalınca `SkyUtil` boş işaretçiye erişiyor (`SelectViewDistanceNum ... mc_pcurEnvironmentData is NULL` uyarısı da bunun belirtisi).

Çözüm: `hyunasf_fix` adlı küçük bir paket, içinde `cerapus.msenv`'in kopyası `cerapus4.msenv` adıyla; `pack/Index` sonuna eklenir. Orijinal paketlere dokunulmaz; geri almak için `tools/install-client-fix-pack.sh --restore` (orijinal indeks `Index.hyunasf-orig` olarak saklanır).

2026-12-01: kopyanın gökyüzü kutusu değiştirildi. `cerapus.msenv`'in istediği `Epic Sunset B_*.dds` resimleri de hiçbir pakette yok (gökyüzü düz mavi kalıyordu); kopya artık `CapeDragonHead_*.dds` mavi bulutlu gökyüzü resimlerini ve küp ölçeği kullanıyor, ışık ve sis aynı. Paket dosyaları artık tek adımda (kopyala + yeniden adlandır) yerine konur, yani client açıkken de kurulabilir; açık client yeni paketi bir sonraki açılışta görür.

Çökme analizi için kullanılan yöntem: `WINEDEBUG=err+all,+seh tools/wine-client.sh 2>&1 | tee /tmp/wine-client.log`, ilk `code=c0000005` satırındaki adres `objdump -d` ile çözülüp client kaynağındaki fonksiyonla eşleştirildi.

## Performans: DXVK

Oyunda takılma görüldü. Sunucu boştaydı (CPU %0); `Nidavelir2.exe` ise ~%200 CPU kullanıyordu: Wine'ın kendi Direct3D'si (`wined3d`, OpenGL üzerinden) bu eski D3D9 client için yavaş. Çözüm: sistemde kurulu `dxvk-mingw-git` ile Direct3D→Vulkan çevirisi: `WINEPREFIX=~/.local/share/hyunasf/wineprefix setup_dxvk install` (yalnızca projenin ayrı prefix'ine; `~/.wine`'a dokunmaz). Geri almak için aynı komut `uninstall` ile. Gerekli paketler: `dxvk-mingw-git`, `vulkan-radeon`, `lib32-vulkan-radeon`.

### GM işareti dosyası (`hyunasf_fix` paketine eklendi)

GM karakterin başında görünen işaret `locale/common/effect/gm.mse` dosyasından yüklenir (client logu: `RegisterEffect(eEftType=27 ... locale/common/effect/gm.mse) Error`). Bu dosya hiçbir pakette yok; yalnızca `locale/<dil>/effect/gm.mse` var. Düzeltme paketi `gm.mse` ve dokusu `ymirred.tga`'yı İngilizce klasörden `locale/common/effect/` altına kopyalar. Sunucu tarafında işareti tetikleyen `AFF_YMIR` etki bayrağı F4.7'de eklendi; client'ta `IsGameMaster()` de aynı bayrağa bakar.

## Harita paketi (`hyunasf_maps`, 2026-12-02)

`tools/install-client-map-pack.sh` haritaların `areadata.txt` dosyalarını, **modeli ya da ağaç dosyası hiçbir pakette
olmayan yerleşimler çıkarılmış** hâlleriyle `hyunasf_maps` paketine koyar; paket `pack/Index`'in başında listelenir,
orijinal dosyaların önüne geçer. `--restore` paketi ve Index satırını kaldırır.

* **Neden:** haritalar, modelleri client'a hiç konmamış süs paketlerinin nesnelerini yerleştiriyor (çim / çiçek
  ağaçları, `dl2_city` şehir süsleri, balıklar, taşlar...). Hiçbir client bunları çizemez; Rust client her biri için
  uyarı yazıyordu (c1'de 54). Kullanıcı kararı (2026-12-02): yerleşimler haritalardan temizlensin.
* **Kapsam (ilk kurulum):** 2099 `areadata.txt` dosyasından 155'i değişti (29 harita), 4478 yerleşim çıkarıldı, 99
  farklı eksik dosya; en çok a1 / b1 / c1 (1094 / 1512 / 1467). Tam döküm: `build/tmp/hyunasf_maps-report.txt`.
* **Kural:** bir yerleşim ancak numarasını (CRC) taşıyan özellik dosyalarının **hiçbiri** var olan bir dosyayı
  göstermiyorsa çıkarılır (aynı numarayı taşıyan çift özellik dosyaları var; orijinal client'ın hangisini seçtiği
  iç sırasına bağlı). Yani bugün çizilen hiçbir şey kaybolmaz. Efekt ve ses yerleşimlerine dokunulmaz.
* **Biçim:** çıkarılan nesnenin `Start ObjectNNN` .. `End Object` bloğu silinir; kalan nesnelerin numaraları ve
  `ObjectCount` satırı aynen kalır (client eksik numaraları atlar).
* **Araç:** `hyunasf-tools pack strip-missing-objects -o <klasör> --except-pack hyunasf_maps` (mantık
  `tools/hyunasf-tools/src/client_assets/missing_objects.rs`); betik her seferinde orijinal paketlerden okur, yani
  yinelenebilir. Paketlere yeni harita / model eklenince betik yeniden çalıştırılır.
* **Yerleşim silerek çözülmeyenler (aynı gün ayrıca çözüldü):**
  * Aynı numarayı taşıyan çift özellik dosyaları (`tree/shye/grass/plant_bush*.prt` ile `plants/plant_bush*.prt`):
    Rust client artık dosyası var olan kopyayı seçer (`PropertyCatalog::insert_checked`; orijinalde seçim hash
    tablosunun sırasına bağlıdır).
  * Eksik resimler `hyunasf_fix` paketine eklendi (`tools/install-client-fix-pack.sh`, `missing_pictures`):
    `tree/shye/grass/plant_grass{,2,3}.dds` (`tree/plants` içindeki aynı adlı resimlerin kopyası; `shye/grass`
    o klasörün kopyasıdır), **yerine koyma (tahmin):** `plant_grass_bush1.dds` <- `plant_grass_bush2.dds`,
    arazi dokusu `texturi_vlad/aerial_beach_4k.dds` <- `terrainmaps/b/beach/beach sand 01.dds`.
  * Client'ın ırk listesinde (`npclist.txt`) olmayan ırk (20025, adı "."): uyarı değil, terminalde bir kez
    `bilgi:` satırı; orijinal client da hiçbir şey göstermez.
* **Sonuç:** c1'de pencere kipinde 12 -> 0 uyarı. Pencere kipi artık her yeni uyarıyı terminale / günlüğe de yazar
  (`uyarı: ...`; menüden açılınca `/tmp/hyunasf-rust-client.log`).

## Arayüz paketi (`hyunasf_ui`)

`tools/install-client-ui-pack.sh` client'ın bazı script'lerini (`tools/client-ui/*.py`) `hyunasf_ui` paketiyle değiştirir; paket `pack/Index`'in başında listelenir, bu yüzden `root.nid` içindeki orijinalin önüne geçer. Şimdilik: `uirestart.py` (ölüm penceresi, geri sayımlı düğmeler). `--restore` paketi ve Index satırını kaldırır (orijinal Index `Index.hyunasf-orig` olarak da saklıdır).

Pakette betik ve metin dışında **doku** da var (2026-12-27): `ymir work/npc/blacksmith/blacksmith avarforge3d.com.dds`, demircinin tenindeki boyalı ocak ışığı temizlenmiş dokusu; `yw_npc` içindeki kopyanın yerine okunur (gerekçe: `game.md` "Demirci"). `tools/client-ui/pack/ymir work/...` düzeni pakette `d:/ymir work/...` yolu olur. Paketi yenileme ve denetleme adımları: `docs/setup/tools.md` "`hyunasf_ui` paketini yenilemek".

## Türkçe dil ayarı (`loca.cfg` = `1254 tr`)

Client'ın dili `loca.cfg` ile seçilir (`1252 en` → `1254 tr`). Türkçe seçilince client başlarken **kapanıyordu**: `syserr.txt` → `'module' object has no attribute 'PARTY_LEADERSHIP'`. Neden: `locale/tr/locale_game.txt` (ve `locale_interface.txt`) İngilizce dosyadaki bazı metinleri (33 + 2 anahtar) içermiyor, script'ler ise onları istiyor.

Çözüm: `hyunasf_ui` paketine `locale/tr/locale_game_ex.txt` ve `locale_interface_ex.txt` eklendi (client bu `_ex` dosyalarını ana dosyadan sonra yükler); eksik anahtarlar İngilizce değerleriyle dolduruldu, mevcut Türkçe metinlere dokunulmadı. Kaynak: `tools/client-ui/pack/locale/tr/`; kurulum `tools/install-client-ui-pack.sh` (paket düzeni `tools/client-ui/pack/` altında, pakete olduğu gibi girer). Başka bir dile geçilirse aynı fark (o dil ↔ `en`) çıkarılıp ilgili `locale/<dil>/*_ex.txt` yazılarak aynı yöntem uygulanır.
Not: `locale_string.txt` (sunucunun `[LS;n]` satırları) ve `locale_quest.txt` Türkçede birkaç yüz satır eksik; bunlar başlangıçta kapanmaya yol açmaz, eksik satırlar oyunda boş/ham görünebilir.
