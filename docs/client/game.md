# Oyun istemcisi (`hyunasf-app`)

Giriş yapıp karakteri dünyada yürütebilen ilk sürüm. Kod: `src/client/app/src/game/`, pencere kabuğu `src/client/app/src/main.rs`.

## Çalıştırma

```
cd src
cargo run --release -p hyunasf-app                                                # giriş ekranı
cargo run --release -p hyunasf-app -- --login <hesap> --password <şifre> --slot 0  # doğrudan oyuna
```

Uygulama menüsü: **HyunaSF Client (Rust)** (`~/.local/share/applications/hyunasf-rust-client.desktop`); derlenmiş
`build/release/hyunasf-app` ikilisini çalıştırır (kaynak değişince `cargo build --release -p hyunasf-app` gerekir),
çıktısı `/tmp/hyunasf-rust-client.log` dosyasına gider.

Sunucu ve kanallar `src/client/app/servers.conf` listesinden gelir (yerel geliştirme yığını); ayar dosyasının yanına konan
`servers.conf` onun yerine geçer, `--host`, `--auth-port`, `--channel-port` ikisini de ezer (`docs/client/ui.md` "Giriş ekranı"). Aynı hesap başka bir yerde (ör. Wine client) oyundaysa sunucu `ALREADY` ile reddeder.

Pencere açmadan otomatik deneme (tek kare PNG yazar; `--walk`, `--say`, `--zoom`, `--attack`, `--pickup` isteğe bağlı):

```
env -u WAYLAND_DISPLAY -u DISPLAY ../build/release/hyunasf-app --login <hesap> --password <şifre> --slot 0 \
    --screenshot /tmp/game.png --seconds 3 --walk 900,-600 --say "merhaba" --zoom 8
env -u WAYLAND_DISPLAY -u DISPLAY ../build/release/hyunasf-app --login <hesap> --password <şifre> --slot 0 \
    --screenshot /tmp/fight.png --seconds 6 --attack --pickup --zoom 5
```

`--attack` en yakın canavara yürüyüp süre boyunca saldırır. Çıktıdaki `dövüş:` satırı savurma, bildirilen vuruş,
görülen hasar sayısı ve ölüm sayılarını; `seçim:` satırı en yakın canavarın ekrandaki yerine tıklamanın hangi
varlığı seçtiğini yazar (fare tıklamasının ışın hesabını gerçek kamerayla doğrular).

`--pickup` erişimdeki (9 m) alınabilir her eşyayı yerden alır. Çıktıdaki `eşya:` satırı yerde görülen eşya, gönderilen
alma isteği, yerden kalkan eşya sayılarını, o an yerde duranların adlarını ve yang miktarını; `eşya seçimi:` satırı
yerdeki bir eşyanın ekrandaki yerine tıklamanın onu bulup bulmadığını yazar.

## Kontroller

| Girdi | Ne yapar |
|---|---|
| `W` `A` `S` `D` / ok tuşları | kameraya göre yürür |
| Sol tık (zemine) | basıldığı an tıklanan yere yürür; tuş basılı kaldıkça imlecin gösterdiği yere yürümeyi sürdürür |
| Sol tık (canavara / metin taşına) | hedef seçer, yanına yürür, bir kez vurur; tuş basılı kaldıkça komboyu sürdürür |
| Sol tık (NPC'ye / oyuncuya) | yalnızca hedef seçer |
| Sol tık (yerdeki eşyaya ya da adına) | yanına (3 m) yürür ve alır |
| `Z` | 9 m içindeki en yakın eşyayı alır |
| `Boşluk` | durduğu yerde, baktığı yöne saldırır (basılı tutunca kombo) |
| `Boşluk` + `W` `A` `S` `D` | saldırırken yön tuşu basılıysa bir sonraki savurma o yöne (kameraya göre) döner; karakter yürümez, savurmanın kendi adımıyla o yöne ilerler |
| `Q` / `E` (basılı) | kamerayı karakterin çevresinde sola / sağa çevirir (saniyede 90°); yürürken ya da yön tuşuyla saldırırken karakter de kamerayla döner |
| `Esc` | hedefi bırakır |
| `1` `2` `3` `4`, `F1` `F2` `F3` `F4` | hızlı erişim çubuğunun o slotundaki eşyayı / beceriyi kullanır (slota sağ tık da aynısı) |
| `Shift` + `1`..`4` | hızlı erişim çubuğunun o sayfasını açar |
| Eşyayı / beceriyi slota taşıma | slot onu gösterir; slottan dışarı bırakma slotu boşaltır |
| `C`, beceri sayfası, ikona sağ tık | beceriyi kullanır (hedef uzaktaysa önce yanına yürür) |
| `Ctrl` + `G` | bineğe biner / iner (`/ride`; bkz. "Binekler") |
| `R` / `T` (ölüyken) | olduğu yerde / şehirde canlanır (`/restart_here`, `/restart_town`) |
| Sağ ya da orta tuş + sürükle | kamerayı karakterin çevresinde döndürür; imleç o sırada gizlenir ve basıldığı yerde kalır (bkz. "Fare düğmeleri") |
| Sağ ya da orta tık (sürüklemeden) | yalnızca hedef seçer, karakter yerinden oynamaz |
| Görev çubuğunun yanındaki iki fare düğmesi | sol ve sağ tuşun işini seçtirir (yürü + saldır, otomatik saldırı, kamera) |
| Tekerlek | yakınlaş / uzaklaş |
| `Enter` | sohbet penceresini açar; `Enter` satırı gönderir (pencere açık kalır), boş satırda `Enter` ya da `Esc` kapatır; `←` `→` `Home` `End` yazının içinde gezdirir, `Delete` / geri sil siler (ayrıntı `docs/client/ui.md` "Sohbet") |
| `↑` / `↓` (sohbet satırı açıkken) | `↑` her basışta bir önceki gönderilen satırı getirir, `↓` ileri gelir; en yeniden sonra yazılmakta olan satıra döner. Geçmiş ışınlanınca, karakter değişince ve oyun kapanınca sıfırlanır (kullanıcı kararı, 2026-12-18) |
| Giriş ekranı | `Tab` alan değiştirir, `Enter` şifreye geçer ya da giriş yapar, `F1`-`F4` kayıtlı hesapla girer, `↑` / `↓` kanal seçer, `Esc` bağlanmaktan vazgeçer |
| Karakter seçme ekranı | ok tuşları ve `1`-`4` yer seçer, `Enter` oyuna girer, `Esc` silme sorusunu kapatır, yoksa giriş ekranına döner |
| Yükleme ekranı | `Esc` giriş ekranına döner |

## Katmanlar

| Modül | Sorumluluk |
|---|---|
| `network` | Sunucu bağlantısı kendi iş parçacığında (tek iş parçacıklı tokio); oyunla `NetworkCommand` / `NetworkEvent` kanallarıyla konuşur. Auth → kanal → karakter seçimi → oyun; ışınlanmada (`GC_WARP`) yeni çekirdeğe aynı anahtarla yeniden bağlanır. |
| `chat_history` (saf) | Gönderilen sohbet satırları (en çok 50; boş satır ve en yeniyi tekrar eden satır eklenmez) ve ok tuşlarıyla içlerinde gezinme. Işınlanma ve yeni oturum geçmişi siler. |
| `world_state` (saf) | Çevredeki varlıklar (konum, yürüyüş enterpolasyonu, ad, parçalar), yerdeki eşyalar (konum, sahip), oynanan karakterin puanları, sohbet satırları. |
| `ground_item_pose` (saf) | Yerdeki eşyanın düşüşü ve duruşu: 1 m yukarıdan 0,3 sn'de takla atarak iner, en ince yüzü yere gelecek şekilde yatar, rastgele döner, eğime uyar. Rastgelelik eşyanın vid'inden türetilir. |
| `player_combat` (saf) | Karakterin dövüşü: gönderildiği rakibe yürüme (gövde kenarına 150 cm), kombo adımları (`NextComboTime`'dan sonra sıradaki adım, son adımdan sonra baştan), saldırı hızıyla tempo, vuruş anı (hareket betiğinin ilk vuruş penceresi). |
| `actor_animation` | Bir varlığın hangi hareketi oynadığı: bekleme / yürüme döngüsü, üstüne bir kez oynayan saldırı, hasar ve ölüm; geçişler ve bekleme varyantları: "Hareket geçişleri". Klibi çağıran verir, bu yüzden paketsiz test edilir. |
| `player_movement` (saf) | Karakterin yürümesi: tuş yönü ya da tıklanan hedef, engelli zeminde kayma/durma, sunucuya 0,2 sn'de bir konum bildirimi (`FUNC_MOVE`), durunca `FUNC_WAIT`. Hız = 450 cm/sn × hız puanı / 100 (`run.msa`). |
| `atlas` (saf) | `atlasinfo.txt`: oyun dünyası konumu → harita adı + harita içi konum. |
| `actor_catalog` | Irk numarası → model dosyası + bekleme / yürüme / koşma hareketleri (oyuncular kökteki `.msm` + client'ın hareket tablosu, diğerleri `npclist.txt` + ırk klasöründeki `.msm` ve `motlist.txt`). |
| `game_scene` | `MapWorld` (arazi + binalar) + varlıkların animasyonlu gövdeleri (`AnimatedModel`; dururken bekleme, hareket ederken koşma/yürüme, hız puanına göre tempo; 120 m'den uzaktakiler çizilmez) + karakteri izleyen yörünge kamerası + zemin seçimi (bakış ışını). |
| `game_client` | Ekranlar (giriş, karakter listesi, yükleniyor, oyun), girdi, HUD ve sohbet metinleri. Pencereden bağımsız; pencere kabuğu ve ekran görüntüsü kipi aynı türü sürer. |

`MapWorld` (`src/client/app/src/map_world.rs`) harita görüntüleyiciyle ortaktır.

## Sunucu ile ilgili bilinenler

- Konumu client belirler; sunucu yalnızca aktarır ve kaydeder (çıkışta DB'ye yazılır).
- Yön açısı: 0° = +y, 90° = +x (oyun dünyası eksenleri); paketlerde 5 derecelik birim.
- Sunucu yalnız oyuncu ve NPC adlarını `CHAR_ADDITIONAL_INFO` ile gönderir. Canavar, metin taşı ve diğerlerinin adı
  orijinaldeki gibi client'ın kendi tablosundan gelir: `locale/tr/mob_proto` (`MonsterNameTable`, Windows-1254).
- Yerden alma mesafesini sunucu da denetler (9 m); sahibi başkası olan eşyayı 30 sn boyunca vermez.

## Dövüş

Orijinal client'taki gibi dövüşe client karar verir, sunucu hasarı hesaplar:

| Olay | Paket |
|---|---|
| Hedef seçme | `CG_TARGET`; sunucu canavarın canını `GC_TARGET` ile yanıtlar |
| Savurma başlar | `CG_MOVE` `FUNC_COMBO`, argüman = kombo adımının hareket numarası (`COMBO_ATTACK_1` = 14 …); çevredekiler savurmayı görür |
| Vuruş anı | erişilen her rakip için `CG_ATTACK` (tür 0) |
| Hasar | `GC_DAMAGE_INFO` (uçan sayı + irkilme hareketi), oyuncuya `GC_CHARACTER_POINT_CHANGE` |
| Ölüm | `GC_DEAD` (ölüm hareketi, son pozda kalır); ceset 2 sn sonra `GC_CHARACTER_DEL` ile kalkar |
| Canavar saldırısı | `GC_MOVE` `FUNC_ATTACK` (normal saldırı çeşitlerinden biri oynar) |

**Saldırıyı yönlendirme** (2026-12-06): saldırı tuşu basılıyken yön tuşlarının (kameraya göre) gösterdiği yön
savurmaya verilir (`CombatSituation::steered_facing_degrees`). Orijinaldeki gibi (`CPythonPlayer::NEW_Attack` yönü
`CActorInstance::InputComboAttackCommand`'a verir, o da `__RunNextCombo`'da uygular) dönüş savurmanın ortasında değil,
kombonun bir sonraki adımı başlarken olur. Gövde yeni yöne atlamaz, 0,1 sn'de döner (`SwingTurn`; orijinalde `ComboAttack` → `BlendRotation(…, 0.1)`); vuruş hesabı ise ilk andan yeni yönle yapılır. Tıklanıp yanına gidilen rakip erişimdeyse o kazanır. `Q` / `E` kamerayı
çevirdiği için yön tuşu basılıyken saldırı da kamerayla birlikte döner. Başsız denemek için `--input` adımları
`press:<tuş>` / `release:<tuş>` (tuş basılı kalır); çıktıdaki `yön:` satırı karakterin ve kameranın açısını yazar.

**Savurmanın adımı** (2026-12-08): her kombo adımı karakteri baktığı yöne, hareket betiğindeki `Accumulation` kadar
(tek el kılıçta 85-145 cm) ileri taşır; yol hareketin süresine eşit dağılır, bir sonraki adım erken başlarsa kalanı
gidilmez (`CombatStep::carry_distance`, orijinalde `CActorInstance::AccumulationMovement`). Engelli zemin ve
başkasının gövdesi adımı durdurur (`GameScene::carry_player_forward`, orijinalde `CInstanceBase::CheckAdvancing`).
Adım için ayrı konum bildirimi gitmez; sunucu yeni konumu bir sonraki savurmanın ya da yürüyüşün paketinden öğrenir.
Başka oyuncuların ve canavarların savurmaları henüz onları taşımaz.

### Yay ve ok (2026-12-23)

Eldeki silah yaysa düz saldırı (tıklama, basılı tutma, `Boşluk`) ok atar. Kurallar saf modüldedir (`game/archery.rs`);
savurmanın kendisi `player_combat.rs` içindedir (`CombatSituation::archer`).

| An | Paket / görünüm |
|---|---|
| Atış hareketi başlar | `CG_FLY_TARGETING` (kime), `CG_MOVE` `FUNC_COMBO` |
| Hareketin `Fly` anı (dişi ninjada 0,85, erkekte 0,56 sn; saldırı hızıyla kısalır) | `CG_SHOOT` tür 0; ok yaydan çıkar. `CG_ATTACK` gitmez |

- **Menzil:** 2400 cm + yay menzili puanı (nokta 34) + hedefin gövde yarıçapı; sunucunun kabul ettiği mesafeyi (2500 + puan x 100)
  aşmaz. Hedef uzaktaysa karakter menzile kadar yürür, durur, döner, atar; mesaj yoktur. Saldırı tuşu yürütmez.
- **Atılamıyorsa** karakter yürümez ve savurmaz, neden sohbette yazar (aynısı 3 sn içinde yinelenmez): ok / sadak yok "Bir oka ihtiyacım var.",
  saldırı tuşunda hedef yok "Hedef kim?", karakter ya da hedef güvenli bölgede (haritanın `BANPK` özniteliği).
- **Beceriler:** hareketinde yalnız `Fly` olayı olanlar (46, 47, 48, 50) `CG_SHOOT`, vuruş penceresi olan 51 `CG_ATTACK` ile bildirilir;
  gerçek paket verisiyle testi `actor_catalog`'da. Hedef, hareket başlarken de bildirilir: çevredekilerin oku çizebilmesi buna bağlı.
- **Art arda ok (46):** hareketin orta bölümü (`.msa` `LoopData`) tekrarlanır, her turda bir ok çıkar. Tur sayısı `skilldesc.txt`
  17. sütundaki formüldür, yalnız 46'da dolu: `2 + floor(6 * SkillPoint)` (seviye 1'de 2, seviye 20'de 5 ok). `CG_MOVE` `arg`'ının alt
  4 bitiyle gider, izleyenler aynı sayıda ok görür. Formülü olmayan beceride hareketin kendi sayısı geçerlidir (sura heukma 2, şaman
  buhwal 5, inma 4, sohwan 3). Oklar görüntüdür: sunucu özgünde de Rust'ta da **bir** hasar verir (`iMaxHit` 1), ok sayısı hasar formülünün
  içindedir. Kod: `app/src/motion_loop.rs` (saf), `skill_use::motion_pass_count`.
- **Beceri menziline yay menzili puanı eklenmez (bilinçli fark):** özgün client ekler ama özgün sunucu da Rust sunucusu da
  (`connection.rs` `hit_with_skill`) puanı saymadan `menzil + 50` cm'den uzağa vurmaz; eklense SP ve bekleme gider, hasar olmaz. Önce
  sunucunun değişmesi gerekir (karar kullanıcının).

Bilinçli farklar: özgün mesajı karakterin üstünde yazar, burada beceri retleri gibi sohbettedir; güvenli bölge atış mesajı özgünde
Python tarafında işleyicisi olmadığı için hiç görünmez, burada görünür. SP yetmeyince (hançer grubu, ok başına 5 SP) sunucu atışı
sessizce düşürür, client özgündeki gibi bunu önceden denetlemez.

### Uçan nesneler: oklar (2026-12-23)

Bir hareketin `Fly` olayı, aktör birini hedef aldıysa `.msf` nesnesini uçurur; kendi okumuz da çevredeki oyuncularınki de aynı yoldan
çizilir. Nesne yalnız görüntüdür, hasarı sunucu `CG_SHOOT` ile verir.

| Katman | Yer |
|---|---|
| Hedef: `GC_FLY_TARGETING` yenisiyle değiştirir, `GC_ADD_FLY_TARGETING` sıraya ekler | `ServerEvent::FlightAimed`, `Actor::flight_targets` |
| Hareketin `Fly` anı, kemik ve kayma | `MotionClip::launches`, `ActorAnimator::attack_progress` |
| Uçuş (saf): güdüm, ivme, menzil, delme, patlama, kuyruk | `game/flying_object.rs` (`CFlyingInstance`, `CFlyTrace`) |
| Yükleme, havadakiler, çizim | `game/flying_objects.rs` |
| Okun gövdesi (`.mde`) | `effect/effect_mesh.rs` okur, `effect_mesh_animation.rs` (saf) kareyi seçer, `LoadedEffect::draw_meshes` çizer |

Ok hedefin gövde merkezine gider (hedef yoksa yerin 60 cm üstüne) ve 20 cm yaklaşınca patlama efektini bırakır. Hedef yolda kaybolursa
son yerine uçar. Sadak takılıyken düz atış (binekte her atış) `FLY_QUIVER_ATTACK_NORMAL` kullanır; başkasının sadağı pakette olmadığı
için onlarda hareketin kendi oku görünür. Başsız koşuda `uçan nesne:` satırı ne uçtuğunu, kaçının isabet ettiğini yazar.

Özgünden fark: başlangıç noktası karakterin baktığı yöne göre döndürülür (özgün kemiğin yerini döndürmeden ekler). Eksik: yolda başka
canavara ya da binaya çarpma (`HitOnAnotherMonster`, bina için `HitOnBackground`; oklarda ikisi de kapalı).

**Sunucunun uçurduğu ışıklar (`GC_CREATE_FLY`):** can / mana çalma, vuruşta geri kazanım ve öldürünce kazanımda canavardan oyuncuya
uçar. Paket `ServerEvent::FlightSent` olur; `kind` bir `FLY_*` numarasıdır, `.msf` dosyası onun tablosundan gelir. Yeri ve başlangıcı
`game/sent_flight.rs` (saf) söyler, sonrası oklarla ortaktır. İki karakterden biri görünürde değilse hiçbir şey çizilmez
(`CFlyingManager::CreateIndexedFly`).

Bilinçli sadeleştirmeler (orijinalden farklı):

- **Vuruş alanı:** orijinal, silahın savrulma yolunu rakiplerin çarpışma küreleriyle keser. Burada karakterin
  baktığı yönün iki yanına 100° ve gövde kenarına 220 cm içindeki rakipler vurulur; hareket betiğinde
  `HitLimitCount` varsa en yakın o kadarı.
- **Kombo türü:** her zaman tür 0 (silahlı 4 adım). Uzun kombolar sunucunun henüz vermediği beceriye bağlı.
- **Gövde yarıçapı:** çarpışma küreleri yerine modelin taban kutusunun kısa kenarının yarısı (30–250 cm).
- **İrkilme:** orijinalde vuran client çarpışmada oynatır; burada sunucunun hasar paketi tetikler. İtilme, yere
  düşme (`DAMAGE_FLYING`), sersemleme ve vuruş efektleri yok.

## Binekler (2026-12-22)

Sunucu kimin neye bindiğini `mount_vnum` ile söyler (`CHAR_ADDITIONAL_INFO`, `CHARACTER_UPDATE`; hayvanın mob
numarası, yayayken 0). Kaynak: `CInstanceBase::SHORSE`, `CActorInstance::__AttachHorseSaddle`, `__SetMotion`.

* **Görünüm** (`game_scene.rs` `MountVisual`): hayvan kendi modeli ve hareketleriyle çizilir, binicinin gövdesi
  hayvanın `saddle` kemiğine asılır ve onunla sallanır. Binicinin silahına uyan binekli hareket kümesi
  (`HORSE_*`) kullanılır; kümede olmayan hareket yaya kümesinden değil `HORSE`'tan alınır. Binicinin başlattığı her hareket
  hayvanda da başlar; hayvanda yoksa süren hareketi devam eder. Ölünce binici eyerden iner.
* **Saldırı ve irkilme biniciyle birlikte biter** (düzeltme, 2026-12-27; `ActorAnimator::update_under_rider`, bütün biniciler için):
  hayvan bu hareketlere ancak binicisi onları oynarken eşlik eder. Önceden kendi klibinin sonunu bekliyordu: hayvanın saldırısı 6 saniyeye
  kadar sürer (20601: 5,33 sn; binicininki en çok 1,5 sn) ve binici yola çıktığında hayvan o pozda kayıyordu. Yola çıkan hayvan, binicisi
  hareketini bitirmemiş olsa da koşar. **Orijinalden fark:** özgün client'ta koşarken vurulan oyuncunun hayvanı da irkilir ve o sırada
  ilerlemez; burada vuruş kimseyi durdurmadığı için hayvan koşmayı sürdürür, yalnız binici irkilir.
* **Kostümlü binici** (düzeltme, 2026-12-22): dururken eyerin 93 cm üstünde kalıyordu; animasyonun "konum 0" diyen
  eğrisi yerine gövdenin duruş pozu alınıyordu (`formats.md` "Kimlik eğrisi"). Kalça artık eyerdedir.
* **Bekleme** (düzeltme, 2026-12-24): bekleme başlarken 29 bineğin bir kemiği 1 cm'den fazla sıçrıyordu; neden eğri okuyucusuydu
  (`formats.md` "Ara değer hesabı"). 20601'in `wait1` hareketi düzgün okununca da gövdeyi 16 cm indirir, özgünde de öyledir; bu
  yüzden `motlist.txt`'inden çıkarıldı (karar: kullanıcı, 2026-12-24) ve hep `wait` oynar. Dosya `hyunasf_costumes` paketindedir.
* **Hız:** binicinin hızı hayvanın koşusudur: koşu `.gr2`'sindeki `LoopTranslation` / süre
  (`Animation::carrying_speed`), hareket hızı puanıyla çarpılır (71124: 884 cm/sn; yaya 450).
* **Dövüş:** binek kombosu üç adımdır ve son adımdan sonra ikinciden sürer (1, 2, 3, 2, 3 …). Silahsız binici
  saldıramaz. Hançer +160, yelpaze +180, çan +80 cm uzağa erişir.
* **Savuran binici yerinde kalır** (düzeltme, 2026-12-27): özgün client'ta biniciyi hayvanın hareketi taşır (`AccumulationMovement`) ve
  hiçbir bineğin saldırısı yer değiştirmez (tarama testi). Önceden binicinin betiğindeki `Accumulation` uygulanıyordu: ninja ve
  lycan kılıç / hançerle, erkek ninja yayla da, her savurmada 140-148 cm ilerliyordu. Yayada savurma adımı aynen sürer.
* **Beceri** (`skill_use::check_riding`): binekteyken yaya becerisi başlamaz, sunucuya da gitmez; "Bunu at sürerken
  kullanamam." yazar. At becerileri binek ve 20. seviye binicilik (109) ister. **Orijinalden fark (bilerek):** özgün
  client binicilik seviyesi yetmeyen binicinin her becerisini sessizce yok sayar.
* **Yeniden gelen `CHARACTER_ADD`:** sunucu binince / inince karakteri yeniden ekler. Görünen oyuncunun yürüyüşü,
  yönü, duygusu, hedef olması ve eski görünümü korunur; yalnız duran oyuncu sunucunun yerine konur. Oynanan karakterin
  yönü yalnız ilk eklemede sunucudan alınır.
* **İsmin yeri (karar: kullanıcı, 2026-12-22; orijinalden fark):** isim eyerin yüksekliğinden 100 cm eksiği kadar,
  en az 100 cm yükselir (`rider_raise`); özgün client hayvanın boyunu bilmediğinde hep 100 cm alır, çok yüksek
  binekte isim binicinin bacağına düşerdi. Eyer yüksekliği bekleme hareketinin ilk karesinden ölçülür.
* **Yaya koşu hızı (karar: kullanıcı, 2026-12-22):** bütün ırklarda 450 cm/sn kalır; `.gr2` verisindeki farklar
  (kadın savaşçı 485, kadın sura 468) bilerek kullanılmaz.
* **Geçiş** (2026-12-24): binince yanda yürüyen hayvan olduğu yerde solar, binici ile altındaki hayvan birlikte belirir;
  inince binici ile yandaki hayvan birlikte belirir. Kural bütün varlıklarındır: "Belirme ve kaybolma".
* **Sunucunun retleri** sohbet satırıdır.
* **Çıktı:** `karakter:` satırı `yaya` ya da `binek N, eyer … cm yukarıda, koşusu … cm/sn` yazar.

**Veri** (eşya tablosundaki 110 farklı binek; tarama testi `every_mount_of_the_item_table…`): 2 bineğin modeli
paketlerde yok (20289, 20290: `easter_2023_rabbit_3` / `_4`; eşyalar 71271, 71272), binici yaya görünür. Owsap
arşivinde de bulunamadı (`docs/setup/extern.md`). Dört civciv (20235, 20237, 20241, 20242) önce "eksik" sayılmıştı,
yanlıştı: ırkın temel modeli yok ama ilk şeklinin modeli var ve özgün client önce onu yükler
(`CActorInstance::SetShape`); `actor_catalog::model_file_of` artık aynısını yapar. Şeklin doku değişimleri de (`SourceSkin` / `TargetSkin`; aynı modelin
başka rengi) uygulanır (`actor_catalog::skins_of`, 2027-01-01): 622 canavar, NPC, binek ve hayvan numarası rengini buradan alır.
Hedef dokusu hiçbir pakette olmayan değişim, özgündeki gibi atlanır (yalnız 20364).
20296'nın koşu betiği bozuk (`formats.md` "Okunamayan dosyalar"): koşu hareketi yok, yaya hızıyla gider.

**Bilinen / taşınmayan:** toz efekti, hayvanın bekleme
çeşitleri ve at komutları (`Ctrl` + `J` / `H` / `B` / `F`) yok.

**Doğrulama:** birim testleri; test sunucusunda başsız: `Ctrl+G` ile binme, bekleme, koşu, canavara vurma, inme, yeniden
girişte binekli, beceri ve duygu reddi, dört ayrı binek; 2026-12-22 akşamı civciv 20235 ve gergedan 32003
(isim binicinin başının üstünde); 2026-12-27'de 20601 ile koş, savur, bırak, koş (Sura): savururken konum değişmiyor, sonra bacaklar koşuyor;
23 Aralık'ın ikilisi aynı adımlarda kayıyor. **Doğrulanmadı:** gerçek pencere, binekte savuran ninja / lycan (test hesabının ninjasının bineği yok), başka
bir oyuncunun bineği, binekte ölüm, binekten bineğe sağ tıkla geçiş, `[LS;501]`, `[LS;1130]`, `[LS;4257]`, `[LS;883]`
ve `[LS;1044]` retlerinin canlısı (metinleri client tablosunda var).

## Belirme ve kaybolma (2026-12-24)

Bütün varlıklar (oyuncu, canavar, NPC, taş, hayvan) saydamdan opaklaşarak belirir ve saydamlaşarak kaybolur. Saf kural
`game/actor_fade.rs`; kaynak `CInstanceBase::Create`, `CActorInstance::__BlendAlpha_Update`, `NetworkActorManager.cpp`,
`CInstanceBase::DeleteBlendOut` / `UpdateDeleting`.

| Olay | Özgündeki gibi |
|---|---|
| Görüş alanına girme | 0'dan 1'e 0,5 saniyede, doğrusal |
| Sunucunun silmesi (`CHARACTER_DEL`) | 1'den 0'a saniyede 1,5 (yaklaşık 0,67 sn); isim hemen kalkar, süren hareket ve yürüyüş devam eder |
| Oynanan karakterin silinmesi | geçişsiz |
| Binme, inme, binek değiştirme | eski görünüm bir anda gider, binici ve hayvan birlikte 0'dan belirir |
| Zırh, silah, saç, kuşak değişmesi | geçiş yok (`ChangeArmor`); süren bir geçiş kaldığı yerden sürer |
| Gelinlik / damatlık giyenin belirmesi | geçişsiz (`IsWearingDress`) |
| Gölge | opaklık 0,5'in altındayken düşmez (`RenderToShadowMap`) |
| Silah parıltısı, GM işareti, süren efektler | solmaz; varlık bitince kesilir |

* **Solan varlık dünyada değildir:** silinen varlık `WorldState`'ten hemen çıkar, gövdesi ve efektleri
  `GameScene::leaving_actors` listesine geçer. Bu yüzden seçilemez, tıklanamaz, vurulamaz ve sayılmaz; aynı `vid` ile yeniden
  gelen varlık kendi gövdesiyle belirir, eskisi yanında solmayı bitirir.
* **Çizim:** `docs/client/render.md` "Saydamlaşan gövdeler".
* **Özgünden korunan davranış:** belirmesi bitmeden silinen varlık önce tam opak olur, sonra solar (`DeleteBlendOut` alfayı 1 yapar).
  Karar (kullanıcı, 2026-12-24): şimdilik böyle kalsın; gerçek pencerede göze batarsa solma o anki opaklıktan başlatılır
  (`ActorFade::leaving`).
* **Çıktı:** `geçiş:` satırı o an beliren ve kaybolan ırkları opaklıklarıyla, şimdiye dek kaç varlığın solduğunu yazar.

**Doğrulama:** birim testleri, ekran dışı çizim testi; canlıda başsız (`--seconds 1 --zoom 4 --input "wait:1;press:control;key:g"`):
binerken binici ve binek %42 opakken yandaki hayvan %69, inerken ikisi birlikte %42 ve %80; karelere bakıldı.
**Doğrulanmadı:** gerçek pencerede akıcılık, başka oyuncunun binmesi, aynı `vid` ile yeniden belirme, gelinlik.

## Fare düğmeleri (2026-12-22)

Sol ve sağ tuşun işini oyuncu seçer. Kaynak: `PythonPlayerInputMouse.cpp` (`NEW_SetMouseState`), `uitaskbar.py`. Saf
model `game/mouse_controls.rs`; ekran `docs/client/ui.md` "Fare düğmeleri".

| İş | Davranış | Hangi tuş |
|---|---|---|
| Yürü + saldır (`move-and-attack`) | imlecin yerine yürür, üstüne basılan rakibe tuş basılı kaldıkça saldırır | sol (varsayılan), sağ |
| Otomatik saldırı (`automatic-attack`) | aynısı, ama saldırı tuş bırakılınca da rakip ölene kadar sürer | sol |
| Kamera (`camera`) | sürükleyince kamera döner, sürüklemeden bırakınca hedef seçer | sol, sağ (varsayılan); orta tuş her zaman |

* **Otomatik saldırıyı bitirenler:** rakibin ölmesi ya da gözden kaybolması, yere / eşyaya / başka birine basmak,
  karakterin ölmesi, duygu göstermesi, ışınlanma, hedefi bırakmak. Yön tuşları yalnız ara verdirir: tuş bırakılınca saldırı
  sürer (orijinaldeki gibi). Uzaktaki hedefe yürünen beceri önce gelir.
* **İmlecin yerinde kalması:** kamera dönerken `GameClient::camera_anchor` imlecin duracağı yeri söyler, pencere
  kabuğu (`main.rs`, `PointerHold`) imleci gizler ve tutar. Wayland'de imleç kilitlenir; kilidi olmayan X11'de pencereye
  hapsedilip her hareketten sonra yerine konur (orijinalin yolu). Dönüş farenin ham hareketinden hesaplanır,
  işletim sisteminin imleç ivmesi buna katılmaz.
* **Orijinalden farklar:** `Esc` ile hedefi bırakmak otomatik saldırıyı da bitirir. Kamera tuşuyla ileri geri gidip
  başladığı yere dönmek tık sayılmaz (orijinal yalnız toplam kaymaya bakar). Sağ tıkla oyuncu menüsü, sağ tuşun
  "beceri kullan" işi ve `Ctrl` + sol tıkla yerinde saldırı yok.
* **Başsız deneme:** `press-button:right;drag:400,-60;release-button:right`, `click-actor:<ırk no>`; çıktıdaki `fare:`
  satırı seçili işleri ve imlecin tutulup tutulmadığını yazar.

**Doğrulama:** birim testleri; canlıda başsız: metin taşına tek tıkla 8 saniyede otomatik saldırıda 15, normal kipte 1
savurma; sağ tuşla kamera 180°'den 65°'ye döndü. **Doğrulanmadı:** gerçek pencerede imlecin gizlenip kilitlenmesi ve
dönüş hızının hissi (başsız koşuda imleç yoktur).

## Yerdeki eşyalar

| Olay | Paket |
|---|---|
| Eşya yere düştü / görüş alanına girdi | `GC_ITEM_GROUND_ADD` (vid, vnum, konum; yang için vnum 1) |
| Eşyanın sahibi | `GC_ITEM_OWNERSHIP` (ad; boş ad = herkes alabilir) |
| Eşya alındı / kayboldu | `GC_ITEM_GROUND_DEL` |
| Yerden alma | `CG_ITEM_PICKUP` (vid) |

Eşya, `item_list.txt`'teki kendi modeliyle, modeli yoksa keseyle (`item_bag.gr2`) çizilir; üstünde adı (`item_proto`,
beyaz), sahibi varken bir üst satırda `Sahibi: <ad>` (sarı) yazar. Başkasına ait eşyaya uzanınca istek gönderilmez,
sohbete bilgi satırı düşer. Orijinalden farklar: sahiplik satırı orijinalde `<ad>'in` biçiminde (yerel ek metni);
parti üyesinin eşyasını alma (parti yok), düşme sesi ve düşen eşya efekti yok; alma filtresi yok.

## Işık ve ton (orijinal client'ın shader yolu)

Orijinal client oyuncuya sabit işlevli D3D ışığını değil, kendi shader yolunu gösterir (`GameShaders/*.hlsl`,
`Frustum::dynamicLight == 3`). Ton buradan gelir; Rust client aynı formülleri kullanır (`render/src/shaders/frame.wgsl`,
sabitler `EnvironmentView` içinde, `app/src/map_loading.rs`):

| Ne | Formül (kaynak) |
|---|---|
| Güneş yönü | ortam dosyasındaki arka plan ışığı, z x 1,5, birim uzunluğa getirilmez; arazi, bina ve karakter aynı yönü kullanır |
| Arazi | doku x güç x 1,25 x (0,01 + 0,2 x (kabartma normali · güneş)); güç gökyüzü dosyasına göre (c1'de 6). Yamaç eğimi ışığa girmez; kabartma, dokunun normal haritası + ortak ayrıntı haritasından gelir (`TerrainBase.hlsl`) |
| Arazi normal haritası | doku dosya adının içerdiği kelimeye göre, `d:/ymir work/terrainmaps/temp/normalmaps/` (`app/src/terrain_normal_maps.rs`, 101 kural) |
| Arazi doku döşemesi | doku setindeki ölçek ne olursa olsun taban uzunlukta 4 tekrar; katman kenarı = maske x 1,5 |
| Bina / nesne | doku x (0,7 + malzeme x ışık x 0,55 x (n' · güneş)) (`ObjectsShadowMap.hlsl`) |
| Karakter | doku x (0,8 + ışık x 0,6 x (n' · güneş)) x 0,85 (80 m'den sonra 2,0'a çıkar); kameraya sırtı dönük yüzler ışıksız ve sissiz (`ShadowMap.hlsl`) |
| Ağaç gövdesi / dalı | doku x (0,7 + malzeme x ışık x 0,4 x (n' · güneş))², gölge çarpanı ışığın içinde (`TreeShadowMap.hlsl`; shader ışığı dokuyla iki kez çarpar) |
| Ağaç yaprağı / frond | doku x sınırla₀₁(karakter ışığı x ağaç malzemesi x (n · güneş) + karakter ortam ışığı x ağaç malzemesi ortamı); köşe başına, gölge almaz (`SpeedTreeLib/VertexShaders.h`) |
| Parlama (karakter) | dokunun alfası 0 ile 1 arasındaysa (parlaklık maskesi), ışıkla çarpılmadan önce eklenir: cilalı ekipmanda küre haritası x (n'·bakış)^0,1 x (güç − 0,33) x 2 x alfa; gölgede değilse ayrıca güneş parıltısı (n'·yarı vektör)^100 x 6 x harita malzemesi x (1, 0,82, 0,55) x alfa (`ShadowMap.hlsl`) |
| n' | normal x (kabartma x 0,5 + 0,5), yeniden birim uzunluk (`frame.wgsl` `shaded_normal`). Kabartma, shader'ın renk dokusunun kırmızı / yeşilindeki komşu farklarından türettiği "normal haritası"dır: bina 1/512 adım ve 6 örnek (düzlük 2,28), karakter 1/2048 ve 4 örnek (0,35), ağaç kabuğu 1/1024 ve 4 örnek (0,008). 2026-12-23'e kadar düz kabul ediliyordu (sabit 0,5, 0,5, 1); karakter ve binaların özgünden donuk durmasının bir nedeni buydu |
| Sis | ortam dosyasının yakın / uzak mesafesi ve rengi, doğrusal |

### Gölge haritaları

Orijinaldeki gibi iki derinlik resmi, ikisi de 2048 px, kameranın baktığı noktanın (oyunda karakterin) çevresinde,
güneşin tarafından dik izdüşümle çizilir (`render/src/shadow.rs`, `shadow_maps.rs`): geniş (350 m kenar) ve yakın
(60 m kenar). Bakış, kenarın 1/128'i adımlarla kayar ki gölgeler titremesin. Arazi, binalar ve karakterler hem gölge
düşürür hem alır; haritanın pişmiş gölge resmi (`shadowmap.dds`) orijinaldeki gibi artık çizilmez.

| Yüzey | Yumuşatma | Sapma (geniş / yakın) | En koyu gölge |
|---|---|---|---|
| Arazi | 30 nokta, üç halka | 0,0005 / 0,00004 | ışığın yarısı |
| Bina / nesne | 30 nokta; geniş harita kenarına doğru söner | 0,0002 / 0,00004 | ışığın 5/12'si |
| Karakter | 7 nokta, her biri 1/10 | 0,000025 | ışığın 7/10 x 7/12'si; 80 m'den sonra zayıflar |
| Ağaç gövdesi | 7 nokta, her biri 1/7 | 0,00008 | ışığın 3/8'i |

Yakın harita, kenarına 0,15–0,2 kala geniş haritaya karışır. Doku kesmeli (çit) bina modelleri orijinaldeki gibi
bütün yüzeyleriyle gölge düşürür; ağaçlar ise dokularının biçimiyle (alfa testi açık çizilirler).

Zeminin maliyeti (2026-12-23): bir bloğun ~11 doku katmanı vardır ve zemin pikseli gölge için 60 okuma yapabilir; ekran
kartı süresinin neredeyse tamamı buydu. Bu yüzden (1) katman yalnız maskesinin dolu olduğu hücrelerde çizilir
(`render/src/terrain.rs` `covered_triangle_indices`; özgün client aynı atlamayı daha iri parçalarla yapar,
`PatchTileCount == 0`), (2) maskenin 0 olduğu pikselde ışık ve gölge hesaplanmaz, (3) sonuçta payı olmayan gölge haritası
okunmaz. Üçü de görüntüyü değiştirmez. Bedeli: blok başına yaklaşık 1 MB indeks tamponu.

Bilinçli eksikler: arazide kar, su birikintisi, parlama yok; binada / ağaç gövdesinde parlama (specular) ve kar yok.

### Ekipman parlaması

Eşyanın parlaklığı client eşya tablosundaki `specular` alanıdır (yüzde). Zırhta yalnız zırhın değiştirdiği dokuları
taşıyan yüzeyler cilalanır ve zırh küre haritasını (`d:/ymir work/special/spheremap.jpg`) yansıtır
(`CActorInstance::SetShape`); silahın bütün yüzeyleri silah küre haritasını (`spheremap01.jpg`) yansıtır
(`AttachWeapon`). Küre haritası zamanla kayar (saniyede yarım tekrar). Kod: `AnimatedModel::polish_armor` /
`polish_weapon`, `SurfaceShine`, `Renderer::set_sphere_maps`, `shaders/skinned_mesh.wgsl` (`character_gloss`).

**Özgünden bilinçli sapma (kullanıcı isteği, 2026-12-27):** güneş parıltısını yalnız oyuncular yakalar (`AnimatedModel::catch_sun_glint`,
`SkinnedMeshDraw::catches_sun_glint`); NPC'ler, canavarlar ve binekler yakalamaz. Özgünde (`ShadowMap.hlsl`) alfası 0 ile 1 arasında olan her
yüzey parlar.

**Demirci (ırk 20016):** parlak görünmesinin nedeni bu parıltı değildir. Dokusunun (`blacksmith avarforge3d.com.dds`) alfası yalnız 0 ve 1'dir;
parıltılı ve parıltısız çizim arasında on açıda en çok kıskacın ucundaki birkaç piksel değişti. Pakette model ve doku başkasıyla değiştirilmiş; ocak
ışığı ve ten parlaklığı dokunun içine boyalıdır, gölgede de görünür. **Karar (kullanıcı, 2026-12-27): doku değişsin.** Tendeki ocak ışığı temizlendi,
elindeki kızgın demir kaldı; yalnız DXT5 bloklarının uç renkleri değişti (yeniden sıkıştırma yok, alfa aynı). Pakette duran eski `blacksmith.dds`
kullanılamaz: yerleşimi bu modele uymuyor. Yeni doku `hyunasf_ui` paketiyle gelir (kuruldu, 2026-12-27; kaynağı `tools/client-ui/pack/ymir work/npc/blacksmith/`).

Orijinalin "yüksek parlaklık" ayarı (küre haritası yerine ekranın küçültülmüş kopyasını yansıtır, güç x 1,7) ve saç
parlaması yok; yükseltme (+7..+9) efektleri ayrı bir konudur (efekt sistemi gerekiyor).

### Kuşak (2026-12-23)

Kuşak `Bip01 Spine2` kemiğine takılır, `item_scale.txt`'teki ölçekle (iş + cinsiyet) kemiğin çevresinde boyutlanır; erkek
savaşçıda merkez, özgündeki gibi kemiğin yanındaki sabit noktadır. Ölçek satırı olmayan kuşak özgündeki gibi çizilmez. Kendi
hareketi olan 13 kanat o hareketi oynatır. Kod: `AnimatedModel::{attach_part, scale_part, play_own_motion}`,
`AttachmentScale`; `ActorVisual::load_player`. **Yok:** kuşağın arka efekti (`EFFECT_ACCE_BACK`) ve modeli olmayan 86074,
86076, 86077, 86078'in efektleri.

## Uzaktaki nesneler (2026-12-23)

Kullanıcı isteği: uzaklaştıkça çizim kalitesi düşsün.

| Ne | Kural |
|---|---|
| Bina | Kameranın baktığı noktadan 5 m'den uzaktaysa en basit modeli çizilir (`<model>_lod_01..03.gr2`, boşluğa kadar sonuncusu; `map_objects.rs`). Özgün client da böyledir: kademeli bir seçimi vardır ama `IsFastTNL` hep yanlış döndüğü için "en düşük ayrıntı" kipinde kalır. `patch_halloween_2025`'in tam modelleri yeşil pencereli olduğundan kural görünümü de değiştirir; basit modeller normaldir |
| Harita efekti | Görüşte değilse ya da kameradan 120 m'den uzaksa oynatılmaz (sapma: özgün hepsini oynatır) |
| Varlıklar | Uzaktakine ve görünmeyene gövde yüklenmez / poz verilmez (önceki dilimler). Basit modelleri **kullanılmıyor**, aşağıya bak |

**Karakter ve canavarların basit modelleri neden yok:** ölçüldü, kazancı çıkmadı. Aynı yerde (c1, 1920x1080) görüşteki 10 varlığın
tamamını hiç çizmemek 932 -> 947 FPS; her birini on kez çizerek kurulan 100 kişilik kalabalıkta tam modellerle 418-491, basit
modellerle 446-485 FPS. Kalabalığın yükü üçgen sayısında değil. Dosyalar da az kazandırıyor (canavar 3126 -> 2029 üçgen, oyuncu
3976 -> 2496) ve her tür için ek model okuma ister (dosya başına 2-5 ms). Kabartmanın bütün maliyeti de %1'in altında.

## Gökyüzü kutusu

Ortam dosyasının `SkyBox` grubu (`CSkyBox::Refresh` / `Render`, `EterLib/SkyBox.cpp`). Kutu gözle birlikte hareket
eder; boyu `Scale x 3`'tür ve küp olmak zorunda değildir (c1'de 3500 x 1500 x 1500: resimler x boyunca esner).

| Mod | Ne çizilir |
|---|---|
| Renk geçişi (`bTextureRenderMode 0`, 120 ortam dosyası) | Yan yüzler üst üste bantlar: üst yarıyı `GradientLevelUpper` bant, alt yarıyı `GradientLevelLower` bant paylaşır; her bant ilk renginden (üst) ikinci rengine (alt) geçer. Üst yüz ilk bandın ilk rengi, alt yüz son bandın ikinci rengi. Bant sayısı 0 ise gökyüzü çizilmez |
| Resimli (`bTextureRenderMode 1`, 48 dosya) | Her yüzde bir resim (sis ve ışık yok, alfa kullanılmaz). Yüzler sırayla çizilir; adı boş ya da önceki bir yüzle aynı olan ilk yüzde çizim durur (kalan yüzlerde arka plan rengi görünür) |
| Resimli ama dosyası olmayan yüz | Yüzün köşe renkleri görünür: yan yüzlerde ilk bandın ilk rengi (üst kenar) → ikinci rengi (alt kenar), üst yüzde ilk bandın ilk rengi |

Yüzlerin dünya eksenleri: front −Y, back +Y, left +X, right −X, top +Z, bottom −Z; resimler içeriden bakınca ayna
görüntüsü değildir (capedragonhead'in beş yüzünde komşu kenarlar sayısal olarak örtüşüyor).

**c1 / a1 / b1 (`cerapus4.msenv`):** `cerapus.msenv`'in istediği beş yüz resmi (`Epic Sunset B_*.dds`) paketlerde
**yok**; Wine'da görülen düz mavi gökyüzü bu yüzlerin köşe renkleriydi (ölçülen (34–49, 79–93, 166–178), hesaplanan
(24, 73, 168) → (59, 103, 186)). Kullanıcı kararı (2026-12-01): `hyunasf_fix` paketindeki `cerapus4.msenv` kopyası
`capedragonhead.msenv`'in mavi, bulutlu gökyüzü resimlerini (`CapeDragonHead_f/b/l/r/t.dds`) ve küp kutu ölçeğini (3500) kullanır; ışık, sis
ve diğer her şey `cerapus.msenv`'deki gibi kalır (`tools/install-client-fix-pack.sh`). Wine client de aynı paketi
okuduğu için orada da aynı gökyüzü görünür (yeniden başlatınca).

Kod: `render/src/sky_box.rs` + `shaders/sky.wgsl` (kutu geometri olarak kurulmaz: tek üçgen, piksel başına bakış yönünden
yüz ve doku koordinatı), `app/src/sky_box.rs` (`SkyBoxPlan`: ortam → yüz başına resim adı + kendi renkleri, saf;
`load_sky_box`), `MapWorld::open` / `draw`. Renk geçişi de yüz resmine çevrilir (1 x 256 piksellik renk sütunu), yani iki
mod tek çizim yolunu kullanır.

Bilinçli farklar / eksikler: bulut katmanı yok (106 ortam dosyası kullanıyor; c1'de yok); gökyüzünün sudaki yansıması
yok; ortam geçişi (renklerin zamanla değişmesi) yok; yüz resimleri mip zinciriyle yükleniyor ama yalnız tam boyu
okunuyor (doku belleğinin üçte biri boşa).

## Ağaçlar

Haritaya yerleştirilmiş ağaçlar (`areadata.txt` → `.prt` → `.spt`) çizilir. Kaynak: `SpeedTreeLib/SpeedTreeForestDirectX8.cpp`,
`SpeedTreeWrapper.cpp`, `VertexShaders.h`. Kod: `render/src/tree.rs` + `shaders/tree*.wgsl` (geçiş), `app/src/tree_loading.rs`
(dosya → mesh, `ResourceManager::loaded_tree` ile tür başına bir kez), `app/src/map_objects.rs` (`PlacedTrees`).

- Geometri `hyunasf_assets::…::speed_tree_geometry` üreticisinden gelir (orijinalle dal dal birebir değil, bkz.
  `formats.md` "SpeedTree geometrisi"). Boyut dosyanınkidir; nesnenin `TreeSize` değeri orijinalde de kullanılmaz.
- Üç parça: gövde/dallar (kabuk dokusu), frond'lar ve yaprak kartları (bileşik atlas). Yaprak kartının dört köşesi
  aynı noktadadır, köşe shader'ı kameranın sağ / yukarı yönünde açar.
- Ağaç yalnız yerine taşınır (dönme / ölçek yok), iki yüzü de çizilir, alfa eşiği 84/255, **her zaman en ayrıntılı
  düzey** (orijinal `SetLodLevel(1.0f)` çağırır; uzaklık düzeyi ve billboard kullanmaz).
- Aynı türün bir bloktaki bütün ağaçları tek çizim çağrısıdır (konumlar örnek tamponunda).
- Rüzgâr: dört dönme matrisi (X sonra Y çevresinde, en çok 12,5° x güç), köşe kendi ağırlığı kadar uyar
  (`CSpeedTreeForest::SetupWindMatrices`). Güç 1,4 (ortam varsayılanı 0,2 x dağıtılan `metin2.cfg`
  içindeki `WIND_LEVEL 3` ayarının dal çarpanı 7; 2026-12-23'e kadar "rüzgâr 1" ile 0,4 idi).
- Gölge haritalarına alfa testiyle çizilir (`Render2`); gövde gölge alır, yaprak / frond almaz.

Bilinçli farklar: orijinal rüzgâr saatini kare başına ilerletir (kare hızına bağlı), burada 60 kare/sn'deki hızıyla
zamana bağlı. Orijinalde yaprak / frond ışığına en son yüklenen ağaç türünün dal malzemesi girer (sabit yalnız dal
çizilirken yazılır); burada her ağacın kendi dal malzemesi. Yaprak sallanması (rocking), gövde parlaması, ortam
dosyasından rüzgâr gücü ve rüzgâr ayarı yok. Paketlerde bulunmayan `.spt` dosyaları (c1'de `shye/grass/*`,
`plants/grass_desert*`) çizilmez; orijinal client da yükleyemez.

## Çimen (2026-12-23)

Özgün client'ın ayrı çimen katmanı (`CMapOutdoor::RenderGrass`, `Grass.hlsl`): karakterin 80 m çevresinde, çimen işaretli zeminde
(`attr.atr` bit 3) çapraz iki resimden oluşan 160 cm'lik demetler. Rüzgârda sallanır, karakterin ayağının dibinde ezilir, gölge alır
ama düşürmez. Kod: `render/src/grass.rs` + `shaders/grass.wgsl` (çizim), `app/src/grass_field.rs` (yerleşim, saf),
`app/src/map_grass.rs` (karakterin çevresindeki hücreler).

- Yalnız özgündeki beş haritada: `metin2_map_a1`, `b1`, `c1`, `wasteland`, `map_n_threeway`. Ayarlar dağıtılan `metin2.cfg`
  değerlerinde sabittir: `GRASS_TYPE 1`, `WIND_LEVEL 3`.
- **Köylerde bugünkü veriyle çimen görünmez:** paketlerdeki `attr.atr` dosyalarında çimen işaretli karo sayısı a1'de 0, b1'de 0, c1'de
  2 925 (hepsi haritanın bir köşesinde), `wasteland`'de 314 378, `map_n_threeway`'de 1 607 712. Özgün client'ın `screenshot/`
  klasöründeki 2025 görüntülerinde köyde çimen var; bugünkü harita paketi (Mayıs 2026) o işaretleri taşımıyor.
- Bilinçli farklar: özgün, demetleri rastgele serper ve yürüdükçe ekler (yoğunluk yolda azalır, geri dönünce yer değişir); burada alan
  sabittir (32 m'lik hücreler, hücre başına tohum) ve her yerde ilk serpişin yoğunluğundadır (~3 demet/m²). Özgün, ışık sabitlerini
  kendi yazmaz, önceki çizimden kalanı kullanır (su görünürken ton değişir); burada hep karakter çiziminin değerleri geçerlidir.
- Ölçüm (`map_n_threeway`, 1920x1080, ekran dışı, 80 135 demet): çimensiz 1002-1066, çimenli 738 FPS. Girişte alanın kurulması 13 ms,
  yürürken en uzun kare eki 0,3 ms.

## Hareket geçişleri (2026-12-23)

`actor_animation.rs`, özgünü `ActorInstanceMotion.cpp`:

- **Bekleme varyantları:** duran varlık her bekleme turunda yüzdelerine göre yeniden seçilen bir varyant oynar (`MotionVariants::pick`,
  `GetRandomMotionKey`); yeni tur, eskisi bitmeden 0,5 sn önce karışarak başlar. Hasar, ölüm ve yürüme varyantları da böyle seçilir.
- **Harman:** giden hareket geçiş boyunca oynamayı sürdürür, eğri yumuşak başlayıp yumuşak biter (`3t² - 2t³`). Süreler: yola çıkma ve
  durma 0,15 sn, saldırı / hasar / ölüm ve onlardan dönüş 0,1 sn. Yarıda kesilen bir geçiş o anki pozdan sürer.
- Yürürken vurulan varlık irkilmez, yoluna devam eder; oyuncunun kendi karakteri irkilir.
- **Yürüme modu (`GC_WALK_MODE`):** varlık, sunucu aksini söyleyene kadar koşar (`Actor::walks`). Yoldayken gelen değişiklik yürüyüşle
  koşuyu 0,15 sn'de birbirine karıştırır (`SetWalkMode`, `SetRunMode`). Yürüyüşü olmayan ırk koşusunu, koşusu olmayan yürüyüşünü oynar.
- **Eksik:** arkadan vurulma (`DAMAGE_BACK`) ve yere düşüp kalkma (`GC_DAMAGE_INFO` vuranı söylemiyor, vuruşun türü de gelmiyor),
  vuruşta 0,1 sn'lik gövde titremesi. Binek kendi varyantını seçer; özgünde binicinin varyant numarasını izler.

## Efektler ve GM işareti (2026-12-06)

`.mse` parçacık efektleri oynatılıyor ve çiziliyor. Ayrıntı ve bilinen eksikler:
`docs/progress/agent-notes/particle-effects.md`.

| Katman | Yer |
|---|---|
| Biçim (`.mse`) | `hyunasf_assets::formats::effect::effect_data` |
| Saf simülasyon (`EffectLib` portu) | `app/src/game/particle_effect.rs` (`EffectInstance`) |
| Dokular + çizim listesine çevirme | `app/src/effect_loading.rs` (`LoadedEffect`; yüklenenleri `EffectLibrary` tutar) |
| Çizim geçişi (sudan sonra, arayüzden önce) | `render/src/particle.rs`, `shaders/particle.wgsl` |
| Karakterlere bağlama | `condition_effects.rs` (hangi durum hangi efekt), `game_scene.rs` `advance_lasting_effects` |

**Görünen durumlar** (`dwAffectFlag`): sunucunun karakter ekleme / güncelleme paketlerindeki bayraklar
`Actor::affect_flags` içinde tutulur (`world_state::affect_bit`, `Actor::has_affect`). `CONDITION_EFFECTS` tablosu
hangi bitin hangi client efektini (`CLIENT_EFFECTS` içindeki adıyla; dosya ve kemik oradan gelir) gösterdiğini
söyler: GM işareti (`AFFECT_YMIR`, bit 0 -> `locale/common/effect/gm.mse`, `Bip01` kemiği) ve beceri auraları (aşağıda).
Efekt, durum karakterde göründüğü anda başlar, her karede kemiği izler (orijinaldeki gibi kemik matrisi x karakter
matrisi), durum ya da karakter gidince biter. Yeni bir durum efekti (zehir, yanma, sersemleme, yavaşlama,
kanama: öncelik kararı bekliyor) eklemek tabloya bir satırdır. Sunucu GM bayrağını `LOW_WIZARD` üstündeki GM'lere zaten veriyordu.

Doğrulama: test çekirdeğinde Cabbar geçici olarak GM yapıldı; başsız görüntüde sarı "GM" amblemi başının üstünde,
düz ve kameraya dönük; çıktıdaki `efekt:` satırı "1 durum efekti · 1 parçacık". **Doğrulanmadı:** gerçek pencerede,
başka bir oyuncunun üstünde, sis altında. **Bilinen:** amblem adın yazıldığı yükseklikten başlayıp yükseldiği için
ad ile üst üste gelebiliyor; mesh ve ışık öğeli efektler çizilmiyor.

### Ekipman parıltısı (2026-12-23; kıyafet ve kanat 2026-12-31)

`shining.txt` hangi kıyafetin, silah kostümünün ve kanadın hangi efektle parladığını söyler (1120 satır). Efekt durum efektleri gibi
sürekli oynar: silahta onu tutan her elin kemiğinde (hançerde iki elde, yayda sol elde), kıyafette ve kanatta `Bip01`'de. Satırın isteğe
bağlı üçüncü sütunu başka bir kemik adı verir. Bazı kanat ve silahların modeli yoktur, yalnız efekttir: onlar için "modeli yok" uyarısı
verilmez, efekt yine elde ya da sırtta oynar. Eşya değişince, kıyafet onu gizleyince ya da karakter gidince biter; karakter görüş alanında
değilken çizilmez. Kod: `equipment_shine.rs` (tablo), `appearance.rs` (`hand_bones`, `sash_item_vnum`), `actor_catalog.rs`
(`EquipmentShine`), `GameScene::advance_lasting_effects`. Başsız koşuda `efekt:` satırı parlayan ekipman (silahta el) sayısını yazar.

**Özgünden fark:** kaynağı elimizde olan client bu dosyayı okumaz. Onun parıltısı ayrı bir eşyadır (`ITEM_TYPE_SHINING`; paketlerin
`adwShining` alanı, `CInstanceBase::AttachShiningEffect`) ve silahın kendisine bağlı değildir; ondan yalnız hangi ele takılacağı
alındı. O parıltı eşyaları hâlâ çizilmiyor.

### Bir kez oynayan efektler: kritik, delici, iksir (2026-12-22)

| Paket | Ne görünür | Nerede |
|---|---|---|
| `GC_DAMAGE_INFO`, kritik bayrağı (`1 << 5`) | "CRITICAL!" yazısı (`EFFECT_DAMAGE_CRITICAL`); hasar sayısı ayrıca çıkar | vurulanın başının hizasında, başladığı yerde kalır |
| `GC_SPECIAL_EFFECT` `SE_CRITICAL` / `SE_PENETRATE` | vuruş ışınları (`EFFECT_CRITICAL`, `EFFECT_PENETRATE`) | paketteki karakterin (vurulanın) kemiğinde |
| `GC_SPECIAL_EFFECT` iksirler (`SE_HPUP_RED`, `SE_SPUP_BLUE`, `SE_SPEEDUP_GREEN`, `SE_DXUP_PURPLE`, `SE_AUTO_HPUP`, `SE_AUTO_SPUP`) | iksir parçacıkları | içende |
| `GC_SPECIFIC_EFFECT` (2026-12-23) | paketin adını verdiği `.mse` dosyası; sunucu hayvan belirirken yollar | paketteki varlığın ayak hizasında |

Özgünde `CInstanceBase::ProcessDamage` ve `CPythonNetworkStream::RecvSpecialEffect`. Hangi olayın hangi efekti
gösterdiği saf modüldedir (`app/src/game/passing_effects.rs`, `EffectRequest`); `GameScene::advance_passing_effects`
yükler, oynatır, son parçacığı bitince atar. Kaçınılan ya da bloklanan vuruş kritik yazısı göstermez. Kemiği olmayan gövdede efekt
ayak hizasında oynar (özgündeki gibi). `GC_SPECIAL_EFFECT`'in öbür türleri (havai fişek, yüzükler, kuşak, evcil
hayvan) `ServerEvent::Other` olarak kalır; iksir sesi yok. Başsız koşuda `geçici efekt:` satırı hangi efektin kaç kez
başladığını yazar.

Doğrulama: birim testleri; canlıda iksir efekti gerçek sunucu paketiyle; kritik ve delicinin çizimi, her vuruşu kritik
sayan geçici bir kopyayla. Sunucu F4.22'den beri (2026-12-22) ikisini de yolluyor; efektler o dilimin canlı denemesinde
görüldü. Hasar bayrakları iki tarafta ortaktır: `hyunasf_protocol::battle_codes`. **Doğrulanmadı:** gerçek pencere.

### Gizlenme: kamuflaj, canlanma koruması, görünmezlik (2026-12-27)

Saf kural `game/concealment.rs` (`Concealment::of`: varlık + bakan → ne kadarı görünür); `GameScene::concealment_of` uygular. Kaynak
`__Assassin_SetEunhyeongAffect`, `SetAffectFlagContainer` (`__ENABLE_STEALTH_FIX__`), `CanRenderActor`, `CanPickInstance`.

| Durum | Kendisi | Başka oyuncu | Bakan oyun yöneticisi (kendisi dahil) |
|---|---|---|---|
| Kamuflaj (bit 18, beceri 34), canlanma koruması (bit 27) | %50 | %0 | %50 |
| Görünmezlik (bit 1) | çizilmez | çizilmez, mini haritada da yok | %50 |

* Geçiş 1 saniye, doğrusal; belirme / kaybolma opaklığıyla çarpılır. Gizliyken görüşe giren bir an bile görünmez; gizliyken giden solarak
  kendini belli etmez.
* Bakan yönetici değilse gizlenenin adı, süren durum efektleri ve ekipman parıltısı çizilmez (kendi ekranında da, özgündeki gibi); fare
  başkasını seçemez. Gelinlik saydamlaşmaz.
* **Özgünden fark:** hiç görünmeyen birinin hareket efektleri de çizilmez. Özgün client, gizlendikten sonra başlayan efekti gösterir;
  orada saldıran ninjanın kamuflajını sunucu zaten bitirir.
* **Çıktı:** `geçiş:` satırındaki `gizlenen`.

**Doğrulama:** birim testleri; `tests/in-game/camouflage.rs` (beceri 34'ü sunucu kodu işler, ninja ve yanındaki oyuncu bit 18'i alır);
canlıda yönetici olmayan ninja canlandıktan sonra %50 saydam, adı yok (karesine bakıldı). **Doğrulanmadı:** canlıda beceri 34'ün kendisi
(test hesabında onu bilen ninja yok), başka oyuncunun gözünden (ikinci hesap gerekir), gerçek pencere.

Sunucu tarafı (canavarların görmemesi, saldırınca düşmesi): `docs/game/phase4-game-service.md` F4.31.

### Beceri efektleri (2026-12-27)

Saldırı ve beceri hareketlerinin betiğindeki `Effect` ve `EffectToTarget` olayları çizilir; kendi karakterinde, başka oyuncularda ve canavarlarda
aynı yoldan. Beceri kademesinin (normal, usta, büyük usta, mükemmel) hareketi ayrı dosyadır, efekti de onunla gelir. Olayın yeri betikten okunur
(`MotionEffectPlace`, `CActorInstance::ProcessMotionEventEffectEvent` karşılığı):

| Betik | Efektin yeri |
|---|---|
| `IndependentFlag` | karakterin o anki yerinde kalır |
| `AttachingEnable` + `FollowingEnable` | kemiğe bağlı, izler |
| `AttachingEnable` | kemiğin o anki yerinde kalır; kemik yoksa çizilmez |
| hiçbiri | karakterin ayak hizasında, izler |
| `EffectToTarget` | nişan alınanın üstünde ya da o anki yerinde; oyuncularda yalnız balıkçılık hareketleri kullanır |

Açık kalan becerilerin aurası (büyülü silah, hava kılıcı, büyülü zırh ...) `condition_effects.rs` tablosundadır. Hızlı koşu ve atıklık yalnız
yürürken görünür; hava kılıcının iki elli silah için ayrı biçimi vardır. Gizlenenin saydamlığı: "Gizlenme".

Kod: `actor_catalog.rs` (`MotionEffect`), `GameScene::effects_of_motions` / `begin_passing_effect`. Doğrulama: birim testleri; sekiz ırkın beceri
efektlerinin tamamı pakette bulunuyor, okunuyor ve kendiliğinden bitiyor (test); canlıda kostümlü surada 61, 62 ve 63 hareketinin ara kareleri ve
efektleri, 63'ün aurası. **Doğrulanmadı:** gerçek pencere; başka oyuncunun becerisi (ikinci hesap gerekir); öbür sınıflar canlıda.

### Haritadaki efektler (2026-12-23)

Haritaya yerleştirilmiş efektler (fener ışığı, dökülen yaprak, şelale, kömür; c1'de çevredeki 9 blokta 177 tane) oynar. Özgünde
`CArea::__SetObjectInstance_SetEffect`. Efekt dosyası bir kez okunur ve bütün yerleri paylaşır (`ResourceManager::loaded_effect`),
yerleri bloğun nesneleriyle gelir (`BlockObjects::effects`), çalan hâlleri `app/src/map_effects.rs` (`MapEffects`) tutar: efekt
ilk göründüğünde başlar, görüş dışında durur, bloğu bırakılınca unutulur. Dosyası hiçbir pakette olmayan efekt, bina ve ağaçlar
(c1'de `licurici`, `ridack_*`, ...) özgünde de görünmez; hata sayılmaz, `map_viewer` "dosyası olmayan" diye sayar.

Efektlerin mesh (`.mde`) öğeleri de çizilir: c1'de su çarkının suyu, ışınlanma kapısının girdabı, fenerin alevi. Harita, karakter, geçici
ve uçan efektler aynı yolu kullanır (`LoadedEffect::draw`: önce parçacıklar, sonra mesh'ler). Kameraya dönen türler
(`effect_mesh_animation::mesh_turn`): 1 kameraya, 2 yalnız dikey eksende, 3 hareket yönüne. Ölçüm (c1, 1920x1080, görünmez gamescope,
`map_viewer`, mesh'li / mesh'siz): fener 1013 / 1013, su çarkı 1068 / 1072, kapı 1204 / 1204 FPS; doku belleği ~5 MB artar.

**Eksik:** efektlerin ışık öğeleri (`CLightInstance`): fener çevresini aydınlatmaz.

## Eksikler (bu aşamada)

- Karakter oluşturma ve krallık seçme ekranı yok; seçme ekranı (U20) boş yerde bunu söyler.
- Ekipman: zırh (gövde modeli + doku değişimleri), saç, silah ve kuşak çiziliyor, duruş ve koşu silahın hareket kümesinden gelir (`actor_catalog::player_look` → `hyunasf_assets::formats::character::appearance`). Dönüşüm, parıltı/yükseltme efektleri yok.
- Beceriler kullanılıyor (karakter penceresinin beceri sayfasında ikona sağ tık; ayrıntı `docs/client/ui.md`
  "Beceriyi kullanma (U8c-1)"); becerilerin uçan nesneleri ("Uçan nesneler") ve efektleri ("Beceri efektleri") çiziliyor. Kazma ve balıkçılık hareketlerinin
  efekti çizilmiyor.
- Dövüşte eksikler: itilme / yere düşme / sersemleme, vuruş ve silah izi
  efektleri, sesler, oyuncuya saldırı (düello, savaş), ölüm penceresi (şimdilik `R` / `T` tuşları).
- Depo ve oyuncu dükkânı yok (envanter, NPC ile konuşma, NPC dükkânı ve takas var: `docs/client/ui.md`).
- Ağaç çarpışması yok (içinden geçilir).
- Nesnelerin yürünebilir yüzeyleri (köprü, merdiven; bina `.mdatr` dosyasındaki yükseklik üçgenleri) var
  (2026-12-02): `app/src/walkable_surface.rs` (`CAttributeInstance::GetHeight` portu), `BlockObjects::walkable_surfaces`,
  `ResourceManager::attribute_data`; `MapWorld::ground_height` araziyle nesne yüzeyinden yüksek olanı verir
  (`CMapOutdoor::GetHeight`), yani köprünün altında durulamaz (orijinalde de öyle). Karakterler, kamera ve yere
  tıklama aynı yüksekliği kullanır. Doğrulama: c1'deki taş köprüde başsız oyun görüntüsü.
- Nesne çarpışma hacimleri (bina `.mdatr` içindeki kutu / küre / silindir: duvarın içinden geçememe) yok; yalnız
  arazi öznitelik haritasındaki engeller.
- Işınlanma kodu yazıldı ama canlı doğrulanmadı (deneme hesabı GM değil, `/goto` reddedildi).
