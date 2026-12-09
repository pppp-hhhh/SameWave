# macOS 安装器

把 `music-desktop` 打成 `SameWave.app` 并生成拖拽式 DMG。

```bash
packaging/macos/build-dmg.sh --version v0.1.0-beta.3 --arch universal
```

完整设计、签名与验收说明见 [docs/INSTALLER.md](../../docs/INSTALLER.md)。
