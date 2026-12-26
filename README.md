<img src="lite/ui/logo.png" width="72" alt="夸克网盘纯净版图标">

# Quark Drive Lite · 夸克网盘纯净版

专注文件管理和传输的 Windows 桌面客户端。用手机夸克扫码登录，支持文件夹上传下载、断点续传、分享转存和磁链离线。独立社区项目，与夸克官方无隶属关系。

**[下载 Windows x64 版](https://github.com/Waser750/QuarkDriveLite/releases/latest)** · [构建与测试](#从源码构建) · [百度网盘纯净版](https://github.com/Waser750/BaiduDriveLite)

<img src="docs/settings.png" width="532" alt="设置页的网络模式选项，展示当前选项与可用线路。示例数据。">

## 第一次使用

1. 在 Windows 10 / 11 x64 上安装 [WebView2 运行时](https://developer.microsoft.com/microsoft-edge/webview2/)。已安装时可跳过。
2. 从发布页下载带 `win-x64` 的 ZIP，完整解压，运行 `QuarkDriveLite.exe`。保留同目录的 `qdl-offline.exe`，磁链离线会校验并调用它。无需安装官方桌面客户端。
3. 用手机夸克扫码并确认。点右上角设置，选择下载目录和主题。关闭窗口会暂停传输，重新打开后可在传输记录中继续。

发布包未签名。可用 PowerShell 的 `Get-FileHash 文件名.zip -Algorithm SHA256` 与发布页校验值比对。

## 网盘文件预览

在「我的文件」或搜索结果里点击文件名，或勾选单个文件后点「预览」。用右上角箭头切换当前页的文件，Esc 关闭。需要保存原件时点击「下载」。预览不会新建下载任务，仍会消耗网络流量。

<img src="docs/preview.png" width="820" alt="客户端内的中文 PDF 预览，示例文件。">

| 类型 | 可以查看的内容 |
| --- | --- |
| 图片 | JPEG、PNG、GIF、WebP、AVIF、BMP、ICO、SVG 等，可缩放和旋转。另支持部分 TIFF 首图、TGA、8 位 PSD 合成图。 |
| 音视频 | MP4、WebM、MP3、M4A、WAV、FLAC、OGG 等可拖动进度条。实际播放取决于系统和 WebView2 支持的容器及编码，不进行云端转码。 |
| PDF | 分段读取，支持翻页、页码跳转、缩放和旋转。使用左右方向键翻页。加密 PDF 请下载后打开。 |
| 办公文件 | DOCX、XLSX、PPTX、ODT、ODS、ODP 和部分 DOC、XLS、PPT。提取正文、表格或幻灯片文字，可能省略图片、样式和批注。数值按原始值显示，不计算公式，不运行宏。 |
| 电子书和漫画 | EPUB 按章节阅读，CBZ 按图片翻页。 |
| 文本、代码、字幕 | 支持 UTF-8、GB18030、Big5、UTF-16 等编码。Markdown 提供简易排版，JSON 可格式化，CSV 和 TSV 可切换表格和原文。HTML 和脚本以原文显示。 |
| 压缩包 | ZIP、JAR、APK 等 ZIP 类文件及 TAR、TGZ、RAR 4/5 可查看目录。普通 GZ 仅显示首个成员信息。加密目录、分卷和部分压缩方法不支持。 |
| 字体及其他 | TTF、OTF、WOFF、WOFF2 可输入样张并调节字号。无法识别的二进制文件显示开头的十六进制数据。 |

使用最新版 [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/)。客户端从网盘按需读取原文件，在本机解析，不会把文件提交给第三方预览服务。部分格式需读取整个文件。视频跳转、文档翻页和重试可能重新请求数据。关闭窗口或切换文件后旧预览会失效。

为控制资源用量，文本最多读取前 2 MiB，图片与旧 Office 文件最多 32 MiB，字体最多 16 MiB，PDF 最多 512 MiB。TIFF、TGA、PSD 另限 1200 万像素。现代 Office 和电子书单个解压部件最多 8 MiB。超长表格和大型压缩目录可能只显示一部分。复杂排版、缺少字体或特殊编码可能影响显示，请保留原件。

## 文件与分享

- 在「我的文件」里新建文件夹、搜索、批量移动文件或上传下载。支持 Ctrl+F 搜索、F2 重命名、F5 刷新。
- 点「分享转存」，粘贴链接或带四位提取码的分享文字。预览并选择要保存的文件，核对目标目录。可勾选转存完成后下载。若提交结果不明确，请先查看目标目录。
- 「磁链离线」支持预览和勾选文件。仅处理有权使用的内容。服务端可能要求验证，会员权益、离线额度和可用性由服务提供方决定。

## 下载位置与卸载

在设置中更改下载位置后点「保存」才会生效。请等待文件夹选择框返回，取消或按 Esc 关闭设置会丢弃这次选择。若选定目录已移除，请重新选择。若保存失败，请检查磁盘空间和权限后重试。已加入队列的任务请在传输记录中核对位置。

下载目录必须允许创建硬链接，才能在不覆盖同名文件的情况下完成下载。若提示不支持，请检查权限和文件系统，改用允许创建硬链接的本机目录。关闭时若暂停或写入失败，建议先返回检查磁盘和权限。强制退出可能丢失进度。

若正在向传输队列添加任务或更新任务状态，关闭窗口会提示稍后再试。关闭时仍未完成的上传选择和下载目录扫描不会自动加入队列。暂缓关闭或返回程序后，请重新选择这些任务。已打开的文件可以继续预览，确认退出后关闭。

卸载前请处理未完成的传输，按需退出登录，关闭程序并备份需要保留的记录。可移除解压目录和自己创建的快捷方式。当前用户的 %LOCALAPPDATA%\local.quark-drive-lite.pure 包含应用资料和任务状态，请先核对是否需要保留。另行管理下载目录、未完成分片及手动设置的文件关联。移除程序不会取消已提交的云端任务。无需卸载共享的 WebView2 运行时。

## 网络和隐私

默认开启智能选路。V5 下载内核在符合条件的大文件上比较可用线路，持续降速时重新评估，必要时局部调整分片。小文件可能直接使用单连接。能否提速取决于网络、服务端和账号。

智能模式可能绕过系统代理或 TUN，服务端可见当前出口 IP。必要时会通过阿里 DNS 查询下载域名。探测和下载均可能消耗代理流量。有代理要求时，在登录和传输前确认环境符合需求，进入设置后可选「跟随系统代理」。独立磁链助手不受此设置控制。

登录记录和密钥保存在当前 Windows 用户的 `%LOCALAPPDATA%\local.quark-drive-lite.pure\drive`，请勿分享该目录。提交问题时请移除账号、文件名、临时链接和凭据。非官方接口可能变化，亦可能触发账号验证。

## 从源码构建

安装 Rust 稳定版（MSVC x64）、Visual Studio 2022 的 C++ 桌面开发工具、Windows SDK 和 WebView2。在仓库根目录运行 PowerShell。

```powershell
cargo test --locked --release --manifest-path lite/Cargo.toml
cargo build --locked --release --manifest-path lite/Cargo.toml
Copy-Item lite/target/release/quark-lite.exe QuarkDriveLite.exe
```

若自定义了 `CARGO_TARGET_DIR`，从该目录的 release 子目录取主程序。UI 已嵌入程序。磁链助手可单独[按说明构建](offline-helper/README.md)。普通文件传输不需要 Go 工具链。

上述测试覆盖 lite 应用本身。核心库、传输库和 Go 助手有单独的测试，不会由这条 cargo test 命令全部执行。锁文件固定解析结果，编译器、Windows SDK、链接器与构建路径也会影响二进制复现。

## 来源与许可

基于 [laihanwen/quark-drive-lite](https://github.com/laihanwen/quark-drive-lite/tree/92cbe903142bd396d1274555ee621c57ffd1de8d) 及原上游 [xiaodianshiuwu/quark-drive-lite](https://github.com/xiaodianshiuwu/quark-drive-lite)。2026-12-26 更新此修改版，包含精简桌面界面、智能选路、分享转存、磁链助手、深色模式与窗口记忆。

应用采用 [AGPL-3.0-only](LICENSE)。修改版 [libquarkpan](vendor/libquarkpan/) 保留 [GPL-3.0-only](vendor/libquarkpan/LICENSE)，Qrypt 保留 [MIT](offline-helper/Qrypt-LICENSE.txt)。[上游许可说明](LICENSING.md) 和 [上游依赖记录](THIRD_PARTY_LICENSES.md) 描述原项目，本仓库仅保留桌面客户端相关部分。实际 Rust 版本见 [锁文件](lite/Cargo.lock)，附加许可见 [licenses](licenses)。

预览使用 [Mozilla PDF.js 6.5.438](https://www.npmjs.com/package/pdfjs-dist/v/6.5.438)（Apache-2.0）。本地 UI 目录的 pdf.js 和 pdf.worker.js 来自该发行包的 build/*.min.mjs，pdfmaps.js 将 cmaps 和 standard_fonts 中的二进制资源按文件名封装为 Base64。相关授权见 [PDF.js](licenses/PDFjs-LICENSE.txt)、[Adobe CMaps](licenses/Adobe-CMaps-LICENSE.txt)、[Foxit](licenses/Foxit-LICENSE.txt) 和 [Liberation](licenses/Liberation-LICENSE.txt)。
