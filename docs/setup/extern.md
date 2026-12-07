# Dış referanslar (`extern/`)

`extern/` kökteki **git'e girmeyen** dizindir (`.gitignore`: `/extern`). Projenin kendi kodu olmayan, port ederken
referans aldığımız ya da çalışma zamanında okuduğumuz her şey burada durur:

| Yol | İçerik | Kim kullanır |
|---|---|---|
| `extern/legacy/server/src/Server` | Orijinal C++ sunucu kaynağı | `tools/protocol-gen`, `tools/gen-*.py`, `tools/proto-tables`, `tools/crypto-oracle` |
| `extern/legacy/server/main/srv1/share` | Çalışma ağacı: `conf/` (proto dosyaları), `locale/english/map` (harita ayarları) | `tools/docker/compose` (`/data/proto`, `/data/maps`), gerçek veri testleri |
| `extern/legacy/mysql` | Orijinal MariaDB veri dizini | `tools/docker/mariadb/init` dökümlerinin kaynağı |
| `extern/Source/Gelismis_Nidavelir2/Client` | Windows client ve paketleri (`pack/`) | `tools/wine-client.sh`, `tools/set-client-server-ip.sh`, `tools/install-client-fix-pack.sh` |
| `extern/Source/Gelismis_Nidavelir2/Client Src` | Client kaynağı (Crypto++ dahil) | `tools/crypto-oracle`, client davranışı araştırmaları |

Depoyu yeni klonlayan kişi bu dizini kendisi doldurur (kaynaklar depoda yoktur). Dizin yoksa: araçlar ve
`extern/` verisini okuyan testler anlaşılır bir hatayla durur ya da atlanır; Docker yığını harita ve proto dizinlerini
buradan bağladığı için kanal çekirdekleri bu dizin olmadan başlamaz.

Yolları değiştirmek gerekirse: betiklerde `HYUNASF_CLIENT_DIR` ortam değişkeni client dizinini, `tools/docker/compose`
içindeki bağlama yolları sunucu verisini belirler.
