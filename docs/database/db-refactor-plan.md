# Faz 6 – Veritabanı yeniden tasarımı (DB refactor)

**Durum:** planlandı, başlamadı (karar 2026-11-29). Hedef: veritabanını baştan sona değiştirmek.
**Sıra:** Q5 (quest olayları) ve Q6 (köy quest'leri) bittikten sonra; F4.12b skill'ler ve F3.S7c-f (ranking, Fatal Fury, Arena
League, Ikarus) **başlamadan önce**. Gerekçe: bu işler yeni tablolar ister; yeni şema hazır olunca bir kez, doğru yere yazılır.

## 1. Bugünün durumu (ölçüldü)
| Konu | Durum |
|---|---|
| Şemalar | 4 veritabanı: `srv1_account` (7 tablo), `srv1_common` (7), `srv1_log` (24), `srv1_player` (78) |
| Şema kaynağı | `tools/docker/mariadb/init/*.sql` (~3.8 bin satır, orijinal sunucunun şemasından), ilk açılışta içe aktarılır |
| Sürücü | MariaDB 10.6, `sqlx` (sorgular el ile yazılmış SQL) |
| db servisi | `src/db` ~13 bin satır Rust: `repository/*` (SQL katmanı), `handlers/*` (paket işleyicileri), `cache/` (yazma-arkası önbellek) |
| Game <-> db | orijinal ikili protokol (`GD_*` / `DG_*` paketleri, `hyunasf-protocol`); game servisi veritabanını **hiç görmez** |
| Kodlama | `LOCALE = latin1` (db.conf), orijinal sütun düzenleri (ör. `player.skills` büyük blob, `quickslot`) |
| Host erişimi | MariaDB `127.0.0.1:3306` (yalnızca yerel), kimlik bilgisi `tools/docker/config/db.conf` |

## 1b. Kararlar (2026-11-29, proje sahibi)
1. **Kapsam:** tablo değişiklikleri; veri değişiklikleri; sıfırdan kurulum betiklerinin hazırlanması; veritabanı motoru
   değişimine ön hazırlık (motor henüz seçilmedi); veritabanı adı / kullanıcı / parola değişimi; tablolardaki verilerin değiştirilmesi
   ve oyuna aktarılması.
2. **Game <-> db protokolü:** şu an orijinal ikili `GD_/DG_` protokolü TCP üzerinden kullanılıyor, game veritabanını görmez.
   Karar bekliyor (öneri: korunsun, değişiklik db servisinin içinde kalsın).
3. **Veri:** mevcut veri taşınmayacak, **sıfırdan başlanacak** (hepsi test verisi).
4. **Kodlama:** **UTF-8'e geçilecek** (`latin1` bırakılıyor). Etkisi: sütun kodlamaları, db.conf `LOCALE`, client ile isim/metin
   kodlaması (client kod sayfası uyumu DR0'da doğrulanacak).
5. **Log veritabanı** (karar (kullanıcı, 2026-12-24)): sunucu olayları **ayrı, yeni bir log veritabanına** yazılır; `srv1_log`
   olduğu gibi kalır, taşınmaz. Şema kuruldu: `hyn_log` (`game_event`, `chat_message`, `management_action`),
   `src/db/scripts/mariadb/log/`, belgesi `KURULUM.md` 6.1. Ad, tablo bölünmesi ve kolonlar DB Admin'in varsayımıdır.
   Kararlar (kullanıcı, 2026-12-28): `game_event` 90 gün, `chat_message` 30 gün, `management_action` süresiz saklanır
   (silme işi `log/050_retention.sql`); fısıltılar kaydedilmez.

## 2. Karar verilmesi gerekenler (faz başlamadan cevaplanır)
1. **Hedef nedir?** (a) yalnızca şema temizliği/normalleştirme, (b) başka bir veritabanı motoru (PostgreSQL, SQLite...), (c) olay
   tabanlı/belge modeli, (d) hepsi. Seçim geri kalan her şeyi belirler.
2. **Game <-> db protokolü:** orijinal `GD_/DG_` ikili protokol kalsın mı (client tarafı etkilenmez, sadece db servisi içi değişir),
   yoksa game doğrudan yeni bir veri servisiyle mi konuşsun (ör. gRPC/yerel kanal)? Protokol kalırsa refactor **yalnızca db servisinin
   içinde** olur, risk çok düşer.
3. **Veri:** mevcut karakterler/eşyalar/loncalar taşınacak mı, yoksa test verisi olduğu için sıfırdan mı başlanacak? (Şu an hepsi test.)
4. **Çok-çekirdekli yazma:** önbellek (write-behind) tasarımı korunsun mu, yoksa tek yazar + olay günlüğü modeli mi?
5. **Bütünlük:** yabancı anahtar, sınırlamalar, geçişler (migration) aracı (ör. `sqlx migrate`), şema sürümü tablosu isteniyor mu?
6. **Sütun kodlaması:** `latin1` mi kalsın, UTF-8'e mi geçilsin? (Client'ın kod sayfası ile ilgisi: isimler, quest metinleri.)
7. **Log veritabanı** (`srv1_log`, 24 tablo): yeniden tasarım kapsamında mı, yoksa ayrı/sonra mı? **Cevaplandı (2026-12-24):** 1b.5.
8. **Araçlar:** `hyunasf-tools` (araç ajanı) DB'ye hangi katmandan erişecek? (db servisi API'si mi, doğrudan SQL mi?)

## 3. Aşamalar (öneri; kararlara göre değişir)
| Aşama | İçerik |
|---|---|
| DR0 | Karar toplantısı: yukarıdaki sorular, hedef şema ilkeleri, başarı ölçütleri |
| DR1 | Envanter: mevcut tüm tablolar, sütunlar, kullanan kod (repository -> handler), kullanılmayanlar (ölü tablolar) |
| DR2 | Yeni şema tasarımı (alan alan eski -> yeni eşleme tablosu, `docs/database/` altında) |
| DR3 | Geçiş (migration) altyapısı ve şema sürümleme; `docker compose` ilk kurulum akışının güncellenmesi |
| DR4 | `repository/*` katmanının yeniden yazımı (yeni şemaya karşı), `PlayerRepository` ... modül modül; her modül testlerle |
| DR5 | `cache/` ve yazma-arkası mantığının uyarlanması |
| DR6 | Veri taşıma betiği/aracı (gerekirse) ve eski şemanın emekliye ayrılması |
| DR7 | Entegrasyon testleri (`tests/database`, `tests/player`, `tests/inventory`), yük/uzun süreli deneme, Wine client ile uçtan uca |
| DR8 | Belgeler (`docs/database/`), `tools/test-db.sh`, araç ajanının DB bağlantı notları |

## 4. Dokunulmayacaklar (risk azaltma)
- Client protokolü ve `hyunasf-protocol` yapıları (client ile byte uyumu) değişmez; sadece db servisinin içi.
- Oyun mantığı (`src/game`) veritabanını bilmez; şema değişikliği oraya sızmamalı (korunacak ilke).

## 5. Bu fazın ön koşulları
- Q5 + Q6 tamam (quest verisi şekli kesinleşir: `quest` tablosu flag/state modeli, ileride zamanlayıcılar).
- Araç ajanının `proto` araçları bitmiş olsun (proto tabloları için içe/dışa aktarma gerekebilir).
