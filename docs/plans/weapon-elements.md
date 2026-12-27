# Silaha element basma

Durum: **karar verildi, başlanmadı.** Kullanıcı, 2026-12-27: yapılacak, element sisteminden (F4.28) ayrı bir iş olarak.
Başvuru: Owsap v6.2.6 `__REFINE_ELEMENT_SYSTEM__` (sunucuda `char_item.cpp` `RefineElement*`, `item.cpp` `*RefineElement`,
`common/length.h` `ERefineElementMisc`; client'ta `uiscript/refineelementchange.py`).

## Oyuncu ne görür

+7 ve üstü silaha bir element basılır, en çok üç kademe. Her kademe rastgele element gücü ve saldırı değeri ekler. Element
gücü F4.28'deki hesaba girer: silah, o elementteki canavara daha sert vurur.

| İşlem | Eşya | Ücret (yang) | Sonuç |
|---|---|---|---|
| Yükseltme | 56002..56007 (element başına bir) | 3.000.000 | Bir kademe artar: element gücü +1..8, saldırı değeri +2..12; ilk basıştan sonra yalnız aynı element |
| Düşürme | 56008 | 10.000.000 | Son kademe ve onun değerleri gider; kademe kalmazsa element de gider |
| Değiştirme | 56009 | 10.000.000 | Element değişir, kademe ve değerler kalır |

Eşya kullanılınca onay penceresi açılır; pencere açıkken eşya taşınamaz. İşlemin başarısız olma ihtimali yoktur.

## Bizde ne var

- 56004..56009 `item_proto.txt`'te doğru türdedir (alt tür 37 / 38 / 39). **56002 ve 56003 deri malzemesi olarak kayıtlı**:
  düzeltilmeleri veri değişikliğidir, karar kullanıcının.
- Basılan element eşyanın kendi verisidir: element, kademe, üç güç, üç saldırı değeri. Atılan temel efsun (AR3 / AR4) ile
  aynı yoldan gider: `item` tablosu, `PlayerItem`, eşya paketleri.

## Kararlar

1. 56002 / 56003'ün düzeltilmesi (öneri: evet; önce oyuncuların elinde bu numaradan eşya var mı bakılır).
2. Oranlar ve ücretler Owsap'taki gibi mi (öneri: evet).
3. Eşyaların nereden geleceği (düşme, dükkân, görev).

## Kart listesi (tahtaya eklenecek)

| Kart | Sahip | İçerik | Bağımlı |
|---|---|---|---|
| WE1 | DB Admin + Files Geliştirici | `item` tablosuna kolonlar (eski ve yeni şema), db servisinin yükleme / kaydetmesi | karar 1-2 |
| WE2 | Tool Geliştirici | `protocol-gen` ek tanımı: eşya yapılarına element alanı, pencere paketleri | WE1 ile eşgüdüm |
| WE3 | Files Geliştirici | Saf kural (yükseltme, düşürme, değiştirme), pencere akışı, vuruşa etkisi, kaydı | WE1, WE2 |
| WE4 | Client Geliştirici | Pencere, ipucu satırları, üçüncü kademede silahın element parıltısı | WE3 |
