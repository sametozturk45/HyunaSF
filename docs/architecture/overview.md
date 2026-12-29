# Mimari

## Çalışma zamanı topolojisi

```
                      +------------------+
   Windows client --> |  auth  (30001)   |--+
   (değiştirilmedi)   +------------------+  |  GD_SETUP / GD_AUTH_LOGIN
        |                                   v
        |  +---------------------+    +-----------+     +-----------+
        +->| chN-coreK (kanal    |--->|    db     |---->|  MariaDB  |
           | çekirdekleri)       |    |  (30000)  |     |   10.6    |
           +---------------------+    +-----------+     +-----------+
              ^   P2P (çekirdekler arası)  |
              +----------------------------+ db, MAP_LOCATIONS / P2P duyurularını yayınlar
```

- **auth**: giriş sunucusu (`hyunasf-game-service`, `AUTH_SERVER` anahtarı ile auth rolünde).
- **chN-coreK**: kanal N'in K. çekirdeği; her çekirdek haritaların bir bölümünü barındırır. Aynı ikili, farklı rol.
- **db**: tek yetkili veri katmanı. Çekirdekler MariaDB'ye doğrudan gitmez.
- Hepsi tek compose ağında; yaşam döngüleri bağımsızdır ([docs/configuration/channels.md](../configuration/channels.md)).

## Depo yerleşimi

| Yol | İçerik |
|---|---|
| `src/shared/common` | Legacy config ayrıştırıcı (+ ortam override'ı), loglama, kapanma sinyali, MariaDB bağlantı yardımcıları |
| `src/shared/protocol` | `DbFrameCodec`, `WireCodec` tabanı, **üretilmiş** paket tipleri/başlıklar/sabitler (`src/generated/`) |
| `src/shared/crypto` | DH2, 13 blok şifre, CTR, `Cipher` durum makinesi |
| `src/shared/management` | Yönetim kanalının oturumu ve araç tarafı ([management-channel.md](management-channel.md)) |
| `src/shared/proto` | item/mob proto okuyucuları ([docs/architecture/proto-tables.md](proto-tables.md)) |
| `src/db` | DB servisi (kütüphane + ikili) |
| `src/game` | Game/auth çekirdeği (şimdilik: db'ye kayıt + dinleyiciler) |
| `tools/protocol-gen` | C++ başlıklarından Rust tipleri üreten araç |
| `tools/crypto-oracle` | Gerçek Crypto++ ile referans vektör/interop |
| `tools/proto-tables` | Proto isim tablolarını C++ kaynağından çıkarır |
| `tools/test-db.sh` | Geçici MariaDB ile DB testleri |
| `tools/docker/compose/`, `src/docker-compose.yml`, `src/Dockerfile` | Konteyner yığını |
| `config/` | Legacy biçimli ayar dosyaları |
| `tools/docker/mariadb/init/` | MariaDB tohum şemaları ve verisi |
| `extern/legacy/` | Orijinal sunucu kaynağı ve MariaDB veri dizini (referans, derlenmez) |
| `extern/Source/` | Orijinal client + client kaynağı (13 GB, `.gitignore`'da) |
| `docs/` | Bu belgeler |

## Crate bağımlılıkları

```
hyunasf-common      <-- (bağımsız)
hyunasf-protocol    <-- (bağımsız)
hyunasf-crypto      <-- (bağımsız)
hyunasf-proto       --> protocol (ItemTable/MobTable)
hyunasf-db-service  --> common, protocol
hyunasf-game-service--> common, protocol         (crypto, oyun fazında bağlanacak)
protocol-gen        --> (yalnızca geliştirme aracı, çalışma zamanına girmez)
```

## Temel tasarım kararları ve desenler

| Desen | Nerede | Neden |
|---|---|---|
| **Kod üretimi** | `protocol-gen` | 427 struct'ın elle yazımı hataya açık ve DRY değil; C++ derleyicisi doğruluk kaynağı |
| **Command + Registry** | `dispatch::HandlerRegistry` | `header -> handler` tablosu, handler başına tek sorumluluk (SRP), yeni paket = yeni handler (OCP) |
| **Strategy** | `ExecutionMode` (Sequential/Concurrent/Immediate) | Handler kendi yürütme modelini seçer |
| **Observer** | `PeerLifecycleListener`, `AccountSessionListener` | `GD_SETUP`/logout birçok sisteme dokunur; her dilim kendi dinleyicisini kaydeder, çekirdek koda dokunulmaz |
| **Repository** | `repository::account::AccountRepository` | SQL tek yerde; handler'lar SQL yazmaz; bind parametreleri |
| **Actor** (peer başına) | `server::run_session` + `PeerHandle` | Kareler okunup sıraya konur, bir görev sırayla işler; yazma ayrı görev + kuyruk |
| **Durum makinesi** | `crypto::Cipher` (`Idle → Prepared → Active`) | Geçersiz geçişler tip düzeyinde hata |
| **Katmanlı config** | `LegacyConfig` + `HYUNASF_*` | Tek ortak dosya, örnek başına env değerleri |

## Eşzamanlılık modeli

- Tokio çok iş parçacıklı çalışma zamanı. Her bağlı peer için: bir **okuma döngüsü** (kareleri sırayla işler)
  ve bir **yazma görevi** (`mpsc` kuyruğunu soketine boşaltır).
- Aynı peer'in kareleri **sıralı** işlenir (bir handler bitmeden sonraki kare başlamaz). Bu, orijinal tek iş
  parçacıklı döngünün sıra garantisini korur (ör. `PLAYER_SAVE` → `PLAYER_LOAD`).
- `ExecutionMode::Immediate` kareleri (çekirdekler arası iletim, `handlers/core_relay.rs`) sıradakileri beklemeden işlenir.
- Salt-okuma handler'ları `ExecutionMode::Concurrent` ile gelen kareleri bloklamadan çalışabilir.
- Paylaşılan durum (`DbState`) kısa süreli `Mutex`/`RwLock` kilitleri ile korunur; **kilit tutulurken `await` yapılmaz**.
- Hatalı bir paket bağlantıyı kapatmaz (kareler uzunluk-sınırlı, akış bozulmaz); hata loglanır.

## Kod kuralları

1. Tüm isimler İngilizce ve tam anlamlı; kısaltma yok (domain terimleri `vid`, `vnum`, `pid` istisna).
2. Yorumlar bol ve İngilizce; "ne" değil "neden" açıklanır.
3. Orijinal davranışlardan sapma (güvenlik düzeltmesi, doğrulama) yorumla ve ilgili belgede işaretlenir.
4. Hata yutulmaz: `unwrap_or(0)` gibi sessiz varsayılanlar yerine hata yayılır.
5. `cargo clippy --workspace --all-targets` sıfır uyarı olmalıdır.
