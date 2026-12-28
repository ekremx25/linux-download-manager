<a id="top"></a>

<div align="center">

**English** · [Türkçe](README.tr.md) · [简体中文](README.zh-CN.md)

![Linux Download Manager · Linux / macOS](docs/images/ldm-cover.jpg)

**Queue files, videos and torrents from your browser and manage them in one desktop app.**

[![Release](https://img.shields.io/github/v/release/ekremx25/linux-download-manager?style=flat-square&color=087D76)](https://github.com/ekremx25/linux-download-manager/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/ekremx25/linux-download-manager/total?style=flat-square&color=5054BC)](https://github.com/ekremx25/linux-download-manager/releases)
[![Stars](https://img.shields.io/github/stars/ekremx25/linux-download-manager?style=flat&label=%E2%98%85%20Stars&labelColor=18233D&color=086E69)](https://github.com/ekremx25/linux-download-manager/stargazers)
[![CI](https://img.shields.io/github/actions/workflow/status/ekremx25/linux-download-manager/regression.yml?branch=main&style=flat-square&label=tests)](https://github.com/ekremx25/linux-download-manager/actions/workflows/regression.yml)
[![MIT](https://img.shields.io/badge/license-MIT-253453?style=flat-square)](LICENSE)

**[Downloads](#download) · [Linux](#install-on-linux) · [macOS](#install-on-macos) · [Browser extensions](#browser-extensions) · [Features](#features) · [Help](#troubleshooting)**

</div>

<a id="download"></a>

## 📦 Downloads · 0.3.2

**New in 0.3.2** · Toggle **Show video download button** from the extension popup or the toolbar icon’s right-click menu. The setting persists across sessions and leaves file capture unchanged. The popup now fits Edge correctly.

| Platform | Choose this for | Downloads | SHA-256 |
|---|---|:---:|:---:|
| **Linux** x86_64 | Portable app · recommended | [**AppImage**](https://github.com/ekremx25/linux-download-manager/releases/download/v0.3.2/Linux_Download_Manager-0.3.2-yt-dlp-x86_64.AppImage) | [SHA256SUMS](https://github.com/ekremx25/linux-download-manager/releases/download/v0.3.2/SHA256SUMS) |
| **Linux** x86_64 | Desktop installer | [**tar.gz**](https://github.com/ekremx25/linux-download-manager/releases/download/v0.3.2/LinuxDownloadManager-0.3.2-linux-x86_64.tar.gz) | [SHA256SUMS](https://github.com/ekremx25/linux-download-manager/releases/download/v0.3.2/SHA256SUMS) |
| **macOS** 11+ · Intel | Mac Download Manager | [**DMG**](https://github.com/ekremx25/linux-download-manager/releases/download/v0.3.2-macos/MacDownloadManager-0.3.2-macos-x86_64.dmg) | [SHA256SUMS-macos](https://github.com/ekremx25/linux-download-manager/releases/download/v0.3.2-macos/SHA256SUMS-macos) |

Apple Silicon is untested. [Linux 0.3.2](https://github.com/ekremx25/linux-download-manager/releases/tag/v0.3.2) · [macOS 0.3.2](https://github.com/ekremx25/linux-download-manager/releases/tag/v0.3.2-macos) · [Release history](https://github.com/ekremx25/linux-download-manager/releases)

| Download library | Connection details |
|:---:|:---:|
| ![LDM](docs/images/download-manager.png) | ![LDM · Progress](docs/images/download-details.png) |

<a id="install-on-linux"></a>

## 🐧 Install on Linux

### AppImage

```bash
chmod +x Linux_Download_Manager-0.3.2-yt-dlp-x86_64.AppImage
./Linux_Download_Manager-0.3.2-yt-dlp-x86_64.AppImage
```

Keep the AppImage in a permanent place such as `~/Applications`: the browser integration and autostart use its path.
If FUSE is missing, start it with `--appimage-extract-and-run`.

### Desktop installer

Extract the `.tar.gz`, then run `Install.desktop` or `bash Install.sh`. It installs LDM under `~/.local/bin` and can install
the system dependencies with `pacman`, `apt` or `dnf`.

### Arch Linux / CachyOS

A source package recipe is in [`packaging/aur`](packaging/aur/README.md) (installs to `/usr` with pacman-managed dependencies).

### Build from source

```bash
git clone https://github.com/ekremx25/linux-download-manager.git
cd linux-download-manager
./install.sh
```

Run it as your normal user; it asks for `sudo` only for system packages. Building needs Rust and the GTK3 / WebKitGTK 4.1
development libraries.

**Requirements:** packages are built on Ubuntu 22.04 and target Ubuntu 22.04+ and compatible x86_64 distributions.
Videos need FFmpeg, Python 3 and Node or Deno. Both packages include yt-dlp and install it to `~/.local/bin/yt-dlp`
on first use without a download; an existing yt-dlp there is kept.

<a id="install-on-macos"></a>

## 🍎 Install on macOS

The macOS app is called **Mac Download Manager**. It is built from the same code (branch
[`macos`](https://github.com/ekremx25/linux-download-manager/tree/macos)) with a native Mac look.

1. Open the DMG and drag **Mac Download Manager** onto **Applications**.
2. The app is not notarized by Apple, so macOS blocks the first start. Open it once, then go to
   **System Settings → Privacy & Security** and click **Open Anyway**.
3. On first start it downloads its helper tools (yt-dlp, Deno, FFmpeg) into
   `~/Library/Application Support/mac-download-manager/bin` and checks each one against its published checksum.
   yt-dlp then updates itself once a day.

Requires macOS 11 or later on an Intel Mac. Tested on macOS 26 Tahoe; Apple Silicon is untested.

<a id="features"></a>

## ⚡ Features

| Feature | What you can do |
| --- | --- |
| Parallel transfers | Automatic or 1–16 connections per file. Supported HLS streams download fragments in parallel. |
| Browser integration | Capture downloads and video streams from Chrome, Chromium, Edge, Brave, Vivaldi and Firefox. |
| Video and audio | Save as MP4, MKV, MOV or WebM, or extract MP3 / M4A audio. Pick the audio language on YouTube. |
| Queue and scheduling | Add up to 100 URLs at once and schedule downloads. |
| Download controls | Pause, resume, retry or cancel, one by one or for a selection. |
| Torrents | Add magnet links and `.torrent` files: paste them, or drop a `.torrent` file on the window. Each torrent is saved to its own folder under `LDM/Torrents`, with the same pause, resume, schedule and speed limit as other downloads. |
| Safe resume | A paused download only continues if the file on the server is still the same. |
| File management | Search, sort and filter by category; remove entries or delete files. |
| Integrity checks | Optionally verify a download against a SHA-256 checksum. |
| Desktop integration | System theme, tray, notifications and optional start at login. |

What works on a website depends on yt-dlp and on how the site serves its media. Some players must start playing before
LDM can see their stream.

> [!NOTE]
> Torrents use a built-in engine (no extra program to install). While a torrent downloads, LDM also uploads pieces to
> other peers, as the protocol expects; when the download is complete the torrent is removed from the engine and sharing
> stops. As with any torrent client, the peers you connect to can see your IP address.

<a id="browser-extensions"></a>

## 🌐 Browser extensions

**Upgrading from an earlier version?** Quit the old app completely. Launch 0.3.2 once, reload the extension and refresh your video tabs. In Firefox, reload the new ZIP from Documents.

[English setup guide](docs/extension-install-en.md) · [Türkçe kurulum rehberi](docs/extension-install-tr.md)

Start the app once. It puts the extension files in your Documents folder:

| Browser | Linux | macOS |
| --- | --- | --- |
| Chrome / Edge / Brave / Chromium | `~/Documents/Linux Download Manager Extension` | `~/Documents/Mac Download Manager Extension` |
| Firefox | `~/Documents/Linux Download Manager Firefox Extension.zip` | `~/Documents/Mac Download Manager Firefox Extension.zip` |

### Chrome, Edge, Brave and Chromium

![Chrome and Edge installation: extensions page, Developer mode, Load unpacked, select folder](docs/images/chrome-extension-install-en.svg)

1. Open `chrome://extensions`, `edge://extensions` or `brave://extensions`.
2. Turn on **Developer mode** and click **Load unpacked**.
3. Select the **Extension folder** from the table above (the folder itself, no ZIP needed).
4. Refresh your open video tabs.

After an update, click **Reload** on the extension's card and refresh the page.

### Firefox

![Firefox installation: about debugging, This Firefox, Load Temporary Add-on, select ZIP](docs/images/firefox-extension-install-en.svg)

1. Open `about:debugging` and choose **This Firefox**.
2. Click **Load Temporary Add-on** and select the **Firefox ZIP** from the table above.

Firefox removes temporary add-ons when it restarts, so load the ZIP again after a restart.
More pictures: [visual extension guide](docs/extension-install-en.md).

<a id="everyday-use"></a>

## 📥 Everyday use

- **Files:** click **Add URL** and paste a link, or one link per line for a batch.
- **Videos:** play the video, then click **Download video · LDM** on the page.
- **Quality and audio:** turn on **Settings → Show video quality menu before downloading** to choose resolution, format or
  audio only each time.
- **Details:** double-click a download. Closing the details window does not stop it.

Files go to `~/Downloads/LDM/` sorted into Videos, Music, Images, Documents, Applications, Archives, ISO and Other.
Closing the main window keeps LDM running in the tray (menu bar on macOS); quit it from there.

| Video quality | App settings |
|:---:|:---:|
| ![Quality menu](docs/images/quality-menu-only.png) | ![Settings](docs/images/settings.png) |

<a id="updates-and-removal"></a>

## 🔄 Updates and removal

**Linux:** download the newer AppImage or run the newer installer; your download history is kept. From a source checkout,
`./install.sh --update` updates and `./uninstall.sh` removes LDM (your files and history stay).
**macOS:** drag the newer app onto Applications; to remove it, move it to the Bin.
After an update, reload the browser extension.

<a id="troubleshooting"></a>

## 🛠️ Troubleshooting

| Symptom | What to check |
| --- | --- |
| No video button | Reload the extension, refresh the page and start the video. |
| Stream not detected | Let the main video play; refresh the page if the player changed. |
| Unknown size | Some streams do not publish a total. Watch the received bytes and speed. |
| 429 Too Many Requests | The server limits requests. Wait, and avoid parallel downloads from that site. |
| 100 % but still working | FFmpeg is merging or converting the video. |
| Firefox `service_worker` error | Load the Firefox ZIP, not the Chromium folder. |
| macOS: "cannot be opened" | Use **Open Anyway** in System Settings → Privacy & Security (see [Install on macOS](#install-on-macos)). |
| Changes do not appear | Quit LDM fully and start it again; reload the extension and refresh the tab. |

To report a problem, right-click the extension icon, choose **Export capture diagnostics**, and include the LDM version,
your browser and the error message. Do not post passwords or private media links.

<a id="development"></a>

## 🧩 Development

Rust + Tauri 2 + SQLite + reqwest, with a plain HTML / CSS / JavaScript interface. Media uses yt-dlp and FFmpeg;
torrents use the embedded librqbit engine (`src-tauri/src/torrent.rs`).

```bash
cargo build --release --locked --bins
cargo test --locked --workspace
./scripts/build-installer.sh        # local Linux installer archive in dist/
```

| Directory | Contents |
| --- | --- |
| `src-tauri/src/` | App, transfer engine, database and native browser bridge |
| `ui/` | Main window, settings and detail windows |
| `browser/chromium/`, `browser/firefox/` | Browser extension |
| `scripts/` | Packaging and regression tests |
| `docs/` | Install guide and screenshots |

Built with [Tauri](https://tauri.app/), [yt-dlp](https://github.com/yt-dlp/yt-dlp), [FFmpeg](https://ffmpeg.org/) and [rqbit](https://github.com/ikatson/rqbit).

<a id="license"></a>

## 📄 License

MIT — see [LICENSE](LICENSE).

[Report an issue](https://github.com/ekremx25/linux-download-manager/issues/new) · [Regression tests](https://github.com/ekremx25/linux-download-manager/actions/workflows/regression.yml) · [Brand assets](docs/BRAND.md)

<details>
<summary>⭐ Star History</summary>

[![Star history](https://api.star-history.com/svg?repos=ekremx25/linux-download-manager&type=Date)](https://www.star-history.com/#ekremx25/linux-download-manager&Date)

</details>

<details>
<summary>❤️ Support the project</summary>

> ### ❤️ Support this project
> I build and maintain my projects in my free time. To keep them going, I need your help. If this project is useful to you, even a small donation makes a real difference. Thank you for your support! 🙏
>
> **PayPal:** [$5](https://paypal.me/EdenEko/5USD) · [$10](https://paypal.me/EdenEko/10USD) · [$15](https://paypal.me/EdenEko/15USD) · [$20](https://paypal.me/EdenEko/20USD) · [any amount](https://paypal.me/EdenEko)
>
> **Bitcoin (BTC, SegWit):** `bc1q0kawe2uadjrdy5rskaytcqqj88zxksqj98rn4q`
>
> **Ethereum (ETH, ERC20):** `0xe0705bcb96bfa2e753a107723e35c068b439812f`
>
> **USDT (TRC20 / Tron):** `TNgv4mS487ehi96rg5TF5Lgij9fbtASXMM`
>
> Please use only the network shown for each address. Funds sent on another network can be lost.

</details>

[↑ Back to top](#top)
