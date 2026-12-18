# Türkçe metin dosyalarının onarımı (2026-12-18)

Kullanıcı kararı (2026-12-18): bozuk Türkçe metin dosyaları ayrı bir araç yazılmadan, doğrudan düzeltilir.

## Sorun

Client paketindeki `locale/tr` metinlerinin bir kısmı Türkçe harfler olmadan kaydedilmişti. İki ayrı bozulma var:

| Bozulma | Örnek | Nerede |
|---|---|---|
| Harfler başka ASCII harflere katlanmış (windows-1252 "best fit" dönüşümü): ş→b / p, ı→y, ğ→o, ö→o, ç→c, ü→u; büyük Ş, İ, Ö, Ü, Ç küçük harfe | "Bu ebya mevcut deoil" = "Bu eşya mevcut değil"; "ypte" = "İşte" | `locale_string.txt` (sunucunun `[LS;n]` mesajları), `locale_quest.txt` (görev metinleri, `[LC;n]`): neredeyse tamamı |
| Türkçe klavyesiz yazılmış: ş→s, ı→i, ğ→g, ö→o, ç→c, ü→u | "Ozel Magaza Anahtari" | `itemdesc.txt`, `locale_game.txt`, `locale_interface.txt`: sonradan eklenmiş birkaç yüz satır (geri kalanı doğru windows-1254) |

Bu dosyalar özgün (Wine) client'ta da aynı biçimde bozuktur; kod hatası değil, veri sorunu.

## Çözüm

Düzeltilmiş dosyalar `tools/client-ui/pack/locale/tr/` altındadır (windows-1254, satır sonları ve anahtar sütunu
değişmeden) ve `hyunasf_ui` paketiyle gelir. Paket `pack/Index` içinde en başta listelendiği için orijinallerin
önüne geçer. Kurulum: `tools/install-client-ui-pack.sh` (özgün client'ın paket klasörüne kurar); Rust client'ın
okuduğu `data/client/pack/hyunasf_ui.nid` / `.nidx` aynı paketin kopyasıdır. Orijinal paketlere dokunulmaz.

Yöntem kelime düzeyindedir: her kelime için katlanmış harflerin yerine gelebilecek bütün Türkçe yazımlar denenir,
bir Türkçe sıklık sözlüğünde (FrequencyWords, OpenSubtitles 2018, `tr_full.txt`, ~756 bin kelime) en sık geçen
gerçek kelime seçilir. Sözlükte olmayan uzun ekli kelimelerde bilinen en uzun gövde alınır, ekler Türkçe ses
kurallarıyla (ünlü uyumu, -yor, -mış, sert ünsüzden sonra ç, ünlüden sonra ğ) çözülür. Ayrıca:

- Satır başına hangi bozulmanın olduğu, hangi eşlemeyle daha çok kelime tanındığına göre seçilir.
- İşaretlemeler korunur: `[ENTER]`, `[DELAY]`, `[COLOR]`, renk kodları (`|cFFxxxxxx`), `%s` / `%d`, `{}` alanları,
  alt çizgili tanımlayıcılar, 1-3 harfli büyük kısaltmalar (YZK, HP). Köşeli parantez içindeki etiketler ("[Lonca]",
  "[Kişisel premium dükkan]") düzeltilir.
- Büyük harfler: cümle başında ve büyük harfli bir addan önce (Şeytan Kulesi) geri getirilir; "önce", "şimdi",
  "çok" gibi kelimeler ad sayılmaz.
- Kesme işaretinden sonraki ek ('yn, 'yy) önceki kelimeye göre ünlü uyumuyla çözülür.
- Bağlama göre değişen kelimeler elle: "puan", "tur / turu / turun" (oyundaki tur), "bahsi", "kurup", "ucu" olduğu
  gibi kalır; sınıf adları Sura ve Şaman, "bas" (tuşa bas), "su", "isim", "tip" korunur; birkaç söz öbeği ("canavar
  türü", "ipi kopuk", "vurup öldür", "Seogan Çorağı", "Osvald Bey") ve 70 kadar kelime (çoğu yazım hatalı kaynak
  kelimesi) elle eşlendi.

## Sonuç ve doğrulama

| Dosya | Satır | Değişen |
|---|---|---|
| `locale_string.txt` | 2121 | 1909 |
| `locale_quest.txt` | 13759 | 11631 |
| `itemdesc.txt` | 8018 | 303 |
| `locale_game.txt` | 5238 | 445 |
| `locale_interface.txt` | 1685 | 89 |

Otomatik denetim: satır sayıları ve anahtar sütunu aynı; `[ENTER]`, `%s`, renk kodu, sekme, `{}`, `[DELAY]` sayıları
her satırda aynı; harfler yalnız izin verilen dönüşümlerle değişti (istisnalar elle eşlenen yazım hataları). Rust
client'ta canlı: sunucu mesajları doğru Türkçe görünüyor ("Karakteri değiştirdiniz. Lütfen bekleyin.").

**Bilinen sınırlar:** düzeltme bağlamı görmez; nadiren yanlış kelime seçilebilir (iki geçerli yazımın olduğu yerlerde
sık olan seçilir). Sözlükte olmayan yaklaşık 2400 kelime (çoğu oyuna özgü ad: Chaegirab, Angmur, Gnoll) olduğu
gibi bırakıldı. Kaynakta zaten yazım hatası olan kelimeler (ör. "ihtyiacın") düzeltilmedi. Görülen hatalar bu
dosyalarda elle düzeltilebilir. Betikler depoda değildir (yerel kopya `build/tmp/turkish-locale/`).
