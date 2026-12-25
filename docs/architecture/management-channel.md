# Yönetim kanalı

Çalışan sunucuya araçlardan (ToolKit, `hyunasf-tools manage`) müdahale yolu: karaktere eşya verme, eşya düzenleme ve silme,
Yang / Won ve biyolog ilerlemesi ayarlama, oyuncuyu atma, duyuru, oyundakilerin listesi. Karar (kullanıcı, 2026-12-24;
eşya düzenleme ve biyolog 2026-12-25).

**Neden veritabanına yazmak yetmiyor:** db servisi oyundaki ve yeni çıkmış (yaklaşık 10 dakika) karakterin satırlarını bellekte
tutar. Tabloya doğrudan yazılan değer sonraki kayıtta ezilir ya da karakter yeniden yüklenene kadar görünmez.

## Yol

```
araç ──(127.0.0.1:30090)──> db servisi ──CoreOrder──> karakterin çekirdeği ──> karakterin bağlantısı
                                 └── karakter oyunda değilse: tablo + önbellek birlikte değişir
```

- Araç yalnız db servisine bağlanır; karakterin hangi çekirdekte olduğunu db servisi bilir (çekirdekler giren, çıkan, harita ya
  da seviye değiştiren karakteri bildirir: `PresenceChange`).
- **Oyundaki karakter:** işi kendi bağlantısı, iki paket arasında yapar. Kayıt db servisine yanıttan önce gider: araç "tamam"
  okuduğunda değişiklik db servisindedir. Oyuncu sonucu anında görür.
- **Oyunda olmayan karakter:** db servisi tabloyu ve önbelleği birlikte değiştirir; o sırada kimse karakteri yükleyemez, önbellek
  de yazamaz. Yeni ya da düzenlenen eşyayı bir kanal çekirdeği hazırlar (eşya tablosu ve envanter kuralı ondadır); açık kanal yoksa `NoGameCore`.
- **Veritabanı da hemen güncellenir (2026-12-25):** değişiklik yapılınca karakterin bekleyen bütün satırları (karakter ve eşyalar)
  yazılır, yanıt ondan sonra gider; tabloları okuyan araç yaptığını hemen görür. O anda veritabanı satırı reddederse yanıt yine
  başarıdır (değişiklik oyundadır); hata db servisinin loguna düşer ve satır sonraki olağan yazımda yeniden denenir.
- **Arada kalan karakter** (yükleniyor, harita değiştiriyor): `CharacterBusy`, hiçbir şey değişmez; biraz sonra yinelenir.

## Açma

`src/.env` içine en az 32 karakterlik bir anahtar yazılır (ör. `openssl rand -hex 32`) ve db servisi yeniden başlatılır:

| `src/.env` | Config anahtarı | Anlam |
|---|---|---|
| `MANAGEMENT_KEY` | `MANAGEMENT_KEY` | Boşsa kanal kapalı; kısaysa kapalı + hata logu. Değer loga yazılmaz |
| `MANAGEMENT_HOST_PORT` | (yalnız compose) | Host'taki port, varsayılan 30090 |
| | `MANAGEMENT_BIND`, `MANAGEMENT_PORT` | Varsayılan `127.0.0.1`, 30090. Konteynerde `0.0.0.0`; compose portu yalnız `127.0.0.1`'e yayınlar |

## Güvenlik

- Anahtar ağdan geçmez: iki taraf rastgele sayılarını değişir, anahtarı bildiklerini HMAC-SHA-256 ile gösterir (araç da sahte
  sunucuyu fark eder). Sonraki her mesaj yönü, sıra numarası ve içeriğiyle imzalıdır; değiştirilen, yinelenen ya da geri
  yollanan mesaj bağlantıyı kapatır.
- **İçerik şifresizdir.** Kanal aynı makine ve compose ağı içindir; portu dışarıya açmayın.
- En çok 8 bağlantı, selamlaşma için 5 saniye, yanlış anahtarda 1 saniye bekletme.
- Her işlem, reddedilenler dahil, `hyn_log.management_action`'a yazılır (kim, hedef, eski ve yeni değer, ret nedeni; `source`
  her zaman `SERVER`). Hangi araçtan geldiği db servisinin logundadır (`tool=`); aracın kendi yazdığı satırda `source` aracın adıdır.
  Liste isteği bağlantı başına bir kez `LIST_CHARACTERS` olarak yazılır. Log veritabanı kurulu değilse işlem yine yapılır,
  db servisinin loguna düşer. Operatör adını araç bildirir; sunucu yalnız biçimini denetler.

## Araçtan kullanım

Crate `hyunasf-management` (`src/shared/management`); tipler `hyunasf_management::requests`.

```rust
let key = ManagementKey::from_text(&key_text).ok_or("anahtar en az 32 karakter olmalı")?;
let operator = Operator { name: "kullanıcı adı".into(), tool: ToolKind::Tools };
let mut client = ManagementClient::connect("127.0.0.1:30090", &key, &operator).await?;
let response = client.request(&ManagementRequest::GiveItem { player_id, gift: ItemGift { vnum: 19, count: 1, ..Default::default() } }).await?;
```

| İstek | Yanıt | Not |
|---|---|---|
| `ListCharacters` | `Characters` | karakter, hesap, seviye, kanal, çekirdek, harita |
| `GiveItem { player_id, gift }` | `ItemGiven { item, in_game }` | adet 1-200; `bonuses: None` = dükkândan alınmış gibi, `Some` = yalnız bunlar (en çok 7); taş sayısı eşyanın soketi kadar (en çok 3). Yığına eklendiyse `item_id` o yığındır |
| `RemoveItem { player_id, item_id }` | `ItemRemoved { item, in_game }` | yığının tamamı; envanter, giyili ve ejderha taşı eşyaları. Depo kapsam dışı |
| `SetMoney { player_id, gold, cheque }` | `MoneySet { money, in_game }` | yeni değeri koyar, `None` dokunmaz; sınır `GOLD_MAX`, `CHEQUE_MAX` |
| `EditItem { player_id, item_id, count, bonuses, stones }` | `ItemEdited { before, item, in_game }` | `None` dokunmaz, hepsi `None` ise `NothingToDo`. `bonuses` eskilerin hepsinin yerine geçer; `stones` yuva sırasıyladır, 0 yuvayı boşaltır. Envanter, giyili ve ejderha taşı eşyaları; depo kapsam dışı. `sockets` ham yuva değerleridir (0 kapalı, 1 boş, yoksa taş) |
| `SetBiologist { player_id, mission, collected, end_wait }` | `BiologistSet { before, progress, in_game }` | `None` dokunmaz; başka göreve geçince teslim ve bekleme sıfırlanır. Görev 0..=görev sayısı (sonuncusu "hepsi bitti"), teslim gerekenden az; aşan değer `BadAmount { maximum }` |
| `Kick { player_id }` | `Kicked` | önce kaydeder |
| `Announce { text }` | `Announced { reached }` | tek satır, en çok 255 karakter, windows-1254'e çevrilebilmeli; bütün kanallar |

- Ret bir yanıttır: `Failed { failure }` (`ManagementFailure`, nedenler tipli). **`OutcomeUnknown` dışında hiçbir ret bir şey
  değiştirmez.** `OutcomeUnknown`: çekirdek 5 saniyede yanıt vermedi, işlem yapılmış olabilir; yinelemeden önce durum denetlenir.
- **Eşya düzenleme kuralları** tek yerdedir: `hyunasf_game_service::management::edited_item` (yuva sayısı `stone_socket_count`), eşya
  verme ile ortak. Yığın 1-200; yığılmayan eşyada adet 1, yığılanda efsun yok; en çok 7 efsun; yalnız `ITEM_METIN` takılır;
  değişmeyen yuvaya (kırık taş, kapalı yuva) dokunulmaz. Biyolog kuralı `hyunasf_protocol::management::BiologistChange::apply`.
  Biyologun kendisi sunucuda henüz yok: ilerleme kaydedilir, client'a bir şey gitmez.
- **Eski sunucu, yeni istek:** `EditItem` ve `SetBiologist` tanımayan (2026-12-25'ten eski) db servisi bağlantıyı kapatır; hiçbir
  şey değişmez. Kanalın sürüm numarası değişmedi, eski istekler iki yönde de çalışır.
- `ClientError`'dan sonra bağlantı kullanılmaz, yeniden bağlanılır.
- `in_game: false`: kayıtlı karakter değişti, oyuncu girince görür.

## Kod

| Yer | İş |
|---|---|
| `src/shared/protocol/src/management.rs` | istek, yanıt, çekirdek emirleri, sınırlar |
| `src/shared/management` | selamlaşma, imzalı oturum, araç tarafı |
| `src/db/src/management/{server,actions,orders}.rs`, `presence.rs` | port ve kayıt; işin kendisi; emir ve yanıt; kim nerede |
| `src/game/src/management.rs`, `connection/orders.rs` | emri alma, eşyayı yapma ve düzenleme; karaktere uygulama |
| `src/db/src/cache/service.rs` (`write_character`) | bir karakterin bekleyen satırlarını hemen yazma |

Testler: `tests/unit/{db,game,shared}/**/management*`, `tests/gamemaster/management.rs`, `tests/database/management_flow.rs`.
