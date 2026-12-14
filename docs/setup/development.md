# Geliştirme rehberi

## Gereksinimler

| Araç | Neden | Sürüm (doğrulanan) |
|---|---|---|
| Rust (cargo) | her şey | 1.99 (edition 2024) |
| Docker + compose | yığın, DB testleri | Docker 29, Compose 5.8 |
| `clang++` | `protocol-gen`, `crypto-oracle` | 32-bit çalıştırılabilir üretebilmeli (`-m32`) |
| `make`, `python3` | Crypto++ derlemesi, bazı betikler | — |

`extern/legacy/` ve `extern/Source/` dizinleri **referanstır**; derlenmez (yalnızca araçlar başlıklarını/kaynaklarını okur);
git'e girmezler ([extern.md](extern.md)).

## Dizin düzeni

```
HyunaSF/
├── src/      kaynak kod: game, db, client (faz 5), shared/{common,crypto,protocol,proto,poly};
│             ayrıca çalışma alanı (Cargo.toml, Cargo.lock, .cargo/), Dockerfile, docker-compose.yml, .env.example
├── tests/    entegrasyon testleri: modules, database, in-game, player, inventory, gamemaster (testing.md)
├── docs/     belgeler: setup, configuration, architecture, database, game, client, progress, reference, presentation
├── tools/    kendi araçlarımız: docker/ (compose, config, mariadb), protocol-gen, crypto-oracle, betikler
├── data/     oyun verisi: server/ (proto, locale, game; depoda), client/pack (client paketleri, parçalı)
├── extern/   dış referanslar (git'e girmez, çalıştırmak için gerekmez): legacy/ (orijinal sunucu), Source/ (client ve kaynağı)
├── build/    derleme çıktısı: build/debug, build/release (git'e girmez)
└── README.md, .gitignore
```

`cargo` ve `docker compose` komutları **`src/` dizininden** çalıştırılır (çalışma alanı ve compose dosyası orada).
`src/.cargo/config.toml` çıktıyı kök `build/` altına yönlendirir (`build/debug`, `build/release`); `tools/*.sh` betikleri
kökten çalışsa da aynı dizini `CARGO_TARGET_DIR` ile kendileri ayarlar.

## Derleme ve test

```sh
cd src
cargo build --workspace
cargo test --workspace                 # birim + entegrasyon testleri; veritabanı gerekmez (setup/testing.md)
cargo clippy --workspace --all-targets # sıfır uyarı olmalı
tools/test-db.sh                       # + MariaDB testleri (geçici konteyner, 13306 portu)
tools/crypto-oracle/interop.sh         # canlı C++ <-> Rust şifre el sıkışması
```

Varsayılan olarak atlanan testler `#[ignore = "..."]` ile işaretlidir ve nedeni mesajında yazar.

## Araçlar

| Araç | Ne yapar | Ne zaman çalıştır |
|---|---|---|
| `hyunasf-tools protocol-gen --write` (yalnız denetim: `--write` olmadan; eski hali: `cargo run -p hyunasf-protocol-gen -- ../extern/legacy/server/src/Server shared/protocol/src/generated ../tests/unit/shared/protocol/generated`, `src/` içinden) | Paket tiplerini, başlıkları, sabitleri ve golden vektörleri üretir | `extern/legacy/` başlıkları değişirse veya üretici kuralları (ör. isimlendirme) değişirse |
| `tools/crypto-oracle/generate.sh` | Şifre referans vektörlerini üretir | Şifre kodu veya oracle değişirse |
| `tools/crypto-oracle/extract_tables.sh > src/shared/crypto/src/ciphers/tables.rs` | MARS/SEED/SHACAL-2 tablolarını Crypto++ kaynağından çıkarır | Normalde gerekmez (checked-in) |
| `tools/crypto-oracle/interop.sh` | Rust sunucu ↔ orijinal C++ client şifresi | Şifre değişikliğinden sonra |
| `tools/proto-tables/extract.sh > src/shared/proto/src/tables.rs` | Proto isim tablolarını `ProtoReader.cpp`'den çıkarır | `ProtoReader.cpp` değişirse (normalde gerekmez) |
| `tools/test-db.sh` | `tests/database/` testlerini geçici MariaDB'ye karşı çalıştırır | DB servisi/repository değişikliğinden sonra |
| `hyunasf-tools generate tests-manifest --write` | `tests/Cargo.toml` içindeki `[[test]]` girişlerini dosyalardan üretir | `tests/` altına dosya eklenince/silinince |

Üretilen dosyaları **elle düzenlemeyin**; üretici kuralını değiştirip yeniden üretin ve `diff` ile etkisini inceleyin.
İleride bu araçlar tek bir "birleşik araçlar programı" altında toplanacak (backlog #16).

## Yeni oturumdan/cihazdan devam etme

1. [docs/progress/progress.md](../progress/progress.md) → faz durumu, karar günlüğü, açık konular.
2. Görev listesi: açıklamaları devam etmeye yetecek ayrıntıdadır (`F3.S3`, `F3.S4-S7`, #15, #16).
3. İlgili belge: DB için [docs/database/db-service.md](../database/db-service.md) ve [docs/database/phase3-db-service.md](../database/phase3-db-service.md);
   protokol için [docs/architecture/protocol.md](../architecture/protocol.md).
4. `extern/legacy/server/src/Server/` içinde ilgili C++ dosyasını oku → orijinal davranışı **ve tuhaflıklarını** not et
   ([docs/reference/legacy-findings.md](../reference/legacy-findings.md)) → Rust'a taşı → test et → belgeyi güncelle.

## Port yaparken izlenen yöntem

1. **Orijinali oku**: sadece imzalar değil, hata/yarış dalları, `#ifdef` varyantları (hangisi aktif: `CommonDefines.h`).
2. **Doğruluk kaynağı seç**: mümkünse makine ile doğrula (clang düzeni, Crypto++ oracle'ı, gerçek MariaDB); elle çevirmeyi son çare yap.
3. **Davranışı koru, hataları düzelt ve işaretle**: SQL enjeksiyonu, tanımsız davranış (taşan indeks) gibi durumlarda
   orijinalin *niyeti* korunur, sapma yorumda ve belgede yazılır.
4. **Önce test, sonra genelleme**: her dilim kendi uçtan uca testiyle gelir; mutasyon (bilerek bozma) ile testin gerçekten
   hatayı yakaladığı gösterilir.
5. **Hata yutma**: sessiz varsayılanlar yerine hata yay.
6. **Tasarım önerileri**: orijinalden daha iyi bir tasarım görürsen kullanıcıya sun, tek başına karar verme.

## Bilinen ortam tuzakları

- Kabuk `zsh`'dir ve değişkenleri **kelimelere bölmez**; `bash` varsayan betikler (ör. `set -- $degisken`) farklı çalışır.
  Betikler `#!/usr/bin/env bash` ile yazılır ve doğrudan çalıştırılır.
- Orijinal MariaDB döküm dosyaları UTF-8 değildir (latin1).
- `docker compose` komutlarında `--profile "*"` durmuş/profilli servisleri de görmek için gerekir.
- Çalışma dizinine veya `extern/legacy/` altına araç çıktısı yazmayın; geçici işler `/tmp` altında yapılır.
