# Plan: kalan quest fonksiyonları

Sahip: **Files Geliştirici** (`src/game/src/quest/**`); Tool Geliştirici (ölçüm aracı `quest-inspect`, gerekirse
`quest-compile`). Motorun tasarımı: [docs/game/quests-plan.md](../game/quests-plan.md). Yazıldığı tarih: 2026-12-17.

## Ölçüm (2026-12-17)

```
cd src && cargo run -q -p hyunasf-tools -- quest-inspect natives --missing
```

`quest_functions` 1014 ad listeler; sunucunun sağlaması gereken 854 native'den betiklerde **252'si çağrılıyor**,
bunların **117'si yazılı**, **158'i eksik** (662 çağrı noktası). Ad alanlarına göre eksikler (eksik sayısı / çağrı):

| Ad alanı | Eksik | Çağrı | Bağlı olduğu sistem |
|---|---|---|---|
| `pc.*` | 37 | 135 | karışık: çoğu karakter alanları, bir kısmı lonca / evlilik / binek |
| `d.*` | 13 | 117 | zindanlar (`dungeon.cpp`) |
| genel (`ad alanısız`) | 16 | 75 | karışık |
| `guild.*` | 14 | 56 | lonca |
| `horse.*` + `horse_menu` | 14 | 57 | binek |
| `SufferingSoulsLIB.*` | 6 | 38 | Acı Çeken Ruhlar zindanının betik kütüphanesi (Lua'da tanımlı olabilir: önce bak) |
| `npc.*` | 3 | 31 | `npc.get_guild` lonca binaları |
| `marriage.*` | 14 | 30 | evlilik |
| `affect.*` | 4 | 27 | etkiler |
| `building.*` | 5 | 20 | lonca arazileri / binalar |
| `game.*`, `item.*` | 12 | 30 | karışık |
| `oxevent.*` | 8 | 9 | OX etkinliği |
| `os.*`, `io.*`, `string.*` | 4 | 27 | Lua standart kütüphanesi: güvenlik kararı gerekir (aşağıda) |
| `arena.*`, `party.*`, `ds.*` | 9 | 11 | arena, parti, ejderha taşı |

Sayılar değişir: her işe başlarken ölçümü yeniden al.

## Ön koşul

Görev tahtasındaki Q6 kartı (köy başlangıç görevleri) bitmiş olmalı: köy görevlerinin istediği fonksiyonlar o kartta
yazılır. Bu plan geri kalanını kapsar.

## İlke: fonksiyonlar sistemleriyle birlikte gelir

Eksiklerin çoğu henüz taşınmamış bir sistemin fonksiyonudur (`guild.*`, `d.*`, `horse.*`, `marriage.*`). Sistem yokken
fonksiyonu "boş" yazmak betiği yanlış dala sokar; bu yüzden:

- **Sistemi olmayan fonksiyon** yazılmaz; saplama olarak kalır ("not implemented yet" mesajıyla durur). Sistem
  [social-systems.md](social-systems.md) ya da [remaining-systems.md](remaining-systems.md) içinde taşınırken onun
  fonksiyonları **aynı dilimde** yazılır ve o dilimin bitiş ölçütü, sistemi kullanan görevlerin oynanmasıdır.
- Okuma fonksiyonları için geçici "yok" cevabı (`pc.hasguild` → `false`) yalnız orijinalin de o durumda verdiği cevapsa
  ve yorumla işaretliyse kabul edilir (`quest/api/player.rs`).
- **Sistemden bağımsız fonksiyonlar** (karakter alanları, `game.*`, `item.*`, `affect.*`, genel yardımcılar) bu planın
  doğrudan işidir: kullanım sıklığı sırasıyla yazılır.

## Yöntem

"Quest fonksiyonu ve olayı ekleme" becerisi. Özetle: ölçüm → sıradaki fonksiyonun orijinalini oku
(`extern/legacy/server/src/Server/game/src/questlua_<grup>.cpp`) → `src/game/src/quest/api/<grup>.rs` içinde yaz
(oyuncuya `with_player`, bağlantıya iş `ConnectionRequest`) → test (`tests/unit/game/quest/api/mod.rs`, gerçek ağaçla
`tests/quest/`) → `docs/game/quests-plan.md` "Status".

Fonksiyonları tek tek değil **görev görev** doğrula: bir görevi (ya da zindanı) baştan sona Rust client'la başsız
oynayıp takıldığı fonksiyonu yaz. `quest-inspect quests <ad>` bir görevin durumlarını ve NPC'lerini, çekirdek logu
(`docker compose logs ch1-core1`) eksik fonksiyonu gösterir.

## Kararlar

1. **`os.*`, `io.*` (dosya ve süreç erişimi):** betiklerin çağırdığı 4 standart fonksiyon. Yorumlayıcı bilerek dosya /
   süreç erişimi vermiyor (`dofile` dışında). Hangi betikler neden çağırıyor, önce bul; zararsız bir alt küme (ör.
   `os.time`, `os.date`) yeterliyse onu öner, dosya yazmayı açma. Karar kullanıcının.
2. **Kullanılmayan görevler:** quest ağacında oyunda hiç kullanılmayan (NPC'si haritada olmayan, kapalı etkinliğe ait)
   görevler olabilir. Onların fonksiyonlarını yazmadan önce görevin gerçekten oynanabilir olduğunu doğrula; değilse
   listeyi kullanıcıya sun.
3. **Sunucu ayarına bağlı davranışlar** (ör. kullanıcının seviye atlatma istisnası `LEVEL_JUMP_IGNORED_BY_QUESTS`):
   orijinalden sapan her davranış kullanıcının kararıdır, yorumda ve belgede işaretlenir.

## Bitiş ölçütü

`quest-inspect natives --missing` çıktısında yalnız (a) bilerek taşınmayan sistemlerin ve (b) kararla kapatılan
fonksiyonların kalması; ikisinin listesi `docs/game/quests-plan.md` içinde gerekçesiyle.

## Kart listesi (tahtaya eklenecek)

| # | Kart | Atanan | Önce |
|---|---|---|---|
| 1 | Karar: `os.*` / `io.*` alt kümesi ve kullanılmayan görevler listesi | kullanıcı (girdiyi Files hazırlar) | — |
| 2 | Sistemden bağımsız `pc.*` fonksiyonları (sıklık sırasıyla ilk 20) | Files | Q6 |
| 3 | `affect.*`, `item.*`, `game.*`, genel yardımcılar | Files | Q6 |
| 4 | Kalan sistemden bağımsız fonksiyonlar + ölçümün belgelenmesi | Files | 2, 3 |
| 5 | `quest-inspect`: fonksiyonları "sisteme bağlı / bağımsız" diye gruplayan rapor (bu tabloyu otomatik üretmek için) | Tool | — |
| — | Sisteme bağlı ad alanları (`guild`, `party`, `marriage`, `d`, `horse`, `oxevent`, `arena`, `ds`, `building`) | ilgili sistem kartlarında | social-systems, remaining-systems |
