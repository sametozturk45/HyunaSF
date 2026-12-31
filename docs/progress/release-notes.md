# Güncelleme notları

Oyuncu diliyle, sürümler arasında ne değiştiği. Teknik ayrıntı `progress.md` ve `git log` içindedir.

**Yeni not nasıl çıkarılır:** en üstteki notun "Son commit" satırından bugüne bakılır (`git log <commit>..HEAD`, `progress.md` paragrafları).
Aşağıdaki notlarda zaten yazan bir şey tekrar yazılmaz. Yeni not en üste, tarihi ve son commit'iyle eklenir; eski notlar değişmez.
Biçim: konu başlıkları altında kısa maddeler, "... eklendi", "... düzeltildi".

## 2026-12-30

Son commit: `49ecd1c`

**Oynanış**
- Evcil hayvan sistemi eklendi (çağırma, takip, bonuslar, girişte geri gelme)
- Element sistemi eklendi, hasar hesabı Owsap'a göre yenilendi, hedef penceresinde elementler görünüyor
- Azami can / SP yüzde bonusları eklendi, can bonuslu eşya takınca mevcut can ve SP oranı korunuyor
- Buff, iksir ve özütler oyundan çıkınca kaybolmuyor. Ölünce bufflar bitiyor, iksirler sürüyor
- Sürekli beceriler her saniye SP harcıyor
- Can ve SP kendiliğinden yenileniyor, canlanma koruması ilk saldırıda bitiyor
- Kamuflaj eklendi: canavarlar görmüyor, saldırınca bozuluyor
- Doğmayan canavar grupları düzeltildi
- Haritaların özel kopyaları ve ilk zindan (Nemere) eklendi

**Sosyal ve ticaret**
- Fısıltı eklendi
- Takas eklendi (eşya, altın, won, gaya)
- Parti eklendi (roller, bonuslar, ortak tecrübe ve eşya, parti sohbeti, görevlerde parti)
- Dükkân penceresi eklendi
- Depo ve nesne market deposu eklendi, depo şifreleri hash'li tutuluyor

**Eşya ve envanter**
- Kış kostüm setleri eklendi (Kutup Işığı, Kristal Melek, Altın Yeni Yıl; 33 eşya, 3 binek, 3 evcil hayvan)
- Özel envantere kostüm sayfaları ve toplu aktarma eklendi
- Çantayı otomatik düzenleme eklendi
- Sandık açma eklendi: içeriğe bakma ve toplu açma
- Silinen eşyanın geri gelmesi düzeltildi
- Takılı ejderha taşlarının Buffi sekmesinde görünmesi düzeltildi

**Ekranlar**
- Giriş ekranı yapıldı (kanal durumu, kayıtlı hesaplar)
- Karakter seçme ekranı yapıldı (karakter 3B ve giydikleriyle, kostüm dahil)
- Yükleme ekranı yapıldı
- Yeni arka planlar ve Hyuna logosu eklendi
- Wiki penceresi eklendi

**Görüntü**
- Çimen ve ağaçlarda rüzgâr eklendi
- Animasyonlar özgün oyundaki gibi hesaplanıyor, hareketler arası geçişler yumuşadı
- Karakter ve canavarlar yumuşak belirip kayboluyor
- Silah kostümü parıltısı, durum ve beceri efektleri eklendi
- Binekte saldırırken kayma düzeltildi
- Demircinin dokusu düzeltildi

**Yönetim ve araçlar**
- Oyun olayları, sohbet ve yönetim işlemleri ayrı bir log veritabanına yazılıyor (olaylar 90 gün, sohbet 30 gün, yönetim işlemleri süresiz)
- Sunucu açıkken eşya verme / düzenleme / silme, para ayarlama, oyuncu atma ve duyuru yapılabiliyor
- ToolKit'in arayüzü yenilendi: oyuncu ve eşya düzenleme, hediye gönderme, karakter arama
- ToolKit'te görevler adım adım, sandık içerikleri şanslarıyla görülebiliyor
- Çıkış kaydı yazılırken geri dönen oyuncunun eski hâlini alması düzeltildi

## Önceki not (kullanıcının yazdığı liste)

Tarihi yazılı değil; içerdiği işler 2026-12-24'e kadar olanlardır. Yeni notlarda tekrar edilmesin diye burada durur.

- Ejderha taşı sistemi geçirildi
- Binek sistemi geçirildi
- Efsun sistemi baştan elden geçirildi
- Yılan eşyaları rastgele efsun veriyor ve bu bonuslar karaktere gerçekten işliyor
- FPS optimizasyonu: zeminde tekrar eden çizimler kaldırıldı, görüş açısında olmayan canavar ve nesneler çizilmiyor
- Shader'lar elden geçti (karakterler, pencereler)
- Delici ve kritik vuruşlar eklendi
- Fare ve kamera hareketleri düzeltildi
- Aksesuarlara cevher, silahlara taş ekleme; taş çıkarma ve kırık taş silme eklendi
- Harita parça parça yükleniyor: karakter yürüdükçe yükleniyor, geride kalan kaldırılıyor
- Efsunlu eşya oluşturma eklendi (düşen eşyalar ve GM'nin oluşturdukları)
- Türkçe dil desteği eklendi
- Sersemleme ve bayılma eklendi
- Okçu becerileri eklendi
- Özel envanter K tuşuna alındı
- Binekten inince bineğin yanda gezmesi eklendi
