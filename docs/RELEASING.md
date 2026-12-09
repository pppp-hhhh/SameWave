# SameWave 发布流程

当前只配置 Beta 预发布，不配置稳定版或公开商店发布。

## 可见性

GitHub Release 没有独立的“仅某人可见”开关：

- 私有仓库的 Release 只对仓库成员可见。
- 公开仓库的 Draft Release 不公开显示，但有仓库协作权限的人仍可查看。
- 一旦把公开仓库的 Draft Release 正式发布，它就是公开 Release。

当前远程仓库 `pppp-hhhh/SameWave` 是公开仓库，因此发布后的 Beta 是公开
Pre-release。如果需要真正只对仓库成员分发，应切换到私有仓库或另建私有仓库；
只靠本 workflow 无法实现单条 Release 的私有可见性。

## 版本 tag

只接受以下格式：

```text
v*-beta.*
```

例如：

```bash
git tag -a v0.1.0-beta.3 -m "SameWave beta 3"
git push origin v0.1.0-beta.3
```

tag 推送后，`.github/workflows/release.yml` 会构建：

| 平台 | 产物 |
|---|---|
| macOS Universal | `SameWave-<tag>-macos-universal.dmg` |
| macOS Apple Silicon | `samewave-<tag>-aarch64-apple-darwin.tar.gz` |
| macOS Intel | `samewave-<tag>-x86_64-apple-darwin.tar.gz` |
| Linux x86_64 | `samewave-<tag>-x86_64-unknown-linux-gnu.tar.gz` |
| Windows x86_64 | `samewave-<tag>-x86_64-pc-windows-msvc.zip` |

每个产物同时生成 `.sha256` 校验文件。

也可以在 Actions 页面手动运行 `Beta Release`，输入已经存在的 Beta tag。

## 发布步骤

1. 确认工作区只包含本次要发布的改动，完成 `cargo build --workspace` 与
   `cargo test --workspace`。
2. 创建并推送 `v*-beta.*` tag。
3. 等待四个平台的 CLI 构建与 macOS 桌面端打包任务通过。
4. 打开 GitHub Releases 的 Draft，逐个下载资产并校验 SHA-256。
5. 至少在本机执行一次 `samewave --help`、`samewave sources` 和 `samewave`，
   并安装一次 macOS DMG，确认能拖入 Applications 并启动。
6. 确认 Draft 内容无误后，再发布为公开 Pre-release。

校验示例：

```bash
sha256sum -c samewave-<tag>-x86_64-unknown-linux-gnu.tar.gz.sha256
shasum -a 256 -c samewave-<tag>-aarch64-apple-darwin.tar.gz.sha256
hdiutil verify SameWave-<tag>-macos-universal.dmg
shasum -a 256 -c SameWave-<tag>-macos-universal.dmg.sha256
```

Windows PowerShell：

```powershell
$expected = (Get-Content .\samewave-<tag>-x86_64-pc-windows-msvc.zip.sha256).Split()[0]
if ((Get-FileHash .\samewave-<tag>-x86_64-pc-windows-msvc.zip -Algorithm SHA256).Hash.ToLower() -ne $expected) {
  throw "checksum mismatch"
}
```

## 运行产物

macOS 桌面端：双击 `SameWave-<tag>-macos-universal.dmg`，把 `SameWave.app`
拖入「应用程序」。App 内已包含桌面端，不依赖单独解压的 CLI。

CLI/TUI 解压后运行：

```bash
./samewave
```

Windows:

```powershell
.\samewave.exe
```

无参数会直接启动 TUI 并恢复上次队列。Linux 需要可用的 ALSA 运行时；
macOS 与 Windows 使用系统音频后端。CLI 压缩包同时附带 `samewave-icon.png`，
macOS 另有 `samewave.icns`，Windows 另有 `samewave.ico`。

DMG 的完整设计、签名和验收说明见 [INSTALLER.md](INSTALLER.md)。

## 已知限制

- 桌面端 DMG 与 CLI 二进制当前都未签名、未公证，macOS Gatekeeper 与
  Windows SmartScreen 可能拦截。
- macOS 使用 `macos-15`（ARM64）与 `macos-15-intel`（Intel）两个 runner。
- 在线平台接口受平台策略、账号权限与地区网络影响，Beta 不承诺长期可用。
- 公开宣传三平台在线取流仍有合规风险，详见
  [音乐平台API调研报告.md](音乐平台API调研报告.md) 第 5 节。
