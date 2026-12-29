# Faz 5 — Rust client (`src/client/core`, crate `hyunasf-client`)

Karar (2026-11-29): Rust client kademeli yazılır. Aşama 1: başsız protokol client'ı (otomatik testler için), aşama 2: sunucuda Q6 +
Faz 6 DB refactor'ü, aşama 3: çizim prototipi. Wine client o zamana kadar test aracı kalır.

Client davranışı için orijinal client kaynağına bakılabilir (kullanıcı izni, 2026-11-29); sunucu anlamları yine yalnızca Rust + DB.

## Katmanlar

| Modül | Görev |
|---|---|
| `server_packets` | Sunucu→client paket çerçeveleme tablosu (başlık, ad, sabit/dinamik uzunluk) |
| `packet_framer` | Çözülmüş akıştan tam paket keser (sıfır dolgu atlanır, bilinmeyen başlık hata) |
| `transport` | `ServerConnection`: TCP, şifreli gönder/al; şifre akışın ortasında devreye girer |
| `handshake` | Saat yoklaması + anahtar anlaşması (cipher client rolü) |
| `events` | Paketlerin tipli görünümü (`ServerEvent`); anlaşılmayanlar `Other` |
| `session` | `authenticate` → `login_with_key` → `select_character` → `enter_game` → `send_chat`/`send_move` |
| `bin/headless_bot` | Komut satırı botu: gerçek sunucuya giriş, sohbet, olayları yazdırma |
| `bin/attack_bot` | Canlı saldırı senaryosu: en yakın canavara yürür ve vurur (`Target`/`Dead` olaylarını yazar) |

## Çerçeveleme tablosu (client kaynağından)

Değerler client'ın `CMainPacketHeaderMap` kaydı ve `Packet.h` yapı boyutlarından alındı (`clang++ -m32`, `time_t` 4 bayt).
`tests/server_packet_table.rs` tabloyu Rust'taki üretilmiş tiplerin `WIRE_SIZE` değerleriyle karşılaştırır.
Dinamik paketlerde `size` alanı başlık dahil toplam uzunluktur (`u16`; `NEW_OFFLINESHOP` için `i32`).

## Sunucu ↔ client kaynağı farkları

* **`ViewEquip` (99):** client kaynağı 2045 bayt, sunucu 1605 bayt (slot sayısı 40/32, eşya 51/50 bayt). Tabloda sunucu değeri.
* **`GC_WHISPER` (34):** özgün client başlığın sabit boyunu kaydeder, metni `RecvWhisperPacket` içinde pakedin boy alanına bakarak ayrıca okur; Rust client
  paketi değişken boylu çerçeveler (2026-12-28).
* **`SafeboxSet` (85), `MallSet` (128):** özgün client'ın tablosundan gelen boy 59 bayttı, sunucu `ItemSet` (80 bayt) yollar. Tablo 2026-12-29'a kadar 59 diyordu; içinde
  eşya olan depo açılınca akış kayardı. Test artık iki boyu da üretilmiş `ItemSet::WIRE_SIZE` ile karşılaştırır.
* **El sıkışma yanıtı:** client kaynağı `TIME_SYNC` (0xfc) gönderir, sunucu yalnız `HANDSHAKE` (0xff) işler. Rust client 0xff gönderir.
  **Karar (kullanıcı, 2026-11-29):** şimdilik böyle kalır; sunucunun 0xfc'yi de kabul etmesi sonraya bırakıldı (backlog).

## Testler

* `cargo test -p hyunasf-client` — çerçeveleyici, olay çözücü, tablo.
* `cargo test -p hyunasf-tests --test in_game_client_handshake --test in_game_client_session --test in_game_client_world --test in_game_client_whisper` — gerçek `ClientConnection`'a karşı
  el sıkışma, tüm fazlar (sahte db/hesap) ve iki client'lı dünya senaryoları (görünme, hareket, sohbet, bağlantı kopması).
  Saldırı senaryosu otomatik testte yok (sahte dünyada canavar + silah kurulumu gerekir); canlı sunucuda `attack_bot` ile doğrulandı.

## Bot

```sh
cd src && cargo run -p hyunasf-client --bin headless_bot -- <login> <password> [host] [auth_port] [channel_port] [slot] [saniye]
```
Varsayılanlar: `127.0.0.1`, auth `30001`, kanal `30003`, slot 0, 5 sn. Gerçek karakterle girer; aynı hesapla açık bir Wine oturumu varsa `ALREADY` alınır.
