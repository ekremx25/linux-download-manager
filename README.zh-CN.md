<a id="top"></a>

<div align="center">

[English](README.md) · [Türkçe](README.tr.md) · **简体中文**

![Linux Download Manager · Linux / macOS](docs/images/ldm-cover.jpg)

**从浏览器发送下载任务，在一个桌面应用中管理文件、视频和种子。**

[![Release](https://img.shields.io/github/v/release/ekremx25/linux-download-manager?style=flat-square&color=087D76)](https://github.com/ekremx25/linux-download-manager/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/ekremx25/linux-download-manager/total?style=flat-square&color=5054BC)](https://github.com/ekremx25/linux-download-manager/releases)
[![Stars](https://img.shields.io/github/stars/ekremx25/linux-download-manager?style=flat&label=%E2%98%85%20Stars&labelColor=18233D&color=086E69)](https://github.com/ekremx25/linux-download-manager/stargazers)
[![CI](https://img.shields.io/github/actions/workflow/status/ekremx25/linux-download-manager/regression.yml?branch=main&style=flat-square&label=tests)](https://github.com/ekremx25/linux-download-manager/actions/workflows/regression.yml)
[![MIT](https://img.shields.io/badge/license-MIT-253453?style=flat-square)](LICENSE)

**[下载](#download) · [Linux](#install-on-linux) · [macOS](#install-on-macos) · [浏览器扩展](#browser-extensions) · [功能](#features) · [帮助](README.md#troubleshooting)**

</div>

<a id="download"></a>

## 📦 下载 · 0.3.2

**0.3.2 新功能** · 在扩展弹窗或工具栏图标的右键菜单中切换 **Show video download button**。设置会保留，不影响文件自动接管。Edge 弹窗宽度问题已修复。

| 平台 | 用途 | 下载 | SHA-256 |
|---|---|:---:|:---:|
| **Linux** x86_64 | 便携版 · 推荐 | [**AppImage**](https://github.com/ekremx25/linux-download-manager/releases/download/v0.3.2/Linux_Download_Manager-0.3.2-yt-dlp-x86_64.AppImage) | [SHA256SUMS](https://github.com/ekremx25/linux-download-manager/releases/download/v0.3.2/SHA256SUMS) |
| **Linux** x86_64 | 桌面安装包 | [**tar.gz**](https://github.com/ekremx25/linux-download-manager/releases/download/v0.3.2/LinuxDownloadManager-0.3.2-linux-x86_64.tar.gz) | [SHA256SUMS](https://github.com/ekremx25/linux-download-manager/releases/download/v0.3.2/SHA256SUMS) |
| **macOS** 11+ · Intel | Mac Download Manager | [**DMG**](https://github.com/ekremx25/linux-download-manager/releases/download/v0.3.2-macos/MacDownloadManager-0.3.2-macos-x86_64.dmg) | [SHA256SUMS-macos](https://github.com/ekremx25/linux-download-manager/releases/download/v0.3.2-macos/SHA256SUMS-macos) |

尚未在 Apple Silicon 上测试。 [Linux 0.3.2](https://github.com/ekremx25/linux-download-manager/releases/tag/v0.3.2) · [macOS 0.3.2](https://github.com/ekremx25/linux-download-manager/releases/tag/v0.3.2-macos) · [全部版本](https://github.com/ekremx25/linux-download-manager/releases)

| 下载列表 | 连接详情 |
|:---:|:---:|
| ![LDM](docs/images/download-manager.png) | ![LDM · 进度](docs/images/download-details.png) |

<a id="install-on-linux"></a>

## 🐧 Linux

将 AppImage 放到固定目录后，在该目录打开终端。浏览器扩展和自动启动会使用这个路径。

```bash
chmod +x Linux_Download_Manager-0.3.2-yt-dlp-x86_64.AppImage
./Linux_Download_Manager-0.3.2-yt-dlp-x86_64.AppImage
```

如果缺少 FUSE，在启动命令后添加 `--appimage-extract-and-run`。如需桌面安装，解压后运行 `bash Install.sh`。下载视频需要 FFmpeg、Python 3 和 Node 或 Deno。

<a id="install-on-macos"></a>

## 🍎 macOS

打开 DMG，将 **Mac Download Manager** 拖入“应用程序”。此应用未经 Apple 公证。打开前，请对照上表检查文件的 SHA-256。首次启动时会下载并验证 yt-dlp、Deno 和 FFmpeg。 [macOS ↗](README.md#install-on-macos)

<a id="browser-extensions"></a>

## 🌐 浏览器扩展

**从旧版升级时**，请完全退出应用，启动一次 0.3.2，重新加载扩展并刷新视频页面。在 Firefox 中，请重新载入“文稿”中的新版 ZIP 文件。

首次运行应用后，扩展文件会出现在“文稿”目录中。

- **Chrome / Edge / Brave** — 在扩展管理页面开启开发者模式，点击“加载已解压的扩展程序”，选择应用生成的扩展文件夹。
- **Firefox** — 打开 `about:debugging` → “此 Firefox”，将 Firefox ZIP 文件作为临时扩展载入。重启浏览器后需重新载入。

[图示安装指南（英文）](docs/extension-install-en.md)

<a id="features"></a>

## ⚡ 功能

- 一次添加最多 100 个链接，安排下载时间，每个文件使用 1 至 16 个连接。
- 将视频保存为 MP4、MKV、MOV 或 WebM，也可提取 MP3 或 M4A 音频。具体支持取决于网站。
- 内置引擎支持磁力链接和 `.torrent` 文件。下载期间会向其他节点上传数据，对方可看到你的 IP 地址。下载完成后停止分享。

[故障排查](README.md#troubleshooting) · [更新和卸载](README.md#updates-and-removal) · [MIT](LICENSE) · [↑ 返回顶部](#top)
