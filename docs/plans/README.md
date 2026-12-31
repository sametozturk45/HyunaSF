# Sonraki aşama planları

Bu klasör, 2026-12-17'de PureKit görev tahtasına yazılan işler (Sprint 1 + birikim, 76 kart) **bittikten sonra** ne
yapılacağını anlatır. Tahtadaki kartlar ayrıntısı bugün bilinen işlerdir; buradaki planlar ise büyük ve henüz karta
bölünmemiş alanları kapsar. Her plan, ilgili ajanların okuyup kendi başlarına ilerleyebileceği ayrıntıdadır.

| Plan | Kapsam | Başlıca sahipler |
|---|---|---|
| [social-systems.md](social-systems.md) | Takas, parti, lonca, mesajlaşma ve fısıltı, depo | Files Geliştirici + Client Geliştirici |
| [database-migration.md](database-migration.md) | Yeni veritabanının tamamlanması ve servislerin ona geçişi (Faz 6, DR2-DR8) | DB Admin + Files Geliştirici |
| [quest-functions.md](quest-functions.md) | Quest betiklerinin çağırdığı ama sunucuda yazılmamış fonksiyonlar | Files Geliştirici (+ Tool Geliştirici) |
| [apply-random.md](apply-random.md) | Rastgele temel efsun (`APPLY_RANDOM`): Yılan silah / zırh / eldivenleri, Yohara eldiven / takı / tılsım / kalkan / kemerleri; eksik efsun tipleri (2026-12-21) | Files Geliştirici + DB Admin + Tool Geliştirici + Client Geliştirici |
| [weapon-elements.md](weapon-elements.md) | Silaha element basma (2026-12-27) | Files Geliştirici + DB Admin + Tool Geliştirici + Client Geliştirici |
| [dungeons.md](dungeons.md) | Zindanlar ve ayrı harita örnekleri: tasarım onaylandı (2026-12-30) | Files Geliştirici + Client Geliştirici |
| [wardrobe-system.md](wardrobe-system.md) | Gardırop: kostüm kırıp görünümünü saklama, yalnız görüntü olarak kuşanma, şablonlar; istemci (U22) ve sunucu (F4.42) yazıldı, kurallar kullanıcıyla kesinleşti (2026-12-31) | Files Geliştirici + Client Geliştirici + Arayüz Tasarımcısı |
| [remaining-systems.md](remaining-systems.md) | Zindanlar, binek, evcil hayvan, ejderha taşı, kuşak, PvP, savaş haritaları, etkinlikler ve diğer taşınmamış sistemler | Files Geliştirici + Client Geliştirici |

## Başlamadan önce: neredeyiz?

Planlar tahtanın tamamen bittiğini varsayar. Gerçekte bazı kartlar yarım kalmış, ertelenmiş ya da kapsamı değişmiş
olabilir. Bu yüzden her plan işe şu kontrolle başlar:

1. `docs/progress/progress.md` içindeki en yeni "SON DURUM" paragraflarını oku.
2. Planın "Ön koşullar" bölümündeki her maddenin gerçekten bittiğini koddan ve belgeden doğrula (kart "done" demek,
   işin bittiği anlamına gelmeyebilir).
3. Eksik bir ön koşul varsa planı başlatma; eksiği kullanıcıya söyle.
4. Kullanıcı kararı gereken maddeleri (her planda "Kararlar" bölümü) kullanıcıya sor; cevap gelmeden o kısma dokunma.

## Bir planı işe çevirmek

Planlar doğrudan iş değildir; önce karta bölünür:

- Her planın sonunda **"Kart listesi"** bölümü vardır: sırasıyla açılacak kartlar, kime atanacakları ve bağımlılıkları.
  Ajanlar görev tahtasına kendileri yazamaz; listeyi kullanıcı ya da PO tahtaya ekler.
- Bir kartı ilk alan ajan, listeyi gerçek duruma göre güncellemekten sorumludur: yeni bilgiyle kart bölünür,
  birleşir ya da sırası değişir. Değişikliği planın kendisine yaz (bu klasör yaşayan bir belgedir).
- **Dilim kuralı:** her kart oyuncunun görebileceği küçük bir davranışı uçtan uca bitirir (sunucu kuralı + paket +
  client penceresi + test + belge). Sunucu ile client'ı aynı özellik için ayrı kartlara böl; sunucu kartı önce gelir,
  client kartı onu bekler.
- **Çakışmama kuralı:** aynı anda çalışan iki kart aynı dosyalara dokunmamalıdır. Sunucuda en sık çakışan dosyalar
  `src/game/src/connection.rs`, `commands.rs`, `player_character.rs`, `quest/api/*.rs`; client'ta
  `src/client/app/src/game/game_client.rs`, `world_state.rs`, `network.rs`. Bunlara dokunan iki kartı aynı sprintte
  aynı anda çalıştırma.

## Sıra önerisi

Dört planın birbirine bağımlılığı:

```
database-migration  ──────────────────────────────┐ (sosyal ve diğer sistemlerin yeni tabloları önce şemada olmalı)
                                                   v
social-systems  ──> quest-functions (guild.*, marriage.*, party.* fonksiyonları sistemler gelince yazılır)
                                                   ^
remaining-systems ─────────────────────────────────┘ (d.*, horse.*, oxevent.* ... aynı şekilde)
```

Öneri: önce `database-migration`'ın şema tasarım kısmı (DB Admin, sunucudan bağımsız yürür) ile `social-systems`'in
veritabanı gerektirmeyen dilimleri (takas, fısıltı, parti) **paralel**; sonra veritabanına geçiş; ardından lonca, depo,
mesajlaşma; `quest-functions` her sistem geldikçe onun fonksiyonlarıyla birlikte; `remaining-systems` en son ve
kullanıcının seçtiği sırayla. Sıra kullanıcının kararıdır.
