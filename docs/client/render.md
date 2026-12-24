# Çizim çekirdeği (R2)

Rust client'ın GPU katmanı. İki crate:

| Crate | Yol | Görev |
|---|---|---|
| `hyunasf-render` | `src/client/render` | GPU çekirdeği (wgpu). Pencere kütüphanesini ve oyun dosya biçimlerini bilmez. |
| `hyunasf-app` | `src/client/app` | Pencere (winit), girdi, varlık → GPU köprüsü, ikililer (`model_viewer`; oyun penceresi sonra). |

## Çalıştırma

```sh
cd src
cargo run -p hyunasf-app --bin model_viewer -- "d:/ymir work/zone/b/obj/general_obj_watermill_01.gr2"
```

- Pack klasörü: `HYUNASF_PACK_DIR`; yoksa depo kökündeki `data/client/pack` (çalışma dizininden yukarı aranır).
- Yazı tipi: `HYUNASF_FONT` (bir `.ttf`); yoksa `font_discovery::FONT_CANDIDATES` sırası.
- **Pencere açmadan PNG:** `--screenshot <dosya.png> [--size 1000x800] [--camera <yaw>,<pitch>[,<uzaklık çarpanı>]] [--alpha-cutout]`.
  Olay döngüsü hiç kurulmaz, ekran dışı hedefe tek kare çizilir. Ajanlar/otomasyon doğrulamayı **yalnızca bu yolla** yapar; emin olmak için
  `env -u WAYLAND_DISPLAY -u DISPLAY` ile çalıştırın ve önce `cargo build -p hyunasf-app` yapın (`clippy`/`test` ikiliyi yenilemez; eski ikili pencere açar).
  Örnek: `model_viewer "d:/ymir work/npc/blacksmith/blacksmith.gr2" --screenshot build/r3-prep/blacksmith.png --size 800x900 --camera 180,10`
- Kontroller: sol tuş döndürür, sağ/orta tuş kaydırır, tekerlek yakınlaştırır, `C` alfa kesme, `R` görünümü sıfırlar, `Esc` çıkar.
- Model yolu bulmak için: `./build/release/hyunasf-tools pack list --filter "*.gr2"`, bilgi için `pack model <yol>`.
- Doğrulama: `cargo clippy -p hyunasf-render -p hyunasf-app --all-targets`, `cargo test -p hyunasf-render -p hyunasf-app`.

## `hyunasf-render` katmanları

| Modül | İçerik |
|---|---|
| `gpu_context` | `GpuContext`: instance/adapter/device/queue, kare hedefi, derinlik dokusu (`Depth32Float`), `resize`, `acquire_frame` / `finish_frame`. Hedef ya pencere yüzeyidir (`new`, yüzey `impl Into<wgpu::SurfaceTarget<'static>>`; eskiyen yüzeyi kendisi yeniden kurar) ya da ekran dışı `Rgba8Unorm` dokusudur (`new_offscreen`; `capture_image` kareyi `CapturedImage` olarak geri okur). Üst katmanlar ikisine aynı kodla çizer. |
| `camera` | Saf matematik. `CameraPose` + `PerspectiveProjection` = `Camera`; `project_to_screen` (isim etiketleri için). `OrbitCameraController` pozu üretir; oyun kamerası aynı pozu yazan başka bir denetleyici olacak. |
| `texture` | `GpuTexture::from_rgba8` (RGBA8, satırlar yukarıdan aşağı), CPU'da kutu filtresiyle mip zinciri (`MipMapping::Generated`). |
| `mesh` | `MeshVertex` (konum, normal, UV), `GpuMesh` (köşe + `u32` indeks tamponu). |
| `text` | `FontFace` (fontdue), `GlyphAtlas` (1024² R8, satır satır paketleme, saf), `text_layout` (`layout_text`, `measure_text`, saf), `text_pass` (GPU). |
| `draw_list` | Kare içeriği: `FrameView` (kamera, ışık, temizleme rengi), `DrawList` → `MeshDraw`, `TextDraw`. |
| `skinned_mesh` | `SkinnedMeshVertex`, `GpuSkinnedMesh`; pozu çizim komutu (`SkinnedMeshDraw::bone_matrices`) taşır. Bkz. "İskelet animasyonu". |
| `grass` | Çimen demetleri: `GpuGrassInstances` (yer listesi), `GrassDraw`, `GrassView` (rüzgâr, karakterin yeri, ışık). Köşe tamponu yok, demet köşe shader'ında kurulur. Bkz. `game.md` "Çimen". |
| `renderer` | `Renderer::new` (yazı tipsiz; metin komutları yok sayılır) / `Renderer::with_font`. `Renderer::render(context, view, draw_list)`: tek render pass; her iç pass önce `prepare` (uniform/köşe/atlas yükleme), sonra `draw`. Sıra: dünya mesh'leri, üstüne metin. |

Oyun kodu yalnızca `DrawList` doldurur; pipeline ve render pass'e dokunmaz. Yeni içerik türleri (arazi yaması, iskeletli karakter, UI dörtgeni)
`draw_list`'e yeni komut tipi + `renderer`'a aynı `prepare`/`draw` kalıbında yeni pass olarak eklenir.

Mesh hattı: grup 0 kare uniform'u (görüş-izdüşüm, ışık), grup 1 nesne uniform'u (model matrisi, normal matrisi, renk çarpanı, alfa eşiği; tek tamponda,
dinamik ofsetle), grup 2 malzeme (doku + örnekleyici: tekrar, trilinear, 8x anizotropik). Shader'lar: `src/client/render/src/shaders/mesh.wgsl`, `text.wgsl`.

Görünürlük (2026-12-23, `visibility.rs`, saf): bina parçaları ve ağaç grupları, sınır kutuları kameranın ya da çizilen gölge
haritasının görüş hacmiyle kesişmiyorsa o geçişte çizilmez (kamera, geniş ve yakın gölge haritası ayrı ayrı denetlenir;
arkadaki bir binanın görünen gölgesi bu yüzden kaybolmaz). Ağacın kutusu rüzgârı ve kameraya dönen yaprakları kapsar
(`TreeVertex::reach`). Zemin elenmez. Varlıkları (oyuncu, canavar, NPC, binek) oyun tarafı eler (`app/src/game/actor_sight.rs`):
kendisi de, güneşin yönünde 30 m aşağıya kadar izlenen gölgesi de kameraya girmeyen varlığa poz verilmez, varlık çizilmez;
hareketinin saati işlemeye devam eder, görüşe girince doğru yerinden sürer. Köşeleri oynatan yeni bir shader, kutusunu da ona göre büyütmelidir.

Harita bloklarının yüklenmesi (2026-12-23): haritanın yalnız karakterin çevresindeki blokları yüklüdür. Karakter yürürken
(`MapWorld::follow`) halkaya giren yeni bloklar ayrı bir iş parçacığında okunup ekran kartına yüklenir
(`app/src/background_loader.rs`) ve hazır olunca görünür; kare beklemez. Haritaya girişte ve zemini henüz yüklenmemiş bir bloğa
sıçramada bütün halka beklenir (`focus_on`): karakterin basacağı zemin gerekir. Yüklenemeyen blok yeniden istenmez. Bu yolda
kaynak üreten kod `GpuContext` ve `Renderer` değil, kopyalanabilen `GpuHandle` (aygıt + kuyruk) ve `WorldResourceFactory`
(malzeme, zemin parçası; `resource_factory.rs`) alır. `map_viewer` serbest kamerasıyla bekleyen yolda kalır.

Görsel testler: `tests/modules/render/offscreen_rendering.rs` gerçek GPU'da ekran dışı hedefe çizip pikselleri denetler (dokulu kare dik ve aynasız mı,
arka yüz ayıklama, derinlik, renk çarpanı, alfa kesme, yeniden boyutlandırma). GPU açılamazsa testler kendini atlar.

## `hyunasf-app` parçaları

| Modül | İçerik |
|---|---|
| `pack_location` | Pack klasörünü bulur (`HYUNASF_PACK_DIR` ya da depo). |
| `font_discovery` | Arayüz yazı tipini seçer; Türkçe harflerin hepsini içermeyen aday atlanır. |
| `background_loader` | Saf: istenenleri kendi iş parçacığında sırayla yükler, bitenleri beklemeden verir (harita blokları). |
| `resource_cache` | Saf, genel önbellek (aşağıda). |
| `resource_manager` | `ResourceManager`: pack yolu → `Arc<GpuTexture>` / `Arc<ModelGeometry>`. |
| `model_loading` | `ModelGeometry` (bir `.gr2`'nin `GpuMesh`'leri + parça → doku yolu; paylaşılır) ve `LoadedModel` (paylaşılan geometri + bu kullanıma özel malzemeler). Eksik/çözülemeyen doku gri yedekle değişir ve uyarı olarak listelenir. |
| `model_scene` | Görüntüleyicinin sahnesi (model, yörünge kamerası, bilgi metni); herhangi bir `GpuContext`'e çizer, pencere ve PNG yolu aynı kodu kullanır. |
| `viewer_options`, `screenshot` | Komut satırı ayrıştırma (saf, testli) ve `CapturedImage` → PNG. |
| `bin/model_viewer` | winit `ApplicationHandler` (yalnızca girdi/yeniden boyutlandırma olduğunda çizer) ya da `--screenshot` ile penceresiz tek kare. |

## Kaynak yöneticisi

```
üst katman (model, arazi, karakter)  ──►  ResourceManager  ──►  ResourceCache<GpuTexture>, ResourceCache<ModelGeometry>
                                            │ yükleyici: PackCollection.read → çözücü (hyunasf-assets) → GPU'ya yükleme (hyunasf-render)
```

- **Konum:** `hyunasf-app`. `hyunasf-render` dosya biçimlerini, `hyunasf-assets` GPU'yu bilmiyor; ikisini birleştiren tek yer burası.
  Üst katmanlar pack okumaz, doku yüklemez; yalnızca yol verip `Arc` alır.
- **`ResourceCache<Resource>`** (saf, GPU'suz birim testli): `get_or_load(ad, yükleyici)`; yükleyici kaynağı ve bayt boyutunu döndürür.
  - Aynı ad bir kez yüklenir; tekrar isteyen aynı `Arc`'ı alır.
  - Eşzamanlı istekler: ad başına bir `OnceLock` yuvası; yükleme sırasında ikinci iş parçacığı bekler, ikinci yükleme başlamaz. Yükleme sırasında
    önbellek kilidi tutulmaz, farklı adlar paralel yüklenir (ileride arka plan yükleme iş parçacıkları için hazır).
  - Başarısız yükleme de hatırlanır (eksik dosya her karede yeniden aranmaz); `forget(ad)` / `clear()` ile sıfırlanır.
  - **Tahliye:** bayt bütçesi aşılınca, önbellek dışında kimsenin tutmadığı (`Arc::strong_count == 1`) kaynaklar en eski kullanılandan başlayarak
    bırakılır. Kullanımdaki kaynak asla bırakılmaz; bütçe hedef, kesin sınır değil. Kural tek saf işlevde (`least_recently_used_victims`);
    farklı politika (tür başına bütçe, harita akışında uzaklık önceliği) bu işlevi değiştirerek eklenir.
  - `statistics()`: isabet, yükleme, hata, tahliye, yerleşik sayı/bayt (görüntüleyici "Doku önbelleği" satırında gösterir).
- **Varsayılan bütçe** (`ResourceBudgets::default`): doku 1 GiB, geometri 512 MiB; bütün harita yüklenince ayarlanacak.
- **Sıkıştırılmış doku yükleme (2026-12-07):** dünya dokuları (`ResourceManager::texture`) için DXT1 / DXT3 / DXT5 DDS dosyaları
  çözülmeden, dosyadaki blokları ve küçültme düzeyleriyle (mip) ekran kartına verilir (`BlockCompressedImage::read` →
  `GpuTexture::from_block_compressed`, BC1 / BC2 / BC3; renkler düz piksellerdeki gibi sRGB çevrimsiz). Bellek düz RGBA'nın 1/8'i (DXT1)
  ya da 1/4'ü (DXT3 / DXT5). Ölçüm (c1, `map_viewer`, 9 blok): doku belleği 1213 MB → 273 MB, blok yükleme 2,7 sn → 1,8 sn.
  - Şu durumlarda eski yol (çöz + RGBA + CPU'da mip üret) kullanılır: ekran kartında `TEXTURE_COMPRESSION_BC` yoksa (özellik yalnızca
    varsa istenir, `GpuContext::OPTIONAL_FEATURES`), dosya DDS / DXT değilse, kenarı 4'ün katı değilse, küp haritaysa ya da **mip zinciri
    1x1'e kadar tam değilse**. Sonuncusu c1'de 39 dosya (gökyüzü kutusu yüzleri, gemi dokuları, çalılar; yaklaşık 90 MB): bunları da
    sıkıştırılmış tutmak için eksik düzeyleri üretip yeniden sıkıştırmak (BC kodlayıcı) ya da zinciri eksik yüklemek gerekir; karar açık.
  - Arayüz resimleri (`InterfaceSheet`) bu yolu kullanmaz: çoğunun kenarı tam blok değil ve mip gerekmiyor.
  - `GpuTexture::memory_bytes` gerçek bayt sayısını tutar; önbellek bütçesi artık tahmin yerine onu sayar.
- Malzemeler (`MeshMaterial`) önbelleğe alınmaz: ucuz bir bind group, alfa kipi kullanıma özel.
- Arazi dokuları, `prb` nesneleri vb. geldiğinde `ResourceManager`'a aynı kalıpla yeni `ResourceCache` alanı + yükleyici eklenir.

## `hyunasf-assets`'ten istenenler

Çizim tarafının doğru sonuç vermesi için okuyuculardan beklenen, bugün olmayan bilgiler (`formats/granny` başka ajanın alanı, buradan dokunulmadı):

1. **Malzeme alfa bilgisi** (`TriangleGroup` ya da ayrı malzeme yapısı): opaklık dokusu var mı ve dosya adı (eski client:
   `GrannyGetMaterialTextureByType(..., GrannyOpacityTexture)`; opaklık dokusu yayılım dokusuyla aynıysa alfa testi/karışımı açılıyor,
   `EterGrnLib/Material.cpp` `TYPE_BLEND_PNT`). Bu olmadan alfa kesme elle (`C` / `--alpha-cutout`) açılıyor.
2. **İki yüzlülük** bayrağı (`Material.cpp` iki yüzlü malzemede `D3DCULL_NONE`).
3. **İskelet ve ağırlıklar:** köşe başına kemik indisleri/ağırlıkları, kemik hiyerarşisi + ters bağlama matrisleri; animasyon eğrileri (R4).
   Şimdilik `ModelMesh::skinned` yalnızca bilgi olarak gösteriliyor, model bağlama pozunda çiziliyor.
4. **BitKnit** açıcı: bu sıkıştırmayı kullanan `.gr2` dosyaları bugün "çizilebilir mesh yok" hatası veriyor.
5. Arazi (R3) için: yükseklik haritası, doku indeks/alfa haritaları, `Setting.txt`/`textureset` çözümü, su; hepsi `ResourceManager` yükleyicisi
   olarak bağlanacak, düz diziler (`Vec<f32>`, `Vec<u8>`) döndürmeleri yeterli.

## İskelet animasyonu

R4 çekirdeği (2026-11-30): bir Granny modeli bir animasyon dosyasıyla hareketli çizilir. Üç katman:

| Katman | Dosya | İçerik |
|---|---|---|
| `hyunasf-assets` | `formats/granny/model.rs` | `ModelMesh::{bone_bindings, bone_indices, bone_weights, skeleton_index}`, `Bone::inverse_bind_world`, `Skeleton::{initial_placement, world_transforms_from, bind_world_transforms, skinning_transforms}`, `StaticModel::skeletons`. |
| | `formats/granny/skinning.rs` | Saf: `BoneBindingMap` (mesh'in kemik bağları → iskelet kemiği, ada göre; `palette`), `blended_local_transforms`, `skinned_position` / `skinned_bounds` (shader'ın CPU eşi). |
| `hyunasf-render` | `skinned_mesh.rs`, `skinned_mesh_pass.rs`, `shaders/skinned_mesh.wgsl` | `SkinnedMeshVertex` (konum, normal, UV, 4 kemik indeksi `u8`, 4 ağırlık), `GpuSkinnedMesh`, `SkinnedMeshDraw` + `DrawList::draw_skinned_mesh`. Shader `mesh.wgsl`'in üstüne eklenir: nesne uniform'u, ışık, sis, alfa kesme ve fragment shader ortaktır; yalnızca köşe shader'ı farklı. |
| `hyunasf-app` | `skinned_model.rs`, `animated_model.rs` | `SkinnedModelGeometry` (paylaşılan GPU mesh'leri + iskelet), `AnimationClip`, `AnimationPlayback`, `SkeletonPose`, `AnimatedModel`. `ResourceManager::{skinned_model_geometry, animation_clip}` önbellekleri. |

### Veri modeli (dosyadan doğrulandı)

- **Bütün mesh'ler model uzayında, bind pozunda saklanır**, rijit olanlar da. Client hepsini aynı "composite" matrisle oynatır
  (kemiğin o anki dünya matrisi × ters bind dünya matrisi, `GrannyGetWorldPoseComposite4x4Array`): iskeletli mesh köşe başına 4 kemiği
  karıştırır (`CGrannyMesh::DeformPNTVertices`), rijit mesh bağlı olduğu tek kemiğinkini kullanır
  (`CGrannyModelInstance::UpdateWorldMatrices`). Bu yüzden rijit mesh "her köşesi 0. bağa ağırlık 1 ile bağlı" bir mesh olarak okunur ve
  aynı geçişten çizilir (canavarın elindeki yay, kılıç modeli).
- **Düzeltme:** eski okuyucu rijit mesh'lerin köşelerine kemiğin duruş pozunu gömüyordu; bu yanlıştı (kanıt: `monster/barbarian_bow` yayı
  elden uzakta, `zone/a/building/a1-001-house3.gr2` yan yatmış çiziliyordu; ikisi de artık doğru). 6 386 rijit mesh etkileniyordu
  (zone 1 803, monster 1 392, npc 919, ...).
- **Köşedeki kemik indeksi mesh'in `BoneBindings` dizisine indekstir**; bağ kemiği adıyla gösterir. Ad, pozu veren iskelette aranır
  (`BoneBindingMap::resolve`, büyük/küçük harf duyarsız): saç gibi parçalar kendi dosyasındaki değil gövdenin iskeletine bağlanır
  (client: `GrannyNewMeshBinding(mesh, kendi iskeleti, gövde iskeleti)`).
- **Bind pozu ≠ duruş pozu:** dışa aktarıcı modeli orijine taşımak için kök kemiğin dönüşümünü (ya da bir kısmını) silmiş, sildiğini
  `granny_model::InitialPlacement`'a yazmış (`Skeleton::initial_placement`; savaşçıda kalça yüksekliği 99,4 cm + 90° dönüş). Ters bind
  matrisleri (`InverseWorldTransform` / `InverseWorld4x4`) özgün sahneye göredir. `bind_world_transforms` (yerleşim + duruş pozu) 4 853
  iskeletin 4 849'unda ters bind matrislerinin tam tersidir. Animasyonların kök izi yerleşimi kendi taşır.
- Ağırlıklar bayt (`NormalUInt8`), toplamı 1'e normalize edilir; bağ sayısının dışındaki indeks ağırlığını kaybeder
  (`sanitized_bone_influences`). En çok bağ: 243 (bayt indekse sığar).

### Çizim

Karedeki bütün iskeletli çizimlerin kemik matrisleri tek bir storage buffer'da ("kemik paleti", grup 3) art arda durur; çizimin nesne
uniform'u paletteki ilk matrisini ve matris sayısını taşır (`parameters.y/z`). Aynı dilimi veren çizimler (bir mesh'in malzeme parçaları)
tek kopya paylaşır. Palet boşsa mesh bind pozunda çizilir. Mesh GPU'da hiç değişmez; yüz karakter aynı `GpuSkinnedMesh`'i paylaşır
(client CPU'da deforme edip dinamik köşe tamponuna yazıyordu). Normal, kemik matrislerinin doğrusal kısmıyla döndürülür.

### Oyun tarafı API'si (`hyunasf_app::animated_model`)

```rust
// Gövde: iskeleti karakterin iskeleti olur. Geometri ve dokular ResourceManager önbelleğinden paylaşılır.
let mut warrior = AnimatedModel::load(&resources, &context, &renderer, "d:/ymir work/pc/warrior/warrior_novice.gr2")?;
// Saç: gövdenin kemiklerine ada göre bağlanır, aynı pozu paylaşır (client: SetLinkedModelPointer).
let hair = warrior.add_linked_part(&resources, &context, &renderer, "d:/ymir work/pc/warrior/hair/hair_1_4.gr2")?;
// Silah: gövdenin bir kemiğine takılır, kendi iskeletinin duruş pozunda kalır (client: AttachModelInstance).
let sword = warrior.attach_part(&resources, &context, &renderer, "d:/ymir work/item/weapon/00010.gr2", "equip_right_hand")?;

// Animasyon: klip önbellekten; oynatma yalnızca "klibin hangi anı" sorusunu yanıtlar.
let run = resources.animation_clip("d:/ymir work/pc/warrior/general/run.gr2")?;
let mut playback = AnimationPlayback::new(run, PlaybackMode::Looping).with_speed(1.0);

// Her karede:
playback.advance(delta_seconds);
warrior.apply_playback(&playback);                  // = apply_animation(&clip.animation, playback.sample_time())
warrior.draw(&mut draw_list, model_matrix);         // draw_tinted(..., tint) de var

// Tek seferlik: PlaybackMode::Once son pozda kalır, playback.is_finished() true olur.
// İki animasyon arası geçiş (şimdilik oyun tarafı yapar):
let blended = blended_local_transforms(&from.sample(warrior.skeleton()), &to.sample(warrior.skeleton()), fraction);
warrior.apply_local_transforms(&blended);
// Kemiğe bağlı efekt / isim etiketi: warrior.bone_world_matrix("Bip01 Head") (model uzayı; model_matrix ile çarpılır).
// Parça değiştirme: warrior.remove_part(sword); bind pozu: warrior.apply_bind_pose().
```

`model_viewer`: `--animation <paket yolu .gr2>` (pencerede gerçek zamanlı, döngülü), `--time <saniye>` (ekran görüntüsündeki an),
`--once`, `--part <gr2>` (bağlı parça), `--attach <kemik>=<gr2>`. Bunlardan biri verilmezse model eski statik yoldan çizilir.

### Doğrulama

- Birim testleri: `skinning.rs` (palet, bağ eşleme, ağırlık normalizasyonu, poz karışımı, takılı model), `skinned_mesh_pass.rs`
  (palet yerleşimi), `animated_model.rs` (oynatma zamanı, pozlar), `tests/modules/render/offscreen_rendering.rs::a_skinned_square_follows_its_bones`
  (gerçek GPU'da piksel denetimi).
- Gerçek veri: `cargo test --release -p hyunasf-assets skinning -- --include-ignored --nocapture` (pc / monster / npc altındaki
  12 416 `.gr2`, 13 311 mesh: tutarsız ağırlık / indeks 0, iskelette bulunamayan bağ 0).
- Görsel (`build/agent-r4/shots/`): savaşçı `general/run.gr2` 0,00 / 0,25 sn, `onehand_sword/attack.gr2` 0,1 / 0,4 sn (saç + kılıç),
  `monster/wolf/20.gr2`, `monster/barbarian_bow/20.gr2` (rijit yay eli izliyor).

### Bilinen eksikler

- Eğriler 2026-12-24'ten beri özgün gibi B-spline'dır, döngünün dikişi dahil (`formats.md` "Ara değer hesabı").
- Kök hareketi: animasyonun kök izi olduğu gibi uygulanır; client'ın `GrannyUpdateModelMatrix` ile ayırdığı birikimli hareket
  (`.msa` `Accumulation`) yok. `run.gr2` yerinde koşuyor; öne atılan saldırılarda model kendi matrisinden uzaklaşabilir.
- Animasyon karışımı hazır bir geçiş denetleyicisi olarak yok (yapı taşı `blended_local_transforms` var). LOD modelleri, iki yüzlü ("2x")
  mesh'ler, takılı parçanın kendi animasyonu (kanat), `.msa` olayları bağlı değil.
- Animasyonu olmayan model: `AnimatedModel` bind pozunu `InitialPlacement` ile kurar (köşeler dosyadaki yerinde). Client hiçbir şey
  oynatmayan modeli yerleşimsiz duruş pozunda çizer; yerleşimi dolu olan binalarda (ör. su değirmeni, +861,6 cm) bu, statik çizimle
  client arasında bir yükseklik farkı demektir. Doğrulanmadı; harita nesneleri havada / gömülü görünürse ilk bakılacak yer burası.
- `Animation::sample_skeleton` her kemik için izi ada göre arar (kemik × iz karşılaştırma); çok karakterli sahnede iz → kemik eşlemesi
  bir kez çözülüp saklanmalı.
- Birden çok iskeletli dosyalarda (6 dosya) yalnızca ilk bağlı mesh'in iskeleti pozlanır.

## Saydamlaşan gövdeler

Beliren ve kaybolan varlıklar (`docs/client/game.md` "Belirme ve kaybolma") `DrawList::draw_fading(opaklık, yer, |liste| ...)` ile çizilir: kapanışın içinde
eklenen katı ve iskeletli mesh'lerin hepsi tek gövde sayılır (binici + hayvan + silah). Opaklık 1 ise sıradan çizimdir, 0 ise hiçbir şey
eklenmez. `tint`'in alfasını yalnız bu fonksiyon değiştirir.

* **İki adım** (`mesh_pass::MeshStage`): gövde önce yalnız derinliğe yazılır, sonra en yakın yüzeyi karışımla çizilir. Arkadaki dünya
  görünür, gövdenin kendi içi ve arka yüzü görünmez. **Özgünden fark (bilerek):** özgün client derinliğe yazarak tek adımda karıştırır; iç
  yüzeylerin görünmesi üçgenlerin sırasına kalır.
* **Sıra:** su ve çimenden sonra, efektlerden önce; uzaktaki gövde önce. **Özgünden fark (bilerek):** özgünde varlıklar sudan önce çizilir;
  derinliğe yazan saydam gövde arkasındaki suyu ve çimeni silerdi. Karşılığı: suyun içinde duran gövdenin su altındaki kısmı geçiş
  boyunca suyun üstündeymiş gibi görünür.
* **Gölge:** opaklığı 0,5'in altındaki çizimler gölge haritasına girmez.

Testler: `offscreen_rendering.rs::a_fading_body_lets_the_world_through_but_not_its_own_far_side`, `tests/unit/client/render/draw_list.rs`.

## Kararlar ve varsayımlar

- **Koordinat sistemi:** sağ el, Z yukarı, 1 birim = 1 cm. Eski client `D3DXMatrixLookAtRH` / `D3DXMatrixPerspectiveFovRH` kullanıyor
  (`EterLib/Camera.cpp`, `GrpBase.cpp`). Granny köşeleri dönüştürülmeden kullanılıyor; model ekranda dik duruyor (doğrulandı).
- **Model yönü:** karakter/NPC modelleri -Y'ye bakar (yaw 25°'de ön, 180°'de sırt görünür; `build/r3-prep/` görüntüleriyle doğrulandı).
- **Yüz yönü:** ön yüz saat yönünün tersi, arka yüz ayıklanır (eski client `D3DCULL_CW`).
- **UV:** V = 0 dokunun üst satırı (Direct3D ile aynı); çevirme yok (doğrulandı: tahta/kaya dokuları doğru oturuyor).
- **İzdüşüm:** FOV 30°, yakın düzlem 100 (eski client varsayılanı), derinlik 0..1.
- **Renk uzayı:** gamma uzayında çizim (sRGB dönüşümü yok; yüzey ve dokular `Unorm`). Eski client'ın sabit işlevli D3D hattı böyle çalışıyor;
  arazi karışımı, eklemeli efektler ve UI alfa karışımı aynı görünsün diye. Mip üretimi de gamma uzayında.
- **Alfa:** varsayılan opak. Oyunun opak dokuları alfa kanalında başka veri tutabiliyor (zırhta parlaklık maskesi); eski client alfayı yalnızca
  malzemede opaklık dokusu varsa kullanıyor (`EterGrnLib/Material.cpp`). `StaticModel` bu bilgiyi henüz vermediği için görüntüleyicide `C` tuşuyla
  elle açılıyor (`AlphaMode::Cutout`). Yarı saydam karışım (`TYPE_BLEND_PNT`) henüz yok.
- **Yazı tipi:** eski client GDI'dan "Tahoma" istiyor (`EterLib/Util.cpp` `GetFontFaceFromCodePage`, Türkçe 1254 dahil; `GrpFontTexture.cpp`
  antialias'lı `CreateFontIndirect`). Client klasöründe TTF yok. Seçilen: **`/usr/share/wine/fonts/tahoma.ttf`** (Wine'ın Tahoma'sı; ğüşıöç ĞÜŞİÖÇ var).
  Yedekler: DejaVu Sans, Noto Sans, Liberation Sans. Rasterleştirici: `fontdue`. Kerning yok (GDI da yapmıyordu).
- **Sürümler:** wgpu 30, winit 0.30 (0.31 henüz beta), glam 0.34 (görüş/izdüşüm işlevleri `glam::camera::rh` altında), pollster 1, fontdue 0.9.
- **Yüzey:** vsync (`AutoVsync`), opak bileşim (`CompositeAlphaMode::Opaque`, destekleniyorsa).

## Bilinen eksikler

- MSAA yok; ışık tek yönlü + ortam (eski client'ın malzeme/ışık ayarları R3–R5'te).
- Yarı saydam malzeme, iki yüzlü malzeme, opaklık dokusu bilgisi yok (bkz. "`hyunasf-assets`'ten istenenler").
- BitKnit ile sıkıştırılmış ve yalnızca animasyon içeren `.gr2` dosyaları "çizilebilir mesh yok" hatasıyla reddedilir (R1 işi).
- Metin: tek yazı tipi, tek atlas; atlas dolarsa bir sonraki karede sıfırlanır. Dış çizgi (outline) yerine 1 piksel gölge var. Sağdan sola yazı yok.
- Kaynak yükleme eşzamanlı (çağıran iş parçacığında); önbellek iş parçacığı güvenli ama arka plan yükleyici henüz yok.
- Pencere kipindeki fare denetimi (döndürme/kaydırma/yakınlaştırma) ekranda denenmedi; yalnızca kamera matematiği birim testli.
