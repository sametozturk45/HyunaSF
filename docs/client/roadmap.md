# Rust client yol haritası (oynanabilir, Wine client'ın yerini alan)

**Karar (kullanıcı, 2026-11-29):** client en öncelikli iş. Hedef: Wine client'a ihtiyaç bırakmayan, Linux'ta derlenen tam bir Rust client.
Sunucu işleri (Q6, Faz 6) client eşitliğine kadar ikinci planda; bundan sonraki bütün özellikler yeni client üzerinden test edilir.
Önceki "kademeli" karar (başsız client → sunucu → çizim) bu kararla değişti; başsız çekirdek (R0) bitti ve çizimin tabanı olarak kalıyor.

## Elde olanlar

| Parça | Durum |
|---|---|
| Ağ: şifreli transport, el sıkışma, oturum (auth → seçim → oyun), 10 paket tipi çözülüyor | `src/client/core` (R0 tamam) |
| Pack okuyucu (`.nid/.nidx`, anahtarlar, 125 bin dosya) | `tools/hyunasf-tools/src/client_pack` |
| Granny `.gr2` modeller (mesh, bind pozu; BitKnit ve animasyon yok) | `tools/.../formats/granny` |
| Görüntü çözme (`tga`, `dds`, `sub`), LZO, Snappy, TEA | `tools/.../client_assets`, `formats/` |
| Çizim çekirdeği: wgpu bağlamı, kamera, dokulu+ışıklı mesh hattı, metin, `model_viewer` | `src/client/render`, `src/client/app` (R2, `docs/client/render.md`) |
| Proto/metin tabloları (eşya, mob, ırk, npc listesi) | `tools/.../formats`, `src/shared/proto` |

## Paketlerdeki varlık türleri (125 011 dosya)

`dds` 19.9k, `gr2` 18.4k (model), `tga` 11k, `txt` 10.6k, `msa` 10.3k (hareket/animasyon), `prb` 9.2k (nesne özellikleri),
`raw` 6.3k (arazi yükseklik/doku verisi), `mss` 6.1k, `sub` 5.5k, `msm` 3.8k, `mdatr` 3.5k, `mse` 3.2k (efekt), `prt` 3k (parçacık),
`atr` 2.1k (arazi öznitelikleri), `wtr` 2.1k (su), `pre`/`spt` (ağaç), `wav` 1.7k, `py` 607 (arayüz betikleri), `msenv` 170 (ortam), `mp3`.

## Aşamalar

| # | Aşama | İçerik | Çıktı |
|---|---|---|---|
| R1 | Varlık katmanı | Pack okuyucuyu paylaşılan crate'e al, sanal dosya sistemi (paket öncelik sırası, önbellek); doku, gr2 (+BitKnit, animasyon), msa/msm, arazi (`raw/atr/wtr/mdatr`, harita düzeni), `prb/prd`, `mse/prt`, `msenv` okuyucuları | Her format için okuyucu + gerçek veriyle test |
| R2 | Çizim çekirdeği (**çekirdek tamam**, bkz. `render.md`; dosya önbelleği R3'e kaldı) | Pencere, GPU bağlamı, kamera, shader hattı, metin/yazı tipi çizimi, dosya önbelleği | Pencerede dönen gr2 modeli: `model_viewer` |
| R3 | Arazi (**çekirdek tamam**: `map_viewer`, yükseklik + doku karışımı + pişmiş gölge + sis + su; gökyüzü kutusu 2026-12-01'de tamamlandı; açık kalan: bulut katmanı, bkz. `docs/progress/agent-notes/r3-terrain.md`) | Harita yükleme, yükseklik, doku karışımı, su, gökyüzü/ortam, öznitelik (yürünebilirlik) | Haritada gezilebilir arazi |
| R4 | Karakter (**çekirdek tamam**: iskelet animasyonu, bekleme/koşma, karakter ışığı; sırada ekipman parçaları, hareket geçişleri) | Irk/parça sistemi (gövde, saç, silah, zırh), iskelet animasyonu, hareket listesi (yürü/koş/saldır/bekle) | Animasyonlu karakter |
| R5 | Dünya nesneleri (**R5a, R5b tamam**: haritaya yerleştirilmiş binalar, ağaçlar ve parçacık efektleri çiziliyor; efektlerin mesh öğeleri kaldı) | Bina/prop (`prb`), ağaç, canavar/NPC, yerdeki eşya, efekt ve parçacık | Dolu dünya |
| R6 | Oyun mantığı (**ilk oynanabilir sürüm**: giriş → karakter seçimi → dünyada yürüme, kamera, sohbet; bkz. `game.md`) | Girdi (tıkla-yürü, kamera), hareket tahmini, saldırı/yetenek animasyonları, sunucu durum aynası (≈130 GC paketinin tamamı) | Oynanabilir dünya |
| R7 | Arayüz | UI çatısı; orijinal `uiscript` yerleşimlerinden veri güdümlü pencereler; giriş/seçim/oluşturma, HUD, envanter, karakter, yetenek, dükkân, görev, takas, parti, lonca, mesajlaşma, depo, yükseltme… | Tam arayüz |
| R8 | Ses | BGM, efekt sesleri, ses ayarları | Sesli oyun |
| R9 | Eşitlik ve cilâ | Eksik özellik taraması (Wine client ile yan yana), performans, Linux paketleme, ayar dosyası, hata raporlama | Wine'sız oyun |

R1 paralel yürüyebilir (her okuyucu bağımsız); R2'den sonra aşamalar sırayla görsel çıktı verir ve her aşama sonunda ekranda doğrulanır.

## Karar bekleyen noktalar

1. **Çizim yığını:** wgpu + winit (Vulkan, Linux'ta AMD'de doğal). **Karar verildi ve R2'de uygulandı.**
2. **Arayüz yaklaşımı:** (a) kendi UI çatımız, orijinal `uiscript` yerleşimleri + dokuları okuyup aynı görünümü üretir; (b) egui gibi hazır çatı, görünüm farklı olur.
   Öneri: (a) — eski client'ın görünümü korunur, yerleşimler veri olarak gelir, sadece mantık Rust'a yazılır.
3. **Paylaşılan varlık crate'i:** pack/format okuyucuları `tools/hyunasf-tools` içinde; client'ın bunlara bağlanması için `src/shared/assets`
   crate'ine taşınmaları (araçlar da ondan kullanır). Öneri: evet, R1'in ilk işi.
4. **Ses kütüphanesi:** R8'de (kira ya da rodio); şimdilik karar gerekmiyor.
