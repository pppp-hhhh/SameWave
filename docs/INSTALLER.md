# SameWave macOS 安装器设计

本文描述桌面端的 macOS 安装器：`SameWave.app` 如何打包、如何签名、用户如何安装，
以及 Beta 发布时 CI 如何产出 DMG。CLI/TUI 的 `samewave` 二进制仍走独立压缩包，
不塞进 App Bundle。

## 1. 目标与非目标

目标：

- 一条路径完成安装：下载 DMG → 拖入「应用程序」→ 双击启动。
- 不要求管理员权限，不写 `/usr/local`、`/Library` 等系统目录。
- 不安装后台服务、不注册开机项、不修改 shell 配置。
- 与现有真实平台适配器共用同一个 `music-desktop` 二进制，不引入第二套运行时。
- 打包可复现，CI 能从 tag 直接产出 DMG 与 SHA-256。

非目标（当前不做）：

- Mac App Store 上架与沙盒化。
- Sparkle 自动更新。
- 把 CLI 安装到 `/usr/local/bin` 的 `.pkg`。
- Linux AppImage / Windows MSI。
- 分发账号凭据、音频缓存或任何平台签名材料。

## 2. 为什么选 DMG

| 形态 | 优点 | 代价 | 结论 |
|---|---|---|---|
| DMG + Applications 快捷方式 | 无管理员权限、符合 macOS 习惯、可视化布局可控 | 需要签名/公证才能完全消除 Gatekeeper 提示 | **采用** |
| `.pkg` | 可同时装 App 和 CLI | 需要 Installer 脚本、管理员权限、包内脚本更难审计 | 暂不做 |
| Homebrew Cask | 升级方便 | 需要维护 tap、用户先装 Homebrew | 后续可选 |
| App Store | 分发最顺滑 | 沙盒、审核、平台合规风险 | 不做 |

DMG 是个人自用工具最轻的安装路径；CLI 用户仍可直接解压 tar 包或
`cargo install --path crates/music-cli`。

## 3. 发布产物矩阵

| 平台 | 产物 | 安装方式 |
|---|---|---|
| macOS Apple Silicon / Intel | `SameWave-<tag>-macos-universal.dmg` | 双击挂载，拖入 Applications |
| macOS Apple Silicon | `samewave-<tag>-aarch64-apple-darwin.tar.gz` | 解压运行 `./samewave` |
| macOS Intel | `samewave-<tag>-x86_64-apple-darwin.tar.gz` | 解压运行 `./samewave` |
| Linux x86_64 | `samewave-<tag>-x86_64-unknown-linux-gnu.tar.gz` | 解压运行 `./samewave` |
| Windows x86_64 | `samewave-<tag>-x86_64-pc-windows-msvc.zip` | 解压运行 `samewave.exe` |

每个产物附 `.sha256`。DMG 文件名保留完整 Beta tag，例如
`SameWave-0.1.0-beta.3-macos-universal.dmg`。

## 4. 安装窗口设计

窗口 660×420 点，背景 660×420（另带 1320×840 的 `@2x` HiDPI 图），
沿用桌面端的纯黑 OLED 视觉：

```text
┌──────────────────────────────────────────────┐
│                  SameWave                    │
│        拖动到「应用程序」文件夹完成安装        │
│                                              │
│   ┌────────┐        ───────▶        ┌──────┐ │
│   │  App   │                        │ Apps │ │
│   └────────┘                        └──────┘ │
│                                              │
│      BETA · macOS 13+ · Apple Silicon / Intel│
└──────────────────────────────────────────────┘
```

- 左图标：`SameWave.app`，坐标 `(180, 230)`。
- 右图标：`Applications -> /Applications`，坐标 `(480, 230)`。
- 背景：`#0A0A0B`，低对比径向辉光、白色标题、40% 白色辅助文字。
- 背景源文件由 `packaging/macos/make-background.py` 生成，颜色与
  `design/heyuan-desktop/ypm/tokens.css` 一致。

## 5. App Bundle 结构

```text
SameWave.app/
└── Contents/
    ├── Info.plist
    ├── PkgInfo
    ├── MacOS/
    │   └── SameWave                 # music-desktop release 二进制
    └── Resources/
        ├── SameWave.icns
        ├── LICENSE
        └── README.md
```

约束：

- 只有一个可执行文件；GPUI Kit 资源已编进二进制，不需要额外资源目录。
- `Resources/` 只放图标、许可证和说明，不放配置、Cookie、缓存或直链。
- 配置仍由 `music-store` 写入
  `~/Library/Application Support/music-player/config.json`；凭据优先进入钥匙串，
  service 名为 `samewave`。
- 退出 App 不会留下后台进程；没有 LaunchAgent/LaunchDaemon。

## 6. Info.plist 关键字段

| 字段 | 值 | 说明 |
|---|---|---|
| `CFBundleIdentifier` | `io.github.pppp-hhhh.samewave` | 与 GitHub 仓库对应，可通过 `--bundle-id` 覆盖 |
| `CFBundleExecutable` | `SameWave` | 与 `Contents/MacOS/SameWave` 一致 |
| `CFBundleDisplayName` | `SameWave` | Finder 与启动台显示名 |
| `CFBundleIconFile` | `SameWave` | 对应 `Resources/SameWave.icns` |
| `CFBundleShortVersionString` | `0.1.0` | 去掉 `-beta.N` 的展示版本 |
| `CFBundleVersion` | git commit 数 | 单调递增，满足 Sparkle/LaunchServices 的未来需要 |
| `LSMinimumSystemVersion` | `13.0` | 与 GPUI Kit 桌面端的最低系统一致 |
| `LSApplicationCategoryType` | `public.app-category.music` | 音乐类 |
| `NSHighResolutionCapable` | `true` | Retina |

默认不启用 App Sandbox，也不声明不必要的权限。当前不需要麦克风、相机、
通讯录、Apple Events 等授权项。

## 7. 版本与命名

输入 tag 形如 `v0.1.0-beta.3`：

- 对外版本：`0.1.0-beta.3`，用于 DMG 文件名和 Release 标题。
- `CFBundleShortVersionString`：`0.1.0`（Apple 只接受点分数字）。
- `CFBundleVersion`：默认 `git rev-list --count HEAD`，也可用 `--build` 覆盖。
- App 内不显示 Beta 版本号；安装窗口底部固定显示 `BETA` 标识。

## 8. 构建方式

本机完整构建：

```bash
packaging/macos/build-dmg.sh --version v0.1.0-beta.3 --arch universal
```

产物：

```text
dist/
├── SameWave.app
└── SameWave-0.1.0-beta.3-macos-universal.dmg
    SameWave-0.1.0-beta.3-macos-universal.dmg.sha256
```

常用参数：

```bash
packaging/macos/build-dmg.sh --binary target/debug/music-desktop --arch arm64
packaging/macos/build-dmg.sh --arch arm64 --no-dmg
packaging/macos/build-dmg.sh --version v0.1.0-beta.3 --arch universal --notarize
```

- `--binary` 用于用现有产物做布局/结构冒烟测试，跳过 `cargo build`。
- `universal` 需要先安装两个 target：
  `rustup target add aarch64-apple-darwin x86_64-apple-darwin`。
- 有 `dmgbuild` 时生成带背景与图标坐标的 DMG；没有时回退到
  `hdiutil` 普通压缩 DMG（仍可安装，但没有布局）。
- 脚本固定 `MACOSX_DEPLOYMENT_TARGET=13.0`。

## 9. 签名与公证

| 场景 | 命令/环境 | 结果 |
|---|---|---|
| 本地冒烟 | 默认 ad-hoc `codesign --sign -` | 能校验结构；下载后 Gatekeeper 会拦截 |
| 正式分发 | `APPLE_SIGNING_IDENTITY="Developer ID Application: ..."` | Developer ID 签名 + hardened runtime + 时间戳 |
| 公证 | 额外 `--notarize` + `APPLE_ID` / `APPLE_TEAM_ID` / `APPLE_APP_PASSWORD`，或 `APPLE_KEYCHAIN_PROFILE` | `notarytool` 提交、`stapler` 装订到 DMG |

签名顺序：

1. 组装 `SameWave.app`；
2. 用 Developer ID 签 App（`--options runtime --timestamp`）；
3. 生成并签名 DMG；
4. 提交公证；
5. `xcrun stapler staple` 到 DMG；
6. 生成 SHA-256。

凭据只从 CI Secrets/本机环境读取，不写入仓库、DMG 或日志。

## 10. 首次启动与权限

- 已签名并公证：双击即可启动。
- 未签名 Beta：首次启动被 Gatekeeper 拦截时，右键 App →「打开」→ 确认；
  或在「系统设置 → 隐私与安全性」允许。
- 首次登录平台时，钥匙串可能弹出 `samewave` 访问确认；选择「始终允许」即可。
- 安装本身不需要管理员密码。

## 11. 升级与卸载

升级：

1. 退出 SameWave；
2. 把新 DMG 中的 `SameWave.app` 拖入 Applications，替换旧版本；
3. 配置、本地库索引与钥匙串条目保留。

卸载：

1. 退出 SameWave；
2. 把 `/Applications/SameWave.app` 拖入废纸篓；
3. 如需彻底清理：

```bash
rm -rf "$HOME/Library/Application Support/music-player"
security delete-generic-password -s samewave 2>/dev/null || true
```

CLI 的 `samewave` 产物不在 App Bundle 内，卸载 App 不会影响它。

## 12. 验收清单

```bash
plutil -lint dist/SameWave.app/Contents/Info.plist
codesign --verify --deep --strict --verbose=2 dist/SameWave.app
lipo -archs dist/SameWave.app/Contents/MacOS/SameWave
hdiutil verify dist/SameWave-<tag>-macos-<arch>.dmg
shasum -a 256 -c dist/SameWave-<tag>-macos-<arch>.dmg.sha256
```

再手工确认：

- 挂载后能看到 `SameWave.app` 与 `Applications` 快捷方式。
- 背景、标题和图标位置正常，HiDPI 不糊。
- 拖入 Applications 后可从启动台/Spotlight 启动。
- 首次启动不要求管理员权限，没有后台服务残留。
- 配置写入 `~/Library/Application Support/music-player/`。

## 13. 后续演进

- Homebrew Cask：`brew install --cask samewave`。
- 为 CLI 增加 `.pkg` 或 Homebrew Formula。
- Sparkle 自动更新：使用 `CFBundleVersion` 单调递增 + appcast。
- Linux `.AppImage` / Windows MSI 或 Scoop。
- CI 配置 Developer ID 与公证 Secrets，Beta 也做到零 Gatekeeper 提示。
