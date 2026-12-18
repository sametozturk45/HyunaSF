# Plan: yeni veritabanının tamamlanması ve servislerin geçişi (Faz 6)

Sahipler: **DB Admin** (şema, betikler, kurulum rehberi: `src/db/scripts/**`), **Files Geliştirici** (db servisi ve
auth'un yeni şemaya bağlanması: `src/db/src`, `src/game/src/account_directory.rs`, Docker yığını), Tool Geliştirici
(araçların veritabanı erişimi). Ana plan: [docs/database/db-refactor-plan.md](../database/db-refactor-plan.md).
Yazıldığı tarih: 2026-12-17. Yaşayan belge.

## Görev tahtası bittiğinde beklenen durum

- `hyn_account` şeması tamam (hesap + onaylanan ek kolonlar / tablolar, kullanıcı yetkileri), `KURULUM.md` güncel.
- Eski şemanın envanteri hazır: `docs/database/schema-inventory.md` (116 tablonun her biri: ne tutuyor, kim kullanıyor,
  öneri).
- Faz 6'nın açık soruları cevaplanmış (karar kartı): motor, game ↔ db protokolü, yazma-arkası önbellek, log kapsamı,
  araç erişimi.
- `hyn_player`, `common`, `log` şemaları: tasarımlarına başlanmış ama tamamlanmamış olabilir (kartlar "tablo grubu
  başına yeni kart aç" diyordu).
- Servisler hâlâ **eski** veritabanına bağlı.

## Ön koşullar

1. Envanter belgesi var ve tablo başına öneri içeriyor.
2. Faz 6 karar kartı kapanmış. Özellikle **motor** kararı: MariaDB'de kalınıyorsa betikler `src/db/scripts/mariadb/`
   altında sürer; başka motor seçildiyse önce `src/db/scripts/<motor>/` altında `hyn_account`'un karşılığı yazılır.
3. Sosyal sistemlerin ([social-systems.md](social-systems.md)) eski şemaya mı yazıldığı biliniyor: yazıldıysa onların
   tabloları da bu planın kapsamındadır.

## Aşamalar

### DR2: şema tasarımı (DB Admin)

Envanterdeki öneri sırasıyla, **tablo grubu başına** "öneri → kullanıcı onayı → betik → baştan kurulum → rehber"
döngüsü ("Tablo tasarlama", "SQL betiği yazma", "Yeniden kurulum ve teslim" becerileri). Önerilen gruplar ve sıra
(db servisinin dilimleri ve sıklık önceliği):

| Sıra | Grup | Eski tablolar (örnek) | Not |
|---|---|---|---|
| 1 | Karakter | `player`, `player_index`, `player_deleted` | En sık yazılan; önbellekle kullanılır. Blob kolonlar (`skills`, `quickslot`, ...) burada çözülür |
| 2 | Eşya | `item`, `item_award` | Soket / efsun kolonlarının normalizasyon kararı (sabit sayılı, hep birlikte okunur) |
| 3 | Etki, görev, hızlı erişim | `affect`, `quest`, `quickslot` | Quest flag / state modeli `docs/game/quests-plan.md`'deki gibi |
| 4 | Sosyal | `guild*`, `party` (varsa), `marriage`, `messenger_list`, `safebox`, `horse_name` | Sosyal plan hangi tabloları eklediyse |
| 5 | Ortak | `srv1_common` (`gmlist`, `gmhost`, `banword`, `priv_settings`, ...) | Çoğu boot tablosu: tohum verisi gerekir |
| 6 | Ekonomi ve market | `ishop_*`, `shop`, `shop_item`, `monarch*`, `land`, `object` | |
| 7 | Log | `srv1_log` (24) | Kapsam kararına göre; yazma yoğun, okuma seyrek: index ve bölümleme kararları farklıdır |

Her grup için uygulamaya çıkan işler ("uygulamadan beklenenler") rehbere ve bu belgenin sonuna eklenir.

### DR3: kurulum akışı (DB Admin + Files)

- Yeni sunucunun (`hyunasf-db`) oyun yığınıyla birlikte kalkması: bugün iki ayrı compose projesi var
  (`src/docker-compose.yml` eski `mariadb`, `src/db/scripts/mariadb/docker-compose.yml` yeni `hyunasf-db`).
  Geçişte hangisinin kalacağı, yığının yeni sunucuyu nasıl başlatacağı ve betiklerin ilk açılışta nasıl çalışacağı
  (bugün `rebuild.sh` siler ve kurar; oyunun gerçek verisi olunca "sil" artık seçenek değildir) Files ile birlikte
  tasarlanır. **Bu noktadan sonra "yama yok, baştan kur" kuralı yeniden değerlendirilmelidir:** gerçek oyuncu verisi
  olan bir veritabanı silinemez; göç (migration) betikleri ve şema sürümü tablosu gerekir. Kararı kullanıcıya sun.
- Tohum verisi: oyunun açılması için gereken sabit veriler betikleşmiş olmalı.

### DR4-DR5: db servisinin yeni şemaya bağlanması (Files)

- `src/db/src/repository/*` (kümeleme başına bir dosya) yeni tablolara göre yeniden yazılır; handler'lar ve
  `GD_*` / `DG_*` protokolü değişmez (ilke: değişiklik db servisinin içinde kalır, game ve client etkilenmez).
- `src/db/src/cache/` (yazma-arkası önbellek) yeni satır biçimine uyarlanır; önbellek kararına göre.
- Satır çözme yardımcıları (`repository/columns.rs`) ve bağlantı ayarları (UTF-8; eskisi latin1 idi): **ad ve metin
  kodlaması değişir.** Client'a giden adlar bugün ham latin1 bayttır; yeni veritabanı UTF-8 tutar. Paketlere yazarken
  client'ın beklediği kod sayfasına (windows-1254) çevirme noktası tek bir yerde olmalı; bu, client'ın "sunucu metinleri"
  kartıyla aynı sorunun sunucu tarafıdır.
- Auth: `src/game/src/account_directory.rs` bugün MySQL'in yerel parola hash'ini veritabanına hesaplatıyor; yeni
  `account` tablosu bcrypt tutar ve hash uygulamada doğrulanır. Saf Rust bir bcrypt crate'i gerekir (C bağımlılığı
  yok; seçenekleri kullanıcıya sun). Güvenlik kodu da hash'lidir. Giriş adı biçim kuralları (`ck_account_username`)
  hesap oluşturma tarafına da uygulanmalıdır.
- Kullanıcılar: auth `hyn_auth`, db servisi `hyn_game` (yetkileri her şemanın `900_grants.sql`'inde, servisin gerçekten
  kullandığı tablolarla sınırlı), araçlar `hyn_read`. Kimlikler `tools/docker/config/*.conf` ve `.env` üzerinden.
- Testler: `tests/database/` yeni şemaya karşı (`tools/test-db.sh` yeni sunucuyu kurmalı); her repository için
  okuma / yazma / önbellek boşaltma testleri.

### DR6: eski şemanın emekliye ayrılması

Veri taşınmayacak (kullanıcı kararı: hepsi test verisi). Geçiş günü: yeni kurulum, test hesaplarının yeniden açılması
(`build/release/create_character` aracı ve hesap betikleri), eski `mariadb` servisinin ve
`tools/docker/mariadb/init/` dökümlerinin kaldırılması (**kullanıcının açık onayıyla**; dökümler referans olarak
`extern/` altına taşınabilir).

### DR7-DR8: doğrulama ve belgeler

- Uçtan uca: Rust client'la hesap açma (araç / betik) → giriş → karakter oluşturma → oynama → çıkış → yeniden giriş;
  önbelleğin kapanışta boşaltıldığı; çekirdek çökünce verinin kaybolmadığı (orijinaldeki pencere kadar).
- Uzun süreli deneme: birkaç saat çalışan yığında kilit beklemesi, bağlantı havuzu, yavaş sorgu yok (`EXPLAIN`).
- Belgeler: `docs/database/db-service.md` (yeni repository katmanı), `KURULUM.md`, `docs/setup/infrastructure.md`,
  `docs/setup/testing.md`; araç tarafı (`proto db-diff`, ToolKit) yeni bağlantıya geçer (Tool Geliştirici).

## Riskler

- **Geçiş yarım kalırsa oyun durur.** Geçiş bir dalda (git branch) yapılır, ana dal eski veritabanıyla oynanır halde
  kalır; birleştirme tek seferde ve kullanıcı onayıyla.
- Önbellek ile yeni kısıtlar (yabancı anahtar, `CHECK`) çakışabilir: önbellek satırları gecikmeli ve toplu yazar,
  sıralama yabancı anahtarı bozabilir. Toplu yazma sırası tasarımda ele alınmalı.
- Kod sayfası: UTF-8 ↔ windows-1254 çevirisi Türkçe karakterli adlarda test edilmeli (`ı`, `ş`, `ğ`, `İ`).

## Kart listesi (tahtaya eklenecek)

| # | Kart | Atanan | Önce |
|---|---|---|---|
| 1 | DR2 karakter tabloları: öneri | DB Admin | envanter, motor kararı |
| 2 | DR2 karakter tabloları: betikler + rehber | DB Admin | 1 onayı |
| 3-12 | DR2 diğer gruplar (eşya, etki / görev, sosyal, ortak, ekonomi, log): her biri öneri + betik | DB Admin | sırayla |
| 13 | Karar: geçiş sonrası şema değişikliği yöntemi (göç betikleri + sürüm tablosu) | kullanıcı | 2 |
| 14 | DR3 kurulum akışı ve yığının yeni sunucuya bağlanması | Files + DB Admin | 13 |
| 15 | Saf Rust bcrypt seçimi (karar) ve auth'un yeni hesap tablosuna geçişi | Files | 14 |
| 16 | DR4 repository katmanı: karakter, eşya, etki / görev | Files | 2-6, 14 |
| 17 | DR4 repository katmanı: kalan kümeler | Files | 16 |
| 18 | DR5 önbellek uyarlaması | Files | 16 |
| 19 | Araçların yeni veritabanına geçişi (`proto db-diff`, ToolKit) | Tool | 14 |
| 20 | DR6-DR8 geçiş günü, eski şemanın kaldırılması, uzun deneme, belgeler | Files + DB Admin + kullanıcı | 15-19 |

## Uygulamadan beklenenler (DB Admin her grupta buraya ekler)

- `hyn_account.account`: parola ve güvenlik kodu bcrypt (uygulamada hash ve doğrulama; bcrypt girdinin ilk 72 baytını
  kullanır), `username` yalnız `A-Z a-z 0-9 _`, e-postada `+` yok, zamanlar UTC.
