# Arazi okuyucuları: client kaynağından çıkan tuhaflıklar (hyunasf-70 bulguları, 2026-11-29)

Not: aşağıdakiler başka bir oturumun client kaynağından çıkardığı bulgular; kullanmadan önce client kaynağında (PRTerrainLib, GameLib/MapOutdoor*, Property*, EterLib/TextFileLoader) doğrula ve doğrulananları `docs/client/formats.md`'ye taşı.

1. **water.wtr:** başlık u16 magic 5426, u16 w=128, u16 h=128, u8 katman sayısı, sonra 128*128 bayt, sonra katman başına i32 yükseklik (ya da u16, alternatif boyut). u16 durumunda client sonradan long olarak yeniden memcpy yapıyor (client hatası). Su z = yükseklik * HeightScale. `MapOutdoor::GetWaterHeight` yerel konumu CELLSCALE(200) yerine WATERMAP_XSIZE(128)'e bölüyor (client hatası). Katman indeksi 0xFF = su yok.
2. **areadata dönüşü** `y#p#r` atoi ile (tam derece); yaw `substr(0,s-1)` kullanıyor ('#' öncesi karakteri atıyor); ikinci '#' yoksa roll = atoi(bütün metin). Yükseklik sapması 5. token, portal id'leri 6. token ve sonrası (en fazla 8, u8).
3. **setting.txt TextureSet:** client `find_first_of("textureset")==0` testi yapıyor; adı t/e/x/u/r/s harflerinden biriyle başlayan her ad olduğu gibi kullanılıyor, aksi halde `textureset\` öne ekleniyor. Ortam: önce `<harita>\<env>`, sonra `d:/ymir work/environment/<env>`; boşsa harita adının son 2 karakteri + `.msenv`. `mapproperty.txt` ParentMapName taşıyabilir (kopya harita üst haritanın veri dizinini kullanır).
4. **MemoryTextFileLoader::Bind:** >=0x80 bayt bir sonraki baytı yutuyor (DBCS), satır sonu dahil. CTextFileLoader: değeri olmayan anahtar grubu bitiriyor (süslü parantez içinde tüm yükleme başarısız).
5. **Yükseklik:** raw 131x131, vertex(x,y) = raw[(y+1)*131 + x+1]. `CTerrain::GetHeight` üçgen interpolasyonu yapıyor (xdist<=ydist sol üçgen). Attr = yerel/100. MapOutdoor |y| alıyor. `isAttrOn` flag>=16 için yüksek nibble'ları karşılaştırıyor.
6. **Splat alfa,** doku i için: tile==i ise 0xFF, ya da tile>i ve 8 komşudan biri ==i ise 0xFF.
7. **Property YPRT:** fourcc `YPRT`, `\r\n`, CRC satırı (atoi), sonra anahtar/değer satırları.

## Çakışma durumu (23:44)
`formats/terrain/` iki oturum tarafından dönüşümlü yazıldı: (1) `TokenDocument` + `dimensions.rs` + `group_text.rs` + `area_ambience/area_property/map_property.rs`, (2) `mod.rs` + `token_text.rs` (`KeyedTokenFile`/`TokenGroup`) + `height_map.rs` + `tile_map.rs`. Tek bir tasarım seçilip diğeri silinmeli. Sahiplik: yalnızca tek bir oturum yazsın; yazmadan önce `docs/progress/agent-notes/terrain-formats.md` sonuna "ŞU AN YAZIYORUM: <tarih>" satırı ekle.
