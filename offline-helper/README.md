# 磁链离线助手

桌面程序通过私有管道调用同目录的 `qdl-offline.exe`。适配器使用 [Qrypt](https://github.com/yinzhenyu-su/qrypt/tree/64bf308f4749c4d58c8461085c90a10306a0f068) 的公开驱动，补丁在提交前重新核对文件清单和选中编号。保留 [Qrypt MIT 许可](Qrypt-LICENSE.txt)。

## 从仓库根目录构建

使用 Git、Go 和 PowerShell 7.4 以上。先完成助手构建，再编译主程序。首次构建需要联网。建议使用干净的 build 目录。

```powershell
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = $PWD.Path
$env:CGO_ENABLED = '0'
$rev = '64bf308f4749c4d58c8461085c90a10306a0f068'
git clone --no-checkout https://github.com/yinzhenyu-su/qrypt.git build/qrypt
git -C build/qrypt checkout --detach $rev
if ((git -C build/qrypt rev-parse HEAD) -ne $rev) { throw 'Unexpected revision' }
git -C build/qrypt apply --check "$root/offline-helper/exact.patch"
git -C build/qrypt apply "$root/offline-helper/exact.patch"
Copy-Item offline-helper/selection_test.go.txt build/qrypt/pkg/drivers/quark/lite_test.go
Push-Location build/qrypt
try {
    go test ./pkg/drivers/quark -run 'Offline|LiteExact'
    go test "$root/offline-helper/main.go" "$root/offline-helper/main_test.go"
    go build -trimpath -buildvcs=false -ldflags="-s -w" -o "$root/qdl-offline.exe" "$root/offline-helper/main.go"
} finally { Pop-Location }
(Get-FileHash qdl-offline.exe -Algorithm SHA256).Hash.ToLowerInvariant()
```

主程序只执行 SHA-256 与 [offline.rs](../crates/quark-core/src/offline.rs) 中 `HELPER` 一致的助手。工具链或依赖变化可能改变结果。若不同，请先审查源码和构建输入，确认可信后把本次摘要写入该常量并重新构建桌面程序。不要移除校验。
