# `src/client`

Rust client. Dört crate; bağımlılık yönü tek: `app` → `core`, `render`, `ui` (bu üçü birbirini bilmez).

| Klasör | Crate | Görev |
|---|---|---|
| `core` | `hyunasf-client` | Ağ: şifreli transport, el sıkışma, oturum akışı; başsız botlar (`src/bin`) |
| `render` | `hyunasf-render` | GPU çizim çekirdeği (wgpu). Pencereyi ve oyun dosya biçimlerini bilmez |
| `ui` | `hyunasf-ui` | Arayüz çekirdeği: tema dosyaları, stil çözümü, yerleşim. Saf: GPU, pencere yok |
| `app` | `hyunasf-app` | Pencere, girdi, oyun döngüsü; çalışan ikililer. Temalar: `app/themes` |

Windows client'ı Wine ile test aracı olarak kalır (bkz. `docs/client/phase4-wine-client.md`).
