# HyunaSF

HyunaSF, Nidavelir2 tabanlı bir MMORPG sunucusunun ve oyun client'ının **Rust ile yeniden yazımıdır**. Amaç; özgün
C++ kaynağına göre daha hızlı, daha okunur ve geliştirmesi daha kolay bir kod tabanı elde etmek ve oyunu Linux'ta
Wine'a gerek kalmadan, kendi client'ımızla oynanır hale getirmek.

- **Sunucu:** `db`, `auth` ve `game` servisleri Rust'tır ve `docker compose` ile tek komutla ayağa kalkar. Ağ
  protokolü ve paket şifrelemesi özgün client ile bayt düzeyinde uyumludur.
- **Client:** Linux'ta derlenen, `wgpu` (Vulkan) ile çizen, arayüzü tema dosyalarından gelen bir Rust client.
- **Araçlar:** veriyi inceleyen ve doğrulayan komut satırı programı `hyunasf-tools` ile masaüstü uygulaması
  **HyunaSF ToolKit**.

> **Önemli:** Sunucunun oyun verisi (proto tabloları, haritalar, görevler, hareketler) depodadır: `data/server`.
> Client paketleri (modeller, dokular, sesler; 5 GB) de depodadır: `data/client/pack` (büyük dosyalar parçalara bölünmüş).
> Özgün kaynakların durduğu `extern/` klasörü oyunu çalıştırmak için **gerekmez**. Ayrıntı: [Kurulum](#kurulum).

## İçindekiler

1. [Şu ana kadar neler yaptık](#şu-ana-kadar-neler-yaptık)
2. [Kurulum](#kurulum)
3. [Sıfırdan hesap oluşturma](#sıfırdan-hesap-oluşturma)
4. [Hesaba GM yetkisi verme](#hesaba-gm-yetkisi-verme)
5. [Taşınmış GM komutları](#taşınmış-gm-komutları)
6. [HyunaSF ToolKit: kurulum ve bağlanma](#hyunasf-toolkit-kurulum-ve-bağlanma)
7. [Yol haritası](#yol-haritası)
8. [Depo düzeni ve belgeler](#depo-düzeni-ve-belgeler)

## Şu ana kadar neler yaptık

### Sunucu

| Alan | Durum |
|---|---|
| Protokol | 427 paket / tablo yapısı ve yaklaşık 2000 sabit özgün C++ başlıklarından **üretilir** ve derleyicinin kendi çıktısıyla doğrulanır |
| Şifreleme | Diffie-Hellman anahtar anlaşması + 13 blok şifresi (CTR); özgün C++ şifresiyle canlı el sıkışma testinden geçer |
| DB servisi | Giriş, oyuncu yükleme / kaydetme (arkadan yazan önbellek), eşyalar, boot tabloları, lonca / parti / evlilik, eşya dükkânı, etkinlik yöneticisi |
| Giriş ve karakter | Hesap girişi, imparatorluk seçimi, karakter oluşturma / silme / seçme |
| Dünya | Haritaya giriş, yürüme, sohbet, çok oyunculu görünürlük, ışınlanma, birbirinden bağımsız kanallar |
| Canavarlar ve NPC'ler | Doğma kuralları, gruplar, yapay zekâ (takip, geri dönme), metin taşları, NPC dükkânları |
| Dövüş | Normal vuruş, beceriler, hasar formülleri, ölüm ve yeniden doğma, tecrübe ve seviye, eşya / Yang düşürme |
| Eşyalar | Envanter, giyme / çıkarma, bölme ve birleştirme, iksirler, süreli etkiler, kostümler, ruh taşı takma, efsun ve taş bonusları |
| Görevler | Kendi Lua yorumlayıcımız (`hyunasf-lua`) ve özgün görev betiklerini çalıştıran görev motoru (köy görevleri sürüyor) |
| GM | Yetki seviyeleri ve [komutlar](#taşınmış-gm-komutları) |

### Client

| Alan | Durum |
|---|---|
| Varlıklar | Client paketleri (`.nid`), Granny modelleri ve animasyonları, DDS / TGA dokular, arazi, ağaç, efekt ve ortam dosyaları için kendi okuyucularımız |
| Çizim | Arazi ve doku karışımı, gölge haritaları, su, sis, gökyüzü kutusu, binalar, ağaçlar (rüzgârla), parçacık efektleri, iskelet animasyonu |
| Oynanış | Giriş, karakter seçimi, yürüme (klavye ve tıklama), kamera, sohbet, canavara saldırma ve kombo, beceri kullanma, yerden eşya alma |
| Arayüz | Kendi arayüz katmanımız: yerleşim `.ui`, görünüm CSS benzeri dosyalardan gelir; oyun içinde anında değişen temalar (özgün görünümlü `classic`, `modern` ve yapım aşamasındaki `neo`) |
| Pencereler | Envanter (ipuçları, sürükle bırak, yere atma, bölme), karakter penceresi (statü ve beceri sayfaları), görev çubuğu ve hızlı erişim, hedef panosu, tecrübe göstergesi, mini harita, büyük harita |
| Performans | Blok sıkıştırmalı dokular ekran kartında sıkıştırılmış kalır; kaynak önbelleği bayt bütçesiyle çalışır |

### Araçlar

- `hyunasf-tools`: proto doğrulama ve veritabanı karşılaştırma, görev inceleme, client paketlerini açma, oyun
  verisi ilişki dizini.
- HyunaSF ToolKit: eşya ve canavar galerileri (simge ve 3D modelle), görevler, tek tıkla veri denetimi.

Ayrıntılı günlük: [docs/progress/progress.md](docs/progress/progress.md).

## Kurulum

### Gereksinimler

| Araç | Ne için |
|---|---|
| Linux | Geliştirme ve testler Linux'ta yapılır |
| Rust (cargo, edition 2024) | Client, araçlar ve testler |
| Docker + Docker Compose | Sunucu yığını (MariaDB, db, auth, kanallar) |
| Vulkan destekli ekran kartı | Client ve ToolKit'in 3D görüntüleyicisi |
| Yaklaşık 12 GB boş disk | Depo 5 GB'tır (client paketleri); klon `.git` ile birlikte bunun iki katını tutar, üstüne derleme çıktısı gelir |

### 1. Depoyu alın

```sh
git clone https://github.com/sametozturk45/HyunaSF.git
cd HyunaSF
```

Klon yaklaşık 5 GB indirir (client paketleri depodadır). Başka bir şey indirmeniz ya da kopyalamanız gerekmez.

### 2. Oyun verisi

Bu adımda yapılacak bir şey yoktur: oyun verisi klonla birlikte gelir. Sunucu ve client şu yollardan okur.

| Yol | İçerik | Depoda mı | Kullanan |
|---|---|---|---|
| `data/server/proto` | item / mob proto dosyaları ve ad dosyaları | Evet | db servisi (bunlar olmadan başlamaz) |
| `data/server/locale` | haritalar (`map/`), görevler (`quest/`), düşürme ve grup tabloları | Evet | Oyun çekirdekleri |
| `data/server/game` | canavar ve karakter hareketleri | Evet | Oyun çekirdekleri |
| `data/client/pack` | Client paketleri (`*.nid`, `*.nidx` ya da parçaları `*.nidx.partNNN`; 5 GB) | Evet | Client, ToolKit |
| `extern/` | Özgün sunucu ve client kaynakları | Hayır | Yalnızca üretici araçlar ve Wine client (isteğe bağlı) |

Paket klasörü başka bir yerdeyse `HYUNASF_PACK_DIR` ortam değişkeniyle gösterebilirsiniz. Ayrıntı:
[docs/setup/extern.md](docs/setup/extern.md).

### 3. Sunucuyu başlatın

`cargo` ve `docker compose` komutları `src/` klasöründen çalıştırılır.

```sh
cd src
cp .env.example .env            # parolaları ve başlayacak kanalları burada ayarlayın
docker compose up -d --build    # MariaDB + db + auth + .env'deki kanallar
docker compose ps               # hepsi "running" olmalı
```

İlk açılışta veritabanı şemaları ve başlangıç verisi kendiliğinden yüklenir. Portlar: auth `30001`, 1. kanal
`30003 / 30005 / 30007`. MariaDB yalnızca `127.0.0.1:3306` üzerinden yayınlanır.

```sh
docker compose logs -f ch1-core1            # bir kanal çekirdeğinin günlüğü
docker compose --profile channel-2 up -d    # 2. kanalı ekle
docker compose --profile "*" down           # her şeyi durdur (veri kalır)
docker compose down -v                      # veritabanını da sıfırla
```

Ayrıntı: [docs/setup/infrastructure.md](docs/setup/infrastructure.md),
[docs/configuration/channels.md](docs/configuration/channels.md).

### 4. Client'ı derleyin ve çalıştırın

```sh
cd src
cargo build --release -p hyunasf-app
../build/release/hyunasf-app                                   # giriş ekranıyla açılır
../build/release/hyunasf-app --login <hesap> --password <parola> --slot 0   # doğrudan karaktere girer
```

Sık kullanılan seçenekler: `--host`, `--auth-port`, `--channel-port` (başka bir sunucu için), `--theme classic|modern`,
`--interface-scale 1.5`. Oyun içinde: `W A S D` ya da tıklama ile yürüme, `Q / E` kamera, `Boşluk` saldırı, `I`
envanter, `C` karakter, `M` harita, `1-4` ve `F1-F4` hızlı erişim, `F6` tema değiştirme.

Yardımcı programlar da aynı pakettedir: `map_viewer <harita>` (haritada serbest gezinti) ve `model_viewer` (model
ve animasyon görüntüleyici).

### 5. Testler

```sh
cd src
cargo test --workspace    # veritabanı gerektirmez
../tools/test-db.sh       # veritabanı testleri, geçici bir MariaDB konteynerinde
```

## Sıfırdan hesap oluşturma

Henüz bir kayıt sayfası yoktur; hesap doğrudan veritabanına eklenir. Parola MariaDB'nin `PASSWORD()` işleviyle
saklanır.

**1. Hesabı ekleyin** (`src/` klasöründen; kullanıcı adı ve parolası `.env` dosyanızdakilerdir, varsayılan `mt2`):

```sh
docker compose exec mariadb mariadb -umt2 -pmt2 -e "
  INSERT INTO srv1_account.account (login, password, social_id, email)
  VALUES ('hesabim', PASSWORD('parolam'), '1234567', 'ben@example.com');"
```

`social_id`, karakter silerken sorulan 7 haneli koddur.

**2. Karakter oluşturun.** Client'ın karakter oluşturma ekranı henüz yoktur; bunun için küçük bir yardımcı program var:

```sh
cargo build --release -p hyunasf-client
../build/release/create_character hesabim parolam KarakterAdi 0 1
#                                 hesap   parola  ad          ırk imparatorluk
```

| Irk | Karakter | Irk | Karakter |
|---|---|---|---|
| 0 | Savaşçı (erkek) | 4 | Savaşçı (kadın) |
| 1 | Ninja (kadın) | 5 | Ninja (erkek) |
| 2 | Sura (erkek) | 6 | Sura (kadın) |
| 3 | Şaman (kadın) | 7 | Şaman (erkek) |

İmparatorluk: `1` Shinsoo (kırmızı), `2` Chunjo (sarı), `3` Jinno (mavi). Programın kalan isteğe bağlı argümanları:
karakter yuvası, sunucu adresi, auth portu ve kanal portu.

**3. Giriş yapın:**

```sh
../build/release/hyunasf-app --login hesabim --password parolam --slot 0
```

## Hesaba GM yetkisi verme

GM yetkisi `srv1_common.gmlist` tablosundan gelir. Bir satır, **bir hesabın bir karakterine** yetki verir: karakter
adı ile hesabın kullanıcı adı birlikte eşleşmelidir.

```sh
docker compose exec mariadb mariadb -umt2 -pmt2 -e "
  INSERT INTO srv1_common.gmlist (mAccount, mName, mAuthority)
  VALUES ('hesabim', 'KarakterAdi', 'IMPLEMENTOR');"
```

Liste, kanal çekirdekleri açılırken okunur; bu yüzden çekirdekleri yeniden başlatın (oyundaki herkes düşer):

```sh
docker compose restart ch1-core1 ch1-core2 ch1-core3
```

Yetki seviyeleri, düşükten yükseğe (yüksek seviye, altındakilerin her komutunu kullanabilir):

| Seviye | `mAuthority` değeri |
|---|---|
| Oyuncu | `PLAYER` |
| 1 | `LOW_WIZARD` |
| 2 | `WIZARD` |
| 3 | `HIGH_WIZARD` |
| 4 | `GOD` |
| 5 | `IMPLEMENTOR` |

Yetkiyi geri almak için satırı silip çekirdekleri yeniden başlatmanız yeterlidir. GM karakterlerin başının üstünde
client'ta GM işareti görünür.

## Taşınmış GM komutları

Komutlar sohbet satırına başında `/` ile yazılır. Yetkisi yetmeyen birine komut "yokmuş gibi" davranır.

| Komut | En düşük seviye | Ne yapar |
|---|---|---|
| `/level <seviye>` | `LOW_WIZARD` | Karakterin seviyesini ayarlar |
| `/goto <x> <y>` | `LOW_WIZARD` | Bulunulan haritada verilen yere ışınlar (haritanın köşesinden metre cinsinden) |
| `/warp <karakter adı>` | `LOW_WIZARD` | Oyundaki bir oyuncunun yanına ışınlar |
| `/setskill <beceri no> <seviye>` | `LOW_WIZARD` | Bir becerinin seviyesini ayarlar |
| `/mob <canavar no> [adet]` (kısası `/m`) | `HIGH_WIZARD` | GM'in çevresinde canavar çağırır (ölünce yeniden doğmazlar) |
| `/item <eşya no> [adet]` | `GOD` | Envantere yeni eşya koyar |
| `/gold <miktar>` | `IMPLEMENTOR` | Yang ekler; eksi değer azaltır |
| `/setjob <grup 0-2>` | `IMPLEMENTOR` | Beceri grubunu seçer ve becerileri sıfırlar |
| `/setskillpoint <puan>` | `IMPLEMENTOR` | Beceri puanını ayarlar |
| `/resetalldata [karakter adı]` | `IMPLEMENTOR` | Karakteri yeni oluşturulmuş haline döndürür (test içindir) |

Client'ın kendiliğinden gönderdiği, her oyuncuya açık komutlar da taşınmıştır: `/stat <st|ht|dx|iq>` (statü puanı
verme), `/skillup <beceri no>` (beceri puanı verme), `/remove_affect <etki no>` (bir etkiyi kaldırma),
`/restart_here` ve `/restart_town` (ölünce yeniden başlama), `/logout`, `/quit`, `/phase_select`.

Eşya ve canavar numaralarını bulmanın en kolay yolu [HyunaSF ToolKit](#hyunasf-toolkit-kurulum-ve-bağlanma)'tir.

## HyunaSF ToolKit: kurulum ve bağlanma

ToolKit, sunucu verisine göz atmak için yazılmış masaüstü uygulamasıdır: eşya ve canavar galerileri (simgeler ve
3D modellerle), eşyanın nereden düştüğü ve nerede kullanıldığı, görevler, tek tıkla veri denetimi ve komut satırı
araçlarının tamamı.

### Kurulum

```sh
cd src
cargo build --release -p hyunasf-toolkit
../build/release/hyunasf-toolkit
```

Uygulama menüsüne eklemek isterseniz `~/.local/share/applications/hyunasf-toolkit.desktop` dosyasını oluşturun
(yolları kendi klasörünüze göre düzeltin):

```ini
[Desktop Entry]
Type=Application
Name=HyunaSF ToolKit
Exec=/depo/yolu/HyunaSF/build/release/hyunasf-toolkit
Icon=/depo/yolu/HyunaSF/tools/hyunasf-toolkit/assets/hyunasf-toolkit.svg
StartupWMClass=hyunasf-toolkit
Categories=Development;
```

### Bağlanma

ToolKit'in iki veri kaynağı vardır; ikisi de hazır olduğunda bütün sayfalar dolar.

1. **Dosyalar (`data/`).** Proto tabloları, görevler ve client paketleri buradan okunur. ToolKit depo kökünü,
   çalıştırıldığı klasörden yukarı doğru arayarak kendisi bulur. Bulamazsa sol alttaki **Ayarlar > Depo kökü**
   alanına `HyunaSF` klasörünün yolunu yazın; veriler yeniden yüklenir.
2. **Veritabanı.** Yükseltme zincirleri, efsunlar ve NPC dükkânları çalışan MariaDB'den gelir.
   - Sunucu yığını açık olmalıdır (`docker compose up -d`); MariaDB `127.0.0.1:3306` üzerinden yayınlanır.
   - Bağlantı bilgileri `tools/docker/config/db.conf` dosyasından okunur (`SQL_PLAYER` satırı: veritabanı,
     kullanıcı, parola, port). `.env` içinde parolayı ya da `MARIADB_HOST_PORT` değerini değiştirdiyseniz bu
     dosyayı da aynı değerlere getirin.
   - Veritabanına ulaşılamazsa uygulama çalışmaya devam eder; ilgili bölümler bir not ve **Yeniden dene** düğmesi
     gösterir.

Ayarlar `~/.config/hyunasf-toolkit/settings.json` dosyasında saklanır. Sayfaların ve komut satırı programının
(`hyunasf-tools`) ayrıntıları: [docs/setup/tools.md](docs/setup/tools.md).

## Yol haritası

Öncelik, Rust client'ın Wine ile çalışan özgün client'ın yerini tamamen almasıdır; sunucu işleri buna paralel
ilerler.

### Client

| Aşama | Kapsam | Durum |
|---|---|---|
| Varlık katmanı | Paket, model, doku, arazi, efekt okuyucuları | Tamam |
| Çizim çekirdeği | Pencere, kamera, shader hattı, yazı | Tamam |
| Arazi ve ortam | Arazi, su, sis, gölge, gökyüzü | Büyük ölçüde tamam (bulut katmanı, su ve çim shader'ları açık) |
| Karakter ve dünya nesneleri | Animasyon, ekipman, binalar, ağaçlar, efektler | Büyük ölçüde tamam (bina çarpışmaları, kuşak çizimi açık) |
| Oyun mantığı | Yürüme, dövüş, beceriler, eşyalar | Oynanabilir; sunucu paketlerinin tamamı henüz işlenmiyor |
| Arayüz | Bütün pencereler ve temalar | Sürüyor |
| Ses | Müzik ve efekt sesleri | Başlanmadı |
| Eşitlik ve cilâ | Özgün client ile yan yana eksik taraması, performans, paketleme | Başlanmadı |

Arayüzde sıradaki işler: beceri sayfasının kalanı (bekleme süresi gösterimi, at ve yardımcı sayfaları), duygu ve
görev sayfaları, haritaların kalan ayrıntıları, özel envanter penceresi; ardından dükkân, takas, parti, lonca,
depo ve yükseltme pencereleri ile giriş ve karakter oluşturma ekranları.

### Sunucu

- Eşya üstüne eşya kullanımının kalanı: yükseltme, taş sökme, efsun nesneleri.
- Hasar kurallarının kalanı: yüzde can / enerji bonusları, durum etkileri, silah ve büyü dirençleri.
- Görev motoru: köy başlangıç görevlerinin baştan sona çalışması, ardından kalan görev işlevleri.
- Veritabanının yeniden tasarımı (MariaDB 12, temiz şema).
- Nidavelir ek sistemleri: sıralama, arena ligi, çevrimdışı pazar ve benzerleri.
- Binek, lonca savaşı, zindanlar gibi henüz taşınmamış oyun sistemleri.

Ayrıntı: [docs/client/roadmap.md](docs/client/roadmap.md), [docs/client/ui.md](docs/client/ui.md),
[docs/game/phase4-game-service.md](docs/game/phase4-game-service.md).

## Depo düzeni ve belgeler

| Yol | İçerik |
|---|---|
| `src/` | Kaynak kod ve çalışma alanı (`Cargo.toml`, `Dockerfile`, `docker-compose.yml`, `.env.example`) |
| `src/db`, `src/game` | DB servisi; auth ve kanal çekirdeği rollerini üstlenen game servisi |
| `src/client` | Client: `core` (ağ ve oturum), `render` (çizim), `ui` (arayüz katmanı), `app` (pencere, oyun döngüsü, temalar) |
| `src/shared` | Ortak crate'ler: protokol, şifreleme, proto okuyucuları, varlık biçimleri, Lua yorumlayıcısı |
| `tests/` | Bütün testler (kaynak klasörlerinde test kodu bulunmaz) |
| `tools/` | `hyunasf-tools`, HyunaSF ToolKit, Docker dosyaları, üreticiler ve yardımcı betikler |
| `docs/` | Belgeler (Türkçe), konu klasörlerine ayrılmış |
| `data/` | Oyun verisi: `server/` (sunucu), `client/pack` (client paketleri) |
| `extern/`, `build/` | Özgün kaynaklar (referans) ve derleme çıktısı; git'e girmez |

Belgelere [docs/README.md](docs/README.md) üzerinden ulaşabilirsiniz: mimari, protokol, şifreleme, DB servisi,
game servisi, client (çizim, oyun, arayüz), kurulum ve test rehberleri.
