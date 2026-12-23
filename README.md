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

## 文件与分享

- 在「我的文件」里新建文件夹、搜索、批量移动文件或上传下载。支持 Ctrl+F 搜索、F2 重命名、F5 刷新。
- 点「分享转存」，粘贴链接或带四位提取码的分享文字。预览并选择要保存的文件，核对目标目录。可勾选转存完成后下载。若提交结果不明确，请先查看目标目录。
- 「磁链离线」支持预览和勾选文件。仅处理有权使用的内容。服务端可能要求验证，会员权益、离线额度和可用性由服务提供方决定。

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

## 来源与许可

基于 [laihanwen/quark-drive-lite](https://github.com/laihanwen/quark-drive-lite/tree/92cbe903142bd396d1274555ee621c57ffd1de8d) 及原上游 [xiaodianshiuwu/quark-drive-lite](https://github.com/xiaodianshiuwu/quark-drive-lite)。2026-12-23 发布此修改版，包含精简桌面界面、智能选路、分享转存、磁链助手、深色模式与窗口记忆。

应用采用 [AGPL-3.0-only](LICENSE)。修改版 [libquarkpan](vendor/libquarkpan/) 保留 [GPL-3.0-only](vendor/libquarkpan/LICENSE)，Qrypt 保留 [MIT](offline-helper/Qrypt-LICENSE.txt)。[上游许可说明](LICENSING.md) 和 [上游依赖记录](THIRD_PARTY_LICENSES.md) 描述原项目，本仓库仅保留桌面客户端相关部分。实际 Rust 版本见 [锁文件](lite/Cargo.lock)，附加许可见 [licenses](licenses)。
