# F3.S4: oyuncu verisi ve write-behind cache — analiz ve öneri

Durum: **KARARLAR VERİLDİ, S4a UYGULANIYOR**. Kaynak: `db/src/Cache.cpp`, `common/cache.h`,
`ClientManager.cpp` (cache fonksiyonları, `Process`), `ClientManagerPlayer.cpp`.

## 1. Orijinal davranış

### Cache şablonu (`common/cache.h`)

Her kayıt: `veri`, `m_bNeedQuery` (kirli), `m_lastUpdateTime` (son erişim/yazma), `m_lastFlushTime`, `m_expireTime`.

| İşlem | Davranış |
|---|---|
| `Put(yeni)` | veriyi kopyalar, erişim zamanını yeniler, **kirli** işaretler (SQL yok) |
| `Get(bUpdateTime)` | erişim zamanını yeniler (isteğe bağlı) |
| `CheckFlushTimeout()` | kirli **ve** son flush'tan beri `expireTime` geçti |
| `CheckTimeout()` | son erişimden beri `expireTime` geçti (boşta) |
| `Flush()` | kirliyse `OnFlush()` (SQL) çalışır, kirli bayrağı iner |

### İki cache

| Cache | Anahtar | Süre (varsayılan) | Yazılan SQL |
|---|---|---|---|
| `CPlayerTableCache` (`TPlayerTable`) | `pid` | `PLAYER_CACHE_FLUSH_SECONDS` = **420 sn** (7 dk), en çok 1800 | `UPDATE player SET ... WHERE id=` (`CreatePlayerSaveQuery`) |
| `CItemCache` (`TPlayerItem`) | item `id`, ayrıca sahibe göre **küme** (`m_map_pkItemCacheSetPtr[pid]`) | `ITEM_CACHE_FLUSH_SECONDS` = **300 sn** (5 dk), en çok 1800 | `INSERT ... ON DUPLICATE KEY UPDATE` (silme: `DELETE FROM item`) |

Mantık, `Process()` içinde **her saniye** çalışan zamanlayıcılarla yürür:

- `UpdatePlayerCache`: boşta kalan (`CheckTimeout`) oyuncu için flush + item kümesi güncelleme; yoksa kirli ve süresi dolmuşsa flush.
- `UpdateItemCache`: süresi dolmuş kirli eşyaları flush eder, **tick başına sayı sınırıyla** (`m_iCacheFlushCountLimit`, en az 10) SQL'i yüklemeden.
- `UpdateLogoutPlayer`: logout'tan `g_iLogoutSeconds` (**600 sn**) sonra o oyuncunun item kümesini ve oyuncu kaydını flush edip **cache'ten atar**.

### Yazma yolları

- `GD_PLAYER_SAVE` → `PutPlayerCache` → yalnızca kirli işaretler (SQL **yok**, flush zamanlayıcıyla).
- `GD_ITEM_SAVE` → eşyanın sahibinin **item kümesi yüklüyse** `PutItemCache` (kirli, gecikmeli); küme yoksa **hemen yazılır** (write-through).
  *Safebox/mall* (ve Ikarus) eşyaları cache'e **hiç girmez**: anında `INSERT ... ON DUPLICATE KEY UPDATE`.
- `GD_ITEM_DESTROY` → cache'te varsa `Delete()` (vnum=0 işaretler, **anında** `DELETE`); yoksa doğrudan SQL `DELETE`.
- `GD_ITEM_FLUSH` → tek eşyayı hemen flush eder. `GD_FLUSH_CACHE` → oyuncunun kaydını + item kümesini flush edip **atar**.

### Okuma yolu (`GD_PLAYER_LOAD`)

1. Hesabın logout kayıtları silinir (oyuncu geri döndü, atılmayacak).
2. Oyuncu cache'te **varsa**: hesap oynuyorsa/kayıt yoksa `PLAYER_LOAD_FAILED`; yoksa cache'teki veri (kaydedilmemiş değişiklikler dahil) döner,
   item kümesi varsa cache'ten, yoksa `item`, `quest`, `affect` tablolarından yüklenir.
3. Cache'te yoksa SQL'den birleşik yüklenir (`player` + `item` + `affect` + `quest`) ve cache'e konur.

SQL'den yalnızca `INVENTORY, EQUIPMENT, DRAGON_SOUL_INVENTORY, BELT_INVENTORY, SWITCHBOT` pencereleri yüklenir.

### Kapanış

Ana döngü bittiğinde (`Destroy`) tüm oyuncu ve item cache'leri **flush edilir**. Yani *temiz* kapanışta veri kaybı yoktur.

## 2. Orijinaldeki riskler

| Risk | Açıklama |
|---|---|
| **Çökmede veri kaybı** | db süreci çökerse (kill -9, OOM, makine kapanması) en çok **7 dk oyuncu / 5 dk eşya** değişikliği kaybolur. Günlük (journal) yok. |
| **SQL hatası sessizce yutulur** | Flush `ReturnQuery` ile asenkron gider, sonuç kontrol edilmez ve **yeniden denenmez**; kirli bayrağı sorgu atılır atılmaz iner. MariaDB o an düşükse veri kaybolur. |
| Eşya sahibi değişimi | `PutItemCache` sahip değişince eski kümeden çıkarıp yenisine ekler; arada çökme/yarış olursa eşya iki kümede ya da hiçbirinde kalabilir. |
| Tek iş parçacığı varsayımı | Kilit yok; Rust'ta paylaşılan durum açıkça kilitlenmeli. |
| Giriş listesi cache'i tercih eder | `LOGIN_BY_KEY` oyuncu listesinde cache'teki taze değerler kullanılır (şu an `TODO(S4)`). |
| Kapanış | `docker stop` SIGTERM gönderir; flush yalnızca sinyal işlenip döngü temiz biterse çalışır, **10 sn sonra SIGKILL** gelir (Docker varsayılanı). |

## 3. Önerilen Rust tasarımı

Davranışı birebir korur, riskleri kapatır.

```
PlayerCache  : HashMap<Pid, Entry<PlayerTable>>     (tek Mutex; kısa kritik bölümler, await yok)
ItemCache    : HashMap<ItemId, Entry<PlayerItem>> + HashMap<Pid, HashSet<ItemId>> (sahip kümesi)
Entry<T>     : { data, dirty, last_access, last_flush }
CacheFlusher : tokio görevi, her 1 sn: UpdatePlayerCache / UpdateItemCache / UpdateLogoutPlayers (orijinal mantık)
PlayerStore  : trait (SQL işlemleri) - testte sahte, üretimde sqlx
```

- **Sıra ve tutarlılık**: önceki karar gereği peer başına sıralı işleme; cache db içinde tek olduğundan çekirdekler arası geçişte
  (A kaydeder, B yükler) tutarlıdır.
- **Zaman**: `tokio::time` ile; testler `time::pause()` ile saatleri ilerletir (7 dk beklemeden).
- **Sınır**: item flush'ı tick başına sınırlı (orijinaldeki `m_iCacheFlushCountLimit`).
- **Yazma**: bind parametreli SQL; item flush'ı aynı tick'tekileri **toplu** (`INSERT ... VALUES (...),(...) ON DUPLICATE KEY UPDATE`)
  yazabilir (performans iyileştirmesi).
- **Hata**: flush başarısız olursa kayıt **kirli kalır**, üstel geri çekilmeyle yeniden denenir, hata sayacı loglanır (orijinalde kayıp).
- **Kapanış**: SIGTERM'de `flush_all()` + `stop_grace_period` artırılır (compose: 60 sn). Flush bitmeden süreç çıkmaz.
- **Gözlemlenebilirlik**: kirli kayıt sayısı, en eski kirli yaş, flush hatası sayacı (log; ileride metrik).
- **Giriş listesi**: `PlayerSummaryProvider` Strategy arayüzü; `LOGIN_BY_KEY` önce cache'e bakar (`TODO(S4)` kapanır).

## 4. Kararlar (VERİLDİ)

| Konu | Karar |
|---|---|
| Çökme koruması | **Orijinal gibi** (günlük yok; 7 dk oyuncu / 5 dk eşya penceresi). Redis/WAL **kullanılmayacak**: cache RAM'de, bir `EntryStore` trait'inin arkasında; ileride gerekirse Redis eklenebilir (handler'lar değişmez) |
| Anında yazılanlar | **Orijinal kapsam** (safebox/mall ve silme anında; küme yoksa eşya anında) |
| SQL hata politikası | **Orijinal gibi**: kirli bayrağı SQL atılmadan iner, hata loglanır ve atılır (yeniden deneme yok) |
| Süreler | Orijinal varsayılanlar: oyuncu 420 sn, eşya 300 sn, logout 600 sn, tick başına en çok 200 eşya flush'ı |
| Kapanış | Temiz kapanışta flush (orijinal `Destroy`); SIGTERM bu temiz çıkış yolunu tetikler |
| Sapma (bellek sızıntısı) | Küme olmadan gelen eşya anında yazılır **ve cache'te tutulmaz** (orijinal haritada sonsuza dek tutuyordu); gözlenebilir sonuç aynı |

Aşağıdaki "Orijinaldeki riskler" ve "Önerilen tasarım" bölümleri **tartışma kaydı** olarak durur; geçerli olan yukarıdaki tablodur.

## 4a. (Eski) Kararlar (sizden)

1. **Çökme koruması seviyesi**
   - **(a) Orijinal gibi**: günlük yok, çökmede ≤7/5 dk kayıp. *En basit, birebir davranış.*
   - **(b) Kısa varsayılan süreler**: oyuncu 60 sn, eşya 30 sn (ayarlanabilir); kayıp penceresi 7× küçülür, SQL yükü artar. *Ucuz, önerim.*
   - **(c) Yazma-önce günlük (WAL)**: her `PLAYER_SAVE`/`ITEM_SAVE` yerel bir günlük dosyasına eklenir, açılışta tekrar oynatılır;
     çökmede kayıp ≈ 0. *En sağlam ama en karmaşık ve diske yazma maliyeti var; ayrı bir dilim olarak sonra eklenebilir.*
   - Önerim: **(b) şimdi, (c) gerekirse sonra** (mimari günlüğü sonradan eklemeye uygun).
2. **Kritik işlemlerde write-through**: altın/eşya ticareti ve eşya silme gibi işlemleri anında SQL'e yazmak.
   Orijinal yalnızca safebox/mall ve silmeyi anında yazıyordu. Önerim: **orijinal kapsam**, listeyi sizinle genişletirim.
3. **SQL hata politikası**: yukarıdaki "kirli kal + yeniden dene" (öneri) mi, yoksa orijinal gibi "at ve devam et" mi? Önerim: **yeniden dene**.
4. **Kapanış**: SIGTERM'de tam flush + `stop_grace_period: 60s` (öneri). Onaylıyor musunuz?

## 5. Dilimler (onaydan sonra)

| Dilim | İçerik |
|---|---|
| **S4a** | Cache çekirdeği: `Entry`, `PlayerCache`, `ItemCache`, sahip kümesi, `CacheFlusher`, logout zamanlayıcısı, kapanış flush'ı. Saat kontrollü testler. Protokol yok. |
| **S4b** | Eşya handler'ları: `ITEM_SAVE` (write-through kuralları), `ITEM_DESTROY`, `ITEM_FLUSH`, safebox/mall anlık yazma; `item` tablosu SQL'i |
| **S4c** | Oyuncu: `PLAYER_LOAD` (cache + SQL: `player`, `item`, `affect`, `quest`), `PLAYER_SAVE`, `ADD/REMOVE_AFFECT`, `QUEST_SAVE`, `LOGIN_BY_KEY` cache tercihi |
| **S4d** | `PLAYER_CREATE`, `PLAYER_DELETE`, `FLUSH_CACHE`, logout entegrasyonu (`AccountSessionListener`), geçişte sahip değişimi |

Doğrulama: saat kontrollü birim testleri (zaman aşımları), sahte `PlayerStore` ile hata/yeniden deneme testleri, MariaDB'ye karşı
`LOAD→SAVE→(flush)→LOAD` uçtan uca testleri, kapanışta flush testi.

## 5. Uygulama durumu

### S4a — önbellek çekirdeği (TAMAM)

`src/db/src/cache/`:

| Dosya | Görev |
|---|---|
| `entry.rs` | `CacheEntry<V>`: orijinal `cache<T>` (kirli bayrağı, son erişim/flush, `MIN(1800, süre)`); `tokio::time::Instant` kullanır, testler saati dondurur |
| `store.rs` | `EntryStore` trait'i (Strategy) + `MemoryEntryStore` (RAM, artan anahtar sırası = orijinal `std::map`) |
| `item.rs` | `ItemCache`: sahip kümeleri, sahip değişimi, kümesiz eşyada anında yazma, vnum 0 = DELETE, tick başına limit. Saf durum makinesi; yazmaları `ItemWrite` olarak döndürür |
| `player.rs` | `PlayerCache` (zaman aşımı → flush + eşya kümesi flush, aksi halde flush süresi) ve `LogoutTracker` (600 sn) |
| `persistence.rs` | `CachePersistence` trait'i (SQL tarafı; S4b/S4c'de doldurulur), `NullPersistence` |
| `service.rs` | `CacheService` cephesi, saniyelik `run_flusher`, kapanışta `flush_all`; SQL hatası loglanıp atılır |
| `settings.rs` | `PLAYER_CACHE_FLUSH_SECONDS`(420) / `ITEM_CACHE_FLUSH_SECONDS`(300) / `CACHE_FLUSH_LIMIT_PER_SECOND`(200, en az 10) |

`DbState.cache` olarak bağlandı; `main.rs` flusher'ı başlatır, SIGTERM/SIGINT'te durdurup tüm kirli kayıtları yazar.
21 birim testi (süre sınırları, tick limiti, sahip değişimi, logout, kapanış flush'ı).

Orijinalden tek bilinçli sapma: sahip kümesi olmadan gelen eşya anında yazılır ve RAM'de **tutulmaz** (orijinal haritada sonsuza dek tutuyordu).

Sıradaki: S4b (eşya handler'ları + `item` SQL) → S4c (oyuncu yükle/kaydet) → S4d (oluştur/sil/logout entegrasyonu).

### S4b — eşya paketleri (TAMAM)

* `repository/item.rs` (`ItemRepository`): `INSERT … ON DUPLICATE KEY UPDATE` (tüm değerler bind; orijinaldeki gibi 6 socket, 7 attr, look) ve `DELETE`. HyunaSF eki (2026-12-21, `docs/plans/apply-random.md` AR3): attr'lardan sonra eşyanın atılan rastgele temel efsunları, 3 × (`random_apply_typeN` `u8`, `random_apply_valueN` `i16`, `random_apply_pathN` `u8`); kolonlar `tools/docker/mariadb/init/30_item_apply_random.sql` ile gelir (eski hacimde bir kez elle çalıştırılır), hepsi 0 = atılmamış. `is_directly_persisted_window`: SAFEBOX, MALL, IKASHOP_{OFFLINESHOP,SAFEBOX,AUCTION}.
* `handlers/item.rs`: `GD_ITEM_SAVE` (doğrudan pencereler: önbellekteki kopya atılır + anında SQL; diğerleri `put_item`), `GD_ITEM_DESTROY` (id, pid → anında DELETE), `GD_ITEM_FLUSH` (tek eşyayı yaz). Yanıt yok; SQL hatası loglanıp atılır.
* `SqlCachePersistence`: eşya yazımları gerçek SQL'e gider; `save_player` `TODO(S4c)`.
* `DbState.items` (doğrudan erişim) ve `DbState.cache` SQL'e bağlı.
* Testler: `tests/item_flow.rs` (4 test, gerçek MariaDB: safebox anında, envanter önbellekte bekler → FLUSH → DESTROY, sahipsiz eşya anında, kapanış flush'ı).

Not: `item.window` SQL'de ENUM; orijinal gibi tamsayı bind edilir (C++ değeri = ENUM sırası, test `window+0` ile doğrular).

### S4c — oyuncu yükleme/kaydetme (TAMAM)

* `repository/player.rs` (`PlayerRepository`): `load` (CAST'li SELECT, sütun sırası = `decode_row`) ve `save` (orijinal `CreatePlayerSaveQuery` sütun kümesi + `last_play=NOW()`, hepsi bind). Blob sütunlar (`skill_level`, `quickslot`, `battlepass*`, `flower_event`) C++ dizilerinin ham baytlarıdır; kısa blob sıfırla doldurulur (orijinal taşma okuyordu). Yüklemede `sub_skill_point` seviye ve alt-beceri seviyelerinden yeniden hesaplanır, `skills[123]` sıfırlanır. `gold` NULL olabilir → 0.
* `repository/item.rs`: `load_for_owner` (INVENTORY/EQUIPMENT/DRAGON_SOUL/BELT/SWITCHBOT pencereleri), `repository/quest.rs`, `repository/affect.rs`.
* `SqlCachePersistence.save_player` artık gerçek SQL'e yazar.
* `handlers/player.rs`: `GD_PLAYER_LOAD` (cache öncelikli; cevap sırası PLAYER_LOAD_SUCCESS → NEED_LOGIN_LOG → ITEM_LOAD → QUEST_LOAD → AFFECT_LOAD; `logoff_interval` = önbellekte boşta kalma süresi), `GD_PLAYER_SAVE` (yalnız cache), `GD_QUEST_SAVE` (0 = sil, değilse REPLACE; anında), `GD_ADD_AFFECT` (REPLACE), `GD_REMOVE_AFFECT`.
* `LoginRegistry`: `begin_play`, `note_last_player`, `player_ids_of_account`. `LOGIN_BY_KEY` karakter listesinde önbellekteki oyuncu durumunu SQL satırlarının önüne koyar (eski `TODO(S4)` kapandı).
* Orijinal davranışlar korundu: oyuncu satırı SQL'den yüklenince önbelleğe girmez (yalnız PLAYER_SAVE koyar); önbellek-isabeti yolunda quest sorgusu `lValue<>0` süzer, SQL yolunda süzmez; yeniden girişte önbellek logout sayacı iptal edilir.
* Sapmalar: (1) başarısız yüklemede (bilinmeyen karakter / hesap zaten oynuyor / SQL hatası) yalnızca `PLAYER_LOAD_FAILED` gönderilir; orijinal arkadan item/quest/affect cevapları da yollayıp o oyuncu için bir eşya kümesi sızdırıyordu. (2) Premium süreleri sıfır (faturalama sunucusu yok). (3) SQL hatasında orijinal hiç cevap vermeyip istemciyi bekletiyordu; burada FAILED döner.
* Ertelendi: yükleme sonrası orijinalin tetiklediği ItemAward (S5), Ranking/FatalFury/ArenaLeague (S7), Ikashop yükleme paketleri (S7).
* Testler: `tests/player_flow.rs` (4 gerçek MariaDB testi) + birim testleri (sub-skill hesabı, kısa blob, logoff_interval).

### S4d — karakter oluşturma/silme ve logout sayacı (TAMAM)

* `repository/character.rs` (`CharacterRepository`): oluşturma adımları (`slot_player_id`, `name_exists`, `insert`, `assign_slot`, geri alma) ve silme adımları (`find_in_slot`, `archive`, `clear_slot`, `purge`). Tüm değerler bind.
* `handlers/character.rs`:
  * `GD_PLAYER_CREATE`: hesap başına 30 sn bekleme (`CreateThrottle`, yalnız başarılı oluşturmada kaydedilir), slot dolu/isim alınmış → `CREATE_ALREADY`, bilinmeyen hesap/geçersiz slot/SQL hatası → `CREATE_FAILED`; başarıda `CreateSuccess` (seviye cevapta her zaman 1, orijinal gibi). `part_main = part_base`.
  * `GD_PLAYER_DELETE`: login kaydı, özel kod (social_id'nin son 7 hanesi), seviye sınırları (`PLAYER_DELETE_LEVEL_LIMIT`, yeni `PLAYER_DELETE_LEVEL_LIMIT_LOWER`; önce önbellekteki seviye, sonra SQL'deki), `player_deleted` arşivi, önbelleğin yazılmadan atılması (oyuncu satırı + eşya kümesi için DELETE), slot boşaltma, ardından player/item/quest/affect/guild_member/myshop_pricelist/messenger_list temizliği. Geçersiz istek (boş login, player_id 0, slot ≥ 5) orijinal gibi cevapsız.
  * `PlayerCacheLogoutListener` (`AccountSessionListener`): hesabın tüm karakterleri için 600 sn'lik boşaltma sayacını başlatır (`main.rs` ve test yardımcısında kayıtlı).
* `GD_FLUSH_CACHE` (`QUERY_FLUSH_CACHE`): orijinalde hiçbir paket başlığına bağlı değil (ölü kod), taşınmadı.
* **Şema bulgusu:** kapsamdaki `player_deleted` tablosunun sütun sırası `player` ile farklı ve `battlepass`, `battlepass_elite`, `flower_event` orada `int(11) NOT NULL`. Orijinalin `INSERT … SELECT *` ifadesi bu yüzden bu şemayla her zaman hata verirdi (silme hiç çalışmazdı). `archive` sütunları ada **ve tipe** göre eşler; uyuşmayan üç sütun arşive kopyalanmaz. **Çözüldü:** `tools/docker/mariadb/init/10_srv1_player.sql` içindeki `player_deleted` artık `player` ile birebir aynı (yalnız `id` AUTO_INCREMENT değil). Bu şema yalnızca boş bir veritabanı hacmi ilk kurulduğunda uygulanır; eski hacimlerde tablo elle `player` ile eşlenmeli veya hacim yeniden kurulmalı. `archive` yine de ada+tipe göre eşlediği için eski tabloyla da çalışır.
* Ertelendi: silme öncesi Ikarus offline mağaza denetimi (S7), `RankingManager::DeletePlayer` (S7).
* Testler: `tests/character_flow.rs` (5 gerçek MariaDB testi) + `create_throttle` birim testi + `discard_owner_set` birim testi. Test yardımcısı artık günlük çıktısını başlatır (`RUST_LOG=info` ile hata akışları okunabilir).

## 6. S4 özeti
S4a–S4d tamamlandı: önbellek çekirdeği, eşya/oyuncu/quest/affect paketleri, karakter oluşturma/silme ve logout sayacı. Kalan orijinal ek yükler (ItemAward, Ranking/FatalFury/ArenaLeague, Ikashop) S5–S7'de.
