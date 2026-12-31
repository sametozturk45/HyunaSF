# Faz 4 — game / auth servisi ve ilk client bağlantısı

## Kararlar

* **Client:** ilk bağlantılar değiştirilmemiş Windows client ile, **Wine** altında yapılır (kullanıcı kararı). Client: `extern/Source/Gelismis_Nidavelir2/Client/Client/Nidavelir2.exe` (PE32 i386; yanında `Nidavelir2_debug.exe`, `.nid/.nidx` paketleri, `python27.dll`, `CShield.dll`). Wine 10.0 sistemde kurulu (`/usr/bin/wine`, `winetricks` var). Rust client Faz 5'te.
* **Faz 3'ün kalanı ertelendi:** S7c ranking, S7d Fatal Fury, S7e Arena League, S7f Ikarus mağaza giriş akışının ön koşulu değil; client oyuna girdikten sonra, ilgili özellik gerektiğinde alınacak (görevler #41–#44 bekliyor, CShield kapalı).

## Dilimler

| Dilim | İçerik | Bitiş ölçütü |
|---|---|---|
| F4.0 | Wine ortamı, client açılıyor mu, sunucu adresi nereden geliyor, pack anahtarı (F2.4e) gerekli mi | Client login ekranına kadar açılıyor, hedef adres belirlenmiş |
| F4.1 | game servisi iskeleti: DB bağlantısı, `GD_SETUP`/`GD_BOOT`, proto tabloları, client/p2p dinleyicileri, desc yönetimi, şifreli oturum | Servis ayağa kalkıyor, boot tablolarını çözüyor, bağlantı kabul ediyor |
| F4.2 | el sıkışma (DH2), auth sunucusu girişi, login anahtarı, kanal girişi, karakter listesi | **İlk client bağlantısı:** Wine client hesabıyla girip karakter listesini görür |
| F4.3 | karakter seçimi, oluşturma, silme | Karakter oluşturulup silinebilir, seçilebilir |
| F4.4 | harita yükleme, karakter dünyaya girer, yürüme, temel sohbet | **Oyuna giriş:** boş dünyada yürüyebilir (canavar/quest/savaş yok) |

Sonrası: oyun mantığı (canavarlar, savaş, eşya kullanımı, quest motoru kararı) dilim dilim; orijinal game kaynağı ~180 bin satır.

## Orijinal kaynak girişleri (okunacak)

`game/src`: `main.cpp`, `desc.cpp` (1148), `desc_client.cpp`, `desc_manager.cpp`, `input_auth.cpp` (222), `input_login.cpp` (1467), `input_main.cpp` (4945), `input_db.cpp`, `char.cpp` (11536), `sectree*.cpp`.

## Bilinen riskler

* Çözüldü (F4.0, bkz. `docs/client/phase4-wine-client.md`): client Wine'da açılıyor; sunucu adresi `root.nid` içindeki `serverinfo.py`'de sabitti (özgün sunucunun genel adresi); kullanıcı kararıyla client'ın `root` paketi `127.0.0.1` (docker) olacak şekilde yeniden üretildi (`tools/set-client-server-ip.sh`). Pack anahtarı client tarafında sorun değil.

## F4.1 — game servisi iskeleti (tamam)

* `tools/gen-client-packet-table.py` → `client_packet_table.rs` (üretilmiş): orijinal `packet_info.cpp`'den 86 client paketinin sabit uzunluğu (başlık baytı dahil; bu build'de `ENABLE_SEQUENCE_SYSTEM` kapalı, sıra baytı yok; kapalı özellikler atlanır).
* `client_stream.rs`: bir client'ın bayt akışı — paket ayırma (sabit uzunluk + paketin bildirdiği ek bayt, sıfır bayt dolgu), parçalı/yapışık okuma, **şifre**: yalnız işlenmekte olan paketin baytları çözülür; böylece anahtar anlaşması paketinden sonra aynı okumada gelen baytlar, şifre etkinleştirilene kadar ham kalır. Giden baytlar şifre etkinse şifrelenir.
* `connection.rs`: `ClientConnection` (orijinal `DESC`) — evre makinesi ve el sıkışma: `GC_PHASE(HANDSHAKE)` + `GC_HANDSHAKE` → client'ın saat yankısı (`bias` 0..50 ms, değilse düzeltilmiş `delta` ile en çok 32 yeniden deneme) → `GC_KEY_AGREEMENT` → client yanıtı → `GC_KEY_AGREEMENT_COMPLETED` (açık metin) → şifre etkinleşir → `AUTH` (auth çekirdeği) ya da `LOGIN` (kanal çekirdeği) evresi. Yanlış el sıkışma kimliği, hazırlanmamış şifre ve başarısız anahtar anlaşması bağlantıyı `CLOSE` evresiyle kapatır.
* `main.rs`: client dinleyicisi her bağlantı için görev açar.
* Test: 13 birim testi; Rust tarafında client rolündeki `Cipher` ile **uçtan uca el sıkışma** (saat düzeltmesi dahil) ve iki rolün sonraki evresi doğrulanır.
* Ertelenenler: `GC_PING`/zaman aşımı, `CG_TEXT` (dinamik uzunluklu yönetim komutu), `DG_BOOT` tablolarının çözülmesi (F4.4'te haritalar/mob/eşya gerekince), p2p dinleyicisi.

## F4.2 — giriş akışı (kod tamam, Wine ile doğrulanacak)

**Akış**
- Auth core: `CG_LOGIN3` → hesap veritabanında doğrudan sorgu (`AccountDirectory`, `PLAYER_SQL` = account DB) → `GD_AUTH_LOGIN` → `DG_AUTH_LOGIN` → `GC_AUTH_SUCCESS` (login anahtarı). Hata kodları: `NOID`, `WRONGPWD`, `ALREADY`.
- Channel core: `CG_LOGIN2` → `GD_LOGIN_BY_KEY` → `DG_LOGIN_SUCCESS` (AccountTable) → `GC_EMPIRE` + `GC_PHASE(SELECT)` + `GC_LOGIN_SUCCESS_NEWSLOT` (5 karakter yuvası).
- Karakter adresi: konumdan harita indeksi (`MapRegions`, `MAP_DIR` içindeki `index`/`Setting.txt`) → `MapLocations` (`DG_MAP_LOCATIONS`) → IP/port; `PROXY_IP` varsa o kullanılır. Hiçbir core konumu barındırmıyorsa karakter imparatorluk başlangıç konumuna alınır ve adres 0 gönderilir.
- Bağlantı kapanınca hesap `GD_LOGOUT` ile bırakılır (`release_account`).

**Yapılandırma**
- `PLAYER_SQL` (auth.conf: account DB), `MAP_DIR` (varsayılan `/data/maps`).
- `tools/docker/compose/templates.yml`: `game-core` artık `extern/legacy/server/main/srv1/share/locale/english/map` dizinini `/data/maps` olarak salt okunur bağlar.
- Client sunucu IP'si `tools/set-client-server-ip.sh` ile 127.0.0.1 yapıldı; IP alias'a gerek yok.

**Test**: `cargo test -p hyunasf-game-service` (28 test, sahte DB/hesap dizini); clippy temiz.

**Gerçek deneme (kullanıcı)**: `docker compose up` (db + auth + channel-1 core) → `tools/wine-client.sh` → hesapla giriş → karakter listesi. Bilinen: channel-2 portu uyuşmazlığı (client 30013 / compose 30201).

## F4.3 — karakter oluşturma / silme / imparatorluk seçimi (kod tamam, Wine ile doğrulanacak)

- **Giriş sırasında bulunan hata (F4.2'ye ek)**: client şifre çözmeyi `recv()` anında yapar ve şifreyi, `KEY_AGREEMENT_COMPLETED` paketini *işledikten sonra* açar. Bu paketle şifreli `PHASE` aynı TCP okumasında gelirse client PHASE'i çöpe çevirir ("bağlanıyor"da takılır). Orijinal sunucu araya bir ana döngü darbesi koyuyordu; `KEY_AGREEMENT_FLUSH_DELAY` (150 ms) aynı işi yapar.
- `character_creation.rs` (saf mantık): ırk→sınıf (`RaceToJob`), sınıf başlangıç puanları (`JobInitialPoints`), imparatorluk başlangıç konumu ±300, binek/pet/kostüm listeleri, isim kuralları (2–24 harf/rakam), kurt adam oluşturma kapalı (`DISABLE_WOLFMAN_ON_CREATE`), isim = hesap adı → "isim var" (tür 1).
- `connection.rs` (Select fazı): `CG_EMPIRE` → `GD_EMPIRE_SELECT` → `DG_EMPIRE_SELECT` (karakterler başkente taşınır, liste yeniden gider); `CG_CHARACTER_CREATE` → `GD_PLAYER_CREATE` → `DG_PLAYER_CREATE_SUCCESS/ALREADY/FAILED`; `CG_CHARACTER_DELETE` → `GD_PLAYER_DELETE` (sosyal no `private_code` db'de denetlenir); `CG_CHARACTER_SELECT` → `GD_PLAYER_LOAD` (cevabı F4.4'te işlenir).
- **Bilinen eksik**: isimde yasaklı kelime ve canavar adı denetimi (`NameValidator::with_lists`) hazır ama listeleri taşıyan `DG_BOOT` tabloları henüz çözülmüyor; şimdilik yalnızca harf/rakam + uzunluk denetimi var.
- Testler: 40 (game-service), clippy temiz.

## F4.4 — haritaya giriş, sohbet, çıkış komutları (Wine ile doğrulandı: giriş + yürüme; sohbet/çıkış kodu tamam)

- **Yükleme → oyun**: `DG_PLAYER_LOAD_SUCCESS` → LOADING fazı (`MAIN_CHARACTER`, `CHARACTER_POINTS`, `SKILL_LEVEL`); `CG_ENTERGAME` → GAME fazı (`CHARACTER_ADD`, `CHAR_ADDITIONAL_INFO`, `CHARACTER_UPDATE`, `GC_TIME`, `GC_CHANNEL`). Karakter mantığı `player_character.rs`, sınıf verisi `job.rs`, exp tablosu `tools/gen-experience-table.py` ile üretilir.
- **Değişken uzunluklu paketler** (`variable_packets.rs`): client akışı paketlere bölmek için uzunluğu paket işlenmeden önce bilmeli. Şimdilik `CHAT`, `WHISPER`, `SYNC_POSITION` (toplam uzunluk başlıktan sonraki `u16`'da). Listede olmayan değişken paket (mağaza, mesajlaşma, lonca…) akışı bozar; ilgili özellik portlanırken eklenecek. (Envanterde sayfa değiştirince oluşan bağlantı kopması bu yüzdendi: sohbet paketi sabit 4 bayt sanılmıştı.)
- **Sohbet ve çıkış** (`chat.rs`, saf mantık + `connection.rs`): normal konuşma `"Ad : mesaj"` olarak yankılanır (aynı haritadaki herkese yayın, dünya kaydı gelince); `/logout`, `/quit`, `/phase_select` 3 saniyelik geri sayımla çalışır (`[LS;510;n]` bilgi satırları, ikinci komut ilkini iptal eder). Bitişte `GD_VALID_LOGOUT`; logout bağlantıyı kapatır, quit client'a `quit` komutunu yollayıp kapatır, phase_select karakter seçimine döner.
- **Henüz yok**: hareketin diğer oyunculara yayını (dünya/görünürlük kaydı), GM yetkisinin karaktere bağlanması, sohbet spam sayacı, yasaklı kelime filtresi, karakter kaydı (`PLAYER_SAVE`), envanter/eşya yükleme.

## F4.6 — kayıt ve eşyalar (kod tamam, Wine ile doğrulanacak)

- **Kayıt** (`PlayerCharacter::save_table`, `ClientConnection::save_character`): karakterin tablosu (konum, yön, harita, oynama süresi — tam dakikalar —, istemci adresi) `GD_PLAYER_SAVE` ile db servisine gider; db bunu önbelleğine alıp sonra yazar. Üç yerde: 5 dakikada bir (`SAVE_INTERVAL`), karakter seçimine dönerken, bağlantı biterken (çıkış, kopma, çökme dahil). Hareket (`CG_MOVE`) şimdilik client'ın bildirdiği konumu olduğu gibi alır (orijinal hız/mesafe denetimi ve sunucu tarafı yürüme dünya kaydıyla gelecek).
- **Boot tabloları** (`boot_tables.rs`): `DG_BOOT` artık çözülüyor: eşya tablosu (aralıklı vnum'lar dahil), canavar adları, yasaklı kelimeler, yöneticiler. Element boyutları denetlenir (db ile game farklı tablo düzeniyle derlenmişse reddedilir). Karakter adı denetimi artık yasaklı kelime ve canavar adlarını da içerir (F4.3'teki eksik kapandı).
- **Eşyalar** (`inventory.rs`): `DG_ITEM_LOAD` çözülür; bilinmeyen vnum'lar atlanır, dolu hücreye düşenler ilk boş hücreye gider (orijinal gibi); taşınan ve giyilen eşyalar `GC_ITEM_SET` ile (bayraklar eşya tablosundan) client'a gider, ardından puanlar yeniden. Diğer pencereler (depo vb.) açılınca gösterilecek.
- **Henüz yok**: giyilen eşyanın görünüme (parts) yansıması, eşya taşıma/giyme/atma paketleri, quest ve affect yükleme (`DG_QUEST_LOAD`, `DG_AFFECT_LOAD` hâlâ yok sayılıyor).
- Deneme için `Hyuna`'ya 5 eşya eklendi (kılıç, kırmızı iksir ×50, hançer, zırh, yeşil iksir ×20).

## F4.6c — eşya giyme / çıkarma / taşıma (kod tamam, Wine ile doğrulanacak)

- **Düzeltme**: giyili eşyalar client'a `INVENTORY` penceresinde, taşınan hücrelerin ardından (`1080 + giyme hücresi`) gösterilir; db ise `EQUIPMENT` penceresi + giyme hücresi olarak saklar (`inventory::client_cell` / `slot_of_client_cell`). Önceki sürümde giyili eşyalar yanlış hücreye gidiyordu.
- **Kurallar** (`equipment.rs`, saf mantık): giyme hücresi eşyanın `wear_flags`'inden; sınıf yasağı (`[LS;1004]`), cinsiyet yasağı (`[LS;1005]`), seviye / güç / zeka / çeviklik / canlılık sınırı (`[LS;462..466]`). Şimdilik silah ve zırh.
- **İşlemler** (`PlayerCharacter::use_item` / `move_item`): çift tık giyer ya da çıkarır (dolu hücredeki eşya yer değiştirir, çıkarılan ilk boş hücreye döner); sürükleme yalnızca eşyanın kendi hücresine giydirir; envanter içinde boşa taşır, doluyla yer değiştirir. Her değişiklik `ITEM_DEL`/`ITEM_SET` ile client'a, `GD_ITEM_SAVE` ile db'ye gider.
- **Görünüm**: silah ve gövde zırhı modeli değiştirir (`CHARACTER_UPDATE`); çıkarınca silah 0, gövde karakterin kendi gövdesine döner. Giriş sırasında giyili eşyalar da görünümü belirler.
- **Henüz yok**: giyilen eşyanın verdiği statlar/saldırı-savunma (`ComputePoints`), eşya boyutuna göre ızgara yerleşimi, yığınlama/bölme, atma/yok etme, kullanılabilir eşyalar (iksir vb.), kostüm/yüzük/kemer hücreleri.

### Envanter ızgarası (F4.6c düzeltmesi)

Taşınan hücreler 5 sütun × 9 satırlık sayfalardır (45 hücre); bir eşya `size` satır yüksekliğindedir ve kendi hücresinin altındaki hücreleri de kaplar (`hücre + 5·satır`), sayfa sınırını ve envanter sonunu aşamaz (orijinal `IsEmptyItemGrid`). Önceki sürüm her eşyayı 1 hücre sandığı için iki satırlık zırhın altına başka eşya düşüyordu.
- `Inventory::fits` / `first_free_cell`: boyut eşya tablosundan (`ItemTable::size`); yüklemede çakışan eşya ilk uygun boş yere gider; giyilen eşyanın yerine eski eşya sığıyorsa oraya, sığmıyorsa ilk uygun yere gider, yer yoksa işlem reddedilir; çıkarılan eşya ilk uygun yere ya da sürüklenen hücreye (sığıyorsa) iner; envanter içinde sürükleme boşa taşır, üst hücresine bırakılan eşyayla ikisi de sığıyorsa yer değiştirir.
- Yeni eşyaların özel sayfalara (kitap, taş, yükseltme, sandık, değiştirici) otomatik yerleşmesi henüz yok; hepsi normal sayfalara (ilk 180 hücre) gider.

## F4.7 — GM yetkisi ve komutlar (kod tamam, Wine ile doğrulanacak)

- **Yetki** (`gm.rs`): `DG_BOOT` yönetici listesi artık çözülüyor; karakter yüklenince adı ve hesabı listeyle eşleşirse seviyesi (`LOW_WIZARD`…`IMPLEMENTOR`) alır. Başkasının hesabıyla aynı adlı karakter açılırsa yetki verilmez (hesap eşleşmesi şart). GM'lere girişte client konsolu açılır (`ConsoleEnable`). Seviyesi `LOW_WIZARD`'ın üstündeki GM'ler karakterin üstünde GM işaretini taşır: etki bayrağı `AFF_YMIR` (`CHARACTER_ADD` / `CHARACTER_UPDATE`'te `affect_flag[0]` bit 0) ve korumalı PK modu; 30. seviyenin altındakiler de korumalıdır.
- **Komut kaydı** (`commands.rs`, Command deseni): her komut `GameCommand` nesnesi (asgari seviye, kullanım, çalıştırma); kayıt adından bulur. Seviyesi yetmeyen ya da olmayan komut aynı cevabı alır ("There is no such command.", orijinal gibi). Çıkış komutları (`/logout`…) hâlâ `chat.rs`'te.
- **Komutlar**: `/item <vnum> [adet]` (GOD; yığınlanabilir eşyada adet, en çok 200; sığacak yer yoksa uyarı), `/gold <miktar>` (IMPLEMENTOR; eksiye düşmez), `/level <seviye>` (LOW_WIZARD; 1–250, tecrübe sıfırlanır).
- **Eşya kimlikleri** (`item_ids.rs`): boot paketindeki çalışma aralığından sırayla verilir (orijinal `GetNewID`); aralık bitince komut hata mesajı verir. Yeni eşya `GD_ITEM_SAVE` ile db'ye yazılır.
- Sıradaki komutlar (ışınlanma, canavar çağırma, duyuru vb.) dünya kaydıyla birlikte eklenecek.

## F4.5 — dünya kaydı: çok oyunculu (kod tamam, Wine ile doğrulanacak)

- **Dünya** (`world.rs`): oyundaki karakterlerin ortak kaydı. Her bağlantı oyuna girerken `World::join` ile katılır ve dünyanın ona paket yolladığı bir kanal alır (`select!` döngüsünde ayrı kol); `WorldMember` düşünce (çıkış, kopma, `/phase_select`) karakter, onu gören herkesin ekranından silinir (`GC_CHARACTER_DEL`). Kilitler hiçbir `.await` boyunca tutulmaz (kanallar sınırsız, gönderim engellemez).
- **Görünürlük**: aynı haritada, iki eksende de `VISIBLE_DISTANCE` (12800) içindeki oyuncular birbirini görür. Orijinal 6400'lük sektör ızgarası (3×3) kullanıyordu; ızgara canavar/NPC ile birlikte gelecek.
- **Yayınlar**: girişte görüş alanındakiler karşılıklı belirir (`CHARACTER_ADD` + `ADDITIONAL_INFO` + `UPDATE`); yürüyüş `GC_MOVE` ile görenlere gider (görüşe girenler belirir, çıkanlar silinir); konuşma aynı haritadaki herkese (konuşan dahil); eşya giyince/çıkarınca yeni görünüm görenlere `CHARACTER_UPDATE` ile gider, sonradan gelenler güncel görünümü alır.
- **Yürüyüş süresi** (`move_duration`): hareket verisi (motion) portlanana kadar, client art arda adım atıyorsa adımlar arasındaki zaman farkı (gerçek tempo); ilk adımda ya da duraklamadan sonra mesafe / 300 birim·sn⁻¹ (orijinalin motion bulunamayınca kullandığı değer).
- **Henüz yok**: aynı çekirdekte olmayan oyuncular (P2P), harita/kanal geçişi, grid tabanlı görünürlük, empire diline göre bozulan konuşma, fısıltı/bağırma/parti/lonca sohbeti.
- Test için ikinci hesap: `$HYUNASF_PLAYER_LOGIN` / `$HYUNASF_PLAYER_PASSWORD` (`src/.env`) (karakteri client'tan oluşturulur).

### Işınlanma (F4.5 eki)

Orijinal `WarpSet` gibi: `/goto <x> <y>` (harita köşesinden metre; LOW_WIZARD) ve `/warp <ad>` (oyundaki oyuncunun yerine; LOW_WIZARD). Karakter yeni yerde kaydedilir (`GD_PLAYER_SAVE`), dünyadan çıkar (diğerlerinin ekranından silinir), client'a `GC_WARP` gider (konumu barındıran çekirdeğin adresi/portu, `PROXY_IP` varsa o); client yeniden bağlanıp login anahtarıyla girer ve karakter kayıtlı yerde yüklenir. Harita ya da kanal geçişi de bu yoldan çalışır; başka çekirdekte barındırılan harita için yeni çekirdek aynı akışı karşılar. `/goto <harita adı>` ve `/transfer` henüz yok.

## F4.8 — canavar ve NPC'ler (kod tamam, Wine ile doğrulanacak)

- **Veri:** her harita klasöründe `regen.txt`, `npc.txt`, `boss.txt`, `stone.txt` (aynı format); gruplar `share/locale/english/group.txt` ve `group_group.txt`. Compose bu klasörü `/data/locale` olarak bağlar (`GROUP_DIR`).
- `spawn_rules.rs`: saf ayrıştırıcı. Satır = `tip cx cy rx ry z yön süre yüzde adet vnum`; tipler `m` (tek mob), `g` (grup), `r` (grup grubu), `e` (istisna, şimdilik yok sayılır), `s` (haritada her yer, şimdilik yok sayılır); sonuna `a` = agresif. Koordinatlar metre → harita başlangıcına eklenip ×100.
- `boot_tables.rs`: tam mob tablosu (`mobs`) tutulur; `BootTableStore::wait_for_tables` ilk DG_BOOT'u bekler.
- `non_player.rs`: `plan_spawns` (kurallar → konumlar, rastgelelik dışarıdan verilir, testler sabit tohumla), `NonPlayer` (CHARACTER_ADD; NPC için ek olarak CHAR_ADDITIONAL_INFO), `Population` (dünyaya koyar, her tik'te gezinmeyi yürütür).
- **Gezinme:** yalnızca `kind = canavar` ve hızı > 0 olanlar; 3–8 sn bekleme, sonra ev alanında (nokta ise 600 birim yarıçapta) en çok 800 birimlik yürüyüş. **Sabit hız tablosu:** 150 birim/sn × `moving_speed`/100 (hareket verisi — motion — portlanınca yerini alacak).
- `world.rs`: girdiler artık oyuncu + oyuncu olmayan (outbox yok); `spawn_non_player` / `move_non_player` / `despawn_non_player`; görünürlük kuralı aynı (12800 birim).
- `world_population.rs`: boot tabloları gelince çekirdeğin `MAP_ALLOW` haritalarını doldurur ve 500 ms'lik dünya tik'ini çalıştırır.
- Henüz yok: ölüm/yeniden doğma (F4.9), `e`/`s` kuralları, saldırı/agresiflik, dungeon örnekleri.
- Gerçek veriyle: bir çekirdekte ~13 bin mob (ör. core3).

## F4.9a — saldırı, hasar, ölüm, yeniden doğma (kod tamam, Wine ile doğrulanacak)

- `combat.rs` (saf): orijinal `CalcAttackRating` + `CalcMeleeDamage` + `CalcBattleDamage`. Saldırı gücü = seviye×2 + sınıfa göre stat karışımı; silah hasarı = rastgele(value3..value4)×2; rating = saldırı − kaçınma; savunma düşülür; <3 ise 1–5 arası. Eşya/skill/direnç bonusları henüz 0.
- `PlayerCharacter::attacker_profile`: kuşanılan silahtan value3/4/5 okur; yay → `None` (yay `CG_SHOOT` ile gelecek).
- `Population` artık paylaşımlı (`ServiceContext::population`, `Mutex`): `hit()` hasarı uygular, görüş alanındakilere `GC_DAMAGE_INFO`, ölümde `GC_DEAD` yayar; ceset 2 sn kalır, sonra kaldırılır; `respawn_seconds` sonra **yeni VID** ile tam canla geri doğar (0 ise geri gelmez).
- `connection.rs`: `CG_TARGET` → `GC_TARGET` (can çubuğu); `CG_ATTACK` (yalnızca `kind = 0`, menzil ±800 birim, yalnızca canavar/metin taşı). Skill saldırıları (`kind > 0`) beceri sistemiyle gelecek.
- Henüz yok: exp/seviye atlama (F4.9b), altın ve eşya düşürme (F4.9b/c), canavarların karşı saldırısı ve takibi, oyuncu ölümü.

## F4.9d — mob yapay zekası, oyuncu canı/ölümü, metin taşı (kod tamam, Wine ile doğrulanacak)

- `vitals.rs`: oyuncu canı ve ölü durumu; bağlantı (sahibi) ile dünya tik'i (canavar vuruşları) arasında paylaşılan küçük kilitli nesne. `PlayerCharacter::vitals`; kayıtta can yazılır (ölü ise 1).
- `world.rs`: `attach_vitals` / `update_defense` / `player_snapshots` / `send_to` / `broadcast_around`. Oyuncunun savunması (zırh) dünyaya verilir, canavar vuruşları onu kullanır.
- `combat.rs`: `AttackerProfile` artık oyuncu ve canavar için ortak (`player(..)`, `monster(..)`); canavarda `dam_multiply` uygulanır. Paket yardımcıları: `damage_info_packet`, `dead_packet`, `hit_points_change_packet`.
- `mob_ai.rs` (saf): en yakın canlı hedef, kovalama noktası, saldırı aralığı, yön, tasma mesafesi (4000).
- `non_player.rs`: `NonPlayer::think` — hedefi koru/bırak, agresifse 1 sn'de bir çevreye bak (`regen` kuralındaki `a` soneki veya mob `AIFLAG_AGGRESSIVE`), menzildeyse vur (menzil ×1.15, bekleme = 1500 ms × 100/saldırı hızı), değilse hedefe koş (en çok 600 birimlik adımlar), hedef kaybolunca eve dön. Vurulan canavar (kind=canavar) saldırgana döner. `strike_player`: saldırı hareketi (`FUNC_ATTACK`), hasar sayısı, oyuncuya can değişimi, öldürücü vuruşta `GC_DEAD`.
- **Metin taşı:** canı %30/%20/%10'un altına inince (bir kez) çevresine 500/1000/1500 birim yarıçapta üç grup çağırır (grup vnum'u = taşın `attack_speed`..`move_speed` aralığından rastgele); çağrılanlar agresif ve saldırgana döner, öldüklerinde geri gelmez.
- **Oyuncu ölümü:** `/restart_here` (düştüğü yerde, tam can) ve `/restart_town` (haritanın şehrinde, tam can; ışınlanma). Ölüm cezası (exp kaybı) henüz yok. Ölü oyuncu saldıramaz.
- **Can yenilenmesi:** 3 sn'de bir maksimumun %2'si (basitleştirilmiş; orijinal: 15 + maksimumun hareket ederken %1'i, 3 sn durunca %5'i). `POINT_HP_REGEN` yüzdesi üstüne eklenir (2026-12-22, Q6b).
- Dünya tik'i 250 ms.
- Henüz yok: mob becerileri, korkak/kaçan mob, party/koruma, oyuncu hasarında direnç/bonuslar, mob'ların birbirine saldırısı.

## F4.9e — düzeltmeler: gruplar, metin taşı aşamaları, gerçek zamanlı hareket

Wine denemesindeki geri bildirimlere göre F4.9d'nin davranışı orijinale yaklaştırıldı:

- **Modül ayrımı:** `spawn_planner.rs` (yerleşim), `non_player.rs` (mob + düşünme + hareket), `population.rs` (mob topluluğu, vuruşlar, gruplar, metin taşı), `metin_stone.rs` (taş aşamaları, saf).
- **Gruplar:** `g`/`r` kurallarıyla doğan mobların her örneği tek bir grup (`group_slot` → `Population` grup kimliği). Bir üye vurulur ya da bir oyuncuyu fark ederse **tüm grup** aynı oyuncuya saldırır (orijinal `PM_ATTACKED_BY`). Tek mob (`m` kuralı) grupsuzdur.
- **Metin taşı:** orijinaldeki 9 aşama (canın %90, %80, … %10'una inince; her aşamada farklı yarıçaplarda 1–3 grup, %10/%20 aşamalarında 500/1000/1500). Aşama atlanırsa telafi edilmez (orijinaldeki `MaxSP` sayacı gibi). Çağrılan gruplar taşa vuranla savaşır.
- **Hareket gerçek zamanlı:** her yürüyüşün başlangıcı, hedefi ve süresi var (`NonPlayer::current_position`); kararlar mobun o anki yerinden verilir, sunucu ile client aynı şeyi görür. Kovalarken hedef 200 birimden fazla kaçınca (en çok 500 ms'de bir) yeniden nişan alır.
- **Eve dönüş kaldırıldı:** orijinalde mob hedefini kaybedince eve gitmez, olduğu yerden gezinmeyi sürdürür. Gezinme doğduğu alanın 1500 birim çevresiyle sınırlı (orijinal arazi kontrolü kullanır; arazi verisi henüz okunmuyor).
- Hedef bırakma nedenleri `debug` log'a yazılır (`a monster gives up its target`).

## F4.9f — motion verisi, yeniden başla düzeltmeleri

- **Motion verisi (`motion_data.rs`):** sunucunun `share/data/monster/<klasör>/motlist.txt` ve `.msa` dosyalarından mobun gerçek koşu hızı (`-Accumulation.y / MotionDuration`) ve normal saldırı süresi okunur (compose `DATA_DIR=/data/game`). Yürüyüş süresi orijinaldeki gibi `CalculateDuration(hareket_hızı, mesafe/koşu_hızı)`; iki saldırı arası = `max(CalculateDuration(saldırı_hızı, 2000), saldırı animasyon süresi)`. Sabit hız tablosu kaldırıldı; verisi olmayan mob 300 birim/sn'ye düşer. (Örnek: kurt 425 birim/sn — eski tablo 150'ydi, bu yüzden gruplar geç yetişiyordu.)
- **`/restart_here` haritayı siliyordu:** client kendi `CHARACTER_DEL` paketini alınca çevresindeki her şeyi unutuyor; orijinal `RestartAtSamePos` sonra çevredeki herkesi yeniden gönderiyor. `World::refresh_view` aynısını yapar.
- **Yeniden başlayınca 5 sn dokunulmazlık** (orijinal `ReviveInvisible(5)`): `Vitals::revive(can, süre)`; korunan oyuncuya mob saldırmaz, hedefi de bırakır. (Önceden yanındaki mobların hemen tekrar öldürmesi "yeniden başlamak için bekleme" gibi görünüyordu.)

## F4.9g — yön, yeniden başla davranışı

- **Yön (açı) düzeltildi:** oyunun açı düzeni `GetDegreeFromPosition`: 0° = +y, açı +x yönüne (doğu = 90°) artar. Mob yönünü ters hesaplıyordum (atan2(dy,dx)); saldırı/yürüyüş paketlerindeki `rot` yanlış tarafa bakıyordu. `mob_ai::facing_degrees` düzeltildi.
- **Dünya tik'i 100 ms** (grup üyeleri uyarıdan sonra daha çabuk harekete geçer).
- **Yeniden başla bekleme süresi:** ölümden sonra 3 sn dolmadan `/restart_here` ve `/restart_town` canlandırmaz, `[LS;516;<kalan sn>]` ("n saniye bekleyin") satırı gönderir (orijinal: şehir 7 sn, burada 10 sn; istenen: 3).
- **`/restart_here` sırası düzeltildi:** karakterin kendi `CHARACTER_DEL`'i client'ın bildiği her şeyi siler; önceki sürümde çevredeki mobların yeniden gönderimi bu silmeden önce gidebiliyordu (sıra rastgele). Şimdi önce kendi DEL+ADD'i, sonra çevredekilerin görünümü gider.
- **Canlanınca 3 sn yarı görünmez:** `AFF_REVIVE_INVISIBLE` (bit 27) 3 sn boyunca karakterin affect bayraklarında; client yarı saydam çizer (`AFFECT_REVIVE_INVISIBILITY`). Süre bitince `CHARACTER_UPDATE` ile bayrak kalkar (client yavaşça tam görünür yapar). Bu sürede mobların hedefi düşer, yeni hedef almazlar; süre sonunda tekrar odaklanırlar. (2026-12-27'den beri saldırmak ya da beceri kullanmak korumayı süresinden önce bitirir: F4.32.)

## F4.9h — grup bütünlüğü, canlanınca yarım can

- **Grup bütünlüğü:** her grubun ilk üyesi lider (`PlannedSpawn::is_group_leader`). Üyeler gezinirken liderin çevresinde (±400 birim) dolaşır; hedefleri yokken lidere 1000 birimden fazla uzaklaşan üye hemen liderine döner (orijinal `Follow(protege)`). Lider ölünce üyeler serbest kalır. Böylece üyeler birbirinden kopmaz ve gruba vurulunca hepsi kısa sürede yetişir.
- **Canlanınca can:** `/restart_here` ve `/restart_town` canı doldurmaz, maksimumun %50'sine getirir (`REVIVE_HIT_POINT_PERCENT`); orijinalde geri getirme yolunda da yarım can kullanılır. Doğal can yenilenmesi devam eder.
- Ölçüm: 21 bin varlıklı dünyada 4000 hareket ≈ 0,43 sn (release). Şimdilik sorun değil; kalabalıkta sektör ızgarası önerilir.

## F4.9i — grupları orijinal kurallarla eşleştirme (regen.cpp / CHARACTER_MANAGER::SpawnGroup / StateIdle)

- **Yüzde sütunu yok sayılır:** orijinal `regen.txt`'deki `percent` değerini okuyup kullanmaz; her satır her zaman doğar (`5000` gibi değerli satırlar da). Önceki sürüm %<100 satırları eliyordu → mob/grup sayısı eksikti.
- **Grup yerleşimi (zincir):** lider kuralın alanında rastgele bir noktada; sonraki her üye bir önceki üyenin etrafında ±(300..500) birimlik kutuda (`SpawnGroup`).
- **Yeniden doğma:** tek mob (`m`) süre sonra **alanın başka bir rastgele noktasında** doğar. **Grup yalnızca ustası** (grubun ilk üyesi, orijinal `pkChrMaster`) ölünce, süre sonunda **bütün üyeleriyle yeni bir grup** olarak doğar; usta yaşarken ölen üyeler yerine konmaz (orijinalde yalnızca usta regen'i taşır). Usta ölünce hayatta kalan üyeler yeni grupla birlikte durur.
- **Lider/takip:** grubun lideri = hayatta olan ilk üye (orijinal parti lideri). Üyeler kendi başlarına gezinir; **lidere 1000 birimden fazla uzaklaşırsa** boşta bir sonraki vuruşta lidere 150..400 birim kala yürüyerek döner (`Follow(protege)`). Önceki "lideri çevrele" davranışı kaldırıldı.
- **Boşta davranışı:** her 3–5 sn'de bir (agresifte 1–3 sn) boşta vuruşu; yedide bir olasılıkla rastgele yönde 300–700 birim yürür (öncekinde sürekli geziyorlardı, çok hareketliydi).

## F4.9j — yeniden başla süreleri ve odak

- **Süreler:** `/restart_here` 5 sn, `/restart_town` 10 sn (`RESTART_HERE_DELAY` / `RESTART_TOWN_DELAY`, `commands.rs`). Erken basılırsa `[LS;516;<kalan sn>]`.
- **Düğmelerde geri sayım:** client'ın ölüm penceresi (`uirestart.py`) bizim sürümümüzle değiştirildi: düğmeler "Burada yeniden başla (5)" / "Şehirde yeniden başla (10)" diye geri sayar ve süre dolana kadar pasiftir. Kaynak `tools/client-ui/uirestart.py`; `tools/install-client-ui-pack.sh` onu `hyunasf_ui` paketine koyup `pack/Index`'in **başına** ekler (yama paketleri gibi ilk paket kazanır); `--restore` geri alır.
- **Odak:** canlanan oyuncu korunurken (yarı görünmez) onu hedef alan mob hedefini **bırakmaz**, sadece bir şey yapmadan bekler; koruma bitince saldırıya/kovalamaya devam eder (yeni mobların bakışı da süre bitince döner).

## F4.9k — ölüm sonrası odak, burada yeniden başla 5 sn

- `/restart_here` bekleme süresi **5 sn** (client düğmesi de 5'ten geri sayar).
- Hedefi ölen ya da korunan (yeni kalkan) bir oyuncu olan mob hedefini hemen bırakmaz: **30 sn** boyunca aklında tutar, bu sürede hiçbir şey yapmadan bekler; oyuncu kalkıp koruması bitince saldırıya devam eder. 30 sn dolarsa ya da oyuncu dünyadan/haritadan çıkarsa (şehirde yeniden başla) bırakır. Önceki sürüm ölen hedefi anında bırakıyordu; ölümü gören mobun (özellikle saldırgan olmayanların) sonra kimseye odaklanmaması bundandı.

## F4.9l — canlanınca can

`/restart_here` ve `/restart_town` karakteri **10 canla** kaldırır (`REVIVE_HIT_POINTS`, `commands.rs`); önceki %50 kaldırıldı. Doğal can yenilenmesi devam eder.

## F4.9b — tecrübe ve seviye atlama (kod tamam, Wine ile doğrulanacak)

- `experience.rs` (saf): seviye farkı tablosu (`mob seviyesi + 15 − oyuncu seviyesi`, 0..30 → %1…%180), bir öldürmeden en çok seviyenin onda biri, hasara göre paylaşım (en çok vuran önce beşte bir bonus alır, kalan hasar oranında bölünür; orijinal `DistributeExp`).
- Mob her vuranın hasarını tutar (`damage_by_player`); öldüğünde `KillReport`'ta liste gider. Öldüren oyuncunun bağlantısı payları hesaplar ve her oyuncuya `PlayerEvent::KillCredit` olarak dünya üzerinden yollar (başkasının bağlantısına doğrudan dokunulmaz); her bağlantı kendi seviyesine göre `experience_from_kill` ile ölçekleyip kendini büyütür.
- `PlayerCharacter::gain_experience`: çubuk dolarken her çeyrekte seviye adımı (ilk üçünde +1 stat puanı, 90. seviyeye kadar), dördüncüde seviye atlama: rastgele +36..44 can, +18..22 SP, 5. seviyeden beceri puanı (9'dan alt beceri), tam can/SP/stamina, artan tecrübe sonraki seviyeye taşınır, en çok seviye 99. Her nokta değişimi `GC_CHARACTER_POINT_CHANGE` ile gider; seviye ve seviye adımı çevredekilere de yayınlanır (`World::broadcast_to_others`).
- Seviye atlayınca: 2 iksir hediyesi (27001 ≤10. seviye, sonra 27002; mevcut yığına eklenir — `PlayerCharacter::give_new_item`, `/item` komutu da artık bunu kullanır), savunma güncellenir, karakter hemen kaydedilir.
- Altın düşürme F4.9c ile birlikte (yerdeki eşya olarak) gelecek.

## F4.9m — takipten vazgeçip geri dönme (orijinal `Follow` / `Return`)

Orijinalde kovalayan mob, hedefe yetişmeye çalışırken iki durumda vazgeçip **geri yürür** (hedefi unutur):
- **Spawn noktasından 8000 birimden fazla** uzaklaştıysa (`ENABLE_AGGR_MOB_AWAY_FIX`) → spawn noktasına döner.
- **15 sn'dir vurulmadıysa** ve **en son vurulduğu yerden 5000 birimden fazla** uzaklaştıysa (yalnızca grubun lideri/tek mob karar verir) → o yere döner.

Ayrıca (eskisi gibi) hedef mobdan 4000 birimden uzaklaşırsa mob hedefi bırakır (geri dönmeden, olduğu yerden gezinir).
Lider vazgeçince grup üyeleri de aynı noktaya döner (`PM_RETURN`). Mob vurulunca "son vurulduğu yer ve zaman" güncellenir (`NonPlayer::note_hit`), spawn'dan itibaren varsayılan yer spawn noktasıdır. Daha önce "eve dönüş" eklemiştim, sonra kaldırmıştım; asıl orijinal kural bu iki eşikti.

## F4.9c — altın ve eşya düşürme, yerden alma (kod tamam, Wine ile doğrulanacak)

- **Veri:** `mob_drop_item.txt` (mob başına gruplar: `drop` her eşya kendi şansıyla, `limit` yalnızca yeterli seviyedeki öldürene, `kill` her N öldürmede bir eşya) ve `etc_drop_item.txt` (mob tablosundaki `DROP_ITEM` eşyasının şansı) — compose'ta `/data/locale` altında. Eşya alanı vnum ya da orijinal addır (ad karşılaştırması bayt bazlıdır; dosyalar EUC-KR). `drop_item_group.txt` ve `common_drop_item.txt` kaynak veride boş.
- `drop_tables.rs` (saf): orijinal `CreateDropItem` şans kuralları (şans × seviye farkı yüzdesi ≥ rastgele(1..4.000.000); patronlar için ayrı fark tablosu; nadir ×1000/×500 şans artışı; `limit` grubunda sabit 1.000.000 aralığı) ve `RewardGold` (rütbeye göre altın düşme yüzdesi 20/20/25/30/50/100, 1–3 yığın, %1'de 10 yığın, patronda 25–35 yığın).
- `ground_items.rs`: yerdeki eşyalar dünyanın nesneleri (`World::spawn_object`; görenler `ITEM_GROUND_ADD` (+ sahibi varsa `ITEM_OWNERSHIP`), kalkınca `ITEM_GROUND_DEL`). Eşya 30 sn öldürene aittir, sonra herkese açılır (sahip adı kalkar); 300 sn sonra (altın 150 sn) kaybolur. Altının sahibi yoktur.
- **Akış:** öldüren bağlantı exp paylarını dağıtırken, en çok hasar veren oyuncunun bağlantısına `PlayerEvent::Loot` yollar; o bağlantı kendi seviyesine göre altını ve eşyaları hesaplar ve ölen mobun yerine bırakır. `CG_ITEM_PICKUP`: yakınlık (900 birim), sahiplik; altın cüzdana eklenir (`POINT_GOLD`), eşya yığına/boş hücreye girer (`give_new_item`), `[LS;444;ad]` ("... aldınız") ya da envanter doluysa `[LS;445]`.
- Test: `tests/in-game/loot.rs` (kral mobun yağması → yığınlar → alma → cüzdan + kaldırma).
- Henüz yok: parti/zar sistemi, otomatik toplama (premium), metin taşı özel düşürmeleri (`aStoneDrop` kaynakta boş), görev düşürmeleri, oyuncunun kendi eşyasını yere atması.

## F4.10 — eşya kullanma (iksir) (kod tamam, Wine ile doğrulanacak)

- `item_use.rs`: **Strategy** deseni — `ITEM_USE` türündeki her alt tür için bir `ItemUseHandler`; `ItemUseRegistry` (tür, alt tür) → işleyici. Yeni tür eklemek = işleyici yazıp kaydetmek. Şimdilik `USE_POTION`.
- **İksir** (value0 = can, value1 = SP): puan hemen eklenmez, bir havuza girer; havuz saniyede en çok maksimumun %7'si kadar boşalır (`PlayerCharacter::recovery_tick`, bağlantıda 1 sn'lik zamanlayıcı). Zaten dolu olan (havuz + mevcut ≥ maksimum) iksiri kullanamaz (kullanılmaz, yığın azalmaz). Efekt: kırmızı/mavi parıltı (`GC_SPECIAL_EFFECT`, görenlere de gider). Ölü kullanamaz.
- Yığın azalır (`ITEM_SET` + kayıt); son iksir bitince hücre boşalır ve eşya `GD_ITEM_DESTROY` ile kalıcı silinir (`ItemChange::destroys`).
- Henüz yok: bekleme süresi (cooldown), `USE_POTION_CONTINUE`, kitaplar, bonus iksirler, yetenek yükseltme eşyaları.

## F4.11 — eşya ve altın atma, yok etme (kod tamam, Wine ile doğrulanacak)

- `CG_ITEM_DROP` / `CG_ITEM_DROP2` (adetli): altın (`gold > 0`, cüzdandan düşer, `[LS;1057;2]`) ya da envanter eşyası (tamamı ya da `count` kadarı; yığın bölünür). `ANTIFLAG_DROP/GIVE` bayraklı eşya atılamaz (`[LS;442]`), ölü atamaz. Atılan eşya oyuncunun ayağının altına düşer, sahibi yoktur (herkes alır), 300 sn (altın 150 sn) sonra kaybolur; `[LS;443]`.
- Atılan eşya, yerde **orijinal verisini** (soket, nitelikler, görünüm) taşır (`GroundItem::original`); geri alınınca (`receive_item`) aynen döner, yeni bir db satırı olarak (yığınlanabilir sade eşya mevcut yığına eklenir). Atma anında db satırı silinir (`GD_ITEM_DESTROY`), almada yeniden kaydedilir.
- `CG_ITEM_DESTROY`: eşya kalıcı silinir (`PlayerCharacter::destroy_item`).
- `give_new_item` artık `receive_item`'in ince bir sarmalayıcısı (DRY).

## F4.13 — dünya sektör ızgarası (performans)

- `world.rs`: girdiler artık yere göre dizinli (`Space`): hücre genişliği = görüş mesafesi (12800 birim), bir girdinin göreceği her şey kendi hücresinde ve çevresindeki sekizinde. `cells` (hepsi) ve `player_cells` (yalnızca oyuncular) ayrı tutulur; hareket eden bir mob yalnızca çevresindeki **oyunculara** bakar (diğer mobların istemcisi yok). Katılma/ayrılma/hareket/yayın/oyuncu listesi artık dünyanın tamamı yerine yakın hücrelerle çalışır.
- Ölçüm (release, 21 bin varlık): 4000 hareket **433 ms → 0,8 ms**, 21 bin doğma ≈ 3,7 ms (eskiden ikinci dereceden), 1000 oyuncu listesi 17 µs.
- Hata düzeltmesi: bir mob görüşe girerken oyuncu artık mobun **eski** konumunu değil yeni konumunu alıyor (yeni görünüm önce yazılır, sonra yayın yapılır).
- Test: sıfır noktası ve hücre sınırlarından geçen görüş (`sight_works_across_the_borders...`).

## F4.12a — becerilerin öğrenilmesi ve seviyelendirilmesi (kod tamam, Wine ile doğrulanacak)

- **Beceri tablosu:** `DG_BOOT` içindeki `skills` bölümü artık okunuyor (`BootTables::skills`, 100+ beceri); eleman boyutu yine kontrol edilir.
- `skills.rs` (saf): sınıf/grup beceri listeleri (`SkillList`: her sınıf iki grup × 6 beceri), `can_use_skill`, `level_up_by_point` (orijinal `SkillLevelUp` / `SKILL_UP_BY_POINT`): beceri tablosu var mı, sınıf becerisi/destek becerisi mi, grup seçilmiş mi, usta türü (puanla yalnızca normal seviyeler; usta/büyük usta seviyeleri kitap/görev işi), `DISABLE_BY_POINT_UP` bayrağı, seviye sınırı, ön koşul beceri, beceri puanı havuzu (sınıf = `POINT_SKILL`, destek = `POINT_SUB_SKILL`). 15. seviyeden sonra 1/(21−seviye) olasılıkla 20 (usta) seviyeye sıçrar. `set_skill_level` seviyeye göre usta türünü (20/30/40) ayarlar.
- `/skillup <vnum>` (herkes; client'ın beceri düğmesi bunu yollar): puan düşer, `POINT_SKILL`/`POINT_SUB_SKILL` değişimi ve tüm beceri seviyeleri (`GC_SKILL_LEVEL`) gider. Reddedilen puan sessizce yok sayılır (orijinal gibi).
- GM komutları: `/setjob <grup 0-2>` (beceri grubu; sınıf becerileri silinir, destek becerileri kalır; client'a `MAIN_CHARACTER` + beceri seviyeleri), `/setskillpoint <n>`, `/setskill <vnum> <seviye>`.
- **F4.12b (aşağıda):** becerileri kullanma — hasar, SP, bekleme, buff'lar.

## F4.10b – Affect (timed effects), ability potions and ground item lifetimes

* `affects.rs`: pure `AffectList` (kind + point + value + seconds left). Adding the same kind/point twice is refused
  (the player sees `[LS;99]`); `tick()` runs once a second from the connection's potion timer and returns the
  effects that ended. `GC_AFFECT_ADD` / `GC_AFFECT_REMOVE` tell the client.
* `USE_ABILITY_UP` (e.g. vnum 27100): `AbilityPotion` handler. Value 0 = `APPLY_*` (attack / move / cast speed are
  supported so far), value 1 = seconds, value 2 = amount. The bonus is added to the speed point
  (`PlayerCharacter::speed_point`) and a `GC_CHARACTER_POINT_CHANGE` is sent when it starts and when it ends.
* Not done yet: other `APPLY_*` targets (stats, max HP...), saving affects to the DB, the visible potion flags
  (`AFF_*_POTION`), moving speed bonus on the server's movement checks.
* Red potions (`USE_POTION`, 27001) are, like in the original, silently not used while HP is already full.
* Ground item lifetimes: items a player throws away vanish after 5 s (`PLAYER_DROP_LIFETIME_MS`); monster drops
  belong to the killer for 30 s, then to everybody, and vanish after 60 s in total (`MONSTER_DROP_LIFETIME_MS`).

### Potion pools on the gauge
The client draws the pale part of the HP / SP gauge from `POINT_HP_RECOVERY` (35) / `POINT_SP_RECOVERY` (36).
`PlayerCharacter::recovery_pool_packets` sends both when a potion is drunk and whenever a recovery tick changes a pool.

## F4.15 – NPC shops (2026-11-29)
* `shop.rs`: `NpcShop` lays the items of a shop table out in the 5x9 window (tall items take rows, `CGrid::FindBlank` order);
  `buy`, `sell`, packets `GC_SHOP` (start/answers). Boot tables now keep `shops` and `shop_by_npc`.
* Click flow: quest thread first; if no quest takes the click it posts `ConnectionRequest::UnhandledClick`, and a shopkeeper
  (`on_click_type == ON_CLICK_SHOP`) opens its shop. `npc.open_shop([shop vnum])` posts `OpenShop`.
* Requests: `CG_SHOP` (end/buy/sell/sell2, body length in `variable_packets`) and `CG_SELL_RENEWAL`. Open within 1000 units, buy within 2000.
* Prices follow the original build (`ENABLE_SHOP_USE_CHEQUE`): only a negative price is refused, 0 yang is free. Cheque priced items
  are refused (no cheque currency yet). Selling pays a fifth of the shop buy price.
* Not done: `shop_table_ex.txt` (tabbed shops), monarch tax, cheques, player shops (`MYSHOP`).

## F4.12b — skill kullanımı (2026-11-29, Wine ile doğrulanacak)

Akış (orijinal `CInputMain::UseSkill` + `CHARACTER::UseSkill/ComputeSkill`):
1. `CG_USE_SKILL(vnum, vid)` → `on_use_skill`: beceri bu karakterin mi + öğrenilmiş mi, SP (veya `USE_HP_AS_COST` ise HP) yeterli mi,
   bekleme (`cooldown_poly` × casting speed) bitmiş mi. Bekleme **ödemeden önce** kontrol edilir (orijinalde SP önce düşer; sapma: tekrar
   basmak SP yemesin). Saldırı olmayan beceriler (`FLAG_ATTACK` yok) hemen `support_effects` ile uygulanır.
2. Saldırı becerilerinde client her vuruş için `CG_ATTACK(kind = skill vnum)` yollar → `on_skill_attack`: `CheckSkillHitCount`
   (hedef başına vuruş sınırı), `HitOnce` (kullanım başına `max_hit`, bekleme penceresi), menzil (`target_range + 50`), hasar
   (`skill_casting::attack_skill_damage`: poly formülü + `atk/wep/mtk/ar/k` değişkenleri, melee için savunma düşümü, penetrate,
   ana hedef dışındakilere `splash_around_damage_adjust_poly`, 1–5 minimum). `FLAG_SPLASH` ise `splash_range` içindeki tüm canavarlar vurulur.
3. `k` = `skill_power(seviye) * max_level / 100`; güç tablosu orijinalde hesap DB'sindeki `locale.SKILL_POWER_BY_LEVEL` — tüm satırlar aynı
   olduğu için koda sabit olarak gömüldü (DB refactor fazında yeniden değerlendirilecek).

Buff / destek (`skill_casting::support_effects` → `PlayerCharacter::apply_skill_effects`):
* `Timed` etki = `AddAffect` (override/ikinci nokta mantığı orijinalle aynı), `Immediate` = `PointChange` (iyileştirme), `ClearOwn` = `RemoveAffect(skill)`.
* `GC_AFFECT_ADD/REMOVE` → client'ın sol üstteki etki listesi (`Affect` artık `flag` + `sp_cost` taşır).
* Görsel efekt: etkinin `affect_flag` numarası (n → bit n-1) `CHARACTER_UPDATE.affect_flag`'e girer ve çevreye yayılır; hız bonusları da
  update paketindeki `moving_speed/attack_speed`'e yansır. Etki bitince (`on_potion_tick`) görünüm yeniden yayınlanır.
* Toggle becerileri tekrar basınca kapanır. Başka oyuncuya atılan destek `PlayerEvent::SkillEffects` ile o oyuncunun bağlantısına gider.
* Sunucunun modellediği noktalar: hız (ATT/MOV/CAST), MAX_HP/MAX_SP, ATT/DEF_GRADE_BONUS; diğer noktalar (kritik, blok, kaçınma,
  yansıtma...) listeye girer; savaş formüllerine F4.17a ve F4.22 ile bağlandı.

Yavaşlatma / sersemletme / zehir / yanma / kanama F4.23a ile (canavarlara), oklar F4.23b ile geldi. Henüz yok:
parti buff'ları, `MUYEONG`/charge becerileri, `AMSEOP` arkadan vuruş çarpanı, zincir şimşek. Buff'ların kaydı ve süre başına SP bedeli F4.26 ile geldi.

### F4.12b-3 — buff etkileri (2026-11-29)
* Karakter penceresi: `ComputeBattlePoints` portu — saldırı/savunma/büyü saldırısı/büyü savunması/silah hasarı (`point_value`) ve
  buff noktaları (`BONUS_ONLY_POINTS`: kritik, kaçınma, blok, yansıtma, hasar direnci...) `GC_CHARACTER_POINTS` ile gidiyor ve buff
  başlayınca/bitince `GC_CHARACTER_POINT_CHANGE` ile güncelleniyor (öncesinde bu noktalar hiç gönderilmiyordu: pencere sıfır gösteriyordu).
* Savaşa bağlı olanlar: `ATT_GRADE`, `DEF_GRADE` (zaten), `RESIST_NORMAL` (gelen vuruştan yüzde düşer), `DODGE` (vuruş ıskalar),
  `CRITICAL` (vuruş iki katı). Blok F4.17a, yansıtma ve vuruşta / öldürmede kazanma F4.22 ile bağlandı (kaçınma artık yalnız oklara); mana kalkanı hâlâ yalnız gösterilir.
* Giyilen eşyanın zırh/silah değerleri `refresh_parts` ile önbelleğe alınır (`GearStats`).

### F4.10c — iksir etkileri, etki kaldırma, benzersiz eşya, özütler (2026-11-29)
* **Hız iksirleri** artık `AFF_MOV_SPEED_POTION` / `AFF_ATT_SPEED_POTION` bayrağını taşır: client'ın etki listesi simgeyi *bayrağa* göre
  çizer (`uiaffectshower.py` AFFECT_DATA_DICT; 500 altı tür numaraları listede yoktur), iksir içilince görünüm paketi de çevreye yollanır.
* **Etki kaldırma:** `tools/client-ui/pack/uiaffectshower.py` (özgün betik + HyunaSF değişikliği): bir etki simgesine tıklayınca
  "Bu etkiyi kaldırmak istiyor musun?" sorulur, Evet → `/remove_affect <anahtar>`. Anahtar: bayrak etkileri için bit numarası (`flag-1`),
  diğerleri için tür. Kurulum: `tools/install-client-ui-pack.sh` (client'ı yeniden başlat). Sunucu: `RemoveAffect` komutu.
* **Benzersiz (unique) eşyalar** (`ITEM_UNIQUE`, wear flag 128; örn. 72702 Rüzgarın Ayakkabıları): `WEAR_UNIQUE1/2` hücreleri (7, 8). Zamanlı
  kalan süre (socket `ITEM_SOCKET_UNIQUE_REMAIN_TIME`) henüz işlenmiyor.
* **Giyilen eşya bonusları** (`APPLY_*` → nokta, `equipment::point_of_item_apply`): hız, max HP/SP, kritik, kaçınma, blok, yenilenme,
  saldırı/savunma/büyü derecesi bonusları. Eşya değişince tüm noktalar client'a yeniden gider. Statü (STR/DEX...) ve direnç applyları henüz yok.
* **Güneş / Ay özütleri** (`auto_recovery.rs`): 72723–72726 / 72727–72730 (özgün), 76004/76005/76021/76022, 79012/79013 ve bu tablodaki eski
  39037–39042. Kullanınca açılır/kapanır (yığından bir tane ayrılır), açıkken her saniye eksik HP (güneş) / SP (ay) kadarını kendi
  deposundan iyileşme havuzuna aktarır; depo bitince eşya yok olur ve etki listeden düşer. "E" özütleri açıkken maksimumu %4 artırır.
  Etki listesi simgesi `NEW_AFFECT_AUTO_HP/SP_RECOVERY` (534/535). Çalışan özüt girişte kaldığı yerden sürer (F4.26).

## F4.16 — kostümler (2026-12-06)

Kostümlerin giyilmesi ve görünüme yansıması. Kaynak: client'ın beklediği parça değerleri (`appearance.rs` başındaki
tablo) ve eşya tablosu; eski sunucu koduna bakılmadı.

* **Hücreler** (`equipment.rs`): kostümlerin `wear_flags` değeri 0'dır; hücreyi alt tür belirler (`costume_wear_cell`):
  kıyafet `WEAR_COSTUME_BODY` (19), saç `WEAR_COSTUME_HAIR` (20), kuşak `WEAR_COSTUME_SASH` (22), silah kostümü
  `WEAR_COSTUME_WEAPON` (23). Sınıf / cinsiyet / seviye sınırları diğer eşyalarla aynı yoldan (`check_wearable`).
* **Görünüm** (`equipment::visible_parts`, saf; `PlayerCharacter::refresh_parts` buna dayanır):

  | Parça | Değer |
  |---|---|
  | gövde | kıyafet kostümü varsa onun vnum'u, yoksa gövde zırhı, yoksa karakterin kendi gövdesi |
  | silah | silah; üstünde aynı türden (kostümün `value3` = silahın alt türü) bir silah kostümü varsa kostümün vnum'u |
  | saç | saç kostümünün `value3` değeri (saç numarası; vnum değil), yoksa 0 |
  | kuşak | kuşağın vnum'u, yoksa 0 |

* **Silah kostümü kuralı**: elde aynı türden silah yokken giyilmez (`[LS;1220]` "Bu kostümü bu silah için alamazsın");
  silah sonradan çıkarılır ya da başka türle değiştirilirse kostüm hücresinde kalır ama görünmez
  (`costume_fits_weapon`).
* **Bonuslar**: eşya tablosundaki `APPLY_*` satırları diğer giyilen eşyalar gibi sayılır (`worn_gear` bütün giyme
  hücrelerini gezer).
* **Henüz yok** (binek kostümleri F4.21a ile geldi): aura kıyafeti (alt tür 5), kuşağın
  emdiği bonuslar (`APPLY_ACCEDRAIN_RATE`, soketteki emilmiş silah), süreli kostümün süresi dolunca silinmesi
  (`LIMIT_REAL_TIME`; kalan süre ipucunda görünür ama sunucu saymıyor), kostüm bonus eşyaları
  (`USE_*_COSTUME_*`). Rust client kuşağı henüz çizmiyor (ölçek + kendi hareketi gerekir; parça değeri gidiyor).
* **Doğrulama**: `equipment` birim testleri (8); ayrı bir test çekirdeğinde (yeni imaj, port 30011; canlı kanal
  yeniden başlatılmadı) Cabbar ile canlı: silahsızken silah kostümü reddedildi; kıyafet 41003, saç 45003 (parça 141),
  kuşak 85001, kılıç 19 üstüne kılıç kostümü 40101 giyildi; her adımda `karakter:` satırındaki parçalar değişti,
  yeniden girişte korundu; Rust client görüntüsünde kıyafet, saç ve silah görünümü doğru, envanterin kostüm
  sayfasında eşyalar ve ipuçları yerinde.

## F4.17 — giyili eşya bonusları (2026-12-06)

Hata: giyili eşyadan yalnız eşya tablosunun (`item_proto`) üç bonusu sayılıyordu. Eşyanın kendi bonusları (`attr`, efsunlar), soketlerine takılı taşların bonusları ve STR / DEX / CON / INT bonusları hiç hesaba girmiyordu.

Yapılan (`equipment::worn_item_bonuses`, `PlayerCharacter::strength / health / dexterity / intelligence`):

- Bonus kaynakları: eşya tablosu + eşyanın kendi `attr` satırları + soketteki taşların tablo bonusları (yalnız silah ve zırhta; kostümün soketi süre tutar).
- `APPLY_STR / DEX / CON / INT` artık saldırı değerini, savunmayı, azami HP / SP / dayanıklılığı, skill formüllerini ve karakter penceresindeki sayıları taşır. Kayıtlı tablo yalnız verilen statları tutar.

- Girişte eşyalar karakterden sonra gelir: `PlayerCharacter::equipment_loaded` azami canı yeniler ve çıplak sınırın kestiği kayıtlı canı geri verir (önceden azami can girişte eşyasız kalıyordu).
- Canlıya alındı 2026-12-06 (yan kanal 98'de Cabbar ile doğrulandı: azami can 852 -> 1352 + seviye).

### F4.17a — hasar çarpanları (2026-12-06, kullanıcı onaylı kurallar; oyun içi testi kullanıcı yapacak)

Formüllerin Rust tarafında ve DB'de kaynağı yoktu; aşağıdaki kurallar kullanıcıya sunuldu ve onaylandı. Kod: `combat.rs` (`plain_hit`, `melee_damage`, `RaceAttackBonuses`), `skill_casting::attack_skill_hit`. Kritik ve delicinin sırası, dirençler ve hasar bayrakları F4.22 ile özgüne uyduruldu.

| Bonus | Etki |
|---|---|
| Irk bonusları (hayvan, ölümsüz, şeytan, insan, ork, mistik, böcek, çöl) | Savunma düşülmeden önce saldırı `× (100 + bonus) / 100`; canavar birden fazla ırktaysa bu sıradaki ilk ırk sayılır (orijinal `CalcAttBonus`, kullanıcı 2026-12-06'da orijinale bakılmasını istedi) |
| `ATTBONUS_MONSTER` | Irk bonusundan sonra saldırı bir kez daha `× (100 + bonus) / 100` |
| `MALL_ATTBONUS` (`POINT_ATT_BONUS`) | Savunma düşülmeden önce saldırı `× (100 + bonus) / 100` |
| `MALL_DEFBONUS` (`POINT_DEF_BONUS`) | Savunma `× (100 + bonus) / 100` |
| Delici vuruş | `bonus` % ihtimalle savunma sonuca geri eklenir (F4.22) |
| Ortalama zarar / karşı koyma | Düz vuruşta son hasar `× (100 + bonus) / 100`, alınan `× (100 − bonus) / 100` |
| Beceri hasarı / karşı koyma | Skill vuruşunda aynı kural |
| Blok | Düz vuruş `bonus` % ihtimalle 0 hasar |

Dışarıda: sınıf bonusları (oyuncuya karşı dövüş yok), `ATTBONUS_CZ`. Sersemletme, HP / SP emme, silah / büyü dirençleri ve elementler F4.22 ile geldi.

Açık:

- [x] F4.17b — azami HP / SP yüzdesi (`APPLY_MAX_HP_PCT / MAX_SP_PCT`), karar (kullanıcı, 2026-12-23): özgündeki gibi. Özgün
  `PointChange(POINT_MAX_HP)` kaynağa bakmaz: iksir ve eşya yüzdeleri toplanır, birlikte en çok 3500 can / 800 SP verir. Yüzde yalnız
  çıplak tabandan hesaplanır (sınıf + rastgele kısım + eğitilmiş VIT / INT, özgün `GetRealPoint`); düz bonuslar ve eşya / etkiden gelen
  VIT / INT üstüne eklenir. Önceden Rust bunları da tabana katıyordu (iksirler fazla veriyordu), düzeltildi. Yüzdenin kendisi de
  (nokta 119 / 120) client'a gider. Kod: `player_character.rs` `max_hit_points` / `max_spell_points`, `equipment::point_of_item_apply`.
  Bonusu taşıyanlar: 20000-21099 arası zırhlar, bazı saç kostümleri, ejderha taşları.
- [x] F4.17e — azami can / SP veren eşya takılınca o anki can / SP de aynı oranda büyür, çıkınca küçülür (özgün `ApplyPoint`; karar
  kullanıcı, 2026-12-23). Düz ve yüzde bonuslar, taş, takı mücevheri, efsun ve ejderha taşı destesi dahil. VIT / INT, iksir ve etkiler
  yalnız azamiyi oynatır; ölüye işlemez. Girişte oran yoktur, kayıtlı can / SP geri gelir (deste yeniden başlarken de), yoksa her girişte
  can artardı. Fark: özgün `float` ile hesaplar, Rust tam sayıyla (dolu bar tam dolu kalır); aynı eşyada VIT ve can varsa oran VIT'siz
  hesaplanır (özgünde bonusların sırasına bağlı). Kod: `vitals::MaximumRatio`, `PlayerCharacter::refresh_parts` / `gear_resumed`.
  Aynı işte düzelen hata: eşya değiştirirken puanlar "çıplak" ara durumla karşılaştırılıyordu, bonuslu eşyanın yerine bonussuz takılınca
  client düşen değerleri duymuyordu.
- [x] F4.17c — skill hasarında savunma iki kez düşülüyordu; özgünde `atk` savunmasızdır, savunma bir kez, sonda düşer (2026-12-22, F4.22).
- [ ] F4.17d — giyme şartı (`check_wearable`) hâlâ verilen statlara bakıyor, bonuslu toplamlara değil.

## F4.18 — `/mob` (`/m`) ile canavar çağırma (2026-12-06)

`/mob <vnum> [adet]`, kısa adı `/m`: GM'in çevresine (her yöne 5 m) verilen vnum'dan canavar çıkarır. En az `HIGH_WIZARD`, bir komutta en çok 20, çağrılanlar ölünce geri gelmez; saldırganlık mob tablosundaki bayraktan gelir. Kod: `commands.rs` (`SummonMonster`, `MonsterSummon`), `Population::summon_around`, uygulama `connection.rs` `run_command`.

## F4.19 — duygular (2026-12-11)

Kaynak `cmd_emotion.cpp` (`do_emotion`, `do_emotion_allow`, `CHARACTER_CanEmotion`). Kod: `emotions.rs` (saf: tablo,
kurallar, izinler), `commands.rs` (`ActEmotion`, `AllowEmotion`), `world.rs` (`player_in_sight`, `attach_race`).

- 21 komut: `clap`, `cheer1`, `cheer2`, `dance1`..`dance6`, `congratulation`, `forgive`, `angry`, `attractive`, `sad`,
  `shy`, `cheerup`, `banter`, `joy` (tek başına) ve `kiss`, `french_kiss`, `slap` (bir oyuncuyla). Sunucu karakteri
  gören herkese (kendisi dahil) `COMMAND` türünde sohbet satırı yayar: `<komut> <vid> <hedef vid ya da 0>`
  (`CommandOutcome::packets_around`).
- Maske şartı ayardan: `EMOTION_MASK_REQUIRE` (ya da eski yazımıyla `DISABLE_EMOTION_MASK`); yazılmamışsa şart
  vardır (orijinal varsayılanı). Bizim `game.conf` içinde 0. Şart varken 71011 / 71033 takılı olmalı (`[LS;414]`).
- Ad verilmişse hedef, karakterin gördüğü o adlı oyuncudur (`FindCharacterInView`): 10'dan yakın (`[LS;448]`) ya
  da 500'den uzak (`[LS;459]`) olamaz (orijinalin yaklaşık uzaklığıyla, `DISTANCE_APPROX`). Bir oyuncuyla gösterilen
  duygu hedefsiz olmaz (`[LS;436]`), öpücükler karşı cins ister (`[LS;470]`), hedef önceden `/emotion_allow <vid>`
  demiş olmalıdır (`[LS;481]`); gösteren de böylece izin vermiş sayılır. İzinler çekirdek yeniden başlayana kadar
  durur (orijinaldeki gibi; VID yeniden kullanılmaz).
- **Taşınmayan:** Korece komut adları, evli çiftin izinsiz öpüşmesi ve düğün haritası istisnası (evlilik yok),
  arena reddi (binekteyken ret F4.21a ile geldi), savaş bileti görevi (`ENABLE_BATTLE_PASS`).

## F4.20a — eşya yükseltme: demirci ve yükseltme parşömenleri (2026-12-17)

Kaynak: `char_item.cpp` (`RefineInformation`, `DoRefine`, `DoRefineWithScroll`, `RefineItem`, demircilerin
`CanReceiveItem` / `ReceiveItem` dalları), `input_main.cpp` (`CInputMain::Refine`), `item_manager.cpp`
(`CopyAllAttrTo`, `m_map_ItemRefineFrom`), `refine.cpp` (`ENABLE_FEATURES_REFINE_SYSTEM`: yükseltme iksirleri). Kod:
`refine.rs` (saf kural), `boot_tables.rs` (`refines`, `refined_from`), `connection.rs` (`on_item_given_to_blacksmith`,
`offer_refine`, `on_refine`, `on_item_use_to_item` içindeki parşömen dalı). Testler: `tests/unit/game/refine.rs`,
`tests/inventory/refine.rs`.

Akış iki adımdır. **Teklif:** oyuncu eşyayı demirciye verir (`CG_ITEM_GIVE`) ya da yükseltme parşömenini eşyanın
üstüne koyar (`CG_ITEM_USE_TO_ITEM`); sunucu tarifi `GC_REFINE_INFORMATION` (119) ile yollar ve teklifi bağlantıda
saklar (`RefineWindow`: hücre, eşya kimliği, tür, parşömenin hücresi ve kimliği). **Yanıt:** client `CG_REFINE` ile
cevap verir; malzeme, altın ve zar o zaman karar verir. Tür 255 pencereyi kapatır.

- **Demirciler** (`blacksmith_answer`): köy demircisi 20016 (`refine_set` < 500), özel demirci 20091 (`refine_set`
  >= 500), lonca demircileri 20044 / 20045 / 20046 (silah; gövde-kalkan-kask; diğer zırhlar) ve şeytan kulesi
  demircileri 20074-20076 (yalnız altınla, `REFINE_TYPE_MONEY_ONLY`). Almadığı eşyada demirci sessiz kalır; aldığı
  ama yükseltemediğinde `[LS;1002]`. Eşya 2000 birimden (yaklaşık uzaklık) uzaktan verilmez. Demirci olmayan NPC'ye
  verilen eşya eskisi gibi quest'e (`TakeItem`) gider.
- **Teklif** (`offer`): sonraki seviyesi olmayan eşya ve tarifi bulunmayan küme `[LS;1002]`; şeytan kulesi hakkı
  bitmişse `[LS;1067]`; yükseltilebilen bir parşömen yalnız başka bir parşömenle (`[LS;1077]`, `[LS;1096]`).
  `main_quest_lv7.refine_chance` bayrağı varken bedava (ücret 0), ama yalnız kullanım seviyesi 20'yi geçmeyen
  silahlara (`[LS;1003]`).
- **Demircide yükseltme** (`DoRefine`): boş yer şartı (`ENABLE_STONES_STACKFIX`, "No stack."), altın (`[LS;67]`),
  malzemeler (`[LS;1035]`; altınla yükseltmede ve bedava yükseltmede istenmez). Şans tarifin `prob`'u; altınla
  yükseltmede zar 10 puan kötü. Başarı: yeni seviye aynı hücreye gelir; başarısızlık: **eşya yok olur**. Her iki
  durumda ücret ödenir, `RefineSuceeded` / `RefineFailed` komut satırı gider.
- **Parşömenle yükseltme** (`DoRefineWithScroll`, parşömen türü `values[0]`): kutsama (0, tarifin şansı), büyülü
  metal (1, tarifin şansı, başarısızlıkta geri düşmez), ejderha tanrısı (2) ve demirci el kitabı (4) seviyeye göre
  kendi şans tabloları, savaş tanrısı (3, %100, +4'e kadar, `[LS;1056]`), not parşömeni (5, %100, yalnız `values[1]`
  seviyesinde, `[LS;162]`), kara ejderha (6, %80, +4 ruh taşları, `refine_set` 702). Bilinmeyen türler tarifin
  şansını kullanır. Parşömen her denemede biter. Başarısızlıkta eşya bir alt seviyeye iner (`refined_from`); büyülü
  metalde ya da alt seviyesi olmayan eşyada olduğu gibi kalır. Yığın hâlindeki ruh taşlarından (28000-29000) yalnız
  biri yükseltilir ve boş bir yere gider. +4 taşlar (28430-28443) yalnız 71056 ile.
- **Taşınanlar:** yeni eşya eskisinin efsunlarını ve soketlerini alır (`carried_sockets`): takı ve kemer bütün
  soketlerini; diğerleri, ilk boş sokete kadar her soket için bir boş soket, sonra takılı taşlar sırayla (kırık taş
  parçası düşer, "daha iyi" boş soket 2 sıradan boş sokete döner). Görünüm (`look`) taşınmaz (orijinaldeki gibi).
  Yeni eşya yeni kimlik alır ve envanterde vurgulanır.
- **Otomatik devam:** client "devam" isterse (`byReopen`, `refine.auto_refine` quest bayrağında saklanır) ve eşyanın
  bir sonraki seviyesi varsa pencere yeniden açılır; parşömenle yükseltmede ayrıca parşömen kalmış olmalı ve pencere
  türü ne olursa olsun `REFINE_TYPE_SCROLL` olarak döner (orijinaldeki gibi). Aksi hâlde `GC_REFINE_CLOSE`.
- **Yükseltme iksirleri** (56001 / 56002 / 56003: +5 / +10 / +15 puan): seçilen iksir envanterde olmalı
  ("refine_cannot_find_item"), toplam 100'ü geçemez ("refine_overflow"), ruh taşlarına kullanılmaz. Bu iki metin
  orijinalde de çevirisiz anahtardır.

**Orijinalden bilinçli farklar (karar kullanıcının, öneri bu):**

1. Yanıt teklifle eşleşmelidir (aynı hücre, aynı eşya kimliği, aynı tür, parşömen aynı yerde). Orijinal `CG_REFINE`'ı
   teklif olmadan da işliyordu: client demirciye gitmeden, istediği hücre için normal yükseltme yaptırabiliyordu.
2. İksirler yalnız seçildikleri denemeye sayılır ve deneme karara bağlanınca harcanır. Orijinal bonusu quest
   bayraklarında denemeler arasında tutuyordu: iksir seçilip deneme reddedilirse (altın yok) iksir satılıp bonus
   sonra yine kullanılabiliyordu. "refine_already_is_increased" satırı bu yüzden yok.
3. Kaynağında Korece metni bozuk olan iki satırın (`LC_TEXT`, çevirisi yok) yerine `[LS;1077]` gönderilir: kara
   ejderha parşömeni yanlış eşyada, +4 taşa başka parşömen. Parşömen isteyen parşömende orijinal bozuk satır +
   `[LS;1096]` yolluyordu; yalnız `[LS;1096]` gider. (Varsayım.)

**Taşınmayanlar:** lonca demircisi ücreti ve lonca payı (lonca yok; ücret hep tarifinki), acıma sayacı
(`LIMIT_PITTY_REFINE`; veride bu sınırı taşıyan eşya yok, orijinal sayacı yerel dosyada tutuyordu), `update_refine_time`
olay bayrağı (olay bayrakları yok), yükseltme logları, battle pass ve başarımlar, kuşak (acce) yükseltmesi, taş sökme
(`USE_DETACHMENT`, F4.20b), efsun (F4.20c). Açık pencere sırasında başka eşya işlemlerinin engellenmesi
(`m_bUnderRefine`) taşınmadı; eşya kimliği denetimi aynı korumayı sağlar.

**Doğrulama:** birim testleri (24) ve iki uçtan uca test (Rust client çekirdeğiyle: demirciye ver → teklif → yanıt
→ `RefineSuceeded`, yeni eşya, pencere kapanır; teklifsiz yanıt hiçbir şey yapmaz). **Doğrulanmadı:** canlıda, gerçek
pencerede. Rust client'ta yükseltme penceresi yok (Client Geliştirici'nin işi); özgün (Wine) client ile denenebilir.

## F4.20b — taş sökme (2026-12-17)

Kaynak: `char_item.cpp` (`UseItemEx` `USE_DETACHMENT` dalı, `RefineItem` içindeki sökme kısmı, `AutoGiveItem`).
Kod: `stone_setting.rs` (`is_stone_remover`, `take_stones_out`, `TakenStones`), `player_character.rs`
(`remove_stones`, `auto_give_item`), `inventory.rs` (`ItemChange::to_ground`), `ground_items.rs`
(`GroundDrop::ownership_ms`, `AUTO_GIVE_*`), `connection.rs` (`apply_item_change` içinde yere bırakma). Testler:
`tests/unit/game/stone_setting.rs`, `tests/unit/game/player_character.rs`, `tests/inventory/stones.rs`.

- Taş sökücü (`ITEM_USE` / `USE_DETACHMENT`, veride 25100) bir eşyanın üstüne konunca, eşya yükseltilebilir bayrağı
  (`ITEM_FLAG_REFINEABLE`) taşıyorsa ilk üç soketteki her taş geri verilir ve **o sokete kırık taş parçası
  (28960) yazılır** (orijinaldeki gibi; orijinalin yorum satırına alınmış kodu soketi boşaltırdı). Böylece sökülen
  soket yeni taş almaz. Taş yoksa `[LS;1108]`, sökücü kalır; bayrağı olmayan eşyada hiçbir şey olmaz. Her sökmede
  bir sökücü biter.
- Giyili eşyadan da sökülür (`__ACCESSORY_AND_ITEM_EQUIP_CHANGE__` açık); eşyanın bonusları yenilenir ve puanlar
  client'a yeniden gider. +4 ruh taşlarına (28430-28443) sökücü kullanılmaz (`[LS;1077]`, F4.20a'daki varsayımla aynı).
- **Otomatik verme** (`auto_give_item`, orijinal `AutoGiveItem`): eşya envantere (varsa yığınına) girer ve client'a
  `DropInfo <vnum> <adet>` komut satırı gider; yer yoksa oyuncunun ayağının dibine düşer, 5 dakika kalır, 1 dakika
  (atılamayan eşyada 5 dakika) yalnız onundur. Bu yol yeni; seviye hediyesi ve quest'in verdiği eşyalar hâlâ eski
  yoldan gidiyor (yer yoksa verilmiyor), bkz. bulgular.
- **Taşınmayan:** kuşak (acce) efsun temizleme / geri çevirme eşyaları (`ACCE_CLEAN_ATTR_VALUE0`, 39046, 90000;
  kuşak sistemi yok), eşya logları.

**Doğrulama:** birim testleri (sökme kuralı; envanterde ve giyili eşyada sökme, yığına ekleme, dolu envanterde yere
düşme, taşsız eşya, bayraksız eşya) ve uçtan uca test (GM `/item` ile kılıç, sökücü kılıca: `[LS;1108]`).
**Doğrulanmadı:** canlıda; yere düşme yolu bağlantı üzerinden sınanmadı (yalnız birim testinde `to_ground`).

## F4.20c — efsun ekleme / değiştirme ve taş parçası temizleme (2026-12-20)

Kaynak: `char_item.cpp` (`UseItemEx`: `USE_CHANGE_ATTRIBUTE`, `USE_CHANGE_ATTRIBUTE2`, `USE_ADD_ATTRIBUTE`,
`USE_ADD_ATTRIBUTE2`, `USE_CLEAN_SOCKET`), `item_attribute.cpp`, `item_addon.cpp`, `constants.cpp`
(`aiItemAttributeAddPercent`, `aiItemMagicAttributePercent*`), `input_db.cpp` (`g_map_itemAttr`). Kod:
`item_attributes.rs` (saf kurallar), `stone_setting.rs` (`is_socket_cleaner`, `clean_broken_pieces`),
`boot_tables.rs` (`item_attributes`: `item_attr` bölümü artık okunuyor), `player_character.rs`
(`use_attribute_scroll`, `clean_sockets`, ortak `replace_target_item`). Testler: `tests/unit/game/item_attributes.rs`,
`tests/unit/game/stone_setting.rs`, `tests/unit/game/boot_tables.rs`, `tests/inventory/attributes.rs`.

- **Efsun tablosu** (`AttributeTable`, orijinal `g_map_itemAttr`): `item_attr` satırları apply türüne göre; tablo
  dışı apply atlanır, aynı apply'ın sonraki satırı öncekini ezer. Efsun kümesi (`attribute_set`, orijinal
  `GetAttributeSetIndex`): silah (ok ve sadak hariç), zırh alt türleri (gövde, bilezik, ayakkabı, kolye, kask, kalkan,
  küpe, tılsım, eldiven); kostüm ve diğer her şey efsun almaz (orijinalin kostüm dalı yorum satırında).
- **Çekiliş** (orijinal `PutAttribute` / `PutAttributeWithLevel` / `AddAttr`): önce seviye tablosundan seviye (1-5),
  sonra eşyanın kümesinde açık olan ve eşyada (tablo satırındaki apply'lar dahil) olmayan efsunlar arasından `prob`
  ağırlığıyla bir efsun; seviye o efsunun o kümedeki en yüksek seviyesine kırpılır. Değeri 0 olan efsun konmaz.
  Yalnız ilk beş (normal) yuva; iki nadir yuvaya dokunulmaz.
- **Değiştirme** (`USE_CHANGE_ATTRIBUTE`, `USE_CHANGE_ATTRIBUTE2`; orijinal `ChangeAttribute`): efsunlar silinir ve
  önceki sayı kadar yeniden çekilir (seviye tablosu 0/10/40/35/15). Addon türü olan eşyaya önce iki hasar efsunu
  (ortalama hasar + beceri hasarı, orijinal `ApplyAddonTo`) gelir ve sayıya dahildir (eşya böylece eskisinden fazla
  efsunla çıkabilir; orijinal). Efsunsuz eşya: `[LS;397]`; kümesi olmayan eşya: `[LS;396]`; başarı: `[LS;399]`, bir
  parşömen biter. 72346 / 72351 / 76014 orijinaldeki gibi önce kendi tablolarıyla, sonra düz tabloyla değiştirir (bkz.
  kararlar). 71097 (ejderha taşı parşömeni) ejderha taşı olmayan eşyada, diğerleri ejderha taşında reddedilir.
- **Ekleme** (`USE_ADD_ATTRIBUTE`; orijinal `AddAttribute`): 4 efsuna kadar; başarı şansı efsun sayısına göre
  100 / 80 / 60 / 50 (0-3 efsun); seviye tablosu 40/50/10. Başarı `[LS;400]`, başarısızlık `[LS;401]` (efsunlar aynı
  kalır), ikisinde de parşömen biter; 4 efsunlu eşyada `[LS;402]`, parşömen kalır. Başarılı ama eklenecek efsun
  kalmamışsa eşya değişmez, metin yine `[LS;400]` (orijinal).
- **Kutsama küresi** (`USE_ADD_ATTRIBUTE2`): yalnız tam 4 efsunlu eşyaya, %30 şansla beşinci efsun; 5 efsunda
  `[LS;404]`, 4'ten azda `[LS;405]`.
- **Başlangıç parşömenleri** (71151, 76023 değiştirme; 71152, 76024 ekleme): yalnız silah ve gövde zırhı, seviye
  sınırı en çok 40. Reddedince parşömen kalır.
- Giyili eşyaya efsun parşömeni sessizce reddedilir (orijinal); kostüme `[LS;396]`.
- **Taş parçası temizleme** (`USE_CLEAN_SOCKET`, 39027 / 71083 / 76028): ilk üç taş soketinde kırık parça (28960)
  yoksa `[LS;395]`; varsa takılı taşlar öne kayar, ardından gelen ve içinde bir şey olan her soket boş sokete (1)
  döner (taş sökücünün bıraktığı parçalar böylece temizlenir). Giyili eşyada da çalışır, bonuslar yenilenir; metin
  yok (orijinal), bir parşömen biter.

**Orijinalden farklar (varsayım, karar kullanıcının):** başlangıç parşömenlerinin ve 71097'nin ret metinleri
orijinalde bozuk Korece / düz İspanyolca; yerine `[LS;396]` gider. Addon'un eski hasar efsunlarını silme adımı
(orijinalde zaten çalışmayan `RemoveAttributeType`) yok; efsunlar temizlenmiş yuvalara eklendiği için sonuç aynı.

**Taşınmayanlar:** değiştirme bekleme süresi (`CHANGE_ATTR_TIME_LIMIT`, quest bayrağı
`Item.LastChangeItemAttr`; config'de `CHANGE_ATTR_TIME_LIMIT: 0`, yani kapalı), ejderha taşı efsunları (sistem yok),
kostüm efsunları (`USE_CHANGE_COSTUME_ATTR`, `USE_RESET_COSTUME_ATTR`, 70063 / 70064; `ENABLE_ATTR_COSTUMES_NEW`
eşyaları), nadir efsunlar (71051 / 71052), aksesuar soketleri (`USE_ADD_ACCESSORY_SOCKET`,
`USE_PUT_INTO_ACCESSORY_SOCKET`, `USE_PUT_INTO_BELT_SOCKET`; ayrı dilim), takas sırasındaki eşya denetimi (takas
yok), eşya logları, `BuffOnAttr`. `USE_CHANGE_ATTRIBUTE_PLUS` (71189) orijinalde de hiçbir şey yapmıyor.
**F4.20c-2 — yeni eşyaların efsunları (2026-12-20, kullanıcı kararı: orijinaldeki gibi):** orijinal `CreateItem`
gibi her yeni eşyaya, tablosunda addon türü varsa önce iki hasar efsunu gelir; canavar düşürmesi ve GM `/item` ise
ayrıca eşyanın büyü şansıyla (`alter_to_magic_item_pct`, ör. kılıçta %15) büyülü eşya efsunlarını alır
(`AlterToMagicItem`: biri kesin, ikinci / üçüncü şansla). Dükkân, quest `pc.give_item2`, seviye hediyesi ve
otomatik verme (`AutoGiveItem`) büyü şansı kullanmaz (orijinalde `bTryMagic` kapalı). Yükseltme orijinal gibi eski
eşyanın efsunlarını taşır. Yüklenen eşyalardan büyü şansı %100 olup efsunu olmayanlar yüklenirken efsunlanır ve
kaydedilir (orijinal `CreateItem`'in yükleme dalı). Kod: `item_attributes::{NewItemBonuses, bless_new_item,
complete_always_magic_item}`, `inventory::new_item_with_bonuses`, `PlayerCharacter::{give_new_item,
complete_always_magic_items}`; komut bağlamına rastgele üreteç eklendi (`CommandContext::random`). Testler:
`tests/unit/game/item_attributes.rs` (3 yeni), `tests/inventory/attributes.rs` (GM `/item` ile addon'lu silah hasar
efsunlarıyla gelir). Canlı: 10 kılıçtan 2'si efsunlu, addon'lu silah (180) hasar efsunlarıyla. **Kararlar
(kullanıcı, 2026-12-20):** 72346 / 72351 / 76014'ün çift değiştirmesi orijinal gibi kalır.

**Doğrulama:** 19 + 3 birim testi (çekiliş, değiştirme, ekleme, küre, başlangıç parşömenleri, addon sınırları,
temizleme), boot tablosu testi, 3 uçtan uca test (ekleme ilk efsunu koyar ve parşömen azalır; efsunsuz eşyada
değiştirme `[LS;397]`; parçasız eşyada temizleme `[LS;395]`). Canlı (Docker yığını, test hesabı, `hyunasf-client`
ile yazılmış geçici bot): yeni kılıçta değiştirme `[LS;397]`, 4 ekleme `[LS;400]` ve her birinde yeni efsun, beşinci
`[LS;402]`, iki değiştirme `[LS;399]` (4 efsun yeniden çekildi), kutsama küresi `[LS;401]`, temizleme `[LS;395]`.
**Doğrulanmadı:** gerçek pencerede (Rust client'ta sürükle-bırak + onay penceresi) ve özgün client'ta; temizlemenin
başarılı yolu canlıda (yalnız birim testinde).

## F4.20d — aksesuar soketleri: elmas ve cevherler (2026-12-20)

Kaynak: `char_item.cpp` (`UseItemEx`: `USE_ADD_ACCESSORY_SOCKET`, `USE_PUT_INTO_ACCESSORY_SOCKET`,
`USE_PUT_INTO_BELT_SOCKET`), `item.cpp` (`IsAccessoryForSocket`, `CanPutInto`, `SetAccessorySocketGrade`,
`ModifyPoints`), `constants.cpp` (`aiAccessorySocket*`). Kod: `accessory_sockets.rs` (saf kurallar), `equipment.rs`
(`worn_item_bonuses`), `refine.rs` (`carried_sockets` ortak `is_accessory_for_socket`'i kullanıyor),
`player_character.rs` (`use_accessory_scroll`). Testler: `tests/unit/game/accessory_sockets.rs`,
`tests/unit/game/equipment.rs`, `tests/inventory/accessories.rs`.

- Bilezik, kolye, küpe ve kemer ilk üç soketini taş için değil mücevher için kullanır: soket 0 takılı mücevher sayısı,
  soket 1 açık soket sayısı (en çok 3), soket 2 bir mücevherin aşınmasına kalan giyim saniyesi.
- **Elmas** (50621, `USE_ADD_ACCESSORY_SOCKET`): aksesuar değilse `[LS;409]`; 3 soket açıksa `[LS;408]`; yoksa bir
  soket açar, `[LS;406]`, elmas biter. `ENABLE_ADDSTONE_FAILURE` kapalı olduğu için hep tutar (`[LS;407]` gitmez).
- **Cevher** (50623-50639, `USE_PUT_INTO_ACCESSORY_SOCKET`; kemer için 18900, `USE_PUT_INTO_BELT_SOCKET`): eşyanın
  cevheri değilse `[LS;417]`. Açık soket yoksa `[LS;412]`; açıkların hepsi doluysa 3'ten az açıkta `[LS;413]` +
  `[LS;415]`, 3 açıkta `[LS;416]`; cevher kalır. Yoksa 90 / 80 / 70 şansla (0 / 1 / 2 mücevher takılıyken) takılır
  (`[LS;410]`, aşınma süresi baştan: 24 / 12 / 6 saat) ya da kaybolur (`[LS;411]`); cevher biter.
- **Hangi cevher** (orijinal `CanPutInto`): yeni aksesuarlar (14420, 14500, ... blokları) kendi mücevherini
  (50634-50639) alır; eskiler vnum bloklarının (20'şerli) sırasıyla 50623'ten başlayan cevheri; on iki türden sonra
  sayım 170 vnum ileriden yeniden başlar; 16210-16219 ve 16230-16239 kolyeleri 50625 / 50626 alır. Kemer yalnız kemer
  cevherini, yüzük hiçbir şeyi almaz.
- Elmas ve cevher giyili aksesuara da kullanılır, puanlar yenilenir; kemer cevheri giyili kemere sessizce reddedilir
  (orijinal). Kostüme `[LS;396]`.
- **Bonus**: takılı her mücevher aksesuarın kendi (tablo) bonuslarını büyütür: `değer + max(mücevher sayısı, değer ×
  %10 / %20 / %40)`; efsunlara dokunmaz. Aksesuarın soketleri artık taş diye okunmaz (önceden soket 2'deki saniye
  sayısı bir eşya vnum'u gibi aranıyordu).

- **Aşınma (F4.20d-2, orijinal `accessory_socket_expire_event` + `AccessorySocketDegrade`):** giyili aksesuarın
  soket 2'si bağlantının dakikalık zamanlayıcısıyla her dakika 60 azalır (eşya client'a ve db'ye gider); süre bitince
  bir mücevher düşer, `[LS;471;ad]` (ad tablodaki baytlarla), bonuslar ve puanlar yenilenir, sonraki mücevherin süresi
  baştan başlar. **Karar (kullanıcı, 2026-12-20): süre her zaman tamdır**; orijinal test sunucusunda düşüşten sonraki
  süreyi 60'a bölüyordu. Bilinçli fark: orijinal her eşya için kendi saatini tutuyordu (takıp çıkarınca kalan
  kesir de sayılıyordu); burada bağlantının dakikası sayılır, takıldığı dakika tam sayılır (takma başına en çok bir
  dakikalık fark).
- **Test sunucusu kipi yok (kullanıcı kararı, 2026-12-20):** hiçbir davranış `TEST_SERVER`'a bağlı değildir; config
  dosyalarından da kaldırıldı. Quest betiklerinin çağırdığı `is_test_server()` her zaman `false` döner.

**Taşınmayanlar:** yüzük soketleri (orijinalde de hiçbir yüzük
almıyor); eşya logları.

**Doğrulama:** 13 birim testi + bonus ve aşınma testleri (giyili bilezik bir dakika aşınır, süre bitince mücevher ve bonusun %10'u
gider, taşınan bilezik aşınmaz), 2 uçtan uca test (elmas ilk soketi açar; yanlış cevher `[LS;417]`).
Canlı (Docker, test hesabı, geçici bot): yeni bilezikte cevher `[LS;412]`, üç elmas `[LS;406]` (soket 1 = 1, 2, 3),
dördüncü `[LS;408]`, yanlış cevher `[LS;417]`, üç cevher `[LS;410]` (soketler `[1,3,86400]` → `[3,3,21600]`),
dördüncü `[LS;416]`; bilezik giyilince bir dakika sonra soket 2 21600 → 21540. **Doğrulanmadı:** gerçek pencerede,
özgün client'ta; giyili aksesuarın puan artışı ve mücevherin düşmesi canlıda (6 saat sürer; yalnız birim testinde).

## AR1 / AR2 — rastgele temel efsun (`APPLY_RANDOM`) (2026-12-21, commit'lenmedi)

Plan ve kararlar: `docs/plans/apply-random.md` (kartlar #79, #80). Özgün Nidavelir2'de yok; kurallar Owsap v6.2.6
kaynağından (`item_apply_random_table.cpp`, `item_manager.cpp` `CreateItem`, `item_attribute.cpp`
`GetRandomApplyTable`, `item.cpp` `ModifyPoints`, `battle.cpp` `CalcAttBonus`, `char_battle.cpp`), bilinçli bir sapma
(karar: kullanıcı, 2026-12-21). Kod: `src/shared/protocol/src/apply_types.rs` (yeni efsun tipleri),
`src/shared/proto/src/item_proto.rs` (`apply_type_value`), `src/game/src/item_apply_random.rs` (saf kurallar),
`inventory.rs` (`roll_random_applies`), `player_character.rs` (`give_new_item`, `receive_item`), `refine.rs`
(`new_item`), `equipment.rs` (`worn_item_bonuses`), `combat.rs`
(`stone_bonus_percent`, `DefenderProfile::metin_stone`, `precision_miss_percent`), `point_types.rs`,
`ground_items.rs`, `boot_tables.rs` (`BootTableStore::complete`), `db_link.rs`, `main.rs`. Veri:
`data/server/locale/item_apply_random.txt`, `data/server/proto/item_proto.txt`.

- **Efsun tipleri (AR1):** 214 `APPLY_ATTBONUS_STONE`, 239..242 `APPLY_SUNGMA_STR` / `HP` / `MOVE` / `IMMUNE`, 243
  `APPLY_HIT_PCT`, 244 `APPLY_RANDOM` (Owsap numaraları). Üretilmiş ad listesine dokunulmadı; proto okuyucusu önce
  özgün listeye, sonra `apply_types` tablosuna bakar. Proto'da 478 satır `APPLY_NONE <grup>` → `APPLY_RANDOM <grup>`,
  53308 / 53317 (evcil hayvan) ve 71260 (binek) sabit efsunlarını geri aldı. Değer taşıyan `APPLY_NONE` yalnız 19
  kostüm silahında kaldı (planın dışında, belirsiz).
- **Tablo:** sekmeyle ayrılmış 19 sütun (grup, tip adı, yol, +0..+15), `#` açıklama. Bilinmeyen ad, `APPLY_NONE`,
  eksik / fazla sütun, sayı olmayan ya da aralık dışı değer, sırası bozuk yol (1'den sayılır) hatadır. Kanal çekirdeği
  dosyasız açılmaz; db servisinin eşya tablosunda tabloda olmayan bir gruptan atan eşya varsa çekirdek
  `item <vnum> rolls from group <n>, which item_apply_random.txt does not have` ile durur.
- **Atış:** yeni eşya (`give_new_item`: GM `/item`, dükkân, quest `pc.give_item2`, canavar düşürmesi yerden
  alınınca) her `APPLY_RANDOM` yuvası için grubun tiplerinden birini, sonra o tipin yollarından birini eşit
  olasılıkla seçer; değer yolun eşyanın derecesindeki (`+N`, `refine_level`) değeridir (+15 üstü +15).
- **Yükseltme:** yeni derece eskinin tipini ve yolunu alır, değeri kendi derecesinden okunur (demirci, parşömen
  başarısı, kutsama parşömeninin bir derece geri düşürmesi). Hiç atılmamış eşya atılmamış kalır (eski eşyalar
  düzeltilmez, karar 4). Yeni grupta olmayan tip / yol tip ve yolunu korur, değeri 0 olur (Owsap gibi).
- **Etki:** giyili eşyada `APPLY_RANDOM` yuvası atılan efsunu verir, grup numarası hiçbir şey vermez; takıdaki
  mücevher artışı atılan efsuna da uygulanır. Bu dilimde puana bağlanan yeni efsunlar: `ATTBONUS_STONE` (puan 183;
  metin taşına yakın dövüş vuruşunda saldırıya canavar bonusundan sonra yüzde olarak eklenir) ve
  `SUNGMA_*` / `HIT_PCT` (puan 184..188; yalnız tutulur ve karakter puanlarıyla client'a gider). Tablodaki diğer
  tiplerin bir kısmı (direnç, can / mana çalma, EXP / altın, element) bu serviste henüz hiçbir puana bağlı değil
  (sabit efsunlarda da öyle); atılır ama etkisizdir.
- **`HIT_PCT`:** Owsap'ta yalnız Yohara haritalarında: harita isabet ister, eksik payı (`(istenen − sahip) × 100 /
  istenen`) kadar vuruş ıskalar. `combat::precision_miss_percent` olarak yazıldı; haritaların istediği değerler AR6
  ile gelecek, o zamana kadar çağrılmaz.
- **Saklama:** AR1 / AR2'de atılan efsun `Inventory` içinde ayrı bir haritada, yalnız bellekte duruyordu. Aynı gün
  AR3 / AR4'ün sunucu kısmı bunu kapattı: efsun artık eşyanın kendisinde (`PlayerItem::apply_random`) taşınır,
  kaydedilir ve client'a gider (aşağıda "AR3 / AR4").
- **Varsayımlar** (plan, "Devir → Files Geliştirici"): yol 1'den sayılır; yükseltmede yeni derecenin değeri; fazla
  sütun hata; puan numaraları 183..188; 53317 de düzeltildi.

**Taşınmayanlar:** Owsap'ın takas / dükkân / depo / posta / küp / kuşak / aura içindeki taşıma blokları (bu sistemler
bizde yok); Anka'daki "yüklenirken eksik olanı at" (karar 4); `SKILL_HIT` isabet becerisi.

**Doğrulama:** birim testleri: `tests/unit/game/item_apply_random.rs` (9: okuma, ret mesajları, atış dağılımı, yeni
eşya, yükseltme taşıması, grup denetimi, etkili efsunlar, gerçek tablo × gerçek proto), `combat.rs` (taş bonusu,
ıskalama payı), `equipment.rs` (atılan efsun + mücevher), `boot_tables.rs` (tablo birleşmesi, eksik grup ret),
`player_character.rs` (atış, giyince puan, yerden dönüş, yeniden yüklenince korunması), `refine.rs` (yükseltme ve geri düşme),
`tests/unit/shared/protocol/apply_types.rs`, `tests/unit/shared/proto/item_proto.rs`,
`tests/modules/proto/real_data.rs` (yalnız 19 kostüm silahı kaldı, 478 / 1064 sayıları). Uçtan uca:
`tests/inventory/random_bonuses.rs` (GM `/item` ile verilen Yılan kılıcı giyilince taş bonusu puanı gelir).
**Doğrulanmadı:** canlıda (Docker yığını yenilenmedi), gerçek pencerede; client'ın 183..188 puanlarını ve atılan
efsunu göstermesi (AR5); metin taşına vuruşun canlı hasarı.

## AR3 / AR4 (sunucu kısmı) — atılan efsunun eşyada taşınması, kaydı ve paketleri (2026-12-21, commit'lenmedi)

Plan: `docs/plans/apply-random.md` (kartlar #81, #82). Şema DB Admin'in, paket alanları Tool Developer'ın
(`tools/protocol-gen/extensions/item_apply_random.txt`: `PlayerItemApplyRandom { kind: u8, value: i16, path: u8 }`, yedi
yapıya `apply_random: [_; 3]`); bu dilim sunucunun onları doldurması ve saklamasıdır.

- **Eşyada taşıma:** `Inventory`'deki ayrı harita (`random_applies`, `random_applies()` / `set_random_applies()` /
  `take_random_applies()`) kaldırıldı. Atılan efsun `PlayerItem::apply_random` içindedir; kurallar
  `item_apply_random::RandomApplies` ile çalışır, dönüşüm `item_apply_random::rolled(&item)` /
  `set_rolled(&mut item, ..)`. Atış `give_new_item`'da şablon eşyaya yazılır; `receive_item_with_random_applies`
  kalktı, eşya `receive_item` ile her şeyini (soket, efsun, atılan efsun, görünüş) götürür. Yığına katılan eşyanın
  "sade" sayılması için atılan efsunu da boş olmalı (yığılan eşya zaten atmaz). Yükseltmede taşıma
  `refine.rs` `new_item` içinde (`carry_over`); yere atılan eşya `GroundDrop::original` ile gider, `GroundItem`'daki
  ayrı alan kalktı. `equipment::worn_item_bonuses(item, proto, tables)` atılan efsunu eşyadan okur (parametre azaldı).
- **Paketler:** `inventory::item_set_packet` (ve `new_item_set_packet`) eşyanın üçlüsünü olduğu gibi yollar.
  `ItemDelDeprecated` boş eşya gibidir, sıfır kalır (doğrusu bu). Sunucu `ItemUpdate`, `EquipmentItemSet` /
  `ViewEquip` (başkasının ekipmanına bakma), `IShopData`, `SwitchbotUpdateItem` paketlerini **hiç kurmuyor**
  (bakma, nesne market listesi ve switchbot bu serviste yok; eşya değişimi her zaman `ItemSet` ile gider); bu
  yüzden doldurulacak yer yoktu. O paketler yazıldığında üçlü `item.apply_random`'dan alınır.
- **db ↔ game:** `PlayerItem` iki yönde de bütün olarak gidip gelir (`GD_ITEM_SAVE`, `DG_ITEM_LOAD`, önbellek satırı
  bütün tutar); ek kod gerekmedi.
- **db servisi:** `src/db/src/repository/item.rs` 9 kolonu (`random_apply_type0..2`, `random_apply_value0..2`,
  `random_apply_path0..2`; `attrvalue6`'dan sonra, üçlü üçlü) yazar (`ASSIGNMENTS`, `bind_item`) ve okur
  (`load_where`: `CAST(.. AS SIGNED)`, `look` 25 → 34. sütun). Kolonlar `tools/docker/mariadb/init/30_item_apply_random.sql`
  ile gelir (DB Admin'in `ALTER`'ı; dökümlerden sonra çalışır, `ADD COLUMN IF NOT EXISTS` ile tekrar zararsız).
  Eski satırlar 0 okunur = atılmamış (karar 4: düzeltilmez). `item_award` ve `ishop_data` tabloları değişmedi
  (verilecek eşyanın tarifi).
- **Davranış değişikliği (bilerek):** AR2'nin "aynı eşya yeniden yüklenince atılmamış görünür" testi
  (`a_new_item_rolls_its_random_bonuses_and_gives_them_when_worn`) artık "atıldığı gibi döner" der: kaydedilen eşya
  üçlüyü taşır, yeniden yüklenen aynısını gösterir. Neden: kalıcılık bu dilimin amacıdır; test silinmedi, beklentisi
  ve yorumu değişti.

**Canlıya geçiş (kullanıcının yapacağı, bir kez):** bugünkü MariaDB hacminde init betikleri yeniden çalışmaz. Sıra
önemli: önce `ALTER`, sonra yeni imaj; tersinde yeni db servisi eşya yüklerken "Unknown column" ile düşer.
`src/` içinden: `docker compose exec -T mariadb sh -c 'exec mariadb -uroot -p"$MARIADB_ROOT_PASSWORD"' <
../tools/docker/mariadb/init/30_item_apply_random.sql`, ardından `docker compose --profile channel-1 up -d --build`.
Wine'daki özgün client genişlemiş `ItemSet`'i okuyamaz (karar 5, kabul edildi).

**Doğrulama:** `tests/unit/game/inventory.rs` (`the_item_packet_carries_the_rolled_random_bonuses_of_the_item`: eksi
değer, yeni tipler, yol 11, kablodan geçince aynı; kural bozulunca kırmızı olduğu görüldü), `player_character.rs`
(kaydedilen eşya taşır, yeniden yüklenince aynı, yerden dönüş), `refine.rs`, `equipment.rs`; uçtan uca
`tests/inventory/random_bonuses.rs` (GM `/item` ile verilen Yılan kılıcının `GD_ITEM_SAVE`'i üçlüyü taşır, giyince
puan gelir); MariaDB (`tools/test-db.sh`) `tests/database/item_flow.rs`:
`rolled_random_bonuses_are_stored_in_their_columns_and_load_back` (8 / −15 / 1, 214 / 32767 / 2, 242 / 7 / 11; kolonlarda
ve yüklenince bütün eşya aynı; yeniden kayıt üstüne yazar), `an_item_row_without_rolls_loads_as_not_rolled` (kolonsuz
yazılmış satır atılmamış; çevresindeki kolonlar kaymadı). **Doğrulanmadı:** canlı veritabanında `ALTER` ve yeni imaj
(kullanıcının kararı; yapılmadı), gerçek client'ta görünüm (AR5, Client Geliştirici).

## F4.21a — binek kostümleri: binme ve inme (2026-12-22, commit'lenmedi)

Kaynak: `char.cpp` (`MountVnum`, `IsRiding`, `UnEquipSpecialRideUniqueItem`), `char_item.cpp` (`EquipItem`,
`UnequipItem`), `cmd_general.cpp` (`do_ride`, `do_unmount`), `char_battle.cpp` (`NEW_GET_EXP`), `cmd_emotion.cpp`.
Kod: `mounts.rs` (saf kurallar), `equipment.rs`, `player_character.rs` (`mount_vnum`, `dismount`,
`ride_carried_mount`), `commands.rs` (`/ride`, `/unmount`), `connection.rs`, `world.rs`. Testler:
`tests/unit/game/mounts.rs`, `tests/player/mounts.rs` ve değişen modüllerin birim testleri.

- **Binmek = binek kostümünü giymek** (`ENABLE_MOUNT_COSTUME_EX_SYSTEM`): `COSTUME_MOUNT` eşyası 21. giyme hücresine
  (`WEAR_COSTUME_MOUNT`) girer; `APPLY_MOUNT` değeri hayvanın mob numarasıdır (`POINT_MOUNT`). Binme durumu
  giyilenden türer (inmiş olmak eşyanın soketindedir, F4.21a-2); ölünce inmez (`DISABLE_STOP_RIDING_WHEN_DIE`).
  Tablodaki 245 bineğin hepsi bu türdür.
- **`/ride`** (özgün client'ta Ctrl+G): binekteyse iner, değilse normal envanter sayfalarındaki ilk bineğe biner; binek
  yoksa `[LS;501]`. **`/unmount`** yalnız iner. **2026-12-23'te değişti (F4.21a-2):** inince eşya çantaya dönmez.
- **Görünüm:** özgün client binek numarasını yalnız karakter yeniden eklenirken okur (`CHARACTER_UPDATE`'tekini yok
  sayar). Bu yüzden binince / inince karakterin kendisine ve görenlere `CHARACTER_ADD` + `CHAR_ADDITIONAL_INFO` +
  `CHARACTER_UPDATE` gider; binekten bineğe geçişte arada yaya görünüm yollanır.
- **Dövüş:** binekteyken güçten gelen saldırı en az 2 × güçtür. **Beceri:** binekteyken yalnız kendi atı 3. derece
  (seviye 21-30) olan beceri kullanır. At henüz taşınmadığı için bugün binekte beceri kullanılamaz.
- **Tecrübe:** 20114 ve 20120-20125 bineklerinde +%30; giyilenlerin `APPLY_MALL_EXPBONUS` toplamı da artık sayılır.
- **Retler:** duygu binekte `[LS;1043]`, eş binekteyse `[LS;1044]`; 218, 110, 103 haritalarına ışınlanma `[LS;4257]`;
  düğün kıyafeti (11901-11904) binekteyken giyilmez (`[LS;883]`; orijinalin satırı kaynakta bozuk, aynı anlamlısı
  seçildi: varsayım).
- **Düzeltilen eski hata:** görünüm paketleri tablodaki `mount_vnum`'u (karakter oluştururken seçilen binek *eşyası*)
  binilen hayvan diye yolluyordu; artık türetilen mob numarası gidiyor.

**Taşınmayanlar:** ahırdaki at (F4.21b önerisi: `/user_horse_ride|back|feed`, dayanıklılık ve sağlık, atın puanları,
137-140 becerileri, at adı, `horse.*`, `pc.mount`, inme quest olayı); süreli bineğin süresinin dolması (süre sistemi
yok); 20110-20113 için +%10 tecrübe (orijinalde yalnız benzersiz eşya hücresinden geçerli, kostüm oraya giremez);
ilk girişte seçilen binek / evcil hayvan / kostüm hediyesi (`intromount.*`; karar kullanıcının) ve onunla birlikte
`UseItem`'ın tablodaki `mount_vnum`'u değiştirmesi; `/mount_test`.

**Doğrulama:** birim testleri, 3 uçtan uca test (biri iki oyuncuyla). Canlı (Docker, test hesabı, başsız Rust client):
`/item 71124`, `/ride` ile eşya 21. hücreye geçti; yeniden girişten sonra `/ride` ile çantaya döndü, ardından duygu
gösterildi. **Doğrulanmadı:** hayvanın görünümü (Rust client bineği çizmiyor; özgün client'ta denenmedi), canlıda ikinci
oyuncu, canlıda ret mesajları ve hasar / tecrübe artışı.

## F4.21a-2 — inince binek takılı kalır ve etrafta dolaşır (2026-12-23, commit'lenmedi)

**Karar (kullanıcı, 12-23):** binekten inince eşya kostüm hücresinden çıkmaz, hayvan oyuncunun etrafında yürür. **Orijinalden bilinçli
fark:** orijinalde binek kostümü inince çantaya döner (`UnEquipSpecialRideUniqueItem`); sahibinin yanında yürüyen yalnız ahırdaki
attır (`HorseSummon`, `StateHorse`). Bu dilimde yalnız mesafeler o attan alındı, yürüyüş biçimi evcil hayvanla ortaktı; at gibi yürümesi
F4.21a-3'te geldi.

Kod: `mounts.rs` (`dismount`, `ride_mount`, `walking_mount_vnum`), `companions.rs` (takip ve gezinme kuralları),
`population.rs` (`summon_companion`, `lead_companions`), `non_player.rs` (`look_after_owner`), `connection.rs` (`settle_walking_mount`). Testler:
`tests/unit/game/{companions,population,player_character}.rs`, `tests/player/mounts.rs`.

- **İnme / binme:** `/ride` ya da `/unmount` ile inince eşya 21. hücrede kalır, soket 2 = 1 olur ve kaydedilir. `/ride` önce yanda
  yürüyen bineğe, o yoksa çantadaki ilk bineğe biner. İnmek için çantada yer gerekmez.
- **Çıkışta, girişte ve ışınlanmada** durum korunur: inmiş giren inmiş gelir, hayvan da onunla gelir.
- **Eşya hücreden çıkınca** soket sıfırlanır ve hayvan gider. Başka binek takılırsa ona hemen binilir.
- **Efsunlar yalnız binekteyken sayılır** (hız, canavara karşı güç, tecrübe ...); inince eskisi gibi düşer. **Varsayım**, karar
  kullanıcının: takılıyken yayayken de sayılsın mı.
- **Dolaşma** (`StateHorse`; takibin bugünkü hâli F4.21a-3'te): sahibine 4 m'den uzaksa peşinden gider, 1,5-3 m kala durur.
  Yakındayken 5-12 saniyede bir 2-4 m gezinir. Sahibi ölünce yanında bekler. NPC sayılır, vurulmaz.
- **İnince yönü** (düzeltme, 2026-12-24, kullanıcı isteği): hayvan, binicisinin baktığı yöne bakarak belirir
  (`CompanionOwner::facing_degrees`). Önceden çevredeki rastgele noktadan sahibine dönüyordu, yani her inişte başka yöne bakıyordu.
  İlk gezintisine de 5-12 saniye sonra çıkar (`first_stroll_pause_ms`); yoksa yarım saniye sonra başka yöne dönüyordu. **Orijinalden
  bilinçli fark:** at sahibinin tersine bakar (`HorseSummon`: `GetRotation() + 180`) ve hemen gezinir. Evcil hayvan eskisi gibi sahibine bakar.
- **Attan farklar:** 45 m'den uzaksa sahibinin yanında yeniden belirir (atta böyle bir kural yoktu); sunucuda hareket verisi
  olmayan 47 binek (137'den) 300 yerine 741 hızla koşar, yoksa yaya sahibinin (450) gerisinde kalırdı; gezinirken zeminin yürünebilir
  olduğuna bakılmaz (sunucuda bu veri okunmuyor, canavarlar da bakmıyor).

## F4.21a-3 — yanda yürüyen binek askeri at gibi yürür (2026-12-24, commit'lenmedi)

**Karar (kullanıcı, 12-24):** yürüyüş evcil hayvandan değil askeri attan alınsın. Kaynak: `char_state.cpp` (`StateHorse`, `StateMove`),
`char.cpp` (`CHARACTER::Follow`, `IsChangeAttackPosition`, `Goto`). Kod: `companions.rs` (`meeting_point`, `changes_side`, `place_beside`),
`non_player.rs` (`look_after_owner`), `population.rs` (`lead_mount`, `lead_pet`), `world.rs` (`PlayerSnapshot::{walk, current_position,
heading}`), `mob_ai.rs` (`WalkPath`). Evcil hayvanın kuralları ve test değerleri değişmedi; iki hayvanın yolu artık ayrı fonksiyonlarda.

- **Yoldayken bakmaz:** hedefine varır, 1, 2 ya da 3 saniye dinlenir, sonra yeniden bakar (gezinti de böyle). Varış, özgündeki gibi durum
  vuruşuyla fark edilir (takipte 0,5 sn, gezintide 0,16 sn).
- **Sahibinin gideceği yere koşar:** sahibi yürüyorsa yönü ve hızıyla buluşma noktası hesaplanır; yol, şimdiki uzaklıktan uzun olmaz.
  Sahibi duruyorsa ya da hayvandan hızlı uzaklaşıyorsa olduğu yere gider. Sahibin yeri artık adımın sonu değil o anki yeridir; hızı son
  adımının uzunluğu ve süresidir (özgün kendi hareket verisinden hesaplar).
- **Koşma / yürüme:** yalnız 7 m'den **uzaksa** koşuya geçer; 4-7 m arasında kipi neyse öyle gider. Yürümeye yalnız gezinti geçirir,
  ilk kip koşudur.
- **Durduğu yan değişir:** sahibine 5 m'den yakınsa geldiği yönün çevresinde (iki kez ±90°), uzaksa herhangi bir yanda durur. Yanı,
  menzil + 1 m'den uzaktayken 1 saniyede, yakındayken 10 saniyede bir değiştirebilir; pratikte her takipte değiştirir. Boss ve üstü
  rütbe düz gelir (137 binekten 2'si).

**Attan farklar** (F4.21a-2'dekiler sürer): 45 m'de yeniden belirme yoldayken de denetlenir; doğduğu yerden 80 m uzaklaşınca geri dönme
(`ENABLE_AGGR_MOB_AWAY_FIX`) binek için alınmadı; seçilen yanın yürünebilir olduğuna bakılmaz (özgün en çok 15 kez yeniden dener, sunucu
bu veriyi okumuyor), hayvan bazen duvarın ya da suyun içinde durabilir.

**Karar bekliyor (yürüme hızı):** özgün `GetMoveMotionSpeed` yürüme hareketini yalnız oyuncuda seçer; at ve evcil hayvan yürürken de yolun
süresi koşu hızından hesaplanır. Bizde yürüyen hayvanın süresi yürüme hızındandır (F4.25'ten beri; karar kaydı yok, değiştirilmedi). Öneri:
böyle kalsın. Rust client yolu paketteki sürede oynatır; koşu süresi verilirse hayvan yürüme hareketiyle 2,5 kat hızlı kayar.

**Test:** `tests/unit/game/{companions,population,world}.rs`, `tests/player/mounts.rs`. 18 kural bilerek bozuldu, hepsi yakalandı.
`a_mount_runs_after_its_owner_also_in_the_middle_of_a_stroll` özgünle çelişiyordu (at gezintisini yarıda bırakmaz); yerine
`a_mount_finishes_its_stroll_and_rests_before_it_runs_after_its_owner` geldi.
**Doğrulama:** clippy sıfır uyarı, `cargo test --workspace` 2287 geçti / 0 kaldı / 61 atlandı. Canlıda (`channel-1`, test hesabı, geçici bot,
32003) paket kaydı: yolda sapma yok, varıştan 1-3 saniye sonra yeni yol, 23 m gerideyken koşuya geçiş, her seferinde başka yan. Başsız Rust
client ile binme, inme, 5 saniye koşu, durma: hayvan sahibinin yanına geldi. **Doğrulanmadı:** gerçek pencerede akıcılık, ikinci oyuncunun
gözünden, haritalar arası ışınlanma, özgün (Wine) client.

## Düzeltmeler — 2026-12-18 (kullanıcı geri bildirimi)

- **Yeni eşyaların soketleri** (`inventory::new_item`, orijinal `CreateItem` → `AlterToSocketItem`): yeni yaratılan
  her eşya, tablosundaki `gain_socket_pct` sayısı kadar (adına rağmen bir sayı; en çok 6) boş soketle doğar. Önceden
  bütün yeni eşyalar soketsiz doğuyordu, bu yüzden silahlara taş takılamıyordu ("[LS;431]", boş yer yok). Yeni eşya
  yaratan yollar: GM `/item`, seviye hediyesi, dükkân, quest `pc.give_item2`, canavar düşürmesinin yerden alınması,
  yükseltmenin yeni seviyesi (`refine::carried_sockets` artık yeni eşyanın soketlerinin üstüne yazar). Oyuncunun
  attığı ve geri aldığı eşya kendi soketleriyle gelir. **Düzeltmeden önce yaratılmış eşyalar soketsiz kalır**
  (veritabanında; yeniden yaratılmaları gerekir). Testler: `tests/unit/game/inventory.rs`, `tests/inventory/stones.rs`.
  **Tek seferlik onarım (kullanıcı kararı, 2026-12-18):** eski eşyalara eksik boş soketler veritabanında açıldı.
  Kapsam: `item_proto` tablosunda `SOCKET` sayısı olan silah ve zırhlar (`ITEM_WEAPON`, `ITEM_ARMOR`; kostüm hariç);
  yalnız ilk `SOCKET` soketten değeri 0 olanlar 1 (boş soket) yapıldı, takılı taşlara ve kırık parçalara (28960)
  dokunulmadı. 4 karakterde 55 eşya değişti, başka satır değişmedi. Sıra: oyunda kimse yokken çekirdekler ve db servisi
  durduruldu (db servisi kapanırken önbelleği yazar), güncelleme tek işlemde yapıldı, yığın geri kaldırıldı. Önceki
  hâl `srv1_player.item_backup_20261218_sockets` tablosunda duruyor (geri dönüş gerekmezse silinebilir).
- **Sohbette Türkçe harfler** (`chat.rs`): sunucu oyuncunun yazdığını UTF-8 sanıp çözüyordu; özgün client'ın
  windows-1254 harfleri (ş, ğ, ı, ...) herkese "?" olarak gidiyordu. Artık konuşma, konuşanın adı ve yerden alınan
  eşyanın adı (`[LS;444;ad]`) orijinaldeki gibi bayt olarak iletilir (`chat_packet_bytes`, `speech_line`). Quest'in
  `chat` / `notice` fonksiyonlarındaki aynı dönüşüm kaldı ama bugünkü quest verisinde ASCII dışı bayt yok.

## F4.22 — hasar hesabı ve etkisiz efsunlar özgüne uyduruldu (2026-12-22, commit'lenmedi)

Kullanıcı kararı (2026-12-22): "Orijinale uygun olsun". Özgün: `battle.cpp` (`CalcMeleeDamage`, `NormalAttackAffect`,
`CalcDamBonus`), `char_battle.cpp` (`CHARACTER::Damage`), `char_skill.cpp` (`FuncSplashDamage`).

**2026-12-27'de değişti (F4.28):** element kuralı, sınıf saldırısı ve beceri kritiği artık Owsap'taki gibidir; aşağıdaki diğer kurallar geçerlidir.

**Düz vuruşun sırası** (`combat::plain_hit`, sonuç `HitOutcome`):

1. saldırı, bonuslarıyla (ırk, canavar, taş, element); savunma düşer; 3'ün altı 1-5 olur;
2. sersemletme atılır (blok onu engellemez); kurbanın silah / ok / büyü direnci düşer;
3. blok (yalnız yakın dövüş) ya da kaçınma (yalnız ok): hasar 0, kendi bayrağı;
4. yansıtma; **kritik kalanı ikiye katlar; delici savunmayı geri ekler** (eklenen savunma katlanmaz);
5. çalma (on vuruşta bir), vuruşta geri kazanım (%80); en son ortalama zarar bonusu ve direnci (en çok %99).

**Beceri** (`skill_casting::attack_skill_hit`, `combat::skill_hit`): `atk` savunmasız hesaplanır (F4.17c). Yakın dövüş becerisi
silah direncine ve çıplak savunmaya, ok becerisi ok direncine, büyü büyü direncine (direnç kırma düşülür) takılır; rüzgâr /
elektrik / ateş becerileri canavarın element direncine de. Kritik ve delici yüzdesi küçülür (`x >= 10`: `5 + (x - 10) / 4`,
değilse `x / 2`), sonra `RESIST_CRITICAL / PENETRATE` düşer. Hasar türü olmayan beceride kritik yoktur.

**Client'a giden:** `GC_DAMAGE_INFO` bayrağı (`hyunasf_protocol::battle_codes`: normal 1, kaçınma 4, blok 8, delici 16,
kritik 32) ve kurbanı gören herkese `GC_SPECIAL_EFFECT` (`SE_CRITICAL` 5, `SE_PENETRATE` 6). Çalınan ve geri kazanılan puan
için `GC_CREATE_FLY` gider.

**Canavarın dirençleri** `mob_proto`'dan gelir (`NonPlayer::defender_profile`); pençe hançer sayılır, eksi direnç hasarı artırır.
Örnek (hançer): 2493 %25, 2091 %35, 2191 / 101 / 114 %0.

| Efsun | Durum |
|---|---|
| `STUN_PCT` 13 | Canavar 4 saniye durur, `AFF_STUN` görünür; bağışık canavar (`IMMUNE_STUN`) etkilenmez |
| `STEAL_HP` 23, `STEAL_SP` 24 | On vuruşta bir, hasarın yüzdesi; kurbanın canından fazlası çalınmaz |
| `MANA_BURN_PCT` 25 | Puanı sayılır; canavarın manası olmadığı için yalnız oyuncuya karşı işler (dövüş yok) |
| `RESIST_SWORD` ... `RESIST_FAN` 29-33, pençe | Hesapta; canavarın elinde silah olmadığından özgündeki gibi yalnız oyuncuya karşı işler |
| `RESIST_BOW`, `RESIST_MAGIC` 37 | Ok atan / büyü yapan canavarlara karşı işler |
| `ITEM_DROP_BONUS` 45 | Puanı sayılır ama özgünde de hiçbir yerde kullanılmaz: etkisiz |
| `IMMUNE_STUN` 48, `ANTI_CRITICAL / PENETRATE` | Hesapta; bugün oyuncuyu sersemleten ya da kritik vuran canavar yok (aşağıda) |
| `REFLECT_MELEE` | Alınan yakın dövüş hasarının yüzdesi canavara döner (öldürebilir) |
| `KILL_HP / SP_RECOVER` | On öldürmede bir, azaminin yüzdesi |
| `ENCHANT_*` (element gücü), element dirençleri, `RESIST_HUMAN`, büyü saldırısı yüzdeleri, büyü direnci kırma | Hesapta |

**Özgünden bilinçli farklar:** beceri hasarı 0'ın altına inmez (özgünde savunması yüksek kurbanı iyileştiriyordu);
`MALL_DEFBONUS` F4.17a'da onaylandığı gibi savunmayı artırır (özgünde hasardan düşer); `SPECIAL` savaş türündeki
canavarlar yakın dövüş vurur (özgünde düz vuruşları yok); hasar sayısı görüş alanındaki herkese gider.

**Taşınmayanlar:**

- canavarların kendi kritik / delici / sersemletme / zehir / yavaşlatma şansları (`mob_proto` `ENCHANT_*`; kritik 959, delici
  1259, sersemletme 516 canavarda var): oyunu zorlaştırır, karar kullanıcının;
- oyuncunun sersemlemesi; mana kalkanı (oyuncunun canavara verdiği zehir, kanama ve yavaşlatma F4.23a ile geldi);
- `EXP_DOUBLE_BONUS`, `GOLD_DOUBLE_BONUS`, `POTION_BONUS`, `MALL_ITEMBONUS / GOLDBONUS`, sınıf bonusları ve dirençleri,
  `ATTBONUS_CZ`, `DAMAGE_SP_RECOVER`, `REFLECT_CURSE`, `SKILL_RESIST_PENETRATE`, `FLAG_IGNORE_TARGET_RATING` (beceri 62).

**Test:** `tests/unit/game/{combat,skill_casting,population,non_player,equipment,player_character}.rs` (beklenen değerler özgün
formülden elle hesaplandı), `tests/in-game/combat.rs` (iki oyuncu: izleyen, bayrağı ve iki efekti görür).
**Doğrulama:** clippy sıfır uyarı, `cargo test --workspace` 2028 geçti / 0 kaldı / 61 atlandı. Canlıda (`channel-1` yeniden kuruldu)
test hesabı kaplanlara vururken client `EFFECT_CRITICAL` x1, `EFFECT_DAMAGE_CRITICAL` x1, `EFFECT_PENETRATE` x8 çizdi.
**Doğrulanmadı:** canlıda çalma, sersemletme, yansıtma, dirençli canavara vuruş ve beceri kritiği; gerçek pencere.

## F4.23a — durum etkileri: zehir, kanama, yanma, yavaşlatma, sersemletme (2026-12-23, commit'lenmedi)

Kaynak: `char_resist.cpp` (`AttackedByPoison / Bleeding / Fire` ve olayları), `battle.h` (`AttackAffect`,
`SkillAttackAffect`), `battle.cpp` (`NormalAttackAffect`), `char_skill.cpp` (`FuncSplashDamage`). Kod: `ailments.rs` (saf:
zarlar ve canavarın üstünde süren etkiler), `combat.rs`, `skill_casting.rs`, `non_player.rs`, `population.rs`
(`hurt_by_ailment`), efsun eşlemeleri `equipment.rs` / `point_types.rs`. **Kapsam: oyuncu canavara verir.** Oyuncuya veren bir şey yok.

| Etki | Düz vuruş (efsun) | Beceri (bayrağı) | Ne yapar |
|---|---|---|---|
| Zehir | `POISON_PCT` 12, yüzde | 33, 35, 36 (`ATTACK_POISON`), yüzde | 3 saniyede bir, 10 kez; öldürmez, 1 can bırakır; bulut 31 sn |
| Kanama | `BLEEDING_PCT` 93, yüzde | 170 (`ATTACK_BLEEDING`), yüzde | Zehir gibi, ama öldürebilir; sayı zehir renginde |
| Yanma | yok | 92, 93 (`ATTACK_FIRE_CONT`): ikinci puan formülü hasar, ikinci süre formülü şans | 3 saniyede bir, 5 kez; öldürebilir; alev 16 sn |
| Yavaşlatma | `SLOW_PCT` 14, yüzde | 80 (`ATTACK_SLOW`), binde | Yürüme hızı 30 düşer; düz vuruşta 20 sn |
| Sersemletme | `STUN_PCT` 13 (F4.22) | 18, 107, 171 (`ATTACK_STUN`), binde | Düz vuruşta 4 sn, beceride formülün süresi |

- **Zehir ve kanama hasarı** azami canın bindesi, canavarın rütbesine göre 80 / 50 / 40 / 30 / 25 / 1; `mob_proto` `RESIST_POISON`
  bu sayıdan **düşer** (80 ve üstü tam koruma). İlk acı hemen gelir.
- Bir canavar ömründe bir kez zehirlenir ya da kanar; biri diğerini de engeller. Saldırandan yüksek seviyede tutma şansı
  düşer: 1-8 seviye farkta %90 / 80 / 70 / 50 / 30 / 10 / 5 / 0.
- Bloklanan vuruş da etki verir; öldüren vuruş vermez. Beceride yalnız ilk bayrak sayılır (sersemletme, yavaşlatma, yanma, zehir,
  kanama sırasıyla). Bağışıklık: `IMMUNE_STUN`, `IMMUNE_SLOW`; `IMMUNE_POISON` özgünde de okunmaz.
- Hasar etkiyi verenindir: tecrübe ve düşürme payına girer, öldürürse öldürme onundur. Veren oyundan çıktıysa etki sürer ama sayı
  görünmez, pay yazılmaz.
- Canavarı **seçmiş** olan oyuncuların can çubuğu her acıda güncellenir (`Population::select`; özgün `BroadcastTargetPacket`).
- `POISON_REDUCE` 41, `BLEEDING_REDUCE` 92, `IMMUNE_SLOW` 49 puanları sayılır ve gösterilir; oyuncuya etki veren bir şey olmadığı için
  bugün karşılıkları yok.

**Özgünden bilinçli fark:** etki hasarının sayısını görüş alanındaki herkes görür (F4.22'deki gibi; özgünde yalnız hedefi seçmiş saldıran).

**Taşınmayanlar:** canavarların kendi etki şansları (karar kullanıcının, F4.22) ve oyuncunun bu etkilere yakalanması; 66'nın iyi
etkileri silmesi (canavarda iyi etki yok); `CRUSH` itmesi; eşya kutusundan çıkan zehir / yavaşlatma; `/poison`, `/slow`, `/stun` GM komutları.

**Test:** `tests/unit/game/{ailments,combat,skill_casting,non_player,population,equipment,player_character}.rs`,
`tests/in-game/combat.rs` (iki oyuncu: izleyen, zehir işaretini ve sayısını görür).
**Doğrulama:** clippy sıfır uyarı, `cargo test --workspace` 2079 geçti / 0 kaldı / 61 atlandı. Canlıda (`channel-1` yeniden kuruldu) efsunlu
kılıçla: 2602'ye zehir üç saniyede bir on kez 88 vurdu (2940 canın binde 30'u), işaret 31 saniyede kalktı; 101 yavaşladı, hızı 100'den 70'e indi.
**Doğrulanmadı:** canlıda kanama, yanma, beceriyle verilen etkiler, etkinin öldürmesi, özgün (Wine) client.

## F4.23b — ok hasarı ve ok becerileri (2026-12-23, commit'lenmedi)

Kaynak: `char_battle.cpp` (`CFuncShoot`, `GetArrowAndBow`, `UseArrow`), `battle.cpp` (`CalcArrowDamage`), `char_skill.cpp`
(`FuncSplashDamage`), `input_main.cpp` (`Attack`). Kod: `combat.rs` (`Archer`, `arrow_damage`, `arrow_hit`), `skill_casting.rs`
(`Fighter`, `hits_only_by_shot`), `player_character.rs` (`archer_profile`, `plain_shot_cost`), `equipment.rs` (`real_time_is_over`),
`connection.rs` (`on_shoot`, `shoot_arrow_at`).

- **Kim atar:** düz oku (`CG_SHOOT` tür 0) yalnız ninja atar. Elde yay, ok yuvasında ok ya da süresi bitmemiş sadak gerekir; yoksa
  atış sessizce düşer. Tür 1 (canavarın büyü topu) oyuncuya kapalı.
- **Bedel:** hançer grubundaki ninja ok başına 5 SP öder (yetmezse atış yok); yay grubu ve grupsuz ninja ödemez.
- **Ok harcanmaz:** özgünde sayacı düşüren satırlar yorumda. Korundu.
- **Hasar:** yayın zarı iki kat + okun `value3`'ü; sonrası düz vuruş gibi (isabet, yükseltme, yüzde efsunları, ırk / element). Savunmayı
  geçemeyen ok 0 vurur, 1-5'lik çizik yoktur.
- **Mesafe:** 5 metreye kadar tam, sonra metre başına %5 düşer (25 metrede 0). `BOW_DISTANCE` efsunu tam hasar mesafesini metre olarak
  uzatır. Sadaktan çıkan ok güç kaybetmez.
- **Kurban:** ok direnci düşer, kaçınabilir; bloklayamaz, yansıtamaz. Zehir / sersemletme gibi vuruş efsunları okta da işler
  (kaçınılsa bile).
- **Beceriler** 46, 47, 48, 50: `atk` okun savunmasız hasarıdır; alan becerisinde her kurbanın kendi mesafesi sayılır. Yay ve ok yoksa
  vurmaz. Yalnız atışla vururlar; `CG_ATTACK` ile bildirilen vuruş reddedilir. 51 özgündeki gibi `CG_ATTACK` ile bildirilir, `atk`'sı yine
  oktur. 50 ve 51 zehirler.

**Özgünden bilinçli farklar:**

- Düz atışın menzili var: 25 metre + `BOW_DISTANCE`. Özgün sunucuda sınır yoktu: çok uzaktan ok 0 vurur ama yine zehirlerdi, sadak ise
  client kimi söylerse her mesafeden tam vururdu.
- Bitiş anı yazılmamış sadak (soket 0 = 0) süresiz sayılır. Özgün, saati eşya oluşurken kurar; bizde süreli eşyaların saati henüz yok.
- Ok, kurbanın **kendi** `DEF_BONUS` yüzdesine takılır (yakın dövüş gibi). Özgün yanlışlıkla okçununkini kullanıyordu: savunma efsunu takan
  okçu daha az vuruyordu. Karar (kullanıcı, 2026-12-23): düzeltildi.

**Taşınmayanlar:** 140 (atlı ok; at sistemiyle), `CRUSH` itmesi (50, 51), yürürken atılan okun 0 vurması, saldırı hızı denetimi (yakın
dövüşte de yok), oyuncuya ok atma. Rust client düz ok atmıyor (`docs/client/game.md`, "yay / ok").

**Test:** `tests/unit/game/{combat,skill_casting,player_character,equipment}.rs`, `tests/in-game/archery.rs` (izleyenin gördüğü sayı,
SP, menzil, beceri). Sahte db servisine iki ninja eklendi: `archer`, `cutthroat` (`tests/common`).
**Doğrulama:** clippy sıfır uyarı, `cargo test --workspace` 2097 geçti / 0 kaldı / 61 atlandı. Canlıda (`channel-1` yeniden kuruldu)
1. seviye ninja 2000 yayı ve 8000 okuyla köpeklere attı: 5 metre içinde 12-39, 17 metrede 6-10, 23 metrede 3, 27 metrede vuruş yok.
**Doğrulanmadı:** canlıda ok becerileri, SP bedeli, sadak; özgün (Wine) client.

## F4.24 — ejderha taşı ve simya (2026-12-23, commit'lenmedi)

Kaynak: `DragonSoul.cpp`, `dragon_soul_table.cpp`, `char_dragonsoul.cpp`, `item.cpp` (süre ve efsun), `char_item.cpp` (taşıma,
`UseItemEx`, `CanHandleItem`), `input_main.cpp` (paket 205), `questlua_dragonsoul.cpp`. Client tarafı: `docs/client/ui.md` "Ejderha taşı ve
arındırma" (U9).

| Kod | İş |
|---|---|
| `dragon_soul.rs` | Saf kurallar: vnum, kutu ve takma hücresi, efsunlar, süre, arındırma, 205 / 209 paketleri |
| `dragon_soul_table.rs`, `apply_names.rs` | `dragon_soul_table.txt` okuyucusu; dosya bozuksa kanal çekirdeği açılmaz |
| `dragon_soul_actions.rs` | Karakterin taşlarla yaptıkları: takma, deste, süre, çıkarıcı, şarj, arındırma |
| `connection.rs` | Paket 205, pencere açıkken eşya engelleri, 540-542 etkilerinin db kaydı |
| `quest/api/dragon_soul.rs` | `ds.is_qualified`, `ds.open_refine_window`, `ds.give_qualification` |

**Envanter.** Yeni taş nereden gelirse gelsin (GM, dükkân, düşme, görev) efsunlarını ve tam süresini alır, pencere 5'teki kendi kutusuna
girer. Eskiden normal envanterde kalmış taş girişte kutusuna taşınır. Takma hücresi `EQUIPMENT` 32-43 (client'ta 1112-1123). Çıkarırken
hedef uygun değilse kutuda ilk boş yer bulunur, yer yoksa `[LS;1130]`.

**Desteler.** `/dragon_soul activate <0|1>` ve `deactivate`. Yalnız çalışan destedeki, süresi olan taşların efsunları sayılır. Süre yalnız
çalışırken düşer, dakikada bir ve bitince yazılır; biten taş kaybolmaz, durur. Çalışan taş kalmazsa deste kapanır. Çalışan deste
(etki 541 / 542) ve ehliyet (540) `GD_ADD_AFFECT` / `GD_REMOVE_AFFECT` ile saklanır, girişte yeniden başlar. Öbür etkiler
F4.26'dan beri aynı yoldan saklanır.

**Arındırma.** Sınıf ve saflık: iki eş taş, sonuç tablodaki ağırlıklarla; çıkan taş yenidir (efsun ve süre baştan). Seviye: bir taş + bir
malzeme; başarısızlıkta bir seviye düşer, +0 yok olur; efsun türleri kalır, değerleri tablodan yeniden hesaplanır. Süre her durumda tama
döner (özgün). Çıkan taşın paketi yanıttan önce gider. Pencere açıkken taşıma, atma ve yok etme `[LS;1069]` ile, kullanma, NPC'ye verme,
yükseltme, alış ve satış sessizce reddedilir.

**Taşa eşya.** 100100 / 100101 takılı taşı çıkarır (her zaman başarılı), 100200 taşı ejderha kalbine çevirir, 100000-100002 süre doldurur,
71097 ek efsunları yeniden çeker.

**Özgünden bilinçli farklar:**

- Her arındırma isteği yanıt alır. Özgün, pencere kapalıyken, takılı taşta ve boş seviye isteğinde yanıtsız bırakıyordu; client'ın
  otomatik geliştirmesi 5 saniye bekliyordu.
- Saflık arındırmasında ilk yerdeki takılı taş da reddedilir (özgün yalnız ikinciden sonrasına bakıyordu).
- Ağırlığı sıfır olan sonuç hiç çekilmez (özgünde zar tam 0 gelirse çekilebiliyordu).
- Yerelleştirilmemiş Korece / İspanyolca metinlerin yerine client'taki satırlar (**varsayım**): `[LS;397]`, `[LS;1420]`, `[LS;1404]`,
  `[LS;1066]`, `[LS;1093;saniye]`.

**Sayılmayan efsunlar:** sınıfa karşı saldırı ve direnç (`ATT_BONUS_TO_WARRIOR` ...,
`RESIST_WARRIOR` ...; PvP yok). Taşta görünürler, etkileri yoktur.

**Ehliyet:** taş kullanmak için istenmez (özgündeki gibi; karar kullanıcı, 2026-12-23).

**Taşınmayanlar:** `DragonSoulExtTables` (özgün zarı atıp sonucu yok sayıyor); 51501-51999 kutuları (kutu sistemi yok); ejderha kalbinin
bir günlük ömrü (gerçek zamanlı eşya saatleri sunucuda hiç yok); ticaret, depo ve küp engelleri (o sistemler yok). Bu işten önce `/item`
ile yapılmış taşlar efsunsuz ve süresizdir, yeniden yapılmalıdır.

**Test:** `tests/unit/game/{apply_names,dragon_soul_table,dragon_soul,dragon_soul_actions}.rs`, `tests/in-game/dragon_soul.rs` (Rust client
ağ katmanı: takma, deste ve yeniden giriş, sağ tıkla çıkarma, gerçek 20001 görevi ve üç arındırma). Sahte db servisi artık etkileri ve boş
görev listesini de yolluyor.
**Doğrulama:** clippy sıfır uyarı, `cargo test --workspace` 2204 geçti / 0 kaldı / 61 atlandı; beş kural bozulunca ilgili test kırmızıya
döndü. Canlıda (`channel-1` yeniden kuruldu, geçici bot): takma, deste, simyacıyla konuşma, sınıf / saflık / seviye arındırması, taştan
kalp çıkarma, bir dakikada 60 saniye düşme, çıkarma. db servisi yeniden başlatıldıktan sonra taşlar, takılı taş (`EQUIPMENT` 32) ve deste
SQL'den geri geldi. Başsız Rust client'ta taş penceresi takılı taşı ve etkin desteyi gösterdi.
**Doğrulanmadı:** canlıda süre doldurma, çıkarıcı ve 71097 (birim testinde), süresi biten taş, simyacı dükkânı, client penceresinden
fareyle arındırma, özgün (Wine) client.

## F4.26 — etkilerin kaydı, SP bedeli ve ölüm (2026-12-24)

Kaynak: `char_affect.cpp` (`ProcessAffect`, `SaveAffect`, `LoadAffect`, `ClearAffect`). Kod: `affects.rs` (kurallar), `player_character.rs`
(`resume_affects`, `end_affects_of_the_dead`), `connection.rs` (`store_affects`, `store_running_affects`). Testler:
`tests/unit/game/affects.rs`, `tests/unit/game/player_character.rs`, `tests/player/effects.rs`.

- **Kayıt:** başlayan etki `GD_ADD_AFFECT`, biten `GD_REMOVE_AFFECT` ile o an db'ye gider (`AffectList` ne başladığını ve bittiğini sırasıyla
  yazar, bağlantı yollar). Oyundan çıkarken, ışınlanırken ve karakter seçimine dönerken çalışanlar kalan süreleriyle yeniden yazılır.
  Karakter oyunda değilken süre işlemez.
- **Girişte:** etkiler kalan süreleriyle döner, client listesi ve görünüm güncellenir. Can kaydedilen değerdir, buff'ın azami canı geri
  gelince kırpılmaz. Eşyası kalmamış özüt ve 78 (Muyeong) dönmez, satırı silinir (özgün satırı bırakır).
- **Işınlanma:** client eski bağlantı bitmeden dönmüş olabilir; eski bağlantı etkileri ışınlanırken bir kez yazar, sonra yazmaz.
- **Saklanmayanlar** (`IS_NO_SAVE_AFFECT`): 215, 222, 335, 336, 500-509, 533, 704, 812.
- **SP bedeli:** `szDurationSPCostPoly` > 0 olan beceriler (63, 79, 174) saniyede bir SP alır; yetmezse etki biter, eksik kalan alınmaz. Sıra
  listenin sırasıdır.
- **Ölüm:** buff'lar ve quest bonusları biter; 500-599 (iksir, özüt, deste), 223, 314-333, 705, 708 ve 814 sürer. Özgün ölüm anında siler, biz en
  geç bir saniye sonra (etki vuruşunda).

**Korunan tuhaflık:** iki bonuslu becerinin (63) SP bedeli yalnız ilk etkisindedir; SP bitince ikinci bonus süresi dolana kadar sürer.

**Taşınmayanlar:** sohbet engelinin (223) kendisi, lonca becerilerinin savaş şartı, saç etkisi (514), premium süreleri.

**Doğrulama:** clippy sıfır uyarı; `cargo test --workspace` 2310 geçti / 0 kaldı / 61 atlandı (yalnız `hyunasf-tools` belge testi derlenmedi: Tool
Developer'ın o sırada yarım olan `management` modülleri). Dokuz kural bilerek bozuldu, dokuzu da yakalandı. Canlıda (test hesabı, sura, geçici bot): 63 saniyede 13 SP aldı,
SP bitince kapandı; 63 ve hız iksiri yeniden girişte kalan süreyle döndü, elle kaldırılınca dönmedi. **Doğrulanmadı:** canlıda
ölüm, özüt ve ışınlanma (testte var); gerçek pencere; özgün (Wine) client.

## F4.25 — evcil hayvan ve kış kostüm setleri (2026-12-23, commit'lenmedi)

Kaynak: `PetSystem.cpp`, `char.cpp` (`SummonPetFromItem`, `EnterPet`). Kod: `pets.rs` (kurallar ve karakterin hayvan eşyası),
`population.rs` (`summon_pet`, `lead_pets`, `dismiss_pet`), `non_player.rs` (`Companion`, yürüyüş), `connection.rs` (`use_pet_item`,
`call_pet`, `resume_pet`). Testler: `tests/unit/game/pets.rs`, `tests/unit/game/population.rs`, `tests/player/pets.rs`.
Takip kuralları 2026-12-23'te `companions.rs`'e ayrıldı (`summon_companion`, `lead_companions`, `SummonedCompanion`); binek 2026-12-24'te kendi yürüyüşünü aldı (F4.21a-3).

- **Çağırma:** `ITEM_PET` / `PET_PAY` eşyasına çift tıklayınca değer 0'daki mob sahibinin en çok 1 m yanında belirir. Bir hayvan
  dışarıdayken hangi hayvan eşyası kullanılırsa kullanılsın hayvan gider; yenisi bir sonraki kullanımda gelir (özgündeki gibi).
- **Eşya:** hayvan dışarıdayken soket 2 = 1'dir ve eşyanın efsunları sahibine sayılır. 34004 ve 34009 özgünde yalnız zindanda
  efsun verir; zindan henüz olmadığı için şimdilik vermez.
- **Takip:** 3 m'den uzaksa yürür, 9 m'den uzaksa koşar, 2 m kala durur; 45 m'den uzaksa ya da harita farklıysa sahibinin yanında
  yeniden belirir. Yürüme ve koşma hızı mob'un hareket verisinden gelir (`MobMotion::walk_speed`).
- **Yürüme modu (`GC_WALK_MODE`):** mod değişince görenlere, hayvan yürüme modundayken de görünüş paketinin sonunda
  (`NonPlayer::appearance_packets`) onu yeni gören herkese gider: sonradan gelen oyuncu ve yeniden belirme aynı yoldan. Client yeni
  varlığı koşar saydığı için koşma modu ayrıca yollanmaz. Yeniden belirme modu sıfırlamaz. Özgün (`CHARACTER::EncodeInsertPacket`)
  modu yalnız varlık yoldayken yollar; bizde duran hayvan için de gider, yoksa sonraki yürüyüşü koşar görünürdü.
- **Gitme:** sahip ölünce soket 0 olur ve hayvan gider; eşya elden çıkınca da gider. Çıkışta ve ışınlanmada soket 1 kalır, hayvan
  girişte geri gelir. Hayvanın ömrü `SummonedCompanion` tutamağına bağlıdır: bağlantı nasıl biterse bitsin dünyada sahipsiz hayvan kalmaz.
- **Vurulmaz:** tablodaki türü ne olursa olsun NPC sayılır.

**Özgünden farklar:** yeniden belirme sahibin arkasında değil, hayvanın geldiği yöndedir (dünya oyuncunun baktığı yönü bilmiyor).
Özgün 250 ms'lik vuruşta 400 ms geçince bakar, biz 500 ms'de bir bakarız.

**Taşınmayanlar:** büyüyen hayvan (`growth_petsystem.cpp`), hayvan eşyasının görünüm değişimi, `pet.*` quest fonksiyonları.

### Kış setleri (veri)

Üç tema: Kutup Işığı, Kristal Melek, Altın Yılbaşı. 33 eşya, 3 binek, 3 hayvan.

| | Kutup Işığı | Kristal Melek | Altın Yılbaşı |
|---|---|---|---|
| Kostüm / saç | 57571 / 57573 | 57586 / 57588 | 57601 / 57603 |
| Silah: kılıç, bıçak, hançer, yay, çan, yelpaze | 57575-57580 | 57590-57595 | 57605-57610 |
| Kanat | 86091 | 86101 | 86111 |
| Hayvan (mob) | 57582 (34437) | 57597 (34438) | 57612 (34439) |
| Binek (mob) | 57583 (20600) | 57598 (20601) | 57613 (20602) |

- **Sunucu:** satırlar `data/server/proto/*`, hareket verisi `data/server/game/monster/ivan_ch2026_*`.
- **Client:** paketler `hyunasf_costumes` (model, doku, simge) ve `hyunasf_costume_tables` (değişen 13 tablo). `Index`'teki yerleri bilerek
  seçildi (5. ve 20. sıra): aynı yolu taşıyan dosyalarda kazananı bu sıra belirler, başka yere taşınırsa ilgisiz dosyalar değişir.
- **Uyarlananlar:** bu sürümde kanat türü yok, kanatlar kuşak (`COSTUME_ACCE`) oldu; client kuşağın arka efektini vnum'un son üç
  hanesinden seçtiği için setin 85584 / 85588 / 85592 numaraları değişti. Bineğin mob'u `APPLY_MOUNT`'a yazıldı. Kutup Işığı bineğinin
  arşivde olmayan `run.msa`'sı öteki ikisinin kuralıyla yazıldı (yürüyüşün süresi, iki katı yol).
- Setin eşyaları efsunsuz gelir; efsun eklenmedi.

**Doğrulama:** clippy sıfır uyarı, `cargo test --workspace` 2243 geçti; kuralların beşi bilerek bozulunca testler kırıldı. Tablo satır
sayılarını sabitleyen test (`tests/modules/proto/real_data.rs`) yeni sayılara güncellendi. Canlıda (test hesabı, sura, başsız client): üç
temanın kostümü, saçı, kılıcı, kanadı, bineği ve hayvanı göründü; hayvan takip etti, çıkıp girince geri geldi.
**Doğrulanmadı:** canlıda öbür sınıflar ve öbür silahlar, sahibin ölümü, eşyayı elden çıkarma, ikinci oyuncunun gözünden hayvan (üçü
testte var); özgün (Wine) client'a kurulmadı.

## F4.27 — olay kaydı ve yönetim emirleri (2026-12-24, commit'lenmedi)

Çekirdek veritabanını görmez: olayı db servisine bildirir, o `hyn_log`'a yazar ([db-service.md](../database/db-service.md) "Olay
kaydı"). Yönetim emirleri: [management-channel.md](../architecture/management-channel.md).

| Olay | Ne zaman |
|---|---|
| `LOGIN` / `LOGOUT` | girişte db servisi istediğinde (`NEED_LOGIN_LOG`); çıkışta, `detail` = bu bağlantıda geçen süre. Harita değiştirmek ikisini de yazmaz |
| `ITEM_LOOT`, `ITEM_PICKUP`, `ITEM_DROP`, `ITEM_DELETE` | canavardan düşme (`counterpart_vnum` = canavar), yerden alma, atma (yer yoksa `NO_ROOM`), silme |
| `ITEM_USE` | tükenen eşya; eşya üstüne kullanmada `detail` = hedef; görevin aldığı eşyada görevin adı |
| `ITEM_DESTROY` | süresi doldu (`RUN_OUT`), yerde kaldı (`LEFT_ON_GROUND`, yalnız oyuncunun attığı), `/resetalldata` |
| `GOLD_CHANGE` | yerden alma, yere atma, görevin aldığı para |
| `NPC_SHOP_BUY` / `SELL`, `REFINE_*`, `ATTRIBUTE_*`, `LEVEL_UP`, `QUEST_REWARD` | para, o olayın satırındadır; simya da `REFINE_*` yazar; görev tecrübesi `detail`'dedir |
| `GM_COMMAND` | GM komutunun metni; `/warp <ad>` ve `/resetalldata <ad>` hedefteki oyuncuyu `counterpart_character_id` / `counterpart_name`'e yazar (2026-12-25); yetkisiz deneme yazılmaz |
| `chat_message` `TALK` | konuşma; komutlar buraya yazılmaz |

**Nasıl:** eşya ve para olayları tek tek işaretlenmez. İşlemden önceki ve sonraki varlık karşılaştırılır (`event_log::Holdings`), fark olaya
çevrilir. Saf kural `event_log.rs`, gönderme `connection/reporting.rs`.

**Yazılmayanlar:** ticaret, oyuncu dükkânı, bağırma, parti / lonca / özel mesaj (sistemler sunucuda yok); harcanan ok; yerde kalan canavar
eşyası; düşen altın (alınınca yazılır). Işınlanıp geri gelmeyen client'ın `LOGOUT`'u yazılmaz. Parola ve oturum anahtarı hiçbir kayda girmez.

**Özgünden fark:** puan paketi artık Won miktarını da taşıyor (`POINT_CHEQUE`, 145).

**Doğrulama:** `tests/unit/game/{event_log,management}.rs`, `tests/in-game/event_log.rs`, `tests/gamemaster/management.rs`,
`tests/database/{log_flow,management_flow}.rs`; on üç kural bilerek bozuldu, testler kırıldı. Gerçek ikililerle ayrı bir yığında (geçici
MariaDB, kendi portları, başsız bot): giriş, görev ödülü, konuşma, oyundaki ve çıkmış karaktere eşya / para, silme, atma, duyuru.
**Doğrulanmadı:** kullanıcının yığını, gerçek pencere, yük altında yazma, iki çekirdek arasında ışınlanan karaktere emir.

**Ek (2026-12-25, commit'lenmedi):** emirlere eşya düzenleme (`EditItem`) ve biyolog ilerlemesi (`SetBiologist`) eklendi; giyili eşya
düzenlenince görünüş ve puanlar yeniden hesaplanır. Kurallar ve doğrulama: [management-channel.md](../architecture/management-channel.md).
Biyolog sistemi taşınmadı, yalnız kayıtlı ilerleme değişir.

## F4.28 — element sistemi ve hasar hesabı Owsap'taki gibi (2026-12-27, commit'lendi)

Karar (kullanıcı, 2026-12-27): "Owsap'taki gibi olsun". Başvuru: Owsap v6.2.6 `battle.cpp` (`CalcAttBonus`), `char.cpp`
(`ComputeBattlePoints`), `char_skill.cpp`. Kapsam (varsayım): elementin tamamı, ayrıca hasar hesabının Owsap'tan ayrılan yerleri.

**Element.** G = oyuncunun element gücü, C = canavarın gücü; canavarın gücü olan her element için, savunma düşülmeden önce:

| Durum | Saldırıya eklenen | G = 0, C = 1 | G = 0, C = 90 |
|---|---|---|---|
| Altı elementin hepsi | `saldırı × (100 + (G − C) / 2) / 100` | +%100 | +%55 |
| Canavar oyuncuya vurur | canavarın ilk elementinde hasardan `direnç × %75` düşer (önceden %30) | | |
| Beceri | canavarın o elemente direnci (artık altı element; eksi direnç hasarı artırır) | | |

**Buz eşitlendi (karar: kullanıcı, 2026-12-27):** Owsap'ta buz satırı eski formülde kalmıştır (`saldırı × (G − C) / 100`; gücü olmayan
oyuncu C = 90'a %90 az vurur). Önce aynen taşınmıştı; şimdi buz da öbür beş elementin formülünü kullanır (`combat::attack_on_elements`).

**Veri:** `data/server/locale/mob_elements.txt`, 1106 canavar (altı güç, altı direnç). 1051'i Owsap'tan; elementli olup orada bulunmayan
55'inin değeri aynı elementte ve yakın seviyede en sık görülen değerdir (güç hep 1; varsayım). Dosyada olmayan canavar elementsizdir.
Dosyadakilerin dirençleri `mob_proto.txt` ateş / elektrik / rüzgâr dirençlerinin yerine geçer (26 değer farklı). 362 canavar ilk kez element
aldı; 4320..4326 karanlıktan buza geçti. Dosya eksik ya da bozuksa kanal çekirdeği açılmaz.

**Hasar hesabında değişenler:**

| Konu | Önce | Şimdi |
|---|---|---|
| Savaşçı, Sura | `2 × GÜÇ` | `(4 × GÜÇ + 2 × ÇEV) / 3` |
| Suikastçı | `(4 × GÜÇ + 2 × ÇEV) / 3` | `(5 × ÇEV + GÜÇ) / 3` |
| Şaman | `(4 × GÜÇ + 2 × ZEKA) / 3` | `(5 × ZEKA + ÇEV) / 3` |
| Wolfman | `2 × GÜÇ` | `(7 × ÇEV + 2 × VIT) / 3` |
| Beceri kritiği | iki kat | bir buçuk kat (düz vuruş iki kat kalır) |
| Delici şansı %100'ün üstünde | etkisiz | fazlanın yarısı kadar yüzde hasar |
| Zırh değeri | gövde, baş, ayak, kalkan | ayrıca tılsım, eldiven, kemer |
| Büyü saldırısı bonusu | becerilerde yoktu | büyü becerilerinin saldırısına eklenir |
| `SKILL_CHAYEOL`, `SKILL_GONGDAB` | | %20 ihtimalle iki kat, kritik ışınıyla |

İsabet oranı, silah ve ok hasarı, canavarın saldırı ve savunması iki kaynakta aynıydı, değişmedi.

**Bilinçli farklar:** buzun formülü öbür elementlerle aynıdır (12-27, yukarıda). Önceki kararlardan: ok kurbanın kendi savunma bonusuna takılır (12-23); beceri hasarı 0'ın altına inmez; savunma
bonusu F4.17a'daki gibidir. **Taşınmayanlar:** silaha element basma (`__REFINE_ELEMENT_SYSTEM__`; ayrı iş: [weapon-elements.md](../plans/weapon-elements.md)), arkadan vuruş, mana kalkanı,
parti / evlilik / monarş bonusları, canavarın kendi kritik / delici şansı (karar bekliyor).

**Hedef penceresinde element (karar, kullanıcı, 2026-12-27; bitti):** Owsap'taki gibi `GC_TARGET` paketinin sonunda altı bayt element
gücü vardır (alan `elements`; sıra elektrik, ateş, buz, rüzgâr, toprak, karanlık). Alanı `NonPlayer::target_packet` doldurur (0..100'e
sınırlı); client her element için bir simge çizer (`docs/client/ui.md` "Hedef tahtası"). Paket 14 bayttan 20 bayta çıktığı için eski
client yeni sunucuyla (ya da tersi) çalışmaz; yığın ve release client 2026-12-27'de birlikte yenilendi. Canlıda 401 rüzgâr,
1101 buz simgesi gösterdi, 301 göstermedi. Simge dört temada da var (`neo` ve `obsidian` aynı gün eklendi).

**Test:** `tests/unit/game/{combat,mob_elements,skill_casting,non_player,population,player_character}.rs`, `tests/in-game/{combat,archery}.rs`. Eski
testlerde değişen sayılar yalnız yukarıdaki kurallardan gelir.
**Doğrulama:** clippy sıfır uyarı, `cargo test --workspace` 2515 geçti / 0 kaldı / 70 atlandı. Canlıda aynı karakterle (tam vuruş, delici):
elementsiz 301'e 162, rüzgâr canavarı 401'e 324.
**Doğrulanmadı:** canlıda element güçlü eşya, element direnci, güçlü buz canavarı (test karakterinin saldırısı savunmayı aşmıyor), beceriler, diğer sınıflar; gerçek pencere.

## F4.29 — özel envanterde kostüm sayfaları ve toplu aktarma (2026-12-27, commit'lendi)

Karar (kullanıcı, 2026-12-27): kostümler özel envanterde kendi kısmına gitsin; çantadaki, özel envantere girebilen bütün eşyalar
tek düğmeyle aktarılsın. İkisi de HyunaSF'ye özgüdür, orijinalde yoktur.

**Hücreler.** Kostüm sayfaları envanter penceresinin **1170-1349** hücreleridir (4 sayfa x 45):
`hyunasf_protocol::carried_cells::{INVENTORY_COSTUME_START, INVENTORY_COSTUME_END}`. Orijinal hücreler (taşınan 0-1079, giyili ve
kemer 1080-1157) yerinde kaldı. Aradaki 1158-1169 bilerek boştur: sayfa hesabı hücreyi 45'e böler, sayfa 45'in katında başlamalıdır.
Eşyalar hücre numarasıyla saklandığı için bu başlangıç değiştirilemez. Veritabanı şeması değişmedi.

**Kurallar.**

* Kostüm = `ITEM_COSTUME`: gövde, saç, binek, kuşak ve silah kostümü (`SpecialInventoryKind::Costumes`). Parıltılar (`ITEM_SHINING`)
  ve evcil hayvanlar kostüm sayılmaz (varsayım).
* Yeni kostüm (yerden, dükkândan, görevden, GM komutundan) kostüm sayfasına düşer; sayfalar doluysa diğer türlerdeki gibi alınmaz.
* Çıkarılan kostüm kostüm sayfasına döner; sayfalar doluysa çantaya. Sürükleyerek de kostüm sayfasına bırakılabilir. Kostüm başka bir
  kostümün yerine giyilirse eskisi, özgündeki gibi, yenisinin boşalttığı hücreye geçer.
* Çantada duran eski kostümler kendiliğinden taşınmaz; aktarma düğmesi taşır.

**Aktarma.** Oyuncu komutu `/collect_special_items` (yetki istemez, argümansız) → `PlayerCharacter::collect_special_items`: normal
sayfalardaki (0-179), özel sayfası olan her eşya türünün sayfasına gider. Yığın önce oradaki eş yığınlara eklenir, kalanı ilk boş
hücreye konur. Yer bulamayan eşya çantada kalır ve oyuncuya `[LS;1130]` ("yer yok") gider. Hızlı erişim çubuğu taşınan eşyayı izler.

**Bedel.** Özgün Wine client bu hücreleri göstermez; oradaki kostüm ancak Rust client ile görülür.

Kod: `src/shared/protocol/src/carried_cells.rs`, `src/game/src/{special_inventory,inventory,player_character,commands}.rs`. Testler:
`tests/unit/shared/protocol/carried_cells.rs`, `tests/unit/game/{special_inventory,inventory,player_character}.rs`
(`special_pages`), `tests/inventory/items.rs`.

## F4.30 — envanteri otomatik düzenleme (2026-12-27, commit'lendi)

Orijinal `do_sort_extra_inventory` → `CHARACTER::SortInventory`. Oyuncu komutu `/sort_extra_inventory <sayfalar> <sıra>`; envanter
penceresinin "Otomatik düzenle" düğmesi `0 0` yollar.

* **Sayfalar:** 0 çanta (0-179), 1-5 orijinalin özel sayfaları (kitap, taş, yükseltme, sandık, efsun), 6 kostüm sayfaları (HyunaSF'ye
  özgü). Başka sayı çantadır (orijinaldeki gibi). **Sıra:** yalnız 0 (türe göre) vardır; başkası ya da eksik argüman hiçbir şey yapmaz.
* **Kural:** tür, alt tür, vnum, eski hücre sırasıyla dizilir; her eşya sığdığı ilk hücreye konur. Yığınlar birleşmez (orijinalde ayrı
  bir komuttur, `/stack_inventory`; taşınmadı).
* **Ret:** 10 saniyede bir (`[LS;4025]`), ölüyken sessizce olmaz, simya arındırma penceresi açıkken `move_item` ile aynı satır.
  Dışarıdaki evcil hayvanın eşyası yerinde kalır.

**Orijinalden farklar.** (1) Orijinal önce bütün eşyaları çıkarıp sırayla geri koyar; sığmayan eşya yeniden girişe kadar kaybolurdu.
Burada ya her şey yer bulur (tür sırası sığmazsa uzun eşyalar öne alınır) ya da hiçbir şey kıpırdamaz ve `[LS;1130]` gider. (2) Küçük
eşyalar uzunların bıraktığı boşlukları doldurur. (3) Hızlı erişim çubuğu eşyayı izler; orijinal yuvaları boşaltırdı.

Kod: `src/game/src/inventory_sorting.rs` (saf), `PlayerCharacter::sort_inventory`, `quickslots::sync_moved_items`,
`commands.rs` (`SortInventory`, `GameCommand::moves_items`). Testler: `tests/unit/game/{inventory_sorting,player_character,quickslots}.rs`,
`tests/inventory/items.rs`, `tests/in-game/dragon_soul.rs`. Dükkân tıklamasının testi de bu işle geldi: `tests/in-game/shop.rs`.

## F4.31 — kamuflaj: canavarlar görmez, saldırınca biter (2026-12-27, commit'lendi)

Kamuflaj (`SKILL_EUNHYUNG`, 34) önceden yalnız görünüş bitiydi (bit 18). Orijinal `FuncFindMobVictim`, `CHARACTER::OnMove(true)`,
`FuncSplashDamage`.

* **Canavarlar:** saldırgan canavar hedef ararken kamuflajlıyı ve görünmezi (bit 1) atlar (`mob_ai::nearest_target`,
  `PlayerSnapshot::is_hidden`; dünya bunu her görünüş güncellemesinde öğrenir). **Zaten kovalayan canavar bırakmaz**, kovalar ve vurur:
  orijinal `StateBattle` kamuflaja bakmaz. Grup arkadaşının haber verdiği hedef de aynıdır.
* **Kamuflajı bitirenler:** silah savurmak (`FUNC_ATTACK`, `FUNC_COMBO`; boşa da olsa), düz vuruş, ok, saldırı becerisinin vuruşu, normal
  türden olmayan destek becerisi (lanet gibi; `skill_casting::casting_is_an_attack`). Çevredeki herkes yeni görünüşü alır.
* **Bitirmeyenler:** yürümek, beceri hareketi, normal türden destek becerisi, kimseye değmeyen saldırı becerisi. Kamuflaj basınca değil
  **vurunca** düşer (orijinaldeki gibi).
* **Pusu (`SKILL_AMSEOP`, 31)** kamuflajdan vurunca çarpanına 0,5 eklenir: hançersiz 1,5, hançerle 2,0 (önce 1,0 / 1,5).

**Canlanma koruması:** aynı anda o da biter; bkz. F4.32 (karar: kullanıcı, 2026-12-27).

**Taşınmayanlar:** beceri formüllerinin `ek` değişkeni (hiçbir formül kullanmıyor), pusunun arkadan vuruş çarpanı (kurbanın yönü izlenmiyor).

Kod: `mob_ai.rs`, `world.rs` (`update_hidden`), `player_character.rs` (`end_camouflage`, `is_hidden_from_monsters`), `skill_casting.rs`
(`damage_adjustment`), `connection.rs` (`after_own_attack`). Testler: `tests/unit/game/{mob_ai,non_player,skill_casting}.rs`,
`tests/in-game/camouflage.rs`.

## F4.32 — SP kendiliğinden yenilenir, canlanma koruması saldırınca biter (2026-12-27, commit'lendi)

İkisi de kullanıcı kararı (12-27): özgündeki gibi.

### SP yenilenmesi

Orijinal `recovery_event` (oyuncu dalı) ve `DistributeSP` (iMethod 0). 3 saniyede bir, tamsayı bölmeyle:

| Kim | Saldırırken | Yürürken | Dururken |
|---|---|---|---|
| Şaman, beceri grubu 2 olan Sura | 2 + azami/100 | 3 + azami·2/100 | 10 + azami·3/100 |
| Diğerleri | 2 + azami/200 | 2 + azami/100 | canı eksikse 2 + azami/100, doluysa 9 + azami/100 |

* Üstüne `POINT_SP_REGEN` yüzdesi eklenir; azami aşılmaz. Client yeni değeri puan paketiyle öğrenir.
* **"Saldırırken / yürürken"** son 3 saniyeye bakar. Saldırı: savurma, düz vuruş, ok, saldırı becerisinin vuruşu, lanet türü beceri
  (kamuflajı bitirenlerin aynısı). Yürüme: yer değiştirmek (yürüyüş sürdüğü sürece), beceri hareketi, bir de **canavardan vuruş almak**
  (orijinal `pkVictim->OnMove()`).
* Ölüde, zehirde, kanamada ve sersemlemede dolmaz. Oyuncuya zehir / kanama / sersemletme veren bir şey henüz taşınmadı; kural
  geldiğinde çalışsın diye etki bitlerine bakar.
* SP candan önce hesaplanır (orijinal sıra): o vuruşta canı dolacak yaralı, yaralı sayılır.

### Canlanma korumasının bitmesi

Süre 3 saniye (F4.9g, değişmedi). Artık daha erken biter:

* **Bitirenler:** saldırmak (boşa savurmak dahil) ve beceri kullanmak. Beceride SP yetmese ya da bekleme süresi dolmasa da biter
  (orijinal `UseSkill`: denetimlerden önce).
* **Bitirmeyenler:** yürümek, beceri hareketi, açık bir aç/kapa becerisini kapatmak.
* Hasar görmezlik, görünüş biti ve süre zamanlayıcısı birlikte gider; çevredeki herkes yeni görünüşü alır. Can ile ödenen beceri artık
  korumadayken bedava değildir: koruma ödemeden önce kalkar.

### Can yenilenmesi (karar: kullanıcı, 2026-12-27, özgündeki gibi)

Aynı 3 saniyelik vuruşta, SP'den sonra: dururken `15 + azami·5/100`, son 3 saniyede hareket ettiyse, saldırdıysa ya da vurulduysa
`15 + azami·1/100`; üstüne `POINT_HP_REGEN` yüzdesi. SP'yi durduran her şey (ölüm, zehir, kanama, sersemleme) canı da durdurur. Önce
azaminin %2'siydi ve etkilere bakmıyordu.

Kod: `natural_recovery.rs` (saf kural), `player_character.rs` (`recover_spell_points`, `recover_hit_points`), `vitals.rs` (`end_protection`, `note_blow`),
`ailments.rs` (`stops_natural_recovery`), `connection.rs` (`on_recovery_tick`, `after_own_attack`, `end_revive_protection`). Testler:
`tests/unit/game/{natural_recovery,vitals,player_character,population}.rs`, `tests/player/natural_recovery.rs`,
`tests/in-game/revive_protection.rs`.

## F4.33 — tırnaklı adları olan canavar grupları da doğar (2026-12-27, commit'lendi)

`group.txt`'te lideri `"Hungriger Wildhund"` gibi tırnaklı ve boşluklu yazılan 249 grup okunamıyor, seçilince hiçbir şey doğmuyordu (açılıştaki
`spawn rules name vnums that do not exist` uyarısı). `text_blocks.rs` artık tırnaklı alanı tek alan sayar (orijinal
`CMemoryTextFileLoader::SplitLine`; kapanmayan tırnağın satırı atlanır). 838 grubun hepsi yüklenir. Kanal 1'in dünyası 21.045'ten 34.424 varlığa
çıktı; köyler yaklaşık iki katı (`metin2_map_a1` 1640 → 3365), ikinci haritalar 2,5-3 katı, lonca haritaları 8 → ~270, maymun zindanları 28 →
~850. Aynı okuyucuyu kullanan `mob_drop_item.txt`'te tırnak yok, düşürmeler değişmedi.

Testler: `tests/unit/game/{text_blocks,spawn_rules}.rs` (depodaki grup dosyalarının tamamı okunur, seçilebilen her grup vardır).

## F4.34a — fısıltı, aynı çekirdek (2026-12-28, commit'lendi)

Oyuncu, adını yazdığı oyuncuya özel mesaj atar (orijinal `CInputMain::Whisper`). Bu dilim **aynı çekirdekteki** oyunculara ulaşır; başka
çekirdektekine F4.34b ulaşır.

* **Paketler:** `CG_WHISPER` (19: toplam boy, alıcının adı, metin) ve `GC_WHISPER` (34, **değişken uzunluklu**: toplam boy, tür, ad, metin). Ulaşan mesajda
  ad gönderenindir (tür 0, oyun yöneticisinde 5); ret paketinde ad alıcınındır ve metin yoktur: 1 oyunda değil, 2 alıcı kapatmış, 3 gönderen kapatmış.
  4: renkli metin eşya bağlantısı olmadan yollanamaz (`[LS;1027;<ad>]`).
* Gönderen kendi mesajını geri almaz (client kendisi yazar); kendine fısıltı sessizce düşer. Adda büyük / küçük harf fark etmez.
* Metin client'ın yolladığı baytlarla gider (windows-1254), en çok 512 bayt. Yasaklı kelimeler `*` olur, eşya bağlantısının adı `[IN;<vnum>]` olur.
* **Sel koruması:** 5 saniyede 10. fısıltı bağlantıyı kapatır. Konuşma yasağı (etki 223) `[LS;652]` ile reddeder.
* **`/setblockmode <sayı>`** (`block_mode.rs`): takas 1, parti daveti 2, lonca daveti 4, fısıltı 8, arkadaşlık isteği 16, parti isteği 32. Fısıltıyı kapatan
  fısıltı atamaz da. Seçim `game_option.block_*` quest bayraklarında durur. Takas ve parti dilimleri aynı seçimi kullanacak.
* **Karar (kullanıcı, 12-28):** fısıltılar kaydedilmez. Orijinal yalnız yöneticilerin fısıltısını kaydediyordu; o da kaydedilmez.

**Orijinalden farklar:** engelleme seçimi girişte geri gelir (orijinal bunu `game_option` görevine bırakıyordu, görev derlenmiş ağaçta yok, seçim her çıkışta
unutuluyordu); 5 saniyelik sayaç oyuncunun ilk fısıltısından başlar, normal sohbeti saymaz (sohbet sınırı taşınmadı).

**Taşınmayanlar:** imparatorluk dili ve prizma bedeli (config'de kapalı), adres başına spam puanı (`spam_db` boş), başarım / savaş bileti sayaçları, ülke kodu.

Kod: `whisper.rs`, `block_mode.rs`, `world.rs` (`addressed_player`), `connection.rs` (`on_whisper`, `announce_block_mode`), `commands.rs` (`SetBlockMode`).
Testler: `tests/unit/game/{whisper,block_mode}.rs`, `tests/player/whisper.rs`.

## F4.34b — fısıltı çekirdekler arasında (2026-12-28, commit'lendi)

**Karar (kullanıcı, 12-28):** başka çekirdekteki oyuncuya mesajı db servisi iletir ve **yalnız iletir**: ne veritabanına ne `hyn_log`'a bir şey
yazar. Orijinalde çekirdekler birbirine doğrudan bağlıydı (P2P). Parti, arkadaş durumu ve lonca sohbeti de bu yolu kullanacak.

* **Yol:** gönderenin çekirdeği oyuncuyu kendinde bulamazsa hazır `GC_WHISPER` paketini db servisine yollar (`hyunasf_protocol::core_relay`, başlık 244);
  db servisi adı oyundakiler listesinde (`presence.rs`) arar, alıcının çekirdeğine geçirir. Bütün kanallara ulaşır (orijinaldeki gibi).
* **Yanıt:** oyuncu yoksa db servisi, fısıltıyı kapatmışsa ya da o arada çıkmışsa alıcının çekirdeği söyler; gönderen aynı ret paketini alır.
  **Orijinalden fark:** orada başka çekirdekteki oyuncu kapatmışsa mesaj sessizce kaybolurdu.
* **Kayıtları beklemez:** db servisi bir çekirdeğin karelerini sırayla işler. İletim karesi (`ExecutionMode::Immediate`) sıradaki yavaş
  kaydın önüne geçer; fısıltıların kendi sırası korunur. Kareleri okuyan ile işleyen artık ayrı (`server.rs`; en çok 1024 kare bekler, dolunca okuma durur).
* Yazım denetimi (renkli metin, boş metin) ada bakılmadan önce, gönderenin çekirdeğinde yapılır.
* Harita değiştiren (yükleme ekranındaki) oyuncu "oyunda değil" görünür.

Kod: `src/shared/protocol/src/core_relay.rs`, `src/db/src/handlers/core_relay.rs`, `src/game/src/core_relay.rs`, `connection.rs` (`on_whisper`, `on_relay_answer`).
Testler: `tests/database/core_relay_flow.rs` (veritabanına ulaşamayan bir db servisiyle, iki gerçek çekirdek bağlantısı; log'a satır düşmediği dahil), `tests/player/whisper.rs`.

## F4.35 — takas (2026-12-28, commit'lendi)

İki oyuncu eşya ve para değiştirir (orijinal `exchange.cpp`). Pencere ikisinde birden açılır, önceden onay sorulmaz.

**Client'tan: `CG_EXCHANGE`** (27, 14 bayt: `sub_header`, `arg1` i64, `arg2` u8, `pos`). Alt başlıklar `EXCHANGE_SUBHEADER_CG_*`:

| Alt başlık | Anlamı |
|---|---|
| 0 `START` | `arg1` = istenen oyuncunun vid'i |
| 1 `ITEM_ADD` | `pos` = envanter hücresi, `arg2` = masadaki hücre (0-11; masa 4 sütun, 3 satır; uzun eşya alttaki hücreleri de kaplar) |
| 2 `ITEM_DEL` | `arg1` = masadaki hücre |
| 3 / 6 / 7 `ELK_ADD` / `CHEQUE_ADD` / `GEM_ADD` | `arg1` = altın / won / gaya miktarı |
| 4 `ACCEPT`, 5 `CANCEL` | kabul, vazgeçme |

**Client'a: `GC_EXCHANGE`** (42, 70 bayt). Masadaki her değişiklik iki tarafa da gider; `is_me` = 1 ise satır alıcının kendi tarafıdır:

| Alt başlık | Anlamı |
|---|---|
| 0 `START` | pencere açılır; `arg1` = karşıdakinin vid'i |
| 1 `ITEM_ADD` | `arg1` = vnum, `arg2.cell` = masadaki hücre, `arg3` = adet, `arg4` = sahibinin envanterindeki yeri, `sockets`, `attr`, `look` |
| 2 `ITEM_DEL` | `arg1` = boşalan masa hücresi |
| 3 / 8 / 10 `GOLD_ADD` / `CHEQUE_ADD` / `GEM_ADD` | `arg1` = miktar |
| 4 `ACCEPT` | `arg1` = 1 kabul etti, 0 kabulü geri alındı |
| 5 `END` | pencere kapanır (takas olsa da olmasa da) |
| 6 `ALREADY` | karşıdaki başka bir takasta |
| 7 / 9 / 11 `LESS_*` | o kadar altın / won / gaya yok |

**Kurallar**

* Uzaklık 1000'den az, ikisi aynı haritada ve karşıdaki sağ olmalı; uzaklaşmak takası bitirir. Dükkân açıkken takas, takastayken dükkân açılmaz
  (`[LS;664]`, `[LS;895]`, `[LS;876]`). Takası kapatana (`/setblockmode`) istek gitmez (`[LS;896]`).
* Giyili ve verilemez (`[LS;710]`) eşya konmaz. Para bir kez konur, değiştirilmez.
* Masada bir şey değişince iki kabul de düşer; karşıdaki kabul ettikten sonra masa değiştirilemez.
* Masadaki eşya sahibinin envanterinde kalır ama kullanılamaz, taşınamaz, atılamaz, satılamaz, yükseltilemez, düzenlenmez.
* **Ya hep ya hiç:** ikinci kabulde iki bağlantı da kendi tarafını denetler (verdiği hâlâ gösterildiği gibi mi, aldığı sığıyor mu, kesesi alıyor mu);
  ikisi de "evet" demeden hiçbir şey el değiştirmez. Olmazsa neden iki tarafa yazılır: `[LS;897]` / `[LS;898]` eşya ya da para yok,
  `[LS;1130]` / `[LS;899]` yer yok, `YANG / WON / GAYA LIMIT`. Olursa `[LS;900;<ad>]`. Verilen eşyanın yeri alınana sayılmaz (orijinaldeki gibi).
* Eşya kimliğini korur, yalnız sahibi değişir. Kayıtlar client'a haber verilmeden önce db servisine yollanır.
* **Log:** her taraf için `TRADE_GIVE` (20) ve `TRADE_RECEIVE` (21) satırları; bir takasın bütün satırları aynı `operation_id`'yi ve zamanı taşır. Gaya miktarı `detail`'dedir.

**Orijinalden farklar**

* Masadan geri almada eşya hücre numarasıyla bulunur (orijinal konuluş sırasıyla buluyordu, client ise hücreyi boşaltıyordu: başka eşya geri gelebilirdi).
* Konduktan sonra değişen eşya (süren iksir gibi) takası iptal eder. Altın sınırı sonda da denetlenir (orijinal yalnız won ve gayayı denetliyordu).
* Çıkış ve harita değişimi takası bitirir (orijinal çıkışı reddediyordu). Kaynakta bozuk olan altın sınırı satırı İngilizce yazıldı.

**Taşınmayanlar:** takastan sonra 10 sn ışınlanma yasağı, depo bekleme süresi, görev çalışırken takas yasağı, oyuncuya eşya verme görevi (`GiveItemToPC`), başarım.

**Client:** takas penceresi Rust client'ta yok; yukarıdaki tablolar onun için yeterlidir.

Kod: `trade.rs` (saf), `connection/trading.rs`, `connection.rs`, `inventory.rs` (`set_offered`), `player_character.rs`, `event_log.rs`, `world.rs`.
Testler: `tests/unit/game/{trade,inventory,player_character,event_log}.rs`, `tests/player/trade.rs`, `tests/in-game/shop.rs`, `tests/database/log_flow.rs`.
Kaydın client paketinden **önce** gittiğini gösteren test yok.

## F4.36 — parti (2026-12-28, commit'lendi)

En çok 8 oyuncu parti kurar, tecrübeyi ve düşen eşyayı paylaşır (orijinal `party.cpp`, `CInputMain::Party*`). Parti liderinin karakter
numarasıyla (pid) anılır ve kanala aittir: üyeler aynı kanalın farklı çekirdeklerinde olabilir, oyundan çıkan üye partide kalır.

**Client'tan**

| Paket | Alanlar | Anlamı |
|---|---|---|
| `CG_PARTY_INVITE` (72) | `vid` | partiye çağırır |
| `CG_PARTY_INVITE_ANSWER` (73) | `leader_vid`, `accept` | davetin yanıtı |
| `CG_PARTY_REMOVE` (74) | `pid` | kendisi: ayrılır (liderse parti dağılır); başkası: lider atar |
| `CG_PARTY_SET_STATE` (75) | `pid`, `role`, `flag` | lider rol verir (`flag` 1) ya da geri alır (0) |
| `CG_PARTY_USE_SKILL` (76) | `skill_index` = 2, `vid` | lider üyeyi yanına çağırır |
| `CG_PARTY_PARAMETER` (78) | `distribute_mode` | tecrübe paylaşımı: 0 seviyeye göre, 1 eşit |
| sohbet türü 3 | | parti sohbeti |
| `/ungroup`, `/party_request <vid>`, `/party_request_accept <vid>`, `/party_request_deny <vid>` | | ayrılma; partiye alınma isteği ve liderin yanıtı |

**Client'a**

| Paket | Alanlar | Anlamı |
|---|---|---|
| `GC_PARTY_INVITE` (77) | `leader_vid` | davet penceresi |
| `GC_PARTY_ADD` (78) | `pid`, `name` | üye; ad boşsa üye oyunda değil. Aynı pid yeniden gelebilir: adı yenilenir |
| `GC_PARTY_UPDATE` (79) | `pid`, `role`, `percent_hp`, `affects[7]`, `x`, `y` | üyenin durumu; `percent_hp` 255 = bu çekirdekte değil. `affects`: tecrübe %, saldırı, HP, destek süresi (sn), SP, saldırı hızı, savunma |
| `GC_PARTY_REMOVE` (80) | `pid` | üye çıktı; alıcının kendisiyse partisi bitti |
| `GC_PARTY_PARAMETER` (83) | `distribute_mode` | tecrübe paylaşımı |
| `GC_PARTY_LINK` / `UNLINK` (91 / 92) | `pid`, `vid` | üye bu çekirdekte ve bu vid ile / artık değil |
| `PartyRequest <vid>`, `PartyRequestDenied` (sohbet türü komut) | | lidere istek penceresi; istek geri çevrildi |

`CHARACTER_ADD` / `CHARACTER_UPDATE` `state_flag` alanında `ADD_CHARACTER_STATE_PARTY` biti: karakter bir partide.

**Kurallar**

* Davet: davet eden partisizdir ya da liderdir; aynı imparatorluk, en çok 30 seviye fark, en çok 8 üye. Yanıt 10 sn içinde gelmezse
  `[LS;838;<ad>]`. Koşullar kabulde yeniden bakılır. `/setblockmode` ile kapatana davet ve istek gitmez. İki kişinin biri ayrılırsa parti dağılır.
* Roller (lider becerisi `121` seviyesine göre sayıları): saldırgan 10 / 40 (bir / iki kişi), hızlandırıcı ve tank 20, destekçi 25, beceri ustası 35,
  savunucu 40. Bonus yalnız lidere 5000'den yakınken geçerlidir ve liderlikle büyür; 3 sn'de bir yeniden bakılır.
* Tecrübe: üyelerin hasarı tek kişininki gibi sayılır, payı canavara 5000'den yakın üyelere bölünür. Lider yakındaysa ek yüzde: 2-8 üye için
  12, 18, 26, 40, 53, 70, 100; lider tecrübe eşyası takıyorsa (70003, 71012, 76011) +30; parti bir saatten eskiyse +5.
* Eşya: birden çok eşya düşerse sahipliği canavara 3000'den yakın üyeler arasında döner.
* Şamanın beş buff'ı (94, 95, 96, 110, 111) parti üyesine atılınca ve parti bayraklı beceriler, lidere yakın bütün üyelere işler.
* Çağırma liderlik 20 ister.
* Üyenin canı 250 ms'de bir bakılıp değiştiyse, 3000'den uzak üyelerin yeri 3 sn'de bir gönderilir.

**Çekirdekler arası:** üyelik ve rol `GD_PARTY_*` / `DG_PARTY_*` ile (S6a). Üyenin adı ve oyunda olup olmadığı ile parti sohbeti çekirdekler arası
iletimle gider (`core_relay`: `PartyMemberPresence`, `PartyChat`). Yeniden başlayan çekirdek kanalının partilerini db servisinden adlarıyla alır.

**Orijinalden farklar**

* Kendini davet yok sayılır (orijinal tek kişilik parti kuruyordu).
* Bir roldeki üye sayısı her seferinde sayılır (orijinalin sayacı client'ın paketiyle bozulabiliyordu).
* Parti sohbeti kanalın öteki çekirdeklerindeki üyelere de ulaşır (orada konuşanın vid'i 0); `hyn_log`'a yazılmaz.
* Çağrılan üye liderin durduğu yere ışınlanır (orijinal 250 birim çevresinde boş yer arıyordu); ölü üye gelmez. Orijinalin "liderlik 12, yeni ölen
  üye" dalı ölçü hatası yüzünden hiç çalışmıyordu, alınmadı.
* Can ve yer değişimi anında değil vuruşla gider. Aynı bağlantı paketi iki kez yollanmaz.

**Korunan tuhaflıklar:** tecrübe paylaşımını her üye değiştirebilir ve öteki çekirdekler bunu duymaz; partisiz birine gönderilen istek kabul
edilince "parti yok" (`[LS;830]`) der.

**Taşınmayanlar:** parti iyileştirmesi (orijinalde kapalı), zindan / gözlemci / arena redleri (sistemler yok), çok eşya düşürmede hasarın %10'undan
çoğunu veren başka partilerin sırası (yalnız en çok vuranın partisi döner). Quest'lerin `party.*` fonksiyonları ve `party_kill` olayı: F4.36c, aşağıda.

**Client:** parti paneli Rust client'ta yok; yukarıdaki tablolar onun için yeterlidir.

Kod: `party.rs` (saf), `party_link.rs`, `connection/party.rs`, `experience.rs`, `population.rs`, `player_character.rs`, `skill_casting.rs`, `combat.rs`,
`world.rs`; `shared/protocol/src/core_relay.rs`; db: `handlers/{party,core_relay,core_reports}.rs`, `presence.rs`, `party.rs`.
Testler: `tests/unit/game/{party,player_character,combat,skill_casting}.rs`, `tests/unit/db/presence.rs`, `tests/unit/shared/protocol/core_relay.rs`,
`tests/player/party.rs`, `tests/database/{core_relay_flow,party_flow}.rs`.

## F4.36c — quest'lerde parti (2026-12-29, commit'lendi)

**`party_kill` olayı** (orijinal `CQuestManager::Kill`): bir canavar ölünce, en çok vuranın `kill` betiklerinden sonra `party_kill` betikleri
**parti liderinin** görevlerinde çalışır; partisizse öldürenin kendisinde.

* Liderin uzaklığına bakılmaz, aynı çekirdekte olması yeter. Lider başka çekirdekteyse ya da oyunda değilse kimsenin görevi saymaz (orijinaldeki gibi).
* Üyenin öldürdüğü yalnız lidere sayılır, üyenin kendi görevine sayılmaz (orijinaldeki gibi).
* Lider o an bir diyalogdaysa o ölüm görevine sayılmaz, diyalog bozulmaz (orijinal `PC::IsRunning`).
* Ağaçta kullananlar: at sınavları `horse_upgrade` (2105, 2107) ve `horse_upgrade2` (1002). Sınavlar oyunda henüz başlatılamaz: `horse.*` fonksiyonları yok.

**Fonksiyonlar** (`quest/api/party.rs`): `party.is_party`, `is_leader`, `get_leader_pid` (partisiz -1), `get_near_count`, `get_min_level`,
`get_max_level` (partisiz 1), `get_member_pids` (aynı haritadaki üyeler), `chat`, `syschat` (bu çekirdekteki üyelere), `setf` / `getf` (parti
dağılınca silinir, öteki çekirdekler bilmez). Ağacın bugün çağırdıkları `is_party` (ad değiştirme eşyası 71055) ve `get_member_pids`
(ortak kütüphane); ötekiler zindan betikleri için hazırdır.

**Yazılmayanlar** (hiçbir betik çağırmıyor; çağrılırsa betik açık mesajla durur): `setqf`, `is_map_member_flag_lt`, `give_buff`, `clear_ready`,
`show_cinematic`, `run_cinematic`, `leave_party`, `delete_party`; `is_in_dungeon` zindanlarla gelir. Oyuncu öldürmenin `kill` / `party_kill` olayı da yok.

Yol: `PlayerEvent::Loot` -> `tell_party_of_kill` -> `PartyRegistry::kill_witness` -> liderin bağlantısına `PlayerEvent::PartyKill` -> `QuestCommand::PartyKill`.
Testler: `tests/quest/party_kill.rs` (iki client, gerçek quest ağacı), `tests/quest/dialogue.rs`, `tests/unit/game/party.rs`, `tests/unit/game/quest/api/mod.rs`.

## F4.37 — depo ve nesne market deposu (2026-12-29, commit'lendi)

İki depo da **hesabındır**: hesabın bütün karakterleri aynı eşyaları görür. Eşya her değişiklikte hemen veritabanına yazılır; kapatmak yalnız pencereyi kapatır.

**Açma**

| Yol | Ne olur |
|---|---|
| `/safebox_open`, `/mall_open` | Hesabın parolası yoksa hemen açılır, varsa client'a parola sordurulur |
| `/safebox_password <parola>`, `/mall_password <parola>` | Parolayla açar |
| Depocu (9005): "stash" görevi | 500 Yang'a açılır; sonra `game.open_safebox` / `game.open_mall` client'a parolayı sordurur (parolasız hesapta `000000`) |
| `/safebox_close`, `/mall_close`, `/click_mall` | Kapatır; nesne marketin parolasını sordurur |
| `/safebox_change_password <eski> <yeni>` | 1-6 karakter |

* Açma isteğinden ve kapatmadan sonra 10 saniye yeniden açılmaz (`[LS;528]`); iki deponun saati ayrıdır.
* Boy: depo 1 sayfa (5 x 9), `PREMIUM_SAFEBOX` süresi ya da 72019 / 72020 / 72021 takılıysa 3 sayfa; nesne market hep 3 sayfa. Veritabanındaki boy orijinalde
  de kullanılmıyor. Premium süresi bugün her zaman 0'dır (db servisi doldurmuyor), yani 3 sayfa şimdilik yalnız eşyayla gelir.
* Depo açıkken takas (`[LS;664]` / `[LS;895]`), dükkân (`[LS;876]`) ve yükseltme (`[LS;1014]`) olmaz; takas ya da dükkân açıkken depo açılmaz (`[LS;773]`).
  Nesne market bunlara karışmaz (orijinaldeki gibi).
* Ölünce depo kapanır (en geç bir saniyede); ölü oyuncu depo açamaz.

**Paketler** (hepsi sabit uzunlukta)

| Yön | Başlık | Düzen | Anlam |
|---|---|---|---|
| CG | 70 `SAFEBOX_CHECKIN` | `header, u8 depo hücresi, ItemPos` | Envanterden / üstünden depoya |
| CG | 71 `SAFEBOX_CHECKOUT`, 69 `MALL_CHECKOUT` | aynı | Depodan verilen envanter hücresine |
| CG | 77 `SAFEBOX_ITEM_MOVE` | `ItemMove`; hücre numaraları depo hücresi | Depo içinde taşıma, yığın birleştirme |
| GC | 88 `SAFEBOX_SIZE`, 122 `MALL_OPEN` | `header, u8 satır (9 ya da 27)` | Pencere açılır |
| GC | 85 `SAFEBOX_SET`, 128 `MALL_SET` | `ItemSet` (80 bayt), pencere 3 / 4 | Hücreye eşya konur |
| GC | 86 `SAFEBOX_DEL`, 129 `MALL_DEL` | `header, u8 hücre` | Hücre boşalır |
| GC | 87 `SAFEBOX_WRONG_PASSWORD` | `header` | Yanlış parola (iki depo için de) |
| GC | 4 `CHAT`, tür 5 (komut) | `ShowMeSafeboxPassword`, `ShowMeMallPassword`, `CloseSafebox`, `CloseMall` | Client'ın yapacağı iş |

**Taşıma kuralları**

* Konamayanlar: `ITEM_ANTIFLAG_SAFEBOX`, depo genişletme eşyası 71009, çalışan iksir (`[LS;667]`); yer yoksa `[LS;666]`. Nesne markete hiçbir şey konmaz.
* Takılı eşya da konabilir (çıkarılamayanlar hariç). Üstünde silah kostümü olan silahta önce kostüm çıkar; ona yer yoksa ikisi de kalır.
* Alınan eşya verilen hücreye gider; özel sayfalar yalnız kendi türünü alır; ejderha taşı yalnız taş envanterine, yanlış kutudaysa kendi kutusuna.
  Nesne marketten çıkan taşın efsunu ve süresi o an başlar.

**Orijinalden bilinçli farklar** (nedenleri `docs/reference/legacy-findings.md`): eksi adetle taşıma reddedilir; yığının bir kısmı taşınınca kalanı yerinde
durur; eşya kendi kapladığı hücrelerin üstüne kayabilir; parolalı hesap girişte sorguyla değil, ilk açılışta varsayılan parola denenerek öğrenilir (`game`
veritabanını görmez); aynı anda tek açma isteği yoldadır; hiç değişmeyen altın için `GD_SAFEBOX_SAVE` yollanmaz.

**Log (F4.37b, 2026-12-29):** depoya konan, depodan ve nesne marketten alınan her eşya `hyn_log`'a bir satır yazar: `SAFEBOX_PUT` (22), `SAFEBOX_GET` (23),
`MALL_GET` (24); reddedilen istek ve depo içinde taşıma yazılmaz (orijinaldeki gibi).

**Taşınmadı:** diyalog sürerken koyma yasağı; ışınlanma
eşyalarının 10 saniye beklemesi (ışınlanınca depo kapanır, eşya zaten kayıtlıdır); süresi biten eşyanın depodan silinmesi (süreli eşyalar envanterde de henüz
silinmiyor); kemer envanteri denetimleri (`[LS;1095]`, `[LS;1097]`; kemer envanteri yok); GM komutları `/safebox <boy>` ve `/click_safebox`;
`game.get_safebox_level` (hiçbir betik çağırmıyor).

**Client:** depo pencereleri ve 85 / 128 numaralı paketlerin boyu U17 ile yapıldı (2026-12-29, `docs/client/ui.md`).

Kod: `safebox.rs` (saf), `connection/storage.rs`, `commands.rs`, `player_character.rs` (`hand_over_item`, `take_over_item`, `is_locked`), `quest/api/world.rs`.
Testler: `tests/unit/game/safebox.rs`, `tests/unit/game/player_character.rs`, `tests/unit/game/quest/api/mod.rs`, `tests/inventory/safebox.rs`, `tests/in-game/shop.rs`,
`tests/quest/dialogue.rs` (depocu, gerçek quest ağacı).

## F4.38a — sandık açma (2026-12-29, commit'lendi)

Türü `ITEM_GIFTBOX` olan eşya çift tıklanınca (Rust client'ta sağ tık) açılır. İçindekiler `data/server/locale/special_item_group.txt`'tendir; grubun `Vnum`'u sandığın numarasıdır.
Bugünkü dosyadan 272 grup okunuyor, hiçbir satır atlanmıyor.

| Grup türü | Ne çıkar | Üçüncü sayının anlamı |
|---|---|---|
| (yok) | satırlardan **biri** | ağırlık: olasılık = ağırlık / grubun toplamı |
| `pct` | her satır **ayrı ayrı** | yüzde şans (bugünkü dosyada hepsi 100: sandık içindekilerin tamamını verir) |
| `attr`, `quest`, `special` | sandık değildir, okunmaz | — |

* Satır: `<sıra> <eşya> <adet> <değer> [<nadirlik>]`. Eşya yerine `mob` yazarsa ikinci sayı canavarın numarasıdır. Nadirlik sayısını orijinal okur ama hiçbir yerde
  kullanmaz; biz de okumuyoruz. Değer tam sayı olarak okunur (`2.5` → 2, orijinaldeki `strtol`); 0 olan satır sayılmaz. Satırlar 1'den başlar, ilk eksik sırada
  okuma biter; aynı sıra ya da aynı `Vnum` iki kez yazılmışsa ilki geçerlidir.
* Eşyalar çantaya (türünün sayfasına, varsa yığına) girer; yer yoksa oyuncunun ayağının dibine düşer. Sonra sandık bir azalır, sohbete `[LS;35;ad]` / `[LS;204;ad;adet]` yazılır.
* Canavar en çok 5 metre yakında belirir ve saldırgandır; ölünce geri gelmez. Satırı `[LS;1299]`.
* Açılmayanlar: seviyesi yetmeyen oyuncu (`[LS;1013]`), ölü oyuncu (yanıt yok), içeriği tanımlı olmayan sandık (`[LS;56]`, sandık kalır; eşya tablosundaki sandıkların yaklaşık yarısı böyle).
* **Log:** `ITEM_USE`, `detail` = içindekiler (`-> 27001 x2, mob 101 x1`; F4.38b'den beri aynı olanlar toplanır).

**Orijinalden bilinçli farklar:** okunamayan satır uyarıyla atlanır (orijinal bütün dosyadan vazgeçer); `pct` grubunda hiçbir satır tutmazsa sandık boş sayılır ve kalır (orijinal
burada hiç yazılmamış bir değişkeni döndürüyordu; bugünkü dosyada bu durum oluşmaz).

**Taşınmadı:** ~~toplu açma ve içeriğe bakma~~ (F4.38b); F4.38c, sonraya bırakıldı (karar (kullanıcı, 29-12)): anahtarla açılan kutular (`ITEM_TREASURE_BOX`, `ITEM_TREASURE_KEY`); türü sandık olmayıp
içeriği bu dosyadan gelen eşyalar (yılbaşı, sevgililer günü ve beyaz gün eşyaları), 27987 (istiridye); dosyada hiç kullanılmayan `exp`, `slow`, `drain_hp`, `poison`,
`bleeding`, `group` satırları (yazılırsa uyarıyla atlanır); quest'lerin sandık grubu fonksiyonu; açma sayısının sıralamaya yazılması. Açma aralığı
(`g_BoxUseTimeLimitValue`) orijinalde de varsayılan olarak kapalıdır.

Kod: `treasure_chests.rs` (saf), `connection.rs` `open_chests`, `population.rs` `release_from_chest`, `world_population.rs` (dosyanın okunması), `event_log.rs` `chests_opened`.
Testler: `tests/unit/game/treasure_chests.rs` (gerçek dosya dahil), `tests/unit/game/population.rs`, `tests/unit/game/event_log.rs`, `tests/inventory/chests.rs`.

## F4.38b — sandıkları toplu açma ve içeriğe bakma (2026-12-29, commit'lendi)

Karar (kullanıcı, 29-12): yapılsın, client penceresiyle birlikte. Sunucu tarafı burada; pencere Client Geliştirici'ye devredildi.

| Yön | Paket | Düzen | Anlamı |
|---|---|---|---|
| CG | 222 `CHEST_DROP_INFO` | `header`, `u16` hücre | "Bu hücredeki eşyanın içinde ne var?" |
| GC | 222 `CHEST_DROP_INFO` | `header`, `u16` toplam boy, `u32` sandık no; ardından n × (`u8` sayfa 1-5, `u8` yuva 0-74, `u32` eşya, `u8` adet) | Pencerenin içeriği; sandık olmayan ya da içeriği tanımsız eşyada n = 0 |
| CG | 172 `OPEN_CHEST` | `header`, eşya konumu (3 bayt), `i32` adet | Aynı numaralı sandıktan bu kadar aç |

* **İçerik:** en çok 5 sayfa, sayfa 15 sütun × 5 satır. Eşya, boyu kadar boş hücrenin olduğu ilk yere konur (soldan sağa, yukarıdan aşağıya). Canavarlar ve şanslar gösterilmez; sığmayan
  eşya gönderilmez. Boş ya da giyili hücreye yanıt yoktur.
* **Toplu açma:** 1-850 adet, oyuncunun o numaradan bütün yığınları sayılır. Önce sandıklar gider (yer açılır), sonra içindekiler verilir; sığmayan yere düşer. Her sandık ayrı ayrı çekilir
  ve sohbete kendi satırını yazar (orijinaldeki gibi).
* **Yanıtsız kalanlar:** elindekinden fazla, 0 ya da eksi adet; sandık olmayan eşya; ölü oyuncu. Dükkân, depo ya da takas açıkken `[LS;1014]`.
* **Orijinalden bilinçli farklar:** tek açmanın kuralları geçerlidir: seviye denetlenir (`[LS;1013]`) ve bir şey vermeyen sandık kalır (`[LS;56]`); orijinal ikisini de yapmıyordu, içeriği
  tanımsız sandıkları karşılıksız siliyordu. Retlerin koda gömülü Almanca metinleri taşınmadı. 255'ten büyük adet 255 gösterilir. Aynı yığın birçok kez büyürse veritabanına bir kez, son hâliyle yazılır.
* **Log:** bütün açma tek satır: `ITEM_USE`, adet = açılan sandık, `detail` = toplam içerik (sütun 512 karakterdir, uzunu kesilir).

Kod: `treasure_chests.rs` (`open_many`, `contents_packet`), `connection.rs` (`on_chest_open`, `on_chest_contents`), `inventory.rs` (`keep_last_saves`), `event_log.rs`.
Testler: `tests/unit/game/treasure_chests.rs`, `tests/unit/game/event_log.rs`, `tests/inventory/chests.rs`.

## F4.39a — haritaların özel kopyaları (2026-12-30, commit'lenmedi)

Zindanların altyapısı; tasarım ve kararlar `docs/plans/dungeons.md`. Bir haritanın aynı anda birçok kopyası (örneği) olabilir; her kopyanın oyuncusu, canavarı ve yerdeki eşyası ayrıdır.

* **Numara:** `harita × 10000 + sıra` (0-9999, dönerek; kullanımdaki atlanır). Koordinatlar asıl haritanınkidir, client numarayı görmez; paketlerde değişiklik yoktur. Yalnız haritayı barındıran çekirdek kopya açar.
* **Karakter haritasını taşır:** numara artık koordinattan hesaplanmaz, `PlayerCharacter::map_index()` söyler. Paylaşılan haritada adımla değişir; kopyadan yalnız ışınlanarak çıkılır. Mesafe ölçen
  kurallar (vuruş, beceri, ok, demirci, dükkân, takas, yerden alma) haritaya da bakar: kopyalarda koordinatlar üst üste biner.
* **Ayrılınca:** kopyadayken yapılan her kayıt **dışarıdaki** yeri yazar (girmeden önce durulan yer; `exit_*`). Oyundan çıkan ya da bağlantısı kopan oyuncu orada uyanır (orijinal `m_posWarp`).
* **Boş kopya** 300 sn bekler, sonra canavarları ve eşyalarıyla silinir (orijinal `DecMember`). Yüklenmekte olan oyuncu süreyi baştan başlatır; kopya o arada silindiyse aynı yerde ama asıl haritada çıkar.
* **GM komutları:** `/private <harita no>` (en yüksek yetki) kopya açar ve haritanın doğuş yerine götürür; kopya canavarsızdır (`/mob` ile çağrılır). `/warp <ad>` oyuncunun kopyasına götürür, `/goto` kopyada kalır.
  Parti liderinin çağırması da üyeyi liderin kopyasına alır. "Köyde diril" kopyadan çıkarır, haritanın doğuş yerine götürür (orijinaldeki gibi).

**Orijinalden bilinçli farklar:** kopya yalnız içeri gönderilen oyuncuyu kabul eder (orijinal numara var mı diye bakardı; numaralar çekirdekle birlikte baştan başladığından eski kaydı olan biri yabancıların
zindanında uyanabilirdi). Çıkış yeri her girişte kaydedilir (orijinalde çağıran unutursa, örneğin `/warp`, çıkış yeri kopyanın kendisi olurdu). `/private` ile açılan kopya da boşalınca silinir (orijinalde hiç silinmezdi).

**Bu dilimde yok:** canavarların doğması, süre, boss, giriş koşulları (F4.39b); başka çekirdeğin haritası (F4.39c); geri dönme (F4.39d). Kopyadaki oyuncunun logdaki ve yönetimdeki harita numarası kopyanınkidir.

Kod: `map_instances.rs` (saf), `map_regions.rs` (`base_map`, `is_instance`, `map_after_step`, `map_of_stored_place`), `player_character.rs` (`save_table`, `warp_to`), `connection.rs` (`map_of_arrival`, `warp_to`,
`open_private_map`), `world_population.rs` `beat`, `population.rs` ve `ground_items.rs` `clear_map`, `commands.rs` `OpenPrivateMap`.
Testler: `tests/unit/game/{map_instances,map_regions,player_character,population,ground_items,commands}.rs`, `tests/in-game/private_maps.rs`, `tests/in-game/shop.rs`.

## F4.39b — zindana giriş, patron, süre ve çıkış (2026-12-30, commit'lenmedi)

`dungeon_info.json` içindeki zindanlar açılıyor (orijinal `dungeon_info.cpp`, `dungeon.cpp`). Zindan, patronunun numarasıyla anılır; ilki Nemere (6191). Kararlar `docs/plans/dungeons.md`.

* **İstek:** `/dungeon_info create <patron> <0 | 1>` (zindan penceresinin göndereceği satır; herkese açık). 5 saniyede bir (`[LS;4097;n]`), önce "Başvuru gönderildi" (`[LS;4095]`). Eksik satır ve bilinmeyen patron sessizce geçilir.
* **Giriş koşulları, bu sırayla:** 250.000 altın (4099), bekleme süresi (4083), takas / dükkân / depo / yükseltme penceresi kapalı (4085), **alt** seviye (4087), biletler (4091). Üst seviye sınırı yoktur; metindeki ikinci sayı oyunun en yüksek seviyesidir.
* **Bedel, zindan açıldıktan sonra alınır:** altın, biletler, sonraki girişin zamanı (`dungeon.<patron>_cooldown`; GM'ye yazılmaz). Binekle girilemeyen harita ve barındıran çekirdeğin bulunamaması bedelden önce denetlenir.
* **Canavarlar** `data/server/game/dungeon/dungeoninfo/` dosyalarından bir kez doğar ve (tek noktada duranlar dışında) saldırgandır; dosyadaki süre etkisizdir.
* **Bitiş:** patron ölünce en kısa süre ve tamamlama sayısı yazılır (`_fastest`, `_completed`), 15 sn sonra herkes çıkar. Süre dolunca canavarlar silinir, 10 sn sonra çıkılır (orijinal metin 5 dese de). İçeride kalan 5 saniyede bir yeniden çıkarılır.
* **Çıkış yeri** zindanın `base_x / base_y` noktasıdır; içerideyken oyundan çıkan da orada uyanır.
* **Rekor:** patrona vurulan en yüksek tek hasar `_damage` bayrağında durur; zindan dışında da sayılır.
* **Deneme** (`... 1`) yalnız GM'ye açıktır: koşul, bedel, tecrübe, düşen eşya, görev ilerlemesi ve kayıt yoktur; 5 sn sonra çıkılır. Başkasına "There is no such command." yazılır.

**Bu dilimde yok:** haritası başka çekirdekte olan zindan ("This dungeon cannot be opened from here."; bedel alınmaz) ve parti zindanı Archakael (F4.39c); geri dönme, `tp_base`, `dungeon_update` gösterimi, GM `clear` / `reload` (F4.39d);
takas, yükseltme ve depodan sonraki 10 saniyelik ışınlanma yasağı (`g_nPortalLimitTime`; sunucuda hiçbir yerde yok). Başarı ve battle pass taşınmadı.

JSON okuyucusu (`json_text.rs`) elle yazıldı: `src/` tarafında `serde_json` yoktur ve yeni bağımlılık kullanıcı kararıdır.

Kod: `dungeon_catalog.rs`, `dungeon_runs.rs`, `json_text.rs` (saf), `connection/dungeons.rs`, `world_population.rs` (`load_dungeons`, `run_dungeons`), `population.rs` (`spawn_rules_on`, `withhold_rewards_on`, `take_fallen`), `commands.rs` `DungeonInfo`.
Testler: `tests/unit/game/{dungeon_catalog,dungeon_runs,json_text,population,commands}.rs`, `tests/in-game/dungeons.rs` (gerçek veri dosyasının yedi zindanı da denetlenir).

## F4.40 — giyilen kostüm karakter listesinde (2026-12-30, commit'lenmedi)

Karakter seçme ekranı (U20) kostümü `player` tablosunun `costume_armor`, `costume_hair`, `costume_weapon` kolonlarından çizer. Bunlar karakter yaratılırken seçilen numarada kalıyordu.

* **Kural:** gövde, saç ya da silah kostümü takılıysa ilgili alan o eşyanın numarası olur (saçta da eşya numarası, saç numarası değil). Reddedilen kostüm alanı değiştirmez.
* **Çıkarınca alan değişmez** (orijinaldeki gibi): listede son giyilen kostüm kalır. **Karar kullanıcıda;** öneri: çıkarınca 0. Yeri `equipment::ListedCostumes::after_wearing`.
* **Orijinalden fark:** orijinal numarayı yalnız çift tıkta (`char_item.cpp`, `SetPlayerCostumeArmor` ...) ve giyme reddedilse de yazardı. Burada alan gerçekten takılı olana bakar; sürükleyerek giyilen ve bu düzeltmeden
  önce giyilmiş kostüm de (ilk girişte) yazılır.
* db servisi değişmedi: alanları zaten kaydediyor ve listeye önbellekten koyuyordu.
* `/phase_select` listeyi yeniden göndermez (orijinaldeki gibi); aynı bağlantıda seçme ekranına dönen client eski listeyi gösterir. Yeni girişte liste günceldir.

**Aynı eksik binek ve evcil hayvanda da var (yapılmadı):** `mount_vnum` ve `pet_vnum` yaratılıştaki değerde kalır. Orijinal ikisine de **eşya** numarasını yazar: binek kostümü giyilince ve `PET_PAY` eşyası kullanılınca
(`SetPlayerMountVnum`, `SetPlayerPetVnum`). Client bunları henüz çizmiyor.

**`/resetalldata`** alanları olduğu gibi bırakır: eşyalar silinse de listede son giyilen kostüm görünür.

Kod: `equipment.rs` (`ListedCostumes`), `player_character.rs` (`refresh_gear`). Testler: `tests/unit/game/{equipment,player_character}.rs`, `tests/player/persistence.rs`, `tests/database/player_flow.rs`.

## F4.41 — gardırop: indirilen kostüm, kanat, binek ve hayvanlar (2026-12-31, commit'lenmedi)

Kullanıcının indirdiği arşivlerdeki (Saki2 kostüm arşivi ve 10 tekil set) her görünüm oyuna eklendi: 1877 eşya, 146 mob.
Numaraların tamamı: [wardrobe.md](wardrobe.md).

| Tür | Eşya | Numara |
|---|---|---|
| Kıyafet, saç, silah kostümü | 340, 301, 952 | `600000 + set x 100 + sıra` |
| Kanat (`COSTUME_ACCE`) | 138 | 690001-690138 |
| Binek | 72 (mob 21000-21071) | setin içinde |
| Hayvan (`PET_PAY`) | 74 (mob 35000-35073) | setin içinde |

- **Kurallar kış setleriyle aynı** (F4.25): kanat kuşaktır, bineğin mob'u `APPLY_MOUNT`'tadır, eşyalar efsunsuz ve sınırsızdır. Kıyafet ile
  saçın şekil numarası eşyanın kendi numarasıdır. Kanat numarasının son üç hanesi 500'ün altında kalmalıdır (client arka efekti ondan seçer).
- **Eklenmeyenler:** oyunda zaten olanlar (saç 359, kıyafet 228, hayvan 113, binek 93, kanat 76, silah 74) ve aynı görünümün kopyaları; 9 pençe
  (Lycan silahı), 7 kazma / olta görünümü ve 6 aura (kostüm türleri sunucuda yok); "Kutup predatörü"nün üç rengi (eyeri ve koşusu
  olmayan yaban ayısı).
- **Sunucu verisi:** `data/server/proto/*` (sona eklendi), hareketler `data/server/game/monster/<ad>/`.
- **Client verisi:** paketler `hyunasf_wardrobe_1..3` (1,6 GB) ve yeniden kurulan `hyunasf_costume_tables` (artık `shining.txt` de içinde).
  `Index`'te `hyunasf_costume_tables` yerinde (20. sıra) kalmalıdır: en üste alınınca `root` paketinin eski tabloları kazandı. Yeni paketler
  `hyunasf_fix`'ten hemen öncedir; eski dosyaların hiçbirinin kazananı değişmedi (listeyle karşılaştırıldı).
- **Simge:** arşivde simgesi olmayan 73 eşyanın simgesi modelinden çizildi.
- **Arşivde eksik dosyalar:** Noel perisi hayvanının kanat efektleri, Noel ejderi hayvanının ateşi, beş efektli mamutun efekti ve birkaç
  parıltının tek dokusu hiçbir arşivde yok; bunlar o parça olmadan görünür.
- **Yeniden üretmek:** betikler `build/nugano/scripts/` (`all.sh`), git'te değildir.

**Doğrulama:** kurulu paketlerdeki 13.776 dosya kaynağıyla bayt bayt aynı; her yeni eşyanın model, doku, efekt ve hareketi paketlerde izlendi
(yalnız yukarıdaki eksikler). Bütün giyilebilir eşyaların modeli bulunuyor, bütün bineklerin eyeri ve koşusu var (testler). Canlıda (test
hesabı, erkek sura, başsız): Lanetli Bekçi ve Prizma Altın setleri (kıyafet, saç, silah, efekt kanat), Saf Melek ve Samuray Ruhu binekleri,
Samuray Ruhu hayvanı. **Doğrulanmadı:** canlıda öbür sınıflar, kadın karakterler ve kalan setlerin tek tek görünümü; gerçek pencere; özgün
(Wine) client'a kurulmadı.

## F4.42 — gardırop sistemi: kostüm kırma, görünüm kuşanma, şablonlar (2026-12-31, commit'lenmedi)

Kullanıcı isteği; orijinalde karşılığı yoktur. Kararlar, varsayımlar ve client ile konuşulan satırlar: [../plans/wardrobe-system.md](../plans/wardrobe-system.md).
F4.41'in "gardırop"u başka şeydir (eklenen kostüm eşyaları).

**Kayıt** (`tools/docker/mariadb/init/60_wardrobe.sql`, var olan hacimde bir kez elle):

| Tablo | Anahtar | İçerik |
|---|---|---|
| `wardrobe_collection` | karakter + vnum | karakterin görünümleri; kırılan eşyanın numarası, zaman |
| `wardrobe_look` | karakter + yuva | kuşanılan görünümler |
| `wardrobe_preset`, `wardrobe_preset_look` | karakter + numara (+ yuva) | şablonlar; ad UTF-8 bayttır |

Yuva numaraları `LookSlot`tadır (`hyunasf_protocol::wardrobe`) ve kayıtlı oldukları için değişmez. Karakter silinince hepsi gider.

**Mesajlar:** `hyunasf_protocol::wardrobe`, başlık 245 (iki yönde de HyunaSF'nin). Db servisi gardırobu her karakterle birlikte ve **eşyalardan önce** yollar: karakter hiçbir an görünümsüz görülmez. Okunamazsa
giriş bozulmaz; karakter gardıropsuz gelir ve her isteği `busy` alır.

**Kırma bölünmezdir:**

1. Çekirdek eşyayı envanterden çıkarır, bekletir ve db servisine sorar. Eşya için kayıt ya da silme yollamaz: bu arada kullanılamaz, satılamaz, verilemez.
2. Db servisi tek SQL işleminde (transaction) koleksiyona ekler ve eşya satırını siler. Aynı görünümün ikincisini tablonun anahtarı engeller. Önbellekteki eşya yalnız işlem tamamlanınca düşer (`CacheService::exchange_item`);
   o sürede hiçbir eşya yazılmaz, yani gecikmiş bir kayıt silineni geri getiremez. İşlem bitirilirken bağlantı koparsa koleksiyona bakılır.
3. `Broken` gelirse görünüm gardıroptadır (`WardrobeAdded`, olay kaydı `ItemDelete` / `WARDROBE`). `NotBroken` gelirse eşya yerine döner; yeri dolduysa ilk boş yere, o da yoksa yere.

Arada bağlantı koparsa db servisinin kararı geçerlidir: oyuncu bir sonraki girişte ya eşyayı ya görünümü bulur.

**Reddedilenler:** takılı kostüm (`worn`), dışarıdaki hayvanın eşyası (`in-use`), gardıropta olan (`owned`), hücrede başka eşya (`gone`); takas, dükkân, depo, nesne market deposu, yükseltme ya da ejderha taşı penceresi açıkken ve önceki kırma
sürerken `busy`.

**Görünüm yalnız görüntüdür:**

- `refresh_gear` giyilenleri okur, `Wardrobe::dress` seçilen görünümleri üstüne koyar, `visible_parts` parçaları bundan çıkarır. Bonuslar (`worn_gear`) görünümü bilmez; testler puanların değişmediğini sabitler.
- **Silah:** eldeki silahın türü için seçilen görünüm; o türde görünüm yoksa takılı silah kostümü eskisi gibi.
- **Binek:** `mount_vnum()` gerçek binektir (hız, tecrübe bonusu, biniş kuralları); çevreye `shown_mount_vnum()` gider. Yanında yürüyen binek de görünümdekidir.
- **Hayvan:** görünüm değişince dışarıdaki hayvan gidip yeni hâliyle gelir; eşyası ve bonusu değişmez.
- Irk ve cinsiyet hem kuşanırken hem **gösterirken** denetlenir: sınıfı değişen karakterde uymayan görünüm saklı kalır, çizilmez. Kostümün seviye sınırı görünüm için aranmaz (client da aramaz).
- **Kırılabilenler:** başka sınıfın kostümü kırılır, başka cinsiyetinki `wrong-wearer` alır (`equipment::is_for_sex_of`).
- **Karakter listesi** görünümü izler; çıkarılan görünüm listede kalmaz. Gerçek kostümde F4.40 davranışı aynen sürer.

**Cinsiyet değişimi** (`pc.change_sex`, orijinal `CHARACTER::ChangeSex`; quest `item_change_sex`, eşya 71048): karakter aynı sınıfın öteki cinsiyeti olur. Bununla birlikte `pc.get_sex` ve `pc.is_polymorphed` (dönüşme taşınmadı: hep hayır) yazıldı;
bunlar yokken quest eşyayı almadan duruyordu. Orijinaldeki gibi oyuncu yeni bedenini çıkıp girince görür, quest bunu söyler. Orijinalden farklar (karar, kullanıcı, 2026-12-31):

- Gardırop boşalır: koleksiyon, görünüm, şablonlar (`empty_wardrobe`, `WardrobeRequest::Empty`). Db servisi önce karakterin yeni cinsiyetini yazar, sonra dört tabloyu tek işlemde boşaltır. Gerçek kostümlere dokunulmaz.
- Quest onay sorusunun üstünde bunu söyler (`translate.lua` `gameforge.item_change_sex._145_sayReward`, windows-1254).
- `pc.is_married` / `pc.is_engaged` evlilik taşınana dek hep hayır der: evlilere konan yasak o zaman işler.

**GM karakterin gardırobu** (karar, kullanıcı, 2026-12-31: "GM karakterde tüm kostümlerin vb ekli olması gerekir. Oyuna sonradan kostüm eklesem de olması lazım."):

- `slot_of_item` yuva veren ve karakterin **cinsiyetine** uyan her eşya GM'in gardırobundadır (cinsiyet süzgeci: karar, kullanıcı, 2026-12-31); başka sınıfınkiler de listededir. Liste her istendiğinde o anki `BootTables`tan çıkarılır, kaydedilmez: `item_proto`ya eklenen kostüm, servisler tabloyu yeniden okuyunca (yığın yeniden başlayınca) kendiliğinden gelir.
  Varsayım: "GM", `is_game_master()` olan her düzeydir.
- `Wardrobe::is_collected` gerçekten kırılanı, `Wardrobe::has_look` kuşanılabileni söyler. Kırma isteği `has_look`a bakar: GM'de `owned`, öteki cinsiyetin kostümünde `wrong-wearer` alır; hiçbiri yok olmaz. Sınıf ve cinsiyet kuşanırken aynen denetlenir.
- **Karakter listesi:** `without_looks` yalnız kırılanları siler; yoksa GM'in gerçek kostümleri de listeden düşerdi. Kırılmamış bir görünüm çıkarılınca listeden `unlist_looks` ile ayrılır.
- **GM'liği kalkan karakter:** `load_wardrobe` kuşanılanlardan ve şablonlardan kırılmamış görünümleri ayıklar; gösterilmez, client'a adı gitmez. Satırlar veritabanında, görünümler ya da şablon yeniden kaydedilene dek durur; karakter o arada yeniden GM olursa
  geri gelirler. Karakter seçme listesi, karakter bir kez girene kadar GM'ken görünen son kostümü gösterir.
- **Cinsiyet değişimi:** kuşanılanlar ve şablonlar gider, yeni cinsiyetin görünümleri hemen yollanır.
- Gerçek tabloda karakterin cinsiyetine göre yaklaşık 3200-3350 numara, 70 kadar satır (en uzunu 400 baytın altında) eder. Satırlar tek `send` ile gider; client akışında giden kuyruk olmadığı için bir sınıra takılmaz.
- Doğrulama (canlı, başsız, test hesabının GM karakteri): kadın karakterde 3332 görünüm göründü (cinsiyet süzgecinden önce 4374), hiç kırılmamış 671001 kuşanıldı, yeniden girişte duruyordu, çıkarıldı. Kalan dört eşyanın (53233, 53234, 71224, 71225)
  yalnız client'ın `item_list.txt`inde satırı yoktu; 2027-01-01'de eklendi (simge resimleri paketteydi): görünüm sayısı 3336 oldu, girişteki uyarılar kalktı. Tablolarda simgesi olmayan bir kostüm eklenirse client onu gösteremez ve
  her GM girişinde uyarır; sunucu bunu bilemez.

**Bilinen sınırlar:** kuşanma ve şablon kaydı veritabanında başarısız olursa yalnız loga yazılır, oyuncuya söylenmez (`PLAYER_SAVE` gibi). Aynı bağlantıda karakter seçmeye dönünce liste eskidir (F4.40). Özgün (Wine) client'ın penceresi yok; onu kullanan oyuncu
başkalarının görünümünü yine görür.

Kod: `src/game/src/wardrobe.rs` (kurallar), `connection/wardrobe.rs`, `commands.rs` (`UseWardrobe`), `player_character.rs`, `mounts.rs`; db: `handlers/wardrobe.rs`, `repository/wardrobe.rs`, `cache/service.rs`; `src/shared/protocol/src/wardrobe.rs`.
Testler: `tests/unit/game/wardrobe.rs`, `tests/unit/db/cache/service.rs`, `tests/unit/shared/protocol/wardrobe.rs`, `tests/in-game/client_wardrobe.rs` (Rust client ile kır → kuşan → şablon → yeniden giriş), `tests/database/wardrobe_flow.rs`.

**Canlı doğrulama (2026-12-31, başsız client, test hesabı):** kıyafet, saç ve binek kostümü kırıldı; kıyafet ve saç görünümü alttaki gerçek kostümün yerine çizildi; şablon ve görünümler yeniden girişte geri geldi. Cinsiyet
değişimi (71048): uyarı Türkçe göründü, kabul edilince gardırop dört tabloda da boşaldı, başka karakterin koleksiyonu kaldı, yürüyen binek yeniden gerçek bineğe döndü, bir sonraki girişte karakter kadındı. Canlıda denenmeyenler: silah ve hayvan görünümü,
binilen binekte görünüm, ikinci oyuncunun gözünden görünüm, karakter listesi, takılı ve başka cinsiyetten kostümün reddi, karakter silme, Wine client'ı.

**Bulgu (karar kullanıcının):** cinsiyet değişince takılı gerçek kostüm orijinaldeki gibi takılı kalır; öteki cinsiyette modeli olmayan saç kostümü çizilemez (client `ırkın 610302 numaralı saçı yok` der, karakter saçsız görünür).
