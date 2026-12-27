<a id="top"></a>

<div align="center">

[English](README.md) · **Türkçe** · [简体中文](README.zh-CN.md)

![Linux Download Manager · Linux / macOS](docs/images/ldm-cover.jpg)

**Dosyaları, videoları ve torrentleri tek bir uygulamada sıraya al. Tarayıcıdan gönder, masaüstünden yönet.**

[![Release](https://img.shields.io/github/v/release/ekremx25/linux-download-manager?style=flat-square&color=087D76)](https://github.com/ekremx25/linux-download-manager/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/ekremx25/linux-download-manager/total?style=flat-square&color=5054BC)](https://github.com/ekremx25/linux-download-manager/releases)
[![Stars](https://img.shields.io/github/stars/ekremx25/linux-download-manager?style=flat&label=%E2%98%85%20Stars&labelColor=18233D&color=086E69)](https://github.com/ekremx25/linux-download-manager/stargazers)
[![CI](https://img.shields.io/github/actions/workflow/status/ekremx25/linux-download-manager/regression.yml?branch=main&style=flat-square&label=tests)](https://github.com/ekremx25/linux-download-manager/actions/workflows/regression.yml)
[![MIT](https://img.shields.io/badge/license-MIT-253453?style=flat-square)](LICENSE)

**[İndirmeler](#download) · [Linux](#install-on-linux) · [macOS](#install-on-macos) · [Tarayıcı eklentileri](#browser-extensions) · [Özellikler](#features) · [Yardım](README.md#troubleshooting)**

</div>

<a id="download"></a>

## 📦 İndirmeler · 0.3.2

**0.3.2 yenilikleri** · Video indirme düğmesini eklenti penceresindeki veya simgenin sağ tık menüsündeki **Show video download button** seçeneğiyle gizleyebilirsin. Tercihin kaydedilir ve dosya yakalama ayarın değişmez. Edge’deki dar pencere sorunu da düzeltildi.

| Platform | Kullanım | İndirmeler | SHA-256 |
|---|---|:---:|:---:|
| **Linux** x86_64 | Taşınabilir uygulama · önerilen | [**AppImage**](https://github.com/ekremx25/linux-download-manager/releases/download/v0.3.2/Linux_Download_Manager-0.3.2-yt-dlp-x86_64.AppImage) | [SHA256SUMS](https://github.com/ekremx25/linux-download-manager/releases/download/v0.3.2/SHA256SUMS) |
| **Linux** x86_64 | Masaüstü kurulumu | [**tar.gz**](https://github.com/ekremx25/linux-download-manager/releases/download/v0.3.2/LinuxDownloadManager-0.3.2-linux-x86_64.tar.gz) | [SHA256SUMS](https://github.com/ekremx25/linux-download-manager/releases/download/v0.3.2/SHA256SUMS) |
| **macOS** 11+ · Intel | Mac Download Manager | [**DMG**](https://github.com/ekremx25/linux-download-manager/releases/download/v0.3.2-macos/MacDownloadManager-0.3.2-macos-x86_64.dmg) | [SHA256SUMS-macos](https://github.com/ekremx25/linux-download-manager/releases/download/v0.3.2-macos/SHA256SUMS-macos) |

Apple Silicon henüz test edilmedi. [Linux 0.3.2](https://github.com/ekremx25/linux-download-manager/releases/tag/v0.3.2) · [macOS 0.3.2](https://github.com/ekremx25/linux-download-manager/releases/tag/v0.3.2-macos) · [Tüm sürümler](https://github.com/ekremx25/linux-download-manager/releases)

| İndirme kitaplığı | Bağlantı ayrıntıları |
|:---:|:---:|
| ![LDM](docs/images/download-manager.png) | ![LDM · İlerleme](docs/images/download-details.png) |

<a id="install-on-linux"></a>

## 🐧 Linux

AppImage dosyasını kalıcı bir klasöre taşı ve terminali orada aç. Tarayıcı eklentisi ve otomatik başlatma bu yolu kullanır.

```bash
chmod +x Linux_Download_Manager-0.3.2-yt-dlp-x86_64.AppImage
./Linux_Download_Manager-0.3.2-yt-dlp-x86_64.AppImage
```

FUSE yoksa komutun sonuna `--appimage-extract-and-run` ekle. Masaüstü kurulumu için arşivi çıkarıp `bash Install.sh` çalıştır. Video indirmek için FFmpeg, Python 3 ve Node veya Deno gerekir.

<a id="install-on-macos"></a>

## 🍎 macOS

DMG’yi açıp **Mac Download Manager** uygulamasını **Uygulamalar** klasörüne sürükle. Uygulama Apple tarafından noter onayından geçmedi. Açmadan önce dosyanın SHA-256 değerini yukarıdaki listeyle karşılaştır. İlk çalıştırmada uygulama yt-dlp, Deno ve FFmpeg’i indirip doğrular. [macOS ↗](README.md#install-on-macos)

<a id="browser-extensions"></a>

## 🌐 Tarayıcı eklentileri

**Güncelleme yapıyorsan** önce uygulamadan tamamen çık. 0.3.2’yi bir kez aç, eklentiyi yeniden yükle ve video sekmelerini yenile. Firefox’ta Belgeler klasöründeki yeni ZIP dosyasını seç.

Uygulamayı bir kez aç. Eklenti dosyaları Belgeler klasörüne gelir.

- **Chrome / Edge / Brave** — Eklentilerde geliştirici modunu aç. **Paketlenmemiş öğe yükle** ile uygulamanın oluşturduğu eklenti klasörünü seç.
- **Firefox** — `about:debugging` → **Bu Firefox** üzerinden Firefox ZIP dosyasını geçici eklenti olarak yükle. Her yeniden başlatmada tekrarla.

[Görsel kurulum rehberi](docs/extension-install-tr.md)

<a id="features"></a>

## ⚡ Özellikler

- Tek seferde 100 bağlantıya kadar ekle, indirmeleri zamanla ve dosya başına 1–16 bağlantı kullan.
- Videoyu MP4, MKV, MOV veya WebM olarak kaydet ya da MP3 / M4A ses çıkar. Destek siteye göre değişir.
- Magnet bağlantıları ve `.torrent` dosyaları için ek uygulama gerekmez. İndirme sırasında diğer eşlerle veri paylaşılır ve IP adresin görünür. İndirme tamamlanınca paylaşım durur.

[Sorun giderme](README.md#troubleshooting) · [Güncelleme ve kaldırma](README.md#updates-and-removal) · [MIT](LICENSE) · [↑ Başa dön](#top)
