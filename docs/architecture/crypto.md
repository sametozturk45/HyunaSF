# Paket şifrelemesi (`hyunasf-crypto`)

Orijinal client `_IMPROVED_PACKET_ENCRYPTION_` ile derlenmiştir: el sıkışmadan sonra **tüm TCP akışı** şifrelidir.
Rust sunucunun client ile konuşabilmesi için algoritma birebir aynı olmalıdır. Client'ın `EterBase/cipher.cpp`'si
ile sunucunun `game/src/cipher.cpp`'si boşluklar yok sayıldığında aynıdır (yalnızca Themida koruması ve derleyici
glue kodu farklı).

## El sıkışma akışı

```
Sunucu                                         Client
  | -- HEADER_GC_HANDSHAKE ----------------------> |
  | <------------------------- HEADER_CG_HANDSHAKE |
  | -- HEADER_GC_KEY_AGREEMENT (261 bayt) -------> |   statik+ephemeral açık anahtar (256 bayt)
  | <------------------- HEADER_CG_KEY_AGREEMENT --|   client'ın açık anahtarları
  | -- HEADER_GC_KEY_AGREEMENT_COMPLETED --------> |   ŞİFRESİZ gönderilir ve flush edilir
  |  (sunucu cipher'ı aktive eder: bundan sonra her bayt şifreli)
```

- `GC_KEY_AGREEMENT`: `1 (header) + 2 (agreed_length) + 2 (data_length) + 256 (data)` = 261 bayt.
- Sunucu, `CG_KEY_AGREEMENT`'ı işlerken önce `COMPLETED`'ı (şifresiz) gönderir ve çıkış tamponunu boşaltır; **sonra**
  `Activate` çağırır. Şifreleme, akışın o noktasından itibaren başlar.
- Şifre, **durağan bir akış şifresidir** (CTR): sayaç durumu bağlantı boyunca ilerler; TCP parçalarının sınırı önemsizdir.

## Anahtar anlaşması (DH2, `dh2.rs`)

Crypto++ "Unified Diffie-Hellman" (DH2). Grup: RFC 5114 §2.1, 1024-bit `p`, 160-bit mertebeli alt grup (`q`), `g`.

| Büyüklük | Değer |
|---|---|
| Özel anahtar | 20 bayt (`1 ≤ x < q`, rastgele) |
| Açık anahtar | 128 bayt (büyük-endian, sıfır dolgulu) |
| El sıkışma verisi | `statik_açık (128) \|\| ephemeral_açık (128)` = 256 bayt |
| Ortak değer | `peer_statik^kendi_statik \|\| peer_ephemeral^kendi_ephemeral` = 256 bayt |

**Açık anahtar doğrulaması** (Crypto++ ile aynı sonucu verir): `2 ≤ y ≤ p−2` ve `y^q mod p = 1`. Bu, küçük alt grup
saldırılarını engeller; `0`, `1`, `2`, `p−1`, `p`, `p+1` Crypto++ gibi reddedilir.

## Anahtar türetme (`cipher.rs`, `Cipher::SetUp` portu)

256 baytlık ortak değer `S`:

1. `hint0 = S[S[0] % 256]`, `hint1 = S[S[1] % 256]`; her biri bir algoritma seçer: `Pick(hint % 14)`.
2. Anahtarlar (hepsi 16 bayt): `key0 = S[0..16]`, `key1 = S[16..32]`.
3. IV'ler blok boyutunda, **sondan**: `iv0 = S[256−blok0 ..]`, `iv1 = S[256−blok0−blok1 ..]`.
4. Sunucu (`CipherRole::Server`): **şifreler cipher0 ile, çözer cipher1 ile**. Client (`Client`): tam tersi.

### Algoritma seçici (orijinal `BlockCipherAlgorithm` sırası)

| Seçici | Algoritma | Blok | Kaynak |
|---|---|---|---|
| 0 | (varsayılan) → Twofish | 16 | `twofish` crate'i |
| 1 | RC6 (20 tur) | 16 | `rc6` crate'i |
| 2 | **MARS** (IBM 1999 "tweak" anahtar kurulumu) | 16 | **crate içi** |
| 3 | Twofish | 16 | `twofish` |
| 4 | Serpent | 16 | `serpent` |
| 5 | CAST-256 | 16 | `cast6` |
| 6 | IDEA | 8 | `idea` |
| 7 | 3DES (EDE2) | 8 | `des` |
| 8 | Camellia-128 | 16 | `camellia` |
| 9 | **SEED** | 16 | **crate içi** |
| 10 | RC5 (32-bit, 16 tur) | 8 | `rc5` |
| 11 | Blowfish | 8 | `blowfish` |
| 12 | **TEA** (32 tur, büyük-endian) | 8 | **crate içi** |
| 13 | **SHACAL-2** | 32 | **crate içi** |

Twofish seçicide iki kez bulunur (0 ve 3): "varsayılan" algoritmanın iki şansı vardır.
Crate içi şifreler yalnızca **şifreleme yönünü** uygular (CTR hiç çözme kullanmaz). Tabloları (MARS S-kutusu,
SEED S0/S1, SHACAL-2 sabitleri) Crypto++ kaynağından `tools/crypto-oracle/extract_tables.sh` çıkarır; elle kopyalama yoktur.

## CTR modu (`ctr.rs`)

Crypto++ `CTR_Mode` ile aynı: sayaç = tüm blok, **büyük-endian tam blok artışı** (taşma bütün baytlardan geçer ve
bloğun tamamında sarar). Anahtar akışı çağrılar arasında korunur (kısmi blok konumu dahil).

## Kullanım

```rust
use hyunasf_crypto::{Cipher, CipherRole};

let mut cipher = Cipher::new();
let offer = cipher.prepare()?;                    // GC_KEY_AGREEMENT için: agreed_length + 256 bayt veri
// ... client'ın CG_KEY_AGREEMENT verisini al ...
cipher.activate(CipherRole::Server, agreed_length, &peer_data)?;   // hata olursa hazırlanan anahtarlar atılır
cipher.encrypt(&mut outgoing);                    // aktif olana kadar no-op (el sıkışma paketleri açık gider)
cipher.decrypt(&mut incoming);
```

Durum: `Idle → Prepared → Active`. Yanlış sıra `CipherError::{AlreadyInitialised, NotPrepared}` döner.
`from_shared_secret(role, &secret)` test/interop için doğrudan aktif cipher kurar.

## Doğrulama

Referans: **gerçek Crypto++ 8.2** + **orijinal `cipher.cpp`** (`tools/crypto-oracle`). Oracle, `cipher.cpp`'nin
`private` üyelerini açan bir kopyasını derleyip deterministik vektör üretir.

| Katman | Ne kanıtlar | Çalıştırma |
|---|---|---|
| `oracle_ctr` (14 test) | 14 seçicinin CTR çıktısı; tek seferde ve 1/3/7/16/31/64 baytlık parçalarla; sayaç sarması | `cargo test -p hyunasf-tests --test modules_crypto_oracle_ctr` |
| `oracle_handshake` (5 test) | 240 `SetUp` vektörü (120 sır × 2 rol), DH açık anahtar ve ortak değer, düşmanca anahtarların reddi, Rust↔Rust el sıkışma, durum makinesi | `cargo test -p hyunasf-tests --test modules_crypto_oracle_handshake` |
| `interop` (1 test, atlanır) | **Canlı el sıkışma**: orijinal C++ `Cipher` client rolünde, Rust sunucu karşısında; 40 tur, rastgele anahtarlar, iki yönde akış | `tools/crypto-oracle/interop.sh` |

Vektörleri yeniden üretmek: `tools/crypto-oracle/generate.sh` (clang++ gerekir; Crypto++ ilk seferde derlenir, ~4 sn).
Çıktı deterministiktir (`tests/modules/crypto/vectors/cipher_vectors.txt`).

## Sınırlar ve notlar

- `num-bigint` sabit zamanlı değildir; DH üstel işlemi zamanlama yan kanalına teorik olarak açıktır. Protokol zaten
  eski (1024-bit grup, ~80-bit güvenlik) ve el sıkışma başına bir kez çalışır; kabul edilmiş ve not edilmiştir.
- Kimlik doğrulama yoktur (CTR + DH, MAC yok): orijinal protokolün özelliği; Rust portu bunu **değiştirmez**
  (client uyumluluğu).
- Pack (`.epk`) şifrelemesi ve `ClientPackageCryptInfo` bu crate'in kapsamında değildir ([docs/reference/legacy-findings.md](../reference/legacy-findings.md)).
