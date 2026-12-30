# Plan: zindanlar ve ayrı harita örnekleri

Sahipler: **Files Geliştirici** (sunucu), **Client Geliştirici** (zindan penceresi), Tool Geliştirici (veri denetimi, klasik
tema), Arayüz Tasarımcısı (temalar). Yazıldığı tarih: 2026-12-30. [remaining-systems.md](remaining-systems.md) "Ayrı harita
örnekleri" bölümünün istediği tasarım budur. **Durum: onaylandı (kullanıcı, 2026-12-30); dilimler sırayla yazılıyor.**

## Orijinalde ne var

Kaynakta zindan adını taşıyan üç ayrı şey vardır; yalnız biri gerçekten çalışan bir içeriktir.

| Sistem | Orijinal | Veri | Durum |
|---|---|---|---|
| **Zindan penceresi** (`__DUNGEON_INFO__`) | `dungeon_info.cpp`, `/dungeon_info` komutu; client'ta `uidungeontrack.py` | `data/server/locale/dungeon_info.json` (7 zindan), `data/server/game/dungeon/dungeoninfo/*.txt` | Taşınacak olan bu |
| Quest zindanı (`d.*`) | `questlua_dungeon.cpp` | `data/server/locale/quest/dungeons/SufferingSouls` (tek zindan) | Betik hatalı, aşağıda |
| Eski zindan tablosu (`ENABLE_DUNGEON_INFO`) | `dungeon_info_new.cpp`, `uidungeoninfo.py` | `srv1_player.date_dungeon` | Tablosu dökümde bozuk ("crashed"); taşınmaz (öneri) |

### Yedi zindan (`dungeon_info.json`)

Hepsi aynı kalıptır: harita örneği açılır, canavarlar doğar, zindanın canavarı (boss) ölünce biter. Kat, kapı, mühür yoktur.
Hepsinin giriş yeri kendi haritasının içindedir (denetlendi) ve haritaların yedisi de her olağan kanalda çalışır.

| Boss | Ad | Harita | Çekirdek | Seviye | Bilet | Not |
|---|---|---|---|---|---|---|
| 6191 | Nemere | 215 | core3 | 75-99 | — | Yalnız boss doğar; en küçük ilk dilim |
| 6091 | Razador | 351 | core2 | 75-99 | — | |
| 1093 | Reaper | 66 | core2 | 50-99 | — | |
| 2092 | Baronessa | 217 | core2 | 60-99 | 30324 × 1 | |
| 2493 | Beran-Setaou | 208 | core2 | 75-99 | 30179 × 1 | |
| 2598 | Azrael | 216 | core2 | 75-99 | 30319 × 3 | |
| 8516 | Archakael | 151 | core3 | 75-99 | 47074 × 1 | Yalnız parti; yalnız boss doğar; süre 3 saat |

Kurallar: giriş 250.000 altın; bekleme 1 saat; süre 1 saat (dolunca canavarlar silinir, 10 saniye sonra herkes çıkar); boss
ölünce 15 saniye sonra herkes çıkar, tamamlama sayısı ve en kısa süre yazılır; çıkış yeri zindanın "taban" haritası
(`base_x`, `base_y`). Bağlantısı kopan 5 dakika içinde geri dönebilir. Sıralama (en çok, en hızlı, en yüksek hasar) ve
iki kişilik eş arama ayrı alt sistemlerdir.

### Harita örneği (`SECTREE_MANAGER::CreatePrivateMap`)

Örneğin numarası `harita × 10000 + sıra` (0-9999, dönerek). Dünya koordinatları **değişmez**: örnekteki oyuncu ile asıl
haritadaki oyuncu aynı x, y'de durur, yalnız harita numaraları farklıdır. Client numarayı hiç görmez (`GC_WARP` yalnız
x, y, adres ve port taşır); bu yüzden **client'ta ve protokolde değişiklik gerekmez**. Numara oyuncunun satırında
(`player.map_index`) saklanır, hedef çekirdek karakteri onunla yükler. Örnek yok olmuşsa oyuncu asıl haritaya düşer.

## F4.39a'dan önce

- `World` (görünürlük, yayın), `Population` (canavarlar), `GroundItems`, parti ve takas zaten her şeyi `map_index` ile ayırıyor:
  karşılaştırmalar eşitliktir, hücre anahtarı harita numarasını taşır. **Farklı numara verilince ayrı dünya kendiliğinden oluşur.**
- Tek engel: numara her seferinde koordinattan hesaplanıyor (`regions.map_index_at(x, y)`, `connection.rs` ve alt modüllerinde,
  `quest/api/*`, `quest/player_link.rs`, `quest/runtime.rs`). Örnekle asıl harita aynı koordinatta olduğundan bu hesap örneği göremez.
- `DB` satırı `map_index` ve `exit_*` alanlarını zaten saklıyor; şema değişmez.

## Tasarım

1. **Karakter haritasını taşır.** `PlayerCharacter` bulunduğu haritanın numarasını tutar; bağlantı ve quest'ler oradan okur.
   Kural saf bir fonksiyondur (`map_regions`): örnekteki karakter yürüyerek örnekten çıkmaz, yalnız ışınlanarak çıkar;
   paylaşılan haritada koordinat belirler. Kayıtlı yer, örneğin asıl haritasının içindeyse örnektedir. `warp_to` isteğe bağlı bir örnek numarası alır. Numarayla harita adı, imparatorluk,
   müzik ya da binek yasağı soran yerler asıl haritaya bakar (`base_map(n)`: `n >= 10000` ise `n / 10000`).
2. **`map_instances.rs` (saf, soketsiz):** `MapInstances` kayıt defteri. Numara verir (orijinal dönen sayaç), örneğin
   kimliğini, içindekileri, bitiş anlarını tutar; `tick(now)` "canavarları sil", "herkesi çıkar", "örneği yok et" gibi
   kararları değer olarak döner. `ServiceContext` içinde `Arc<Mutex<_>>`, dünya vuruşuyla (`run_population`) ilerler.
3. **`dungeon_catalog.rs` (saf):** `dungeon_info.json` okuyucusu; eksik alan orijinaldeki gibi hatadır ve açılışta loglanır.
4. **Canavarlar:** `Population::spawn_map` örnek numarasıyla çağrılır (doğma dosyası `spawn_rules` ile okunur); yeni
   `Population::clear_map(numara)` ve `GroundItems::clear_map(numara)`. Örnekte doğma satırındaki süre **yok sayılır**, canavar bir
   kez doğar ve hangi harfle yazılırsa yazılsın **saldırgandır** (orijinal `regen_do`: `bOnce = true`, `is_aggressive = true`);
   istisna: alanı sıfır olan satır (tek nokta) `SpawnMob`'a gider ve ona saldırganlık geçirilmez;
   dosyalardaki 60s / 3600s bu yüzden etkisizdir.
5. **Çekirdekler arası:** örneği, haritayı barındıran çekirdek açar. Oyuncunun çekirdeği isteği db servisi üzerinden iletir
   (F4.34b `core_relay`; db yalnız iletir), yanıtta numarayı alır, sonra oyuncuyu ışınlar. Kanal değişmez.
6. **Yok etme:** örnek boşaldıktan sonra belirli bir süre bekler ve silinir; kalan canavar ve eşya temizlenir.

### Orijinalden farklar (onaylandı)

| Orijinal | Bizde | Neden |
|---|---|---|
| Altın ve bilet, örnek açılmadan **önce** alınır | Örnek açıldıktan sonra alınır | Açılamazsa oyuncu 250.000 altın ve biletini kaybediyor |
| Partide yalnız liderin altınına bakılır, ama partide seviye hatası mesajı atılan üyeye gider | Mesaj lidere de gider | Lider neden giremediğini göremiyor |
| Süresi dolduğunda içi zaten boş olan örnek hemen değil, çıkış emrinden 30 sn sonra; süresi dolmadan boşalan örnek ise süre bitene dek yaşar | Dönüş süresi (5 dk) geçince boş örnek silinir | 1-3 saat boyunca boş zindan bellekte kalıyor |
| `/dungeon_info create <boss> 1` (deneme kipi: bedava, bekleme yok, ödül yok) herkese açık; client'taki düğmesi kapatılmış | Yalnız GM | Komutu bilen herkes kullanabiliyor |

## Bozuk quest zindanı: `SufferingSouls`

Derlenmiş betikten ve `questlua_dungeon.cpp`'den okundu; **orijinal sunucuda da bitirilemez.** `d.*` fonksiyonlarını yazmak tek
başına çalıştırmaz, betiğin düzelmesi gerekir (veri; karar kullanıcının):

1. `login` olayı haritaya bakmıyor: zindanla ilgisi olmayan her karakter ilk girişinde "başladı" (`ss_initialized = 1`) işaretlenir;
   zindana gerçekten girince betik hemen çıkar ve hiç canavar doğmaz. İşaret hiçbir yerde sıfırlanmaz.
2. İkinci kata geçiş `d.new_jump` ile yapılıyor; bu, **yeni ve boş** bir örnek açar. İkinci katın taşı eski örnekte kalır.
3. Ödül sandığı `d.spawn_mob`'a dünya koordinatıyla (35247, 22608) veriliyor; fonksiyon haritaya göre metre bekler. Sandık
   haritanın çok dışına düşer.

Girişi yapan NPC (9435) de yalnız o haritanın (155, kanal 99) içinde duruyor.

## Kararlar (kullanıcı, 2026-12-30)

1. **Tasarım onaylandı;** ilk zindan Nemere, öbür altısı aynı kodla gelir.
2. **`SufferingSouls` sonraya bırakıldı.**
3. **Orijinalden dört fark** (yukarıdaki tablo) yapılacak.
4. **Zindanlarda üst seviye sınırı yok, yalnız alt sınır var.** `levelrange` alanının ikinci sayısı okunur ama uygulanmaz
   (orijinalden bilinçli fark); veri dosyası değişmez. Pencere de yalnız alt sınırı gösterir.

## Dilimler

| Dilim | İçerik | Kim | Önce |
|---|---|---|---|
| ~~F4.39a~~ | Karakter haritasını taşır; `map_instances`, `clear_map`; GM komutuyla (`/private`) örnek açma ve girme. **Yapıldı, 2026-12-30** (`docs/game/phase4-game-service.md`) | Files | — |
| ~~F4.39b~~ | `dungeon_info.json`, `/dungeon_info create`: denetimler, bedel, aynı çekirdekte giriş, boss ölümü, süre, çıkış. **Yapıldı, 2026-12-30** (`docs/game/phase4-game-service.md`) | Files | F4.39a |
| F4.39c | Başka çekirdekten giriş, parti ile giriş (Archakael) | Files | F4.39b |
| F4.39d | Geri dönme (`rejoin`), `tp_base`, bekleme ve kayıtların gösterimi (`dungeon_update`) | Files | F4.39b |
| U19 | Zindan penceresi (`uidungeontrack.py` karşılığı) ve temalar | Client, Tool, Tasarım | F4.39d |
| F4.39e | Sıralama: db servisine yeni istek (orijinal `game`'den doğrudan SQL atıyor) | Files | U19 |
| F4.39f | Eş arama (iki kişilik eşleştirme, aşama ödülleri) | Files, Client | U19 |
| Q7 | `d.*` fonksiyonları ve `server_timer` | Files | `SufferingSouls` kararı |

## Bitiş ölçütü

İki oyuncu aynı zindanın iki ayrı örneğindeyken birbirini, birbirinin canavarını ve yerdeki eşyasını görmez; boss ölünce ikisi de
taban haritaya döner; boşalan örnekten geriye canavar, eşya ve kayıt kalmaz (hepsi uçtan uca testle).
