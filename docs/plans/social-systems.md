# Plan: sosyal sistemler (takas, parti, lonca, mesajlaşma, depo)

Sahipler: **Files Geliştirici** (sunucu: `src/game`, gerekirse `src/db/src`), **Client Geliştirici** (pencereler),
Tool Geliştirici (klasik tema ad tablosu), Arayüz Tasarımcısı (neo / obsidian ekranları).
Yazıldığı tarih: 2026-12-17. Yaşayan belge: ilerledikçe güncelle.

## Bugünkü durum

| Sistem | db servisi (`src/db/src`) | game servisi (`src/game/src`) | Rust client |
|---|---|---|---|
| Parti | var: `party.rs`, `handlers/party.rs` (S6a) | var, çekirdekler arası dahil: `party.rs` (F4.36, 2026-12-28); quest olayı ve fonksiyonları F4.36c (2026-12-29) | var: U16 (2026-12-28), dört temada |
| Lonca | var: `guild.rs`, `guild_war.rs`, `guild_reservation.rs`, handler'ları (S6b) | yok | yok |
| Evlilik | var: `marriage.rs` (S6c) | yok | yok |
| Depo ve nesne market deposu | var: `handlers/safebox.rs` (`SAFEBOX_LOAD/SAVE/CHANGE_SIZE/CHANGE_PASSWORD`, `MALL_LOAD`) | var: F4.37 (2026-12-29) | var: U17 (2026-12-29) |
| Takas | gerekmez (tamamen game içinde) | var: `trade.rs` (F4.35, 2026-12-28) | var (U15, 2026-12-28) |
| Mesajlaşma (arkadaş listesi) | yok (aşağıdaki mimari soruna bak) | yok | yok |
| Fısıltı (özel mesaj) | yalnız iletir: `handlers/core_relay.rs` | var, çekirdekler arası dahil (F4.34a/b, 2026-12-28) | var (U14, 2026-12-28) |

Yani db katmanı büyük ölçüde hazır; eksik olan oyun çekirdeğindeki kurallar, paketler ve client pencereleridir.

## Ön koşullar

- Görev tahtasındaki sunucu ve client kartlarının bitmiş olması; özellikle bekleyen değişikliklerin commit'lenmiş,
  "sunucu metinlerinin kod sayfası" kartının bitmiş olması (oyuncu adları ve sohbet metinleri doğru görünmeli).
- **Lonca, evlilik, depo ve mesajlaşma için:** veritabanı kararı (aşağıda "Kararlar" 1). Takas, fısıltı ve parti
  veritabanına yazmaz (parti bilgisi db servisinde bellekte ve çekirdekler arası yayında), bu yüzden beklemeden
  başlayabilir.

## Mimari not: orijinal game sürecinin doğrudan SQL'i

Orijinal `game` süreci bazı sistemlerde db servisini atlayıp veritabanına **kendisi** sorgu atar (`DBManager`,
`game/src/db.cpp`). Sosyal sistemlerden `messenger_manager.cpp` (`messenger_list` tablosu), `guild.cpp` ve
`guild_manager.cpp` (lonca işaretleri, bazı lonca sorguları) böyledir. Rust mimarisinde game veritabanını **görmez**
(`docs/architecture/overview.md`). Bu sorgular taşınırken db servisine yeni paketler (`GD_*` / `DG_*`) olarak girer:
iki ucu da Rust'ta olduğu için bu paketler orijinal protokolde yoktur ve `hyunasf-protocol`'e elle değil, Rust
tarafında tanımlı yeni tipler olarak eklenir. Yeni paket numaralarının orijinal başlıklarla çakışmaması gerekir.
**Bu bir tasarım kararıdır:** ilk böyle paketten önce yaklaşımı (numara aralığı, tiplerin yeri, adlandırma) kullanıcıya
öner ve onay al; sonra bütün sistemler aynı yolu kullanır.

## Çekirdekler arası iletim

**Karar (kullanıcı, 2026-12-28): A.** db servisi yalnız iletir, hiçbir mesajı yazmaz (veritabanı büyümez). Yapıldı: F4.34b.
Parti, arkadaş durumu ve lonca sohbeti aynı yolu kullanır (`hyunasf_protocol::core_relay`).

Fısıltı, parti ve arkadaş durumu başka çekirdekteki oyuncuya ulaşmalı. Orijinalde her çekirdek ötekilere doğrudan bağlanır (P2P) ve girişleri
birbirine duyurur. Bizde çekirdekler yalnız db servisine bağlı; db servisi kimin hangi çekirdekte olduğunu zaten biliyor (`src/db/src/presence.rs`).

| Seçenek | Artı | Eksi |
|---|---|---|
| A. db servisi iletir | Yeni bağlantı yok, oyuncu listesi tek yerde | db servisine veritabanı dışı bir iş biner; bir çekirdeğin kareleri sırayla işlendiği için fısıltı, önündeki yavaş bir kaydı bekleyebilir |
| B. Çekirdekler birbirine bağlanır (orijinal) | db yalnız veriyle ilgilenir, ek durak yok | Yeni dinleyici, kimlik doğrulama, yeniden bağlanma; her çekirdek oyuncu listesinin kopyasını tutar |
| C. Ayrı iletim servisi | Sorumluluklar ayrı | Bir süreç ve bir kopma noktası daha; oyuncu listesinin oraya taşınması gerekir |

Hangisi seçilirse seçilsin game tarafında tek arayüzün arkasında durur; taşıma yolu sonradan değişebilir.

## Kararlar (kullanıcıya sorulacak)

1. **Karar (kullanıcı, 2026-12-28): eski şemaya yazılır.** Lonca, evlilik, depo, mesajlaşma tabloları **eski şemaya** mı yazılsın (bugünkü db servisi), yoksa yeni veritabanı
   (Faz 6) hazır olana kadar beklensin mi? Öneri: eski şemaya yazılsın; Faz 6 geçişi zaten bütün repository
   katmanını yeniden yazacak, sistemi beklemek oyunu aylarca kilitler.
2. Doğrudan SQL'in db servisine taşınma yaklaşımı (yukarıdaki mimari not).
3. Lonca işareti (amblem) yükleme: özgün client resmi sunucuya yükler (`GuildMarkUploader`), sunucu dağıtır. Taşınsın mı,
   yoksa ilk sürümde lonca işaretsiz mi olsun?
4. Depo parolası: orijinalde düz metin. **Karar (kullanıcı, 2026-12-29): hash'lenir**, hash sunucuda alınır. Yapıldı: F4.37c
   (`docs/database/phase3-s5-helpers.md` S5b).

## Dilimler ve sırası

Her dilim: orijinal kaynağı oku → saf kural modülü (`src/game/src/<sistem>.rs`) → bağlantıya bağla → birim + uçtan uca
test (iki oyunculu senaryolar `two_players_in_the_game()` ile) → `docs/game/phase4-game-service.md` içinde kendi
`F4.x` başlığı → client kartı. Sunucu dilimi biterken client'ın ihtiyacı olan paketleri (başlık, alanlar, ne zaman
gittiği) belgeye yaz; client kartı oradan başlar.

### 1. Fısıltı (özel mesaj)

- Orijinal: `input_main.cpp` (`CInputMain::Whisper`), `cmd_general.cpp`; client `uiwhisper.py`.
- Kural: alıcı aynı çekirdekte değilse çekirdekler arası iletme (P2P). Bugün çekirdekler arası iletim yalnız db üzerinden
  yayın olarak var; fısıltı için P2P kanalı (`input_p2p.cpp`) gerekir mi, yoksa db servisi üzerinden yönlendirme mi
  yapılacağı sunucu ajanının tasarım önerisidir.
- Client: fısıltı penceresi + sohbet satırında `/w ad mesaj`.
- En küçük dilim; çekirdekler arası iletimin altyapısını kurduğu için önce gelir.

### 2. Takas

- Orijinal: `exchange.cpp` (867 satır), `input_main.cpp` (`Exchange`), client `uiexchange.py`, `PythonExchange.cpp`.
- Kural: istek / kabul, iki tarafın eşya ve yang koyması, iki tarafın da onayı, atomik değiş tokuş (envanterde yer
  kontrolü dahil), uzaklık sınırı, takas sırasında başka işlem yasağı. Eşya kopyalama hatası en büyük risktir: değiş
  tokuşu tek bir saf fonksiyonda yap ve "yarım takas" olmadığını testle göster.
- İki oyuncu farklı bağlantı aktörlerindedir: takasın ortak durumu `ServiceContext`'te kısa kilitli bir kayıt defteri
  olur (dünya kaydı gibi), eşya değişiklikleri her oyuncunun kendi bağlantısında `PlayerEvent` ile uygulanır.
- Client: takas penceresi (iki taraf, onay düğmeleri, yang kutusu).

### 3. Parti

- Orijinal: `party.cpp` (1801 satır), `questlua_party.cpp`, db tarafı hazır (`party.rs`); client `uiparty.py`.
- Kural: davet / kabul / ayrılma / atma, lider değişimi, tecrübe paylaşımı (`experience.rs` ile birleşir), parti
  üyelerinin can bilgisi, parti buff'ları (dövüş kalanları kartıyla ilişkili), çekirdekler arası üye takibi.
- Client: parti paneli (üyeler, can çubukları), harita üzerinde üye işaretleri (U8g-3b'de bekleyen parça).

### 4. Depo (safebox) ve nesne market deposu

- Orijinal: `safebox.cpp`, `char_item.cpp` depo dalları, `input_main.cpp`; db tarafı hazır; client `uisafebox.py`,
  `PythonSafeBox.cpp`.
- Kural: depocu NPC'si, parola, sayfa / boyut, eşya taşıma (envanter ↔ depo), nesne market deposu (`MALL_LOAD`).
- Client: depo penceresi (envanterle aynı hücre mantığı: `screens/item_cells.rs` yeniden kullanılır).

### 5. Mesajlaşma (arkadaş listesi)

- Orijinal: `messenger_manager.cpp` (doğrudan SQL: `messenger_list`), client `uimessenger.py`, `PythonMessenger.cpp`.
- Kural: arkadaş ekleme isteği / kabul / silme, çevrimiçi durumu (çekirdekler arası), listeden fısıltı açma.
- Önce: mimari not kararı (db servisine `messenger_list` paketleri).

### 6. Lonca

En büyük dilim; alt dilimlere böl:

- 6a lonca kurma / dağıtma, üye davet / ayrılma / atma, rütbeler ve yetkiler, lonca bilgisi paketleri;
- 6b lonca seviyesi, tecrübe bağışı, lonca becerileri;
- 6c lonca savaşı (db tarafı hazır: `guild_war.rs`, rezerv savaş ve bahis), savaş haritası (`war_map.cpp`; bkz.
  remaining-systems), lonca işareti (karar 3), lonca arazileri ve binalar (`building.cpp`, db tarafı hazır).
- Orijinal: `guild.cpp` (2209), `guild_manager.cpp` (1084), `guild_war.cpp`, `questlua_guild.cpp`; client
  `uiguild.py`, `uiguildwar.py`, `PythonGuild.cpp`.

### 7. Evlilik (isteğe bağlı, kullanıcıya sor)

`marriage.cpp`, `wedding.cpp`, `questlua_marriage.cpp`; db tarafı hazır. Quest betiklerinin `marriage.*` fonksiyonları
(14 eksik) bu dilimle yazılır.

## Her dilimde quest fonksiyonları

Sistem geldikçe ona ait quest fonksiyonları da yazılır: `party.*`, `guild.*` (14 eksik, 56 çağrı), `marriage.*`,
`pc.get_guild`, `pc.hasguild`, `npc.get_guild` ... Bugün bunların bir kısmı "yok" cevabı veren geçici okumalardır
(`quest/api/player.rs`: `// Not ported yet`); sistem gelince gerçeğiyle değiştir. Ayrıntı: [quest-functions.md](quest-functions.md).

## Bitiş ölçütü

- İki oyuncu Rust client'la takas yapar, parti kurar, fısıldaşır, depoyu kullanır, arkadaş ekler, lonca kurar ve üye
  alır; farklı çekirdeklerdeki iki oyuncu arasında da (fısıltı, parti, arkadaş durumu) çalışır.
- Her sistemin uçtan uca testi var; eşya kopyalanamadığı testle gösterilmiş.
- Wine'daki özgün client ile karşılıklı (bir oyuncu Rust, biri Wine) en az bir kez denenmiş (kullanıcıyla).

## Kart listesi (tahtaya eklenecek)

| # | Kart | Atanan | Önce |
|---|---|---|---|
| 1 | Karar: sosyal sistemlerin veritabanı ve doğrudan SQL yaklaşımı (Kararlar 1-2) | kullanıcı | — |
| 2 | F4.x Fısıltı ve çekirdekler arası iletim (sunucu) | Files | — |
| 3 | Fısıltı penceresi (client) | Client | 2 |
| 4 | F4.x Takas (sunucu) | Files | 2 (iletim altyapısı) |
| 5 | Takas penceresi (client) | Client | 4 |
| 6 | F4.x Parti (sunucu) | Files | 2 |
| 7 | Parti paneli ve haritada üyeler (client) | Client | 6 |
| 8 | ~~F4.37 Depo ve nesne market deposu (sunucu)~~ (2026-12-29) | Files | 1 |
| 9 | ~~Depo penceresi (client)~~ (U17, 2026-12-29) | Client | 8 |
| 10 | F4.x Mesajlaşma (db paketleri + sunucu) | Files | 1 |
| 11 | Arkadaş listesi penceresi (client) | Client | 10 |
| 12-14 | Lonca 6a / 6b / 6c (sunucu) | Files | 1 |
| 15-16 | Lonca pencereleri (client) | Client | 12 |
| 17 | Klasik tema ad tablosu girdileri: exchange, party, safebox, messenger, whisper, guild | Tool | client kartlarıyla birlikte |
| 18 | neo / obsidian: sosyal pencereler | Arayüz Tasarımcısı rolü | client kartları |
| 19 | Karar + dilim: evlilik | kullanıcı / Files | 12 |
