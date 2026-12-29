# Faz 3 / S5 — yardımcı paketler (safebox, atlar, bayraklar, ...)

Durum: **S5a tamam** (küçük yardımcılar, myshop fiyat listesi, priv); safebox/mall (S5b) ve item award (S5c) sırada.

## S5a — tamamlananlar

| Paket | Davranış (orijinal gibi) | Kod |
|---|---|---|
| `GD_UPDATE_HORSE_NAME` | `REPLACE INTO horse_name`, ardından **gönderen hariç** tüm kurulu çekirdeklere `DG_UPDATE_HORSE_NAME` | `handlers/horse_name.rs`, `repository/horse_name.rs` |
| `GD_REQ_HORSE_NAME` | `DG_ACK_HORSE_NAME` (isimsiz at: boş isim) | aynı |
| `GD_SET_EVENT_FLAG` | önce **gönderen dahil** tüm kurulu çekirdeklere iletilir; sonra bellekte güncellenir, değiştiyse `quest` (dwPID=0) satırı yazılır. `track` içeren, `achievement_reload` ve `worldboss_` bayrakları yalnız iletilir, saklanmaz | `handlers/event_flag.rs`, `event_flags.rs` |
| Kurulumda bayrak tekrarı | `GD_SETUP` sonunda tüm bayraklar yeni çekirdeğe gönderilir (`EventFlagSetupListener`) | aynı |
| `GD_UPDATE_CHANNELSTATUS` / `GD_REQUEST_CHANNELSTATUS` | port → durum haritası (port sırasıyla), `DG_RESPOND_CHANNELSTATUS` = `i32 adet` + `(u16 port, u8 durum)` | `handlers/channel_status.rs`, `channel_status.rs` |
| `GD_MONEY_LOG` | (tür, vnum) başına toplanır; saatte bir **en yeni bağlı çekirdeğe** `DG_MONEY_LOG` olarak verilir (çekirdek yoksa bellekte kalır) | `handlers/economy.rs`, `money_log.rs` |
| `GD_REQUEST_CHARGE_CASH` | `UPDATE account SET cash/mileage = ... + amount` (hesap veritabanı); geçersiz tür yok sayılır | `handlers/economy.rs`, `repository/wallet.rs` |
| `GD_BLOCK_CHAT` | isimden karakteri bulur, 223 numaralı affect'i süreyle ekler | `handlers/player.rs` |

`PeerRegistry::forward` orijinal `ForwardPacket`'in karşılığıdır (kanalı olmayan çekirdeklere gitmez, istenirse gönderen hariç).

### Sapmalar / notlar
* Money log türü aralık dışıysa yok sayılır (orijinal dizinin dışına yazıyordu).
* `account` tablosuna `mileage bigint(20) NOT NULL DEFAULT 0` sütunu eklendi (`tools/docker/mariadb/init/20_account_mileage.sql`; dump dosyasındaki konumsal INSERT'ler bozulmasın diye dump'a değil, ayrı göç dosyasına); hem cash hem mileage yüklemesi çalışır. Eski veritabanı hacimlerinde elle `ALTER TABLE account ADD COLUMN mileage bigint(20) NOT NULL DEFAULT 0 AFTER cash;` gerekir.
* Event flag adları latin1 bayt olarak saklanır/okunur.
* Billing paketleri (`GD_BILLING_EXPIRE`, `GD_BILLING_CHECK`): faturalama sunucusu olmadığı ve premium süreleri tutmadığımız için bilinçli olarak **taşınmadı**.
* Testler: `tests/helpers_flow.rs` (5 gerçek MariaDB testi) + birim testleri (event flag, channel status, money log).

## S5a — myshop fiyat listesi

* `GD_MYSHOP_PRICELIST_UPDATE` / `GD_MYSHOP_PRICELIST_REQ` → `DG_MYSHOP_PRICELIST_RES` (başlık + girişler). Fazla giriş (>40) yok sayılır.
* Üçüncü bir write-behind önbellek (`cache/price_list.rs`): ilk erişimde SQL'den yüklenir (temiz), güncelleme birleştirilir (yeni girişler önde, güncellenmeyen eskiler kapasite kadar arkada), kirli olur; **540 sn** sonra (`ITEM_PRICELIST_CACHE_FLUSH_SECONDS`) önce `DELETE`, sonra her giriş için `REPLACE` ile yazılıp önbellekten atılır. Temiz listeler önbellekte kalır (orijinal davranış). Kapanışta kirliler yazılır.
* `CachePersistence` trait'ine `save_price_list` eklendi.

## S5a — priv (bonus) yöneticisi

* `priv_manager.rs`: saf durum makinesi (zaman parametreli). Kurallar orijinalden: lonca grantı her zaman öncekini değiştirir, süresi dolunca (değer ≠ 0 ve hâlâ güncelse) değeri 0 olarak duyurulur; değeri 0 olan lonca grantı hiç kaldırılmaz/duyurulmaz; imparatorlukta negatif süre 0 sayılır ve eski grant geçersizdir; karakter privi tür başına bir tane, değer 0 yok sayılır, süre iyi için 2 saat / kötü için 1 saat.
* Yayın: tüm bağlı çekirdeklere (en yeni önce); log bayrağı yalnızca ilk çekirdekte 1. Kurulumda aktif privler her biri log=1 ile tekrar gönderilir (`PrivSetupListener`; orijinal sıra: priv → event flag).
* Kalıcılık: `priv_settings` (common DB) tablosu (orijinal `ENABLE_DEFAULT_PRIV`); açılışta süresi dolanlar silinir, kalanlar kalan süreyle geri yüklenir. Her istek (grant başarısız olsa bile) tabloya yazılır.
* Sapma: imparatorluk numarası ≥ 4 ise yok sayılır (orijinal dizinin dışına yazıyordu).
* Dosyalar: `handlers/priv_handlers.rs`, `repository/priv_settings.rs`.
* Test: `privs_are_broadcast_stored_and_replayed_to_late_cores` (gerçek MariaDB) + 5 birim testi.

## S5b — safebox + mall

* `GD_SAFEBOX_LOAD` / `GD_MALL_LOAD` → `DG_SAFEBOX_LOAD` / `DG_MALL_LOAD` (11 baytlık `SafeboxTable` + `PlayerItem` dizisi) veya `DG_SAFEBOX_WRONG_PASSWORD` (boş gövde). `GD_SAFEBOX_SAVE` yalnız altını yazar, `GD_SAFEBOX_CHANGE_SIZE`, `GD_SAFEBOX_CHANGE_PASSWORD` (yanıt: 1 bayt bayrak).
* Parola kuralları: satır yoksa yalnız `000000`; saklı parola boşsa `000000`; aksi halde birebir (büyük/küçük harf duyarlı), açarken de değiştirirken de. Mall boyutu satır varsa hep 1; satır yoksa 0.
* Altın yüklemede okunmaz (orijinalde sorgudan çıkarılmıştı), yanıtta 0 gider; `SAFEBOX_SAVE` yine de `gold` sütununu günceller.
* Eşyalar `item` tablosundan `window` = SAFEBOX/MALL ile yüklenir (`ItemRepository::load_for_window`, `load_for_owner` ile ortak çözümleme). Yazma tarafı S4b'de doğrudan SQL.
* **Sapma:** orijinal `CHANGE_SIZE` yanıtı hiç göndermiyordu (`uiNumRows` INSERT/UPDATE için hep 0), yani oyun genişletilmiş depoyu bir sonraki yüklemeye kadar öğrenmiyordu. Rust portu başarıda `DG_SAFEBOX_CHANGE_SIZE` (yeni boyut) yanıtlar. Orijinali istenirse `SafeboxChangeSizeHandler` içindeki `send_raw` kaldırılır.
* Item award (yükleme sırasında ödül eşyası ekleme) S5c'de: yükleme akışı `load_storage` içinde, eşya listesi okunduktan sonra eklenecek.
* **Parola hash'i (F4.37c, 2026-12-29; karar (kullanıcı, 29-12)):** `safebox.password` artık okunur metin değil
  `pbkdf2-sha256$<tur>$<tuz>$<hash>` tutar (tuz ve hash onaltılık, 118 karakter; 100.000 tur, yaklaşık 60 ms). SHA-256 zaten `hyunasf-crypto`'daydı
  (`pbkdf2_hmac_sha256` eklendi), yeni bağımlılık yok. Tur sayısı her hash'in içindedir: ileride artırılırsa eski satırlar açılmaya devam eder. Hash ayrı bir iş
  parçacığında hesaplanır; aynı çekirdeğin sonraki paketleri sırayı korumak için onu bekler.
  * **Eski satırlar:** db servisi açılırken okunur parolaların hepsini hash'ler (`protect_readable_passwords`), sayısını loglar. Çalışırken elle yazılmış okunur parola
    da açar, bir sonraki açılışta hash'lenir. Parolayı sıfırlamak için sütunu boşaltmak yeter (`000000` olur).
  * **Göç:** `tools/docker/mariadb/init/50_safebox_password.sql` sütunu `varchar(6)`'dan `varchar(128)`'e büyütür. Var olan hacimde yeni db servisinden **önce** bir kez elle
    çalıştırılır (komut dosyanın başında); çalışmadıysa ve okunur parola varsa servis açılmaz, hata göçün adını söyler.
  * **Orijinalden farklar:** parola değiştirirken eski parolada büyük / küçük harf artık önemlidir (hash'te duyarsız karşılaştırma olmaz; depoyu açarken zaten önemliydi);
    parola yazılamazsa yanıt "değişti" değil "değişmedi"dir.
  * **Sınırı:** parola en çok 6 karakterdir. Veritabanını ele geçiren biri kısa parolaları deneyerek yine bulabilir; hash yalnız düz okunmayı önler ve denemeyi pahalılaştırır.
    Parola client'tan sunucuya oyun paketinin içinde (şifreli akışta) gelir. Göçten önce alınmış yedeklerde eski parolalar okunur durur.
* Dosyalar: `handlers/safebox.rs`, `safebox_password.rs`, `repository/safebox.rs`. Test: `tests/unit/db/safebox_password.rs`, `tests/database/safebox_flow.rs` (gerçek MariaDB).

## S5c — item award

* Alan: `item_award.rs` (saf kurallar + `ItemAwardRegistry`), `storage_grid.rs` (orijinal `CGrid`), `repository/item_award.rs`, `handlers/item_award.rs`. Test: `tests/item_award_flow.rs` (gerçek MariaDB) + 9 birim testi.
* Kayıt defteri (`ItemAwardManager`): `item_award` tablosundan `taken_time IS NULL AND id > son_id` satırları **5 sn'de bir** okunur (`run_item_award_refresh`, orijinal `ENABLE_ITEMAWARD_REFRESH`); `[GIFT]` ile başlayan `why` için tüm çekirdeklere `DG_ITEMAWARD_INFORMER` yayınlanır. Oyuncu yüklenirken (QUEST_LOAD'dan sonra) hesabın tüm ödülleri için bildirim tekrarlanır (orijinal `ItemAward`, taken bayrağına bakmaz). `GD_DELETE_AWARDID` ödülü bellekten siler (SQL'de kalır).
* Teslim (`deliver_awards`, safebox/mall yüklenirken, `award_delivery` kilidi ile tek tek): mevcut eşyalarla `OccupancyGrid` (5 sütun × 9·boyut satır) kurulur (bilinmeyen vnum → hiç teslim yok); her ödül ilk boş yere konur, yer yoksa/ID bitmişse (`OwnItemIds`, orijinal `GainItemID` + "UNIQUE ID OVERFLOW")/INSERT başarısızsa durulur; başarıdan sonra `taken_time`/`item_id` damgalanır. Satır sahibi hesap, pakete giden kopyada owner 0 (orijinal).
* Kurallar (`prepare_award_item`, `ENABLE_EXTEND_ITEM_AWARD` açık, `USE_ITEM_AWARD_CHECK_ATTRIBUTES` kapalı): unique eşya socket2'si süreye göre; zaman tabanlı vnum'larda socket2 = proto value0; süreli eşyada socket0 zamanlayıcısı; stack sınırı (istiflenemeyen = 1, en çok 850); `gain_socket_pct` kadar soket 1; addon_type -1 eşyaya rastgele ortalama/yetenek hasarı; bilinmeyen beceri kitabına rastgele (iş/lonca/destek olmayan) beceri.
* Rastgelelik `AwardRandom` trait'i (`fastrand` ile `ThreadRandom`), testlerde kontrollü.
* Sapmalar: ödül sırası orijinalde işaretçi adresine göreydi, burada id sırası; Gauss üreteci ikinci değeri önbelleğe almaz (dağılım aynı); beceri kitabı için döngü yerine uygun beceriler arasından düzgün seçim (aynı dağılım, sonsuz döngü riski yok); `Taken` SQL güncellemesi ödül arada silinmiş olsa da yapılır.
* Ertelenen: `ItemAwardManager` içindeki `CheckItemBlend` yalnız log yazıyordu (taşınmadı).

## Sıradakiler
* Faturalama (`GD_BILLING_*`) bilinçli olarak taşınmıyor (yukarıda).
