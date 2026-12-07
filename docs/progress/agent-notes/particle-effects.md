# Parçacık efektleri (`.mse`): ajan notu

- 2026-12-06 · Bitti: `.mse` parçacık sistemleri oynatılıyor ve çiziliyor (saf simülasyon + render geçişi + model_viewer `--effect`). Derleme dizini: `build/agent-particles`. Kanıt resimleri: `build/agent-particles/shots/`.

## Ne yapıldı

1. **Saf simülasyon** — `src/client/app/src/game/particle_effect.rs` (GPU / dosya erişimi yok, rastgelelik tohumlu `EffectRandom` ile). `EffectLib` portu: `CEffectInstance::OnUpdate`, `CEffectElementBaseInstance::Update` (başlangıç gecikmesi), `CParticleSystemInstance::OnUpdate` / `CreateParticles` (döngü, `LoopCount`, saniyedeki üretim + artık, `MaxEmissionCount`, yayıcı şekilleri nokta / elips / kare / küre, inner / outer, yön + rastgele saçılma, hız), `BuildDecorator` + dekoratörler (dönme türleri, doku animasyonu ileri / geri / rastgele kare / rastgele yön, ölçek, renk + alfa, yerçekimi, hava direnci), `CParticleInstance::Update` (hareket, yayıcının açısal hızı), `CEffectElementBase::GetPosition` (yol: doğrusal + Bézier), `AttachEnable` (parçacık efekt uzayında kalır, origin'i izler; değilse doğduğu anda çizim uzayına geçer ve geride kalır), LIE türünde origin'in yönü.
2. **Render geçişi** — `src/client/render/src/particle.rs` + `shaders/particle.wgsl`. Sudan sonra, arayüzden önce; derinlik testi açık (`LessEqual`), derinlik yazımı kapalı, culling yok. Dörtgenler her kare CPU'da kurulur (`quad_axes` = `CParticleInstance::Transform` portu, saf, testli) ve büyüyen tek vertex buffer'a yüklenir; aynı (doku, blend) ardışık çizimler tek GPU çizimi olur. Blend başına pipeline tembel oluşturulur (`HashMap<ParticleBlend, RenderPipeline>`). Bütün `D3DBLEND_*` 1..11 eşlendi (eski client'ın 8→5 ve 7→2 değişimleri dahil), `D3DTOP_*` renk işlemleri 2..11 shader'da. Hedefin alfa kanalına dokunulmaz (ekran görüntüsünde delik açılmasın). Sis: parçacık sis renginde boyanmaz, sis oranında görünmez olur.
3. **GPU yapıştırıcısı** — `src/client/app/src/effect_loading.rs`: `LoadedEffect` (script + parçacık dokularının materyalleri) ve simülasyon çıktısını `DrawList`'e çeviren `draw`.
4. **model_viewer** — `--effect <paket yolu .mse>` (modelle ya da modelsiz), `--time` artık efekt için de geçerli. `ViewerOptions::model_path` `Option<String>` oldu, `ViewerOptions::effect: EffectOptions` eklendi.
5. **Testler** — `tests/unit/client/app/game/particle_effect.rs` (22 test), `tests/unit/client/render/particle.rs` (11 test), `tests/unit/client/app/viewer_options.rs` (+1 test, 1 test güncellendi). `cargo test -p hyunasf-app -p hyunasf-render` yeşil (231 + 59), build ve clippy uyarısız.

## Çağrılacak API

```rust
// hyunasf_app::effect_loading
pub struct LoadedEffect { pub pack_path: String, pub data: Arc<EffectData>, pub warnings: Vec<String>, /* materyaller */ }
impl LoadedEffect {
    pub fn load(resources: &ResourceManager, context: &GpuContext, renderer: &Renderer, pack_path: &str) -> Result<Self>;
    pub fn start(&self, seed: u64) -> EffectInstance;
    pub fn draw<'effect>(&'effect self, instance: &EffectInstance, draw_list: &mut DrawList<'effect>);
}
pub fn particle_facing(billboard_type: BillboardType) -> ParticleFacing;
pub fn particle_draw<'material>(material: &'material MeshMaterial, batch: &ParticleBatch<'_>) -> ParticleDraw<'material>;

// hyunasf_app::game::particle_effect
pub const REFERENCE_FRAMES_PER_SECOND: f32 = 60.0;
pub const MAXIMUM_STEP_SECONDS: f32 = 1.0 / 30.0;
pub struct EffectRandom; // new(seed: u64), next_number(), fraction(), between(min, max), index(count), coin()
pub enum BillboardType { None, AllAxes, AroundVertical, Lying, TwoFaces, ThreeFaces } // from_number(u8)
pub fn element_position(path: &[PositionKey], time: f32) -> Vec3;
pub struct DrawnParticle { pub position: Vec3, pub half_size: Vec2, pub rotation_degrees: f32, pub color: [f32; 4], pub movement: Vec3 }
pub struct ParticleBatch<'effect> { pub texture_path: &'effect str, pub blending_source: u8, pub blending_destination: u8, pub color_operation: u8, pub billboard_type: BillboardType, pub stretched: bool, pub particles: Vec<DrawnParticle> }
impl EffectInstance {
    pub fn new(effect: Arc<EffectData>, seed: u64) -> Self;
    pub fn effect(&self) -> &Arc<EffectData>;
    pub fn advance(&mut self, elapsed_seconds: f32, origin: Mat4);
    pub fn set_emitting(&mut self, emitting: bool);
    pub fn is_over(&self) -> bool;
    pub fn particle_count(&self) -> usize;
    pub fn particle_batches(&self) -> Vec<ParticleBatch<'_>>;
}

// hyunasf_render
pub struct ParticleQuad { pub position: Vec3, pub half_size: [f32; 2], pub rotation_degrees: f32, pub color: [f32; 4], pub movement: Vec3 }
pub struct ParticleDraw<'resources> { pub material: &'resources MeshMaterial, pub blend: ParticleBlend, pub color_operation: ParticleColorOperation, pub facing: ParticleFacing, pub stretched: bool, pub quads: Vec<ParticleQuad> }
impl DrawList<'resources> { pub fn draw_particles(&mut self, draw: ParticleDraw<'resources>); }
impl ParticleBlend { pub const ALPHA; pub const ADDITIVE_ALPHA; pub const ADDITIVE; pub fn from_direct3d(source: u8, destination: u8) -> Self; }
impl ParticleColorOperation { pub fn from_direct3d(number: u8) -> Self; }
pub enum ParticleFacing { Camera, AroundVertical, Lying, TwoFaces, ThreeFaces }
pub struct CameraAxes { pub view: Vec3, pub cross: Vec3, pub up: Vec3 } // CameraAxes::of(&CameraPose)
```

Oyun sahnesinde kullanım (GM işareti):

```rust
let gm_mark = LoadedEffect::load(&resources, context, &renderer, "locale/common/effect/gm.mse")?; // bir kez, paylaşılır
let mut instance = gm_mark.start(seed);                 // karakter başına (seed: ör. VID)
instance.advance(delta_seconds, bone_matrix_in_drawn_space); // her kare; origin = Bip01'in çizim uzayındaki matrisi
gm_mark.draw(&instance, &mut draw_list);                // her kare
if instance.is_over() { /* at */ }                      // gm.mse döngülü: hiç bitmez; yumuşak bitirmek için set_emitting(false)
```

`LoadedEffect`'in ömrü `DrawList`'ten uzun olmalı (materyaller ondan ödünç alınır); `EffectInstance` ödünç alınmaz.

## Bulgular

- `gm.mse`: tek sistem, `MaxEmissionCount 1`, döngülü (`CycleLength 0.5`, `LoopCount 0`), ömür 2,2 sn, alfa ile belirip kaybolur, `AttachEnable 1`, blend 5/6, yol noktası `(0, 0, 110.15)` (origin'in 110 cm üstü), yukarı doğru 45 cm/sn ile başlar, yerçekimi ve hava direnciyle yavaşlar. **Dokusu `ymirred.tga` adına rağmen bu pakette sarı bir "GM" amblemi** (kırmızı "ymir" yazısı değil); resimde düz, okunur, kameraya dönük.
- Boyut ekseni: eski client'ta `SizeX × ScaleX` ekranda DİKEY, `SizeY × ScaleY` YATAY yarı uzunluktur (gm: 12,8 yüksek × 25,6 geniş yarı boyut). Aynen taşındı.
- Kare hızı: eski client hava direncini ve yayıcının açısal hızını kare başına uygular. 60 kare/sn'ye göre normalleştirildi (240 Hz'de aynı görünüm; testli). Uzun adımlar en çok 1/30 sn'lik adımlara bölünür.
- Bir adımda doğan parçacıklar dönme yönü / doku animasyonu yönü seçimini ilk parçacıktan devralır (client dekoratörü klonluyor); aynen taşındı.

## Yapılmayan / doğrulanmayan

- **Mesh ve ışık öğeleri oynatılmıyor** (`EffectData::meshes` / `lights`); `EffectInstance::advance` içinde yerleri yorumla işaretli. Yalnızca mesh'ten oluşan bir efekt ilk adımda "bitti" sayılır. `drugup_red.mse`'nin 2 mesh'i çizilmiyor, yalnız parçacıkları.
- Efekt sesleri (`.mss`) yok.
- Renk: client anahtarlar arasını 8 bit `DWORDCOLOR` ile karıştırır; burada kayan noktalı (`ParticleProperty::color_at`).
- Dokusu olmayan sistem: client'ta sonsuza dek canlı ama görünmez kalır; burada hemen biter.
- `set_emitting(false)` + döngülü efekt: client'ta efekt canlı kalır; burada son parçacık ölünce `is_over()` true (bilinçli ek).
- Frustum culling yok (client parçacık başına yapıyor); `BoundingSphere*` kullanılmıyor.
- Parçacıklar kendi aralarında derinliğe göre sıralanmıyor (client da sıralamıyor); çizim sırası = `draw_particles` çağrı sırası.
- Örnekleyici: dünya materyalinin tekrar eden örnekleyicisi (`create_material`); client da WRAP kullanıyor.
- **Doğrulanmadı**: pencere modu (`--effect` gerçek zamanlı; kod yolu aynı ama pencere açılmadı), sis altında görünüm (model_viewer'da sis yok; shader derleniyor, görsel bakılmadı), `stretched` ve `TwoFaces` / `ThreeFaces` türleri gerçek bir efektle (yalnız birim testleri), `LoopCount > 0`, yol üzerinde hareket eden yayıcı ve açısal hız gerçek efektle (yalnız birim testleri), ALL dışı blend / renk işlemi kombinasyonlarının çoğu. GPU piksel testi eklenmedi.
- `ResourceManager`'a efekt önbelleği eklenmedi (`LoadedEffect::load` her çağrıda scripti yeniden okur; dokular önbellekten gelir). Çağıran `LoadedEffect`'i kendisi saklamalı.
- Dokunulmaması istenen dosyalarda değişiklik gerekmedi.

## Görsel doğrulama (Read ile bakıldı)

`cd src && env -u WAYLAND_DISPLAY -u DISPLAY ../build/agent-particles/release/model_viewer --effect "locale/common/effect/gm.mse" --time 1 --camera 0,0,2.5 --size 640x480 --screenshot /tmp/gm.png`

- `gm_front.png`, `gm_side_above.png`: sarı "GM" amblemi, düz, kameraya dönük (iki farklı açıdan aynı duruş).
- `gm_behind_warrior.png`: model origin'inde (göğüs hizası) savaşçının arkasında kalıyor: derinlik testi çalışıyor.
- `level_up_warrior.png` (`d:/ymir work/effect/etc/levelup_1/level_up.mse`): yerde yatan halka (LIE) + dikey ışık sütunları (Y), toplamalı blend.
- `drugup_red_0.3.png`, `drugup_red_warrior.png`: küreden doğan ~10 kırmızı halka parçacığı (MODULATE2X, 5/2).
