# Gardırop: görünüm (transmog) sistemi

Kullanıcı isteği, 2026-12-31. Özgün oyunda karşılığı yoktur. Durum: **istemci (U22) ve sunucu (F4.42) yazıldı; ana kurallar kullanıcıyla kesinleşti (2026-12-31).** Sunucunun ayrıntısı: [../game/phase4-game-service.md](../game/phase4-game-service.md) F4.42.
Aynı adlı [../game/wardrobe.md](../game/wardrobe.md) bu sistemi değil, indirilen kostüm eşyalarının numaralarını anlatır.

## İstenen (kararlar, kullanıcı, 2026-12-31)

- **Kostüm Kır:** düğmeye basınca imleç kerpetene döner; tıklanan kostüm için "Bu kostümü kırmak istiyor musun? Kalıcı olarak yok edilecektir." sorulur. Onaylanırsa kostüm yok edilir, görünümü gardıroba kalıcı eklenir.
- Gardıroptaki görünümler (zırh, saç, silah, binek, hayvan ve benzeri) istendiği gibi kuşanılır ve değiştirilir. Altta bonusu için takılan kostüm ne olursa olsun görünen budur.
- Kuşanılan görünüm **yalnız görüntüdür**, hiçbir bonus vermez.
- Zaten gardıropta olan bir ürün kırılamaz.
- **Şablonlar (preset):** bütün görünüm bir adla saklanır ve tek seferde kuşanılır.

## Kesinleşen kurallar (karar, kullanıcı, 2026-12-31, ilk sürümden sonra)

- Koleksiyon hesabın değil **karakterin** malıdır; karakter silinince koleksiyon, görünüm ve şablonlar da silinir.
- Süreli kostüm kırılınca görünümü kalıcı olur.
- Başka **cinsiyetin** kostümü kırılamaz; başka **sınıfınki** kırılabilir (onu yalnız uygun karakter kuşanır).
- Cinsiyet değişince gardırop boşalır (koleksiyon, görünüm, şablonlar) ve bu, oyuncuya değişimden önce söylenir.
- Kıyafet, saç ve kanat altta kostüm yokken de görünür; silahta aynı tür silah, binek ve hayvanda gerçeğinin dışarıda olması gerekir.
- En çok **20** şablon; boş şablon da kaydedilir.
- **GM karakterin gardırobunda bütün kostüm, binek ve hayvan görünümleri kendiliğinden vardır**; oyuna sonradan eklenen de. Sunucu bunu eşya tablosundan türetir, kaydetmez (yazıldı, 2026-12-31). Yalnız karakterin **cinsiyetine** uyanlar gelir (karar, kullanıcı, 2026-12-31); başka sınıfınkiler listededir, kuşanma denetimi aynıdır.

## Varsayımlar (karar kullanıcının; değişirse yeri yanında)

| Varsayım | Yeri |
|---|---|
| Cinsiyet değişimi yalnız gardırobu boşaltır; envanterdeki ve takılı gerçek kostümler kalır | sunucu `empty_wardrobe` |
| `/resetalldata` gardıroba dokunmaz | sunucu |
| "GM karakter", GM listesindeki her düzeydir (en düşüğü `LOW_WIZARD` dahil) | sunucu `load_wardrobe` |
| GM'liği kaldırılan karakterde yalnız gerçekten kırılmış görünümler kalır; kuşandığı ve şablonlarındaki ötekiler gösterilmez | sunucu `load_wardrobe` |
| Kanat (kuşak kostümü) da kırılabilir | istemci `LookSlot::of_item`, sunucu |
| Aynılık eşya numarasıyla ölçülür (erkek ve kadın kıyafeti ayrı üründür) | sunucu |
| Takılı kostüm ve dışarıdaki hayvan kırılamaz | ikisi de |
| Her silah türünün kendi görünümü vardır | ikisi de |
| Şablon adı en çok 16 harf; aynı adla kaydetmek üzerine yazar | ikisinde `MAXIMUM_PRESET_NAME_LENGTH` |
| Kısayol `U`; kerpeten vazgeçilene dek (Esc, sağ tık, düğme) elde kalır | istemci |

## Sözleşme

Depo gibi sohbet komut satırlarıyla konuşulur; yeni paket yoktur. İstemcideki karşılığı ve testleri: `src/client/app/src/game/wardrobe.rs`, `tests/unit/client/app/game/wardrobe.rs`.

| İstemci → sunucu | Anlamı |
|---|---|
| `/wardrobe_break <hücre> <vnum>` | envanter penceresinin (`INVENTORY`) bu hücresindeki kostümü kır; hücrede başka eşya varsa `gone` |
| `/wardrobe_wear <vnum>` | bu görünümü kuşan |
| `/wardrobe_take_off <yuva>` | bu yuvanın görünümünü çıkar; `all` hepsini |
| `/wardrobe_preset_save <ad>` | kuşanılan görünümü sakla (ad boşluk içerebilir) |
| `/wardrobe_preset_wear <no>` | şablonu kuşan: yalnız onun görünümleri kalır |
| `/wardrobe_preset_delete <no>` | şablonu sil |

| Sunucu → istemci (`CHAT_TYPE_COMMAND`) | Anlamı |
|---|---|
| `WardrobeClear` | bilinen her şeyi unut, arkası geliyor |
| `WardrobeItems <vnum> <vnum> ...` | bunlar gardıropta (satır başına yaklaşık 50) |
| `WardrobeAdded <vnum>` | az önce kırılan eklendi |
| `WardrobeLook <görünümler>` | şu an kuşanılanların tamamı |
| `WardrobePreset <no> <görünümler> <ad>` | böyle bir şablon var (aynı numara üzerine yazar) |
| `WardrobePresetRemoved <no>` | şablon silindi |
| `WardrobeRefused <neden>` | istek yapılmadı |

`<görünümler>` = `yuva=vnum,yuva=vnum`, hiç yoksa `-`. Yuvalar: `body` `hair` `sash` `mount` `pet` ve silah türleri `sword` `dagger` `bow` `two-handed` `bell` `fan` `claw`.
Olmayan bir şablon kuşanılmak istenirse `not-owned`, silinmek istenirse yine `WardrobePresetRemoved <no>` gelir. Kaydedilemeyen kırma (veritabanı hatası) `busy` der ve eşyayı geri verir.
Başka cinsiyetin kostümünü kırma isteği `wrong-wearer` alır. Cinsiyet değişince sunucu kendiliğinden `WardrobeClear` ve `WardrobeLook -` yollar; GM'de araya bütün `WardrobeItems` satırları girer.
GM'in kendi cinsiyetindeki her görünümü olduğu için kırma isteği `owned`, öteki cinsiyetinki `wrong-wearer` alır: gerçek kostüm boşuna yok olmaz.
Nedenler: `owned` `not-a-costume` `worn` `wrong-wearer` `preset-name` `in-use` `gone` `not-owned` `preset-limit` `busy`.

Sunucu bütün durumu oyuna her girişte (ışınlanma dahil) kendiliğinden, `WardrobeClear` ile başlayarak yollar: `WardrobeClear`, `WardrobeItems`, `WardrobeLook`, `WardrobePreset`. İstemci bu gelmeden hiçbir istek yollamaz,
"Gardırop bilgisi sunucudan bekleniyor" der.

## Sunucu dilimi (F4.42, Files Geliştirici)

1. **Kayıt:** koleksiyon (karakter, vnum, kırılan eşya, zaman), kuşanılanlar, şablonlar. `game` veritabanını görmez, db servisiyle konuşur. Yeni tablo için `tools/docker/mariadb/init/` altına sıradaki numarayla SQL; var olan hacme elle bir kez.
2. **Kırma bölünmez olmalı:** eşyanın silinmesi ile koleksiyona eklenmesi arasında kopma ne eşyayı bedavaya yok etmeli ne ikisini birden bırakmalı. Aynı karakter iki kez ekleyemez (tekil anahtar). Takas, dükkân ve depo açıkken `busy`.
3. **Görünüm:** `equipment.rs` `visible_parts`, binek (`mounts.rs`) ve hayvan (`pets.rs`) modeli seçilen görünümden gelir. Bonus, hız, süre, `costume_fits_weapon` gibi kurallar takılı gerçek eşyadan hesaplanmaya devam eder. Değişince çevredekilere bildirilir; karakter
   seçme ekranındaki görünüm de buna uyar.
4. **Denetim:** görünümün ırk ve cinsiyet uygunluğu, gardıropta bulunması ve silah türü sunucuda da denetlenir. Şablon başka karakterin işine yaramayan görünüm taşıyamaz (şablonlar karakterindir).
5. **Testler:** kuralların birim testleri; `tests/in-game/client_*.rs` altında Rust client ile uçtan uca kır → kuşan → şablon → yeniden giriş; bonus değerlerinin görünümle değişmediği.

## Kart listesi

1. ~~F4.42 sunucu dilimi (Files Geliştirici).~~ Yazıldı, 2026-12-31.
2. `neo` ve `obsidian` için `wardrobe` ekranı, envanter düğmesi, kerpeten imleci (Arayüz Tasarımcısı).
3. ~~Klasik envantere `wardrobe-button` (Tool Developer, ad tablosu).~~ Yapıldı, 2026-12-31.
4. ~~Client Geliştirici: kırma sorusundan önce başka cinsiyetin kostümünü reddetmek; `docs/client/ui.md` durum satırı.~~ Yapıldı, 2026-12-31.
