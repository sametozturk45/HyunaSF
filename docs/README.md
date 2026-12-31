# HyunaSF dokümantasyonu

HyunaSF, Nidavelir2 MMORPG sunucusunun (C++/FreeBSD) Rust'a taşınmış ve `docker compose` ile ayağa
kalkan halidir. Mevcut Windows client'ı değiştirmeden bağlanabilmesi için ağ protokolü ve şifreleme
orijinaliyle **bayt düzeyinde uyumlu** tutulur.

## Nereden başlamalı?

Belgeler konu klasörlerine ayrılmıştır:

| Klasör | İçerik |
|---|---|
| [setup/](setup/) | Geliştirme ortamı, Docker/compose, testler, `extern/` referansları |
| [configuration/](configuration/) | Kanal ve sunucu yapılandırması |
| [architecture/](architecture/) | Bileşenler, ağ protokolü, şifreleme, proto tabloları |
| [database/](database/) | DB servisi referansı ve port dilimleri (S1–S7) |
| [game/](game/) | Game/auth servisi (faz 4) |
| [client/](client/) | Client: Wine, sunucu adresi, düzeltme paketi |
| [progress/](progress/) | Durum, kararlar, sıradaki işler |
| [plans/](plans/) | Görev tahtası bittikten sonraki aşamaların planları (sosyal sistemler, veritabanı geçişi, quest fonksiyonları, kalan sistemler) |
| [reference/](reference/) | Orijinal kaynakta bulunan tuhaflıklar, riskler |
| [presentation/](presentation/) | Projeyi anlatan özet |

| Amaç | Belge |
|---|---|
| Projenin özeti | [presentation/overview.md](presentation/overview.md) |
| Projenin şu anki durumu, kararlar, sıradaki işler | [progress/progress.md](progress/progress.md) |
| Güncelleme notları: oyuncu diliyle ne değişti | [progress/release-notes.md](progress/release-notes.md) |
| Görev tahtası bitince ne yapılacak | [plans/README.md](plans/README.md) |
| Bileşenler, katmanlar, tasarım desenleri | [architecture/overview.md](architecture/overview.md) |
| Geliştirme ortamı, komutlar, araçlar, katkı kuralları, dizin düzeni | [setup/development.md](setup/development.md) |
| Docker, compose, config, MariaDB tohum verisi | [setup/infrastructure.md](setup/infrastructure.md) |
| Testlerin düzeni ve çalıştırılması | [setup/testing.md](setup/testing.md) |
| `extern/` (git'e girmeyen dış referanslar) | [setup/extern.md](setup/extern.md) |
| Veritabanı yeniden tasarımı planı (Faz 6) | [database/db-refactor-plan.md](database/db-refactor-plan.md) |
| Araç programı `hyunasf-tools` (quest-inspect, ...) ve araç ajanının istekleri | [setup/tools.md](setup/tools.md), [progress/tools-requests.md](progress/tools-requests.md) |
| Kanalların bağımsız konteynerler olarak işletilmesi | [configuration/channels.md](configuration/channels.md) |
| Ağ protokolü ve üretilmiş paket tipleri | [architecture/protocol.md](architecture/protocol.md) |
| Paket şifrelemesi (DH2 + CTR) ve doğrulaması | [architecture/crypto.md](architecture/crypto.md) |
| Çalışan sunucuya araçlardan müdahale (eşya, para, atma, duyuru) | [architecture/management-channel.md](architecture/management-channel.md) |
| Proto dosyası okuyucuları (item/mob) ve bilinen uyuşmazlıklar | [architecture/proto-tables.md](architecture/proto-tables.md) |
| DB servisinin uygulama referansı | [database/db-service.md](database/db-service.md) |
| DB servisi port planı ve dilimler (S1-S7) | [database/phase3-db-service.md](database/phase3-db-service.md) |
| Oyuncu verisi + cache (S4, tamam) | [database/phase3-s4-player-cache.md](database/phase3-s4-player-cache.md) |
| Yardımcı paketler (S5) | [database/phase3-s5-helpers.md](database/phase3-s5-helpers.md) |
| Sosyal sistemler (S6) | [database/phase3-s6-social.md](database/phase3-s6-social.md) |
| Nidavelir ek sistemleri (S7) | [database/phase3-s7-extras.md](database/phase3-s7-extras.md) |
| Faz 4: game/auth servisi ve oyun akışı | [game/phase4-game-service.md](game/phase4-game-service.md) |
| Faz 4: Wine ile client, sunucu adresi, düzeltme paketi | [client/phase4-wine-client.md](client/phase4-wine-client.md) |
| Orijinal kaynakta bulunan tuhaflıklar, riskler, güvenlik notları | [reference/legacy-findings.md](reference/legacy-findings.md) |
| Client'ın Türkçe metin dosyalarının onarımı (yöntem, sınırlar) | [reference/turkish-locale.md](reference/turkish-locale.md) |

## Hızlı başlangıç

```sh
cd src                               # cargo ve docker compose buradan çalışır
cp .env.example .env                 # isteğe bağlı
docker compose up -d --build         # altyapı + .env'deki kanallar
docker compose --profile channel-2 up -d   # kanal 2'yi ekle
cargo test --workspace               # testler (veritabanı gerekmez; bkz. setup/testing.md)
tools/test-db.sh                     # MariaDB'ye karşı testler (geçici konteyner)
```

## Çalışma kuralları (kısa)

- Dil Rust; kod, değişken ve tip adları **İngilizce ve tam anlamlı** (kısaltma yok: `PLAYER_SPEED`, `p_speed` değil).
- Belgeler ve konuşma Türkçe; kodun içindeki yorumlar İngilizce (kodla aynı dil).
- Tasarım desenleri ve SOLID/DRY önemsenir; iyileştirme önerileri kullanıcıya sunulur, tek taraflı karar verilmez.
- İş, görevlere bölünerek ilerler; her görevin açıklaması başka bir oturumdan devam etmeye yetecek ayrıntıdadır.
