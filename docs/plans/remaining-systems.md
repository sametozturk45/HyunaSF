# Plan: taşınmamış oyun sistemleri (zindanlar, binek, evcil hayvan, savaş, etkinlikler ...)

Sahipler: **Files Geliştirici** (sunucu), **Client Geliştirici** (pencereler, görünüm), Tool Geliştirici (veri
denetimleri, tema ad tablosu), Arayüz Tasarımcısı (tasarım temaları), DB Admin (yeni tablolar).
Yazıldığı tarih: 2026-12-17. Yaşayan belge.

Orijinal `game/src` yaklaşık 146 bin satırdır; bugün taşınan kısım oynanışın çekirdeğidir (dünya, dövüş, beceriler,
envanter, görevler, dükkânlar). Aşağıdaki sistemler henüz yoktur. Hepsini taşımak zorunlu değildir: kaynak "EXTRA
SİSTEMLİ" bir sürümdür ve bazı sistemler bu sunucuya özgüdür. **Hangilerinin taşınacağı ve sırası kullanıcının
kararıdır**; bu belge karar için gereken bilgiyi ve her sistemin nasıl taşınacağını verir.

## Ön koşullar

- Görev tahtası ve [social-systems.md](social-systems.md) planının en azından parti ve lonca dilimleri (birçok sistem
  partiye ya da loncaya bağlı: zindanlar parti ister, savaş haritaları lonca ister).
- Yeni tablo gerektiren sistemler için [database-migration.md](database-migration.md) "Kararlar"daki yaklaşım.

## Sistem listesi

Satır sayısı orijinal `extern/legacy/server/src/Server/game/src` dosyalarından; "db" sütunu db servisinde hazır bir şey
olup olmadığını söyler. Client betiği özgün client'ın `root` paketindedir (`hyunasf-tools pack list --filter "*ad*"`).

| Sistem | Orijinal (game/src) | db | Client (özgün) | Bağımlılık | Not |
|---|---|---|---|---|---|
| Zindanlar | `dungeon.cpp` 1915, `dungeon_info.cpp` 1659, `dungeon_info_new.cpp`, `questlua_dungeon.cpp` 2313 | — | zindan bilgisi pencereleri | parti, quest `d.*` (13 eksik, 117 çağrı) | En çok içerik açan sistem; ayrı harita örnekleri (instance) gerektirir |
| Binek ve at | `char_horse.cpp`, `horse_rider.cpp`, `questlua_horse.cpp` | at adı (`horse_name`) | at sayfası (U8c-2b-2) | binek görünümü (client) | `horse.*` 14 eksik; binek kostümleri yapıldı (F4.21a, 2026-12-22), at kaldı (F4.21b) |
| Evcil hayvan | `PetSystem.cpp` 648, `growth_petsystem.cpp` 1526 | kısmen | `uipetsystem.py` | — | Normal hayvan yapıldı (F4.25, 2026-12-23); büyüyen pet sistemi kaldı, bu sürüme özgü |
| Yardımcı (buffi) | `buffi.cpp` | — | buffi sayfası | — | Bu sürüme özgü |
| Ejderha taşı (simya) | `DragonSoul.cpp` 1232, `dragon_soul_table.cpp` | kısmen | `uidragonsoul.py` | ayrı envanter penceresi | Yapıldı: client U9, sunucu F4.24 (2026-12-23); kalanlar F4.24 "Taşınmayanlar" |
| Kuşak (acce / sash) | `char_item.cpp` dalları, kuşak birleştirme | kısmen | `uiacce.py` | kostüm sistemi (var) | Görünüm client'ta da eksik |
| Küp / üretim (yenilenmiş) | `cuberenewal.cpp` 679, `craftingmanager.cpp` | — | `uicube.py`, `uicuberenewal.py` | tahtadaki `cube.txt` kartı | |
| PvP ve düello | `pvp.cpp` 701, `pvp_duel.cpp` 1138 | — | — | — | İmparatorluklar arası saldırı kuralları dahil |
| Savaş haritası ve lonca savaşı (oyun tarafı) | `war_map.cpp` 1467, `guild_war.cpp` 924 | savaş + bahis hazır | `uiguildwar.py` | lonca | |
| Üç imparatorluk savaşı, kale, monarş | `threeway_war.cpp`, `castle.cpp`, `monarch.cpp`, `questlua_monarch.cpp` | monarş hazır | — | — | |
| Arena ve Arena League | `arena.cpp` 1166, `arenaleague*.cpp` | S7e kartı | — | — | |
| Fatal Fury, Ranking | `fatalfury.cpp`, `rank_manager.cpp`, `ranking_damage.cpp` | S7c / S7d kartları | — | — | |
| Ikarus çevrimdışı mağaza | `ikarus_shop*.cpp` 4600+ | S7f kartı | mağaza pencereleri | — | Büyük ve bu sürüme özgü |
| Etkinlikler | `OXEvent.cpp`, `new_events.cpp`, `worldboss_event.cpp` | event flag hazır | — | — | `oxevent.*` 8 eksik |
| Başarımlar | `achievement.cpp` 910 | kısmen | — | — | Doğrudan SQL kullanıyor |
| Switchbot | `switchbot.cpp` 848 | kısmen | `uiswitchbot.py` | efsun kuralları (F4.20c) | Otomatik efsun değiştirme |
| Biolog | `BiologSystemManager.cpp` | tablolar hazır | — | görevler | |
| Madencilik, balık tutma | `mining.cpp`, `fishing.h` ve onu kullanan dosyalar (`grep -ln fishing *.cpp`) | — | — | tahtadaki `fishing.txt` kartı | |
| Dönüşüm (polymorph) | `polymorph.cpp` ve ilgili | — | — | client görünümü | |
| Evlilik, düğün | `marriage.cpp`, `wedding.cpp` | hazır | — | lonca değil, sosyal plan | social-systems dilim 7 |
| İmparatorluk değiştirme, ad değiştirme | `char_change_empire.cpp` | ad değiştirme hazır | — | — | Doğrudan SQL kullanıyor |
| GM komutlarının kalanı | `cmd_gm.cpp` 5042, `cmd_general.cpp` 4277 | — | — | — | Bugün ~20 komut var; ihtiyaç oldukça |

Taşınmayacağı bilinenler: CShield (Windows'a özgü koruma), billing (faturalama sunucusu yok), orijinaldeki ölü kod.

## Karar (kullanıcıya sorulacak)

Bu tabloyu üçe ayır: **taşınacak (sırayla)**, **sonra**, **hiç**. Önerim:

1. Zindanlar (en çok içerik açan; parti ve `d.*` ile birlikte),
2. Binek ve at, PvP ve düello, ejderha taşı, kuşak (oyuncunun her gün kullandığı sistemler),
3. Savaş haritası ve lonca savaşı, etkinlikler, arena, ranking,
4. Bu sürüme özgü büyük sistemler (büyüyen pet, buffi, Ikarus mağaza, switchbot, başarımlar): oyuncu kitlesinin
   isteğine göre.

## Bir sistemi taşıma yöntemi

Her sistem aynı kalıpla dilimlenir ("Özellik portlama" becerisi):

1. **Envanter:** sistemin orijinal dosyaları, paketleri (`packet.h` içinde `HEADER_CG_*` / `HEADER_GC_*`), veri
   dosyaları (`data/server/locale/...`), tabloları (doğrudan SQL var mı: varsa db servisine paket olarak taşınır, bkz.
   social-systems "Mimari not"), quest fonksiyonları (`quest-inspect natives --missing` içinde o ad alanı), client
   betikleri. Envanteri bu belgede sistemin altına yaz.
2. **Dilimleme:** oyuncunun görebileceği en küçük parça önce (zindan için: tek bir zindana giriş, bir kat, çıkış).
3. **Sunucu kartı** (Files): saf kural modülü + paketler + quest fonksiyonları + testler + `phase4-game-service.md`
   başlığı. Veri dosyası okuyorsa Tool Geliştirici'den `data-check` denetimini iste.
4. **Client kartı** (Client): paketlerin okunması, pencere, görünüm; klasik tema için ad tablosu isteği (Tool).
5. **Tema kartı** (Arayüz Tasarımcısı rolü): neo / obsidian ekranları.
6. **Tablo kartı** (DB Admin): yeni veritabanı tasarımına sistemin tabloları.
7. **Uçtan uca doğrulama:** Rust client'la başsız; iki oyuncu gerekiyorsa iki başsız client ya da kullanıcıyla Wine.

## Ayrı harita örnekleri (zindanlar için ön çalışma)

**Tasarım onaylandı (2026-12-30): [dungeons.md](dungeons.md).**

Zindanlar, aynı haritanın oyuncu grubuna özel kopyalarını (instance) ister. Bugün `world.rs` ve `population.rs` harita
başına tek bir dünya tutar (`map_index`). Zindan diliminden önce bir tasarım kartı gerekir: örnek kimliği (orijinal
`map_index` × 10000 + numara kuralı), örneğin yaratılması / yok edilmesi, örneğe özel canavar yerleşimi
(`d.regen_file`), görünürlüğün örnek başına ayrılması, çekirdekler arası (örnek hangi çekirdekte). Tasarımı
kullanıcıya sun; dünya modeli değiştiği için bütün sunucuyu etkiler.

## Bitiş ölçütü

Kullanıcının "taşınacak" dediği her sistem Rust client'la oynanır, uçtan uca testi vardır, quest fonksiyonları yazılmış
ve bu tabloda "tamam" diye işaretlidir. "Hiç" denenler gerekçesiyle `docs/reference/legacy-findings.md` ya da bu
belgede listelenmiştir.

## Kart listesi (tahtaya eklenecek)

| # | Kart | Atanan | Önce |
|---|---|---|---|
| 1 | Karar: sistemlerin taşınacak / sonra / hiç ayrımı ve sırası | kullanıcı | — |
| 2 | Tasarım: ayrı harita örnekleri (zindan altyapısı) | Files | 1 |
| 3 | Zindan 1: tek zindan uçtan uca (sunucu + `d.*` çekirdeği) | Files | 2, parti |
| 4 | Zindan pencereleri ve zindan bilgisi (client) | Client | 3 |
| 5 | Binek ve at (sunucu + `horse.*`) | Files | 1 |
| 6 | Binek görünümü ve at sayfası (client; U8c-2b-2 ile birleşir) | Client | 5 |
| 7 | PvP ve düello (sunucu) + düello penceresi (client) | Files, Client | 1 |
| 8 | Ejderha taşı (sunucu: bekliyor) + simya penceresi (client: 2026-12-23 yapıldı, U9) | Files, Client | 1 |
| 9 | Kuşak (sunucu) + birleştirme penceresi ve görünüm (client) | Files, Client | 1 |
| 10+ | Kararla seçilen diğer sistemler, aynı kalıpla | — | 1 |
| her biri | Tema ekranları | Arayüz Tasarımcısı rolü | ilgili client kartı |
| her biri | Yeni tablolar | DB Admin | ilgili sunucu kartı |
