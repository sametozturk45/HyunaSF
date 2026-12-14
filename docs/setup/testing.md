# Testler

## İki katman

| Katman | Nerede | Ne sınar |
|---|---|---|
| Birim testleri | `tests/unit/<crate>/<modül>.rs` | tek bir modülün mantığı (özel öğelere erişebilir): `world`, `chat`, `equipment`, `commands`, `inventory`, `boot_tables`, … |
| Entegrasyon testleri | `tests/` altındaki diğer klasörler (paket `hyunasf-tests`) | bir servisi **dışarıdan**, herkese açık API'siyle sürer: gerçek el sıkışması, sahte db servisi, gerçek MariaDB, canlı C++ şifre |

**Kural: `src/` altındaki kaynak dosyalarında test kodu bulunmaz.** Ne `#[test]` fonksiyonu, ne teste özel yardımcı,
ne de crate içi `tests/` klasörü; hepsi kökteki `tests/` klasöründe durur.

## Birim testleri (`tests/unit/`)

Bir birim testi sınadığı modülün özel öğelerine erişebilmek için o modülün **alt modülü** olarak derlenmek zorundadır.
Bu yüzden kaynak dosyasında yalnızca test dosyasını gösteren üç satır kalır, testin kendisi `tests/unit/` altındadır:

```rust
// src/game/src/combat.rs dosyasının sonu
#[cfg(test)]
#[path = "../../../tests/unit/game/combat.rs"]
mod tests;
```

- Yol, `src/<crate>/src/<modül>.rs` → `tests/unit/<crate>/<modül>.rs` olarak birebir yansıtılır
  (`src/shared/assets/src/formats/lzo1x.rs` → `tests/unit/shared/assets/formats/lzo1x.rs`).
- Test dosyası `use super::*;` ile başlar; `super` sınanan modüldür.
- Birden çok modülün testinin paylaştığı yardımcılar da burada durur ve aynı yolla bağlanır
  (`tests/unit/game/mob_test_support.rs`, `tests/unit/shared/assets/formats/test_packs.rs`); yalnızca testlerin
  ihtiyaç duyduğu metotlar test dosyasında `impl` bloğu olarak yazılır (`tests/unit/game/vitals.rs`).
- Bu dosyalar `hyunasf-tests` paketinin test ikilisi **değildir**; ait oldukları crate ile derlenir ve
  `cargo test -p hyunasf-game-service` gibi o crate'in testleriyle koşar.

## `tests/` düzeni

```
tests/
├── Cargo.toml        # her test dosyası [[test]] girişiyle listelenir (`hyunasf-tools generate tests-manifest` üretir)
├── unit/             # birim testleri, crate ve modül yoluna göre (yukarıdaki bölüm); test ikilisi değildir
├── common/           # game servisi için ortak test donanımı (TestClient, sahte db/hesap, giriş yardımcıları)
├── modules/          # kütüphane modülleri: crypto/ (CTR, el sıkışma vektörleri, canlı interop), proto/ (gerçek veri),
│                     #   lua/ (özgün betikler), client/ (paket tablosu), render/ (ekran dışı çizim, gerçek GPU)
├── quest/            # görev motoru: özgün görev ağacıyla açılış ve diyalog akışı
├── database/         # DB servisi uçtan uca testleri (gerçek MariaDB: tools/test-db.sh) + kendi common/'ı
├── in-game/          # bağlantı akışı: handshake, login, çok oyunculu dünya
├── player/           # karakter seçimi/oluşturma, sohbet ve çıkış komutları, kayıt
├── inventory/        # eşya yükleme, giyme/çıkarma
└── gamemaster/       # GM yetkisi, konsol, /item /goto /warp
```

Cargo yalnızca `tests/` kökündeki dosyaları otomatik bulur; alt klasörlerdeki dosyalar `tests/Cargo.toml`'da yol
vererek listelenir. Yeni entegrasyon testi dosyası ekleyince ya da silince: `hyunasf-tools generate tests-manifest --write`
(`unit/` ve `common/` klasörlerini atlar). Test ikilisinin adı
`<klasör>_<dosya>` olur (`player_chat`, `database_login_flow`, …):

```sh
cd src                                               # cargo buradan çalışır
cargo test -p hyunasf-tests                          # hepsi (veritabanı ve canlı interop testleri atlanır)
cargo test -p hyunasf-tests --test player_chat       # tek dosya
cargo test -p hyunasf-tests --test 'in_game_*'       # bir klasör
tools/test-db.sh                                     # tests/database/ gerçek MariaDB'ye karşı
tools/crypto-oracle/interop.sh                       # canlı C++ <-> Rust şifre el sıkışması
```

## Yeni test yazarken

- Bir oyuncunun gördüğü davranış (paket alışverişi) → `tests/<alan>/`; `#[path = "../common/mod.rs"] mod common; use common::*;`
  ile ortak donanımı kullan (`connect_full`, `enter_game`, `attach_client`, `read_chat`, …).
- Tek modülün iç mantığı → `tests/unit/<crate>/<modül>.rs`; kaynak dosyasının sonuna yalnızca `#[cfg(test)] #[path = "…"] mod tests;`
  eklenir. Kaynak dosyasının içine test yazılmaz.
- Zamana bağlı davranış (geri sayım, kayıt zamanlayıcısı) → `#[tokio::test(start_paused = true)]`: gerçek saniyeler beklenmez.
- Sunucu verisi (`data/server`) depodadır; onu okuyan testler her klonda çalışır. Client paketleri de (`data/client/pack`) depodadır; onları okuyan testler klasör yoksa sessizce atlanır.
