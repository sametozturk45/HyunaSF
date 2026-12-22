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

Sunucu varsayılanı yerel geliştirme yığınıdır (`127.0.0.1`, auth 30001, kanal 30003); `--host`, `--auth-port`,
`--channel-port` ile değişir. Aynı hesap başka bir yerde (ör. Wine client) oyundaysa sunucu `ALREADY` ile reddeder.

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
| Giriş ekranı | `Tab` alan değiştirir, `Enter` giriş yapar |
| Karakter listesi | yukarı / aşağı seçer, `Enter` oyuna girer |

## Katmanlar

| Modül | Sorumluluk |
|---|---|
| `network` | Sunucu bağlantısı kendi iş parçacığında (tek iş parçacıklı tokio); oyunla `NetworkCommand` / `NetworkEvent` kanallarıyla konuşur. Auth → kanal → karakter seçimi → oyun; ışınlanmada (`GC_WARP`) yeni çekirdeğe aynı anahtarla yeniden bağlanır. |
| `chat_history` (saf) | Gönderilen sohbet satırları (en çok 50; boş satır ve en yeniyi tekrar eden satır eklenmez) ve ok tuşlarıyla içlerinde gezinme. Işınlanma ve yeni oturum geçmişi siler. |
| `world_state` (saf) | Çevredeki varlıklar (konum, yürüyüş enterpolasyonu, ad, parçalar), yerdeki eşyalar (konum, sahip), oynanan karakterin puanları, sohbet satırları. |
| `ground_item_pose` (saf) | Yerdeki eşyanın düşüşü ve duruşu: 1 m yukarıdan 0,3 sn'de takla atarak iner, en ince yüzü yere gelecek şekilde yatar, rastgele döner, eğime uyar. Rastgelelik eşyanın vid'inden türetilir. |
| `player_combat` (saf) | Karakterin dövüşü: gönderildiği rakibe yürüme (gövde kenarına 150 cm), kombo adımları (`NextComboTime`'dan sonra sıradaki adım, son adımdan sonra baştan), saldırı hızıyla tempo, vuruş anı (hareket betiğinin ilk vuruş penceresi). |
| `actor_animation` | Bir varlığın hangi hareketi oynadığı: bekleme / yürüme döngüsü, üstüne bir kez oynayan saldırı, hasar ve ölüm; her geçiş 0,1 sn'de önceki pozdan karıştırılır. Klibi çağıran verir, bu yüzden paketsiz test edilir. |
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
* **Kostümlü binici** (düzeltme, 2026-12-22): dururken eyerin 93 cm üstünde kalıyordu; animasyonun "konum 0" diyen
  eğrisi yerine gövdenin duruş pozu alınıyordu (`formats.md` "Kimlik eğrisi"). Kalça artık eyerdedir.
* **Hız:** binicinin hızı hayvanın koşusudur: koşu `.gr2`'sindeki `LoopTranslation` / süre
  (`Animation::carrying_speed`), hareket hızı puanıyla çarpılır (71124: 884 cm/sn; yaya 450).
* **Dövüş:** binek kombosu üç adımdır ve son adımdan sonra ikinciden sürer (1, 2, 3, 2, 3 …). Silahsız binici
  saldıramaz. Hançer +160, yelpaze +180, çan +80 cm uzağa erişir.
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
* **Sunucunun retleri** sohbet satırıdır.
* **Çıktı:** `karakter:` satırı `yaya` ya da `binek N, eyer … cm yukarıda, koşusu … cm/sn` yazar.

**Veri** (eşya tablosundaki 110 farklı binek; tarama testi `every_mount_of_the_item_table…`): 2 bineğin modeli
paketlerde yok (20289, 20290: `easter_2023_rabbit_3` / `_4`; eşyalar 71271, 71272), binici yaya görünür. Owsap
arşivinde de bulunamadı (`docs/setup/extern.md`). Dört civciv (20235, 20237, 20241, 20242) önce "eksik" sayılmıştı,
yanlıştı: ırkın temel modeli yok ama ilk şeklinin modeli var ve özgün client önce onu yükler
(`CActorInstance::SetShape`); `actor_catalog::model_file_of` artık aynısını yapar.
20296'nın koşu betiği bozuk (`formats.md` "Okunamayan dosyalar"): koşu hareketi yok, yaya hızıyla gider.

**Bilinen / taşınmayan:** toz efekti, belirirken saydamlaşma, hayvanın bekleme
çeşitleri ve at komutları (`Ctrl` + `J` / `H` / `B` / `F`) yok.

**Doğrulama:** birim testleri; test sunucusunda başsız: `Ctrl+G` ile binme, bekleme, koşu, canavara vurma, inme, yeniden
girişte binekli, beceri ve duygu reddi, dört ayrı binek; 2026-12-22 akşamı civciv 20235 ve gergedan 32003
(isim binicinin başının üstünde). **Doğrulanmadı:** gerçek pencere, başka
bir oyuncunun bineği, binekte ölüm, binekten bineğe sağ tıkla geçiş, `[LS;501]`, `[LS;1130]`, `[LS;4257]`, `[LS;883]`
ve `[LS;1044]` retlerinin canlısı (metinleri client tablosunda var).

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
| n' | normal x (0,5, 0,5, 1), yeniden birim uzunluk (shader'ın dokudan türettiği "normal haritası" düz dokuda bu değerdir) |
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
Orijinalin "yüksek parlaklık" ayarı (küre haritası yerine ekranın küçültülmüş kopyasını yansıtır, güç x 1,7) ve saç /
kuşak parlaması yok; yükseltme (+7..+9) efektleri ayrı bir konudur (efekt sistemi gerekiyor).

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
  (`CSpeedTreeForest::SetupWindMatrices`). Güç 0,4 (ortam varsayılanı 0,2 x "rüzgâr 1" ayarının dal çarpanı 2).
- Gölge haritalarına alfa testiyle çizilir (`Render2`); gövde gölge alır, yaprak / frond almaz.

Bilinçli farklar: orijinal rüzgâr saatini kare başına ilerletir (kare hızına bağlı), burada 60 kare/sn'deki hızıyla
zamana bağlı. Orijinalde yaprak / frond ışığına en son yüklenen ağaç türünün dal malzemesi girer (sabit yalnız dal
çizilirken yazılır); burada her ağacın kendi dal malzemesi. Yaprak sallanması (rocking), gövde parlaması, ortam
dosyasından rüzgâr gücü ve rüzgâr ayarı yok. Paketlerde bulunmayan `.spt` dosyaları (c1'de `shye/grass/*`,
`plants/grass_desert*`) çizilmez; orijinal client da yükleyemez.

## Efektler ve GM işareti (2026-12-06)

`.mse` parçacık efektleri oynatılıyor ve çiziliyor. Ayrıntı ve bilinen eksikler:
`docs/progress/agent-notes/particle-effects.md`.

| Katman | Yer |
|---|---|
| Biçim (`.mse`) | `hyunasf_assets::formats::effect::effect_data` |
| Saf simülasyon (`EffectLib` portu) | `app/src/game/particle_effect.rs` (`EffectInstance`) |
| Dokular + çizim listesine çevirme | `app/src/effect_loading.rs` (`LoadedEffect`) |
| Çizim geçişi (sudan sonra, arayüzden önce) | `render/src/particle.rs`, `shaders/particle.wgsl` |
| Karakterlere bağlama | `game_scene.rs`: `AFFECT_EFFECTS`, `advance_affect_effects` |

**Görünen durumlar** (`dwAffectFlag`): sunucunun karakter ekleme / güncelleme paketlerindeki bayraklar
`Actor::affect_flags` içinde tutulur (`world_state::affect_bit`, `Actor::has_affect`). `AFFECT_EFFECTS` tablosu
hangi bitin hangi client efektini (`CLIENT_EFFECTS` içindeki adıyla; dosya ve kemik oradan gelir) gösterdiğini
söyler. Şimdilik tek satır var: GM işareti (`AFFECT_YMIR`, bit 0 -> `locale/common/effect/gm.mse`, `Bip01` kemiği).
Efekt, durum karakterde göründüğü anda başlar, her karede kemiği izler (orijinaldeki gibi kemik matrisi x karakter
matrisi), durum ya da karakter gidince biter. Yeni bir durum efekti (zehir, sersemleme, beceri auraları) eklemek
tabloya bir satırdır. Sunucu GM bayrağını `LOW_WIZARD` üstündeki GM'lere zaten veriyordu.

Doğrulama: test çekirdeğinde Cabbar geçici olarak GM yapıldı; başsız görüntüde sarı "GM" amblemi başının üstünde,
düz ve kameraya dönük; çıktıdaki `efekt:` satırı "1 durum efekti · 1 parçacık". **Doğrulanmadı:** gerçek pencerede,
başka bir oyuncunun üstünde, sis altında. **Bilinen:** amblem adın yazıldığı yükseklikten başlayıp yükseldiği için
ad ile üst üste gelebiliyor; mesh ve ışık öğeli efektler çizilmiyor.

### Bir kez oynayan efektler: kritik, delici, iksir (2026-12-22)

| Paket | Ne görünür | Nerede |
|---|---|---|
| `GC_DAMAGE_INFO`, kritik bayrağı (`1 << 5`) | "CRITICAL!" yazısı (`EFFECT_DAMAGE_CRITICAL`); hasar sayısı ayrıca çıkar | vurulanın başının hizasında, başladığı yerde kalır |
| `GC_SPECIAL_EFFECT` `SE_CRITICAL` / `SE_PENETRATE` | vuruş ışınları (`EFFECT_CRITICAL`, `EFFECT_PENETRATE`) | paketteki karakterin (vurulanın) kemiğinde |
| `GC_SPECIAL_EFFECT` iksirler (`SE_HPUP_RED`, `SE_SPUP_BLUE`, `SE_SPEEDUP_GREEN`, `SE_DXUP_PURPLE`, `SE_AUTO_HPUP`, `SE_AUTO_SPUP`) | iksir parçacıkları | içende |

Özgünde `CInstanceBase::ProcessDamage` ve `CPythonNetworkStream::RecvSpecialEffect`. Hangi olayın hangi efekti
gösterdiği saf modüldedir (`app/src/game/passing_effects.rs`, `EffectRequest`); `GameScene::advance_passing_effects`
yükler, oynatır, son parçacığı bitince atar. Kaçınılan ya da bloklanan vuruş kritik yazısı göstermez. Kemiği olmayan gövdede efekt
ayak hizasında oynar (özgündeki gibi). `GC_SPECIAL_EFFECT`'in öbür türleri (havai fişek, yüzükler, kuşak, evcil
hayvan) `ServerEvent::Other` olarak kalır; iksir sesi yok. Başsız koşuda `geçici efekt:` satırı hangi efektin kaç kez
başladığını yazar.

Doğrulama: birim testleri; canlıda iksir efekti gerçek sunucu paketiyle; kritik ve delicinin çizimi, her vuruşu kritik
sayan geçici bir kopyayla. Sunucu F4.22'den beri (2026-12-22) ikisini de yolluyor; efektler o dilimin canlı denemesinde
görüldü. Hasar bayrakları iki tarafta ortaktır: `hyunasf_protocol::battle_codes`. **Doğrulanmadı:** gerçek pencere.

## Eksikler (bu aşamada)

- Arayüz düz metin: giriş/karakter ekranı ve HUD. Gerçek pencereler R7'de.
- Karakter oluşturma / silme ekranı yok; karaktersiz hesap girişte geri çevrilir.
- Ekipman: zırh (gövde modeli + doku değişimleri), saç ve silah çiziliyor, duruş ve koşu silahın hareket kümesinden gelir (`actor_catalog::player_look` → `hyunasf_assets::formats::character::appearance`). Kuşak (ölçek gerekiyor), dönüşüm, parıltı/yükseltme efektleri yok.
- Beceriler kullanılıyor (karakter penceresinin beceri sayfasında ikona sağ tık; ayrıntı `docs/client/ui.md`
  "Beceriyi kullanma (U8c-1)"); uçan nesneler ve beceri efektleri çizilmiyor.
- `GC_CREATE_FLY` çizilmiyor (önceliği kullanıcının kararı): sunucu F4.22'den beri can / mana çalma, vuruşta geri kazanım
  ve öldürünce kazanımda canavardan oyuncuya uçan ışık için yolluyor (`kind`: `battle_codes::FLY_HP_SMALL` 15,
  `FLY_SP_SMALL` 4; `start_vid`, `end_vid`). Paket çerçeveleme tablosunda (10 bayt) ve `ServerEvent::Other` olarak
  atlanıyor, akış bozulmuyor (testi `tests/unit/client/core/packet_framer.rs`). Özgünde
  `CPythonNetworkStream::RecvCreateFlyPacket` → `CFlyingManager::CreateIndexedFly`; iki karakterden biri görünürde
  değilse hiçbir şey çizilmez. Hazır olan: tür → `.msf` tablosu (`CLIENT_FLY_EFFECTS`) ve okuyucusu (`FlyData`). Eksik
  olan: tipli olay, uçuşun hareketi (hız, güdüm, ivme), ekli efekt ve kuyruk çizimi.
- Dövüşte eksikler: yay / ok, itilme / yere düşme / sersemleme, vuruş ve silah izi
  efektleri, sesler, oyuncuya saldırı (düello, savaş), ölüm penceresi (şimdilik `R` / `T` tuşları).
- Envanter yok: yerden alınan eşya sunucuda envantere girer ama client göstermez (yang HUD'da artar). Eşya
  kullanma / giyme / atma, NPC ile konuşma yok.
- Ağaç çarpışması yok (içinden geçilir).
- Nesnelerin yürünebilir yüzeyleri (köprü, merdiven; bina `.mdatr` dosyasındaki yükseklik üçgenleri) var
  (2026-12-02): `app/src/walkable_surface.rs` (`CAttributeInstance::GetHeight` portu), `BlockObjects::walkable_surfaces`,
  `ResourceManager::attribute_data`; `MapWorld::ground_height` araziyle nesne yüzeyinden yüksek olanı verir
  (`CMapOutdoor::GetHeight`), yani köprünün altında durulamaz (orijinalde de öyle). Karakterler, kamera ve yere
  tıklama aynı yüksekliği kullanır. Doğrulama: c1'deki taş köprüde başsız oyun görüntüsü.
- Nesne çarpışma hacimleri (bina `.mdatr` içindeki kutu / küre / silindir: duvarın içinden geçememe) yok; yalnız
  arazi öznitelik haritasındaki engeller.
- Işınlanma kodu yazıldı ama canlı doğrulanmadı (deneme hesabı GM değil, `/goto` reddedildi).
