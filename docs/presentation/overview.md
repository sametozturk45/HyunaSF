# HyunaSF — proje özeti

**HyunaSF**, Nidavelir2 adlı MMORPG sunucusunun (C++/FreeBSD, yaklaşık 27 bin satırlık db servisi dahil) **Rust'a
taşınmış** halidir. Hedef: daha hızlı, daha güvenli, daha kolay geliştirilebilir bir temel; mevcut Windows client'ı
**hiç değiştirmeden** bağlanabilsin diye ağ protokolü ve şifreleme orijinaliyle bayt düzeyinde uyumlu.

## Neler çalışıyor (güncel)

- **Altyapı:** tek komutla `docker compose up`; MariaDB + db servisi + auth + kanallar, her kanal bağımsız konteyner grubu.
- **Protokol ve şifreleme:** 427 paket yapısı, 2000 sabit makineyle (clang) doğrulandı; DH2 + 13 blok şifreli CTR kanalı
  orijinal C++ şifresiyle canlı birlikte çalıştı.
- **DB servisi:** giriş, karakter, eşya, depo, parti, lonca ve lonca savaşı, evlilik, monarş, arazi/bina, eşya mağazası,
  etkinlikler; gerçek MariaDB'ye karşı uçtan uca testli.
- **Oyun (Wine ile gerçek client):** giriş → karakter oluştur/seç → haritaya gir → yürü → sohbet; envanter ve eşya giyme
  (ızgara yerleşimi dahil); GM yetkisi ve komutları (`/item`, `/gold`, `/level`, `/goto`, `/warp`); çok oyunculu dünya
  (görünürlük, hareket, sohbet); karakter kaydı; ışınlanma.

## Henüz yok

Canavar ve NPC'ler, savaş, görevler (quest), mağaza/ticaret, lonca/parti oyun içi akışları, Rust client (faz 5).
Güncel liste ve sıra: [../progress/progress.md](../progress/progress.md).

## Nasıl çalışıyoruz

- Her adım küçük, test edilebilir bir dilim; gerçek client ile doğrulanır.
- Orijinal kod okunur, tuhaflıkları belgelenir, doğruluk kaynağı mümkünse makineyle (clang, Crypto++, gerçek MariaDB) seçilir.
- Tasarım desenleri (komut/kayıt, gözlemci, depo, strateji), SOLID ve DRY; kod ve değişken adları İngilizce ve tam anlamlı.
- Dizin düzeni: [../setup/development.md](../setup/development.md), test düzeni: [../setup/testing.md](../setup/testing.md).
