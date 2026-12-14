# tests

Projenin bütün testleri burada durur (`src/` altında test kodu bulunmaz); düzen ve çalıştırma: [docs/setup/testing.md](../docs/setup/testing.md).

| Klasör | Ne sınar |
|---|---|
| `unit/` | Birim testleri, `src/<crate>/src/<modül>.rs` → `unit/<crate>/<modül>.rs`; sınadığı modülün içine `#[path]` ile derlenir |
| `modules/` | Kütüphane modülleri (crypto vektörleri ve canlı interop, proto gerçek veri, lua özgün betikler, client paket tablosu, render ekran dışı çizim) |
| `quest/` | Görev motoru: özgün görev ağacıyla açılış ve diyalog |
| `database/` | DB servisi, gerçek MariaDB ile (`tools/test-db.sh`) |
| `in-game/` | Bağlantı akışı: handshake, login, çok oyunculu dünya |
| `player/` | Karakter seçimi/oluşturma, sohbet ve çıkış komutları, kayıt |
| `inventory/` | Eşya yükleme, giyme, çıkarma |
| `gamemaster/` | GM yetkisi, konsol, komutlar |
| `common/` | game servisi testleri için ortak donanım |

Yeni entegrasyon testi dosyası ekleyince: `hyunasf-tools generate tests-manifest --write` (`unit/` için gerekmez).
