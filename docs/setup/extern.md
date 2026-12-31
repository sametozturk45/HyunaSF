# Dış referanslar (`extern/`)

`extern/` kökteki **git'e girmeyen** dizindir (`.gitignore`: `/extern`). Projenin kendi kodu olmayan, port ederken
referans aldığımız her şey burada durur. **Oyunu çalıştırmak için gerekmez** (2026-12-11'den beri): çalışma zamanında
okunan veri `data/` altındadır (aşağıda "Oyun verisi (`data/`)").

| Yol | İçerik | Kim kullanır |
|---|---|---|
| `extern/legacy/server/src/Server` | Orijinal C++ sunucu kaynağı | `tools/protocol-gen`, `hyunasf-tools generate`, `tools/proto-tables`, `tools/crypto-oracle` |
| `extern/legacy/server/main/srv1/share` | Özgün çalışma ağacı; `data/server` buradan kopyalandı | Artık hiçbir şey (yalnızca karşılaştırma) |
| `extern/legacy/mysql` | Orijinal MariaDB veri dizini | `tools/docker/mariadb/init` dökümlerinin kaynağı |
| `extern/Source/Gelismis_Nidavelir2/Client` | Windows client ve paketleri (`pack/`) | `tools/wine-client.sh`, `tools/set-client-server-ip.sh`, `tools/install-client-fix-pack.sh` |
| `extern/Source/Gelismis_Nidavelir2/Client Src` | Client kaynağı (Crypto++ dahil) | `tools/crypto-oracle`, client davranışı araştırmaları |
| `extern/Source/Owsap_v6.2.6_Renewal` | Başka bir dağıtımın client'ı, kaynağı ve araçları (2026-12-22, kullanıcının izniyle) | Yalnız karşılaştırma; `.eix` / `.epk` paketleri elimizdeki anahtarlarla açılamadı |

Dizin yoksa: üretici araçlar (`protocol-gen`, `generate`, `proto-tables`, `crypto-oracle`) ve Wine client betikleri
çalışmaz; üretilmiş kod depoda olduğu için derleme, testler, Docker yığını ve Rust client bundan etkilenmez.
Wine betiklerinde `HYUNASF_CLIENT_DIR` ortam değişkeni özgün client dizinini belirler.

## Oyun verisi (`data/`)

| Yol | İçerik | Kaynağı | Depoda mı |
|---|---|---|---|
| `data/server/proto` | `item_proto.txt`, `mob_proto.txt`, `item_names.txt`, `mob_names.txt` | `share/conf` | Evet |
| `data/server/locale` | `map/`, `quest/`, düşürme / grup tabloları, `settings.lua`, `translate.lua` | `share/locale/english` | Evet |
| `data/server/game` | `monster/`, `pc/`, `pc2/`, `pc3/`, `dungeon/` hareket dosyaları | `share/data` | Evet |
| `data/client/pack` | Client paketleri (`Index`, `*.nid`, `*.nidx` ya da `*.nidx.partNNN`) | özgün client'ın `pack/` klasörü | Evet |

- Compose bağlamaları: `data/server/proto` -> `/data/proto` (db), `data/server/locale/map` -> `/data/maps`,
  `data/server/locale` -> `/data/locale`, `data/server/game` -> `/data/game` (çekirdekler).
- Kopyalanmayanlar: quest derleyicisinin ikilileri (`qc`, `qc.exe`, `qc.core`), `share/data/data` sembolik bağı,
  `conf` altındaki boş dosyalar.
- `quest/object/notarget/target/` bir veri klasörüdür; `.gitignore`'daki `target/` kuralından ayrıca muaf tutulur.
- **Client paketleri** 5 GB'tır ve özgün halinde 11 veri dosyası GitHub'ın 100 MB dosya sınırını aşar (en büyüğü
  1,5 GB). Bu yüzden depoda **parçalı** dururlar: 48 MiB'ı aşan her `<ad>.nidx`, `<ad>.nidx.part000`,
  `<ad>.nidx.part001`, ... dosyalarına bölünmüştür (34 paket, 129 veri dosyası). Parçalar uç uca özgün dosyanın
  aynısıdır; okuyucu (`hyunasf-assets`, `client_pack/data_file.rs`) bütün ve parçalı dosyayı aynı biçimde okur, yani
  klondan sonra birleştirme adımı yoktur. Client ve araçlar yalnızca `data/client/pack` klasörüne bakar; başka
  klasör için `HYUNASF_PACK_DIR`.
- **Paketleri yenilemek:** özgün client'ın `pack/` klasörü değiştiyse (ör. `tools/install-client-*-pack.sh` yeni bir
  paket kurduysa) depo kopyası kendiliğinden değişmez. `data/client/pack` klasörünü silip yeniden yaz
  (`tools/hyunasf-tools` içinden):
  `cargo run --release -- pack split --pack-dir "../../extern/Source/Gelismis_Nidavelir2/Client/Client/pack" -o ../../data/client/pack`
  **Dikkat:** `hyunasf_costumes`, `hyunasf_costume_tables`, `hyunasf_wardrobe_1..3` paketleri ve `Index`'teki satırları özgün client'ta yoktur (F4.25, F4.41);
  klasörü silmeden önce onları ayır, sonra geri koy.
- `.gitattributes` paketleri ikili ve deltasız işaretler (zaten sıkıştırılmış ve şifreli veri).
