#!/usr/bin/env bash
# 构建 SameWave.app 并生成拖拽式 macOS 安装 DMG。
#
# 默认：从当前 workspace 构建 release 桌面端，ad-hoc 签名，生成带布局的 DMG。
# 发布签名/公证通过环境变量开启：
#   APPLE_SIGNING_IDENTITY   Developer ID Application 证书名
#   APPLE_ID / APPLE_TEAM_ID / APPLE_APP_PASSWORD  公证账号

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
HERE="$ROOT/packaging/macos"
APP_NAME="SameWave"
BUNDLE_ID="io.github.pppp-hhhh.samewave"
MIN_MACOS="13.0"

VERSION=""
BUILD_VERSION=""
BINARY=""
ARCH=""
ARCH_EXPLICIT=0
OUTPUT_DIR="$ROOT/dist"
SIGN=1
MAKE_DMG=1
NOTARIZE=0

die() {
    printf '错误：%s\n' "$*" >&2
    exit 1
}

usage() {
    cat <<'EOF'
用法：packaging/macos/build-dmg.sh [选项]

  --version <版本>       版本号或 release tag，例如 v0.1.0-beta.3（默认读 Cargo.toml）
  --build <编号>         CFBundleVersion，纯数字或点分隔数字（默认 git commit 数）
  --binary <路径>        使用已构建的 music-desktop 二进制，跳过 cargo build
  --arch <架构>          arm64 / x86_64 / universal（默认本机架构）
  --output-dir <目录>    产物目录（默认 dist/）
  --bundle-id <标识>     CFBundleIdentifier（默认 io.github.pppp-hhhh.samewave）
  --no-sign              跳过 codesign（仅用于本地结构检查）
  --no-dmg               只生成 SameWave.app
  --notarize             签名后提交 Apple 公证并 staple（需要 Developer ID）
  -h, --help             显示帮助
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --version)
            [[ $# -ge 2 ]] || die "--version 缺少参数"
            VERSION="$2"
            shift 2
            ;;
        --build)
            [[ $# -ge 2 ]] || die "--build 缺少参数"
            BUILD_VERSION="$2"
            shift 2
            ;;
        --binary)
            [[ $# -ge 2 ]] || die "--binary 缺少参数"
            BINARY="$2"
            shift 2
            ;;
        --arch)
            [[ $# -ge 2 ]] || die "--arch 缺少参数"
            ARCH="$2"
            ARCH_EXPLICIT=1
            shift 2
            ;;
        --output-dir)
            [[ $# -ge 2 ]] || die "--output-dir 缺少参数"
            OUTPUT_DIR="$2"
            shift 2
            ;;
        --bundle-id)
            [[ $# -ge 2 ]] || die "--bundle-id 缺少参数"
            BUNDLE_ID="$2"
            shift 2
            ;;
        --no-sign)
            SIGN=0
            shift
            ;;
        --no-dmg)
            MAKE_DMG=0
            shift
            ;;
        --notarize)
            NOTARIZE=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            die "未知参数：$1"
            ;;
    esac
done

[[ "$(uname -s)" == "Darwin" ]] || die "该脚本只能在 macOS 上执行"
command -v cargo >/dev/null 2>&1 || die "未找到 cargo"
command -v codesign >/dev/null 2>&1 || die "未找到 codesign"
command -v hdiutil >/dev/null 2>&1 || die "未找到 hdiutil"

if [[ -z "$VERSION" ]]; then
    VERSION="$(awk -F'"' '/^version = / { print $2; exit }' "$ROOT/Cargo.toml")"
fi
VERSION="${VERSION#v}"
[[ -n "$VERSION" ]] || VERSION="0.0.0"

MARKETING_VERSION="$(printf '%s' "$VERSION" | sed -E 's/^([0-9]+(\.[0-9]+)*).*/\1/')"
if [[ ! "$MARKETING_VERSION" =~ ^[0-9]+(\.[0-9]+)*$ ]]; then
    MARKETING_VERSION="0.0.0"
fi

if [[ -z "$BUILD_VERSION" ]]; then
    BUILD_VERSION="$(git -C "$ROOT" rev-list --count HEAD 2>/dev/null || printf '1')"
fi
if [[ ! "$BUILD_VERSION" =~ ^[0-9]+(\.[0-9]+)*$ ]]; then
    BUILD_VERSION="1"
fi

case "$(uname -m)" in
    arm64) HOST_TRIPLE="aarch64-apple-darwin" ;;
    x86_64) HOST_TRIPLE="x86_64-apple-darwin" ;;
    *) die "不支持的构建机架构：$(uname -m)" ;;
esac

if [[ -z "$ARCH" ]]; then
    case "$(uname -m)" in
        arm64) ARCH="arm64" ;;
        x86_64) ARCH="x86_64" ;;
    esac
fi

case "$ARCH" in
    aarch64|arm64) ARCH="arm64" ;;
    amd64|x86_64) ARCH="x86_64" ;;
    universal) ;;
    *) die "不支持的 --arch：$ARCH（可选 arm64 / x86_64 / universal）" ;;
esac

ensure_target() {
    local triple="$1"
    [[ "$triple" == "$HOST_TRIPLE" ]] && return
    if command -v rustup >/dev/null 2>&1; then
        INSTALLED_TARGETS="$(rustup target list --installed)"
        if ! grep -qx "$triple" <<<"$INSTALLED_TARGETS"; then
            die "缺少 Rust target $triple；请先运行：rustup target add $triple"
        fi
    fi
}

build_for() {
    local arch="$1" triple out
    case "$arch" in
        arm64) triple="aarch64-apple-darwin" ;;
        x86_64) triple="x86_64-apple-darwin" ;;
        *) die "内部错误：未知构建架构 $arch" ;;
    esac

    ensure_target "$triple"
    if [[ "$triple" == "$HOST_TRIPLE" ]]; then
        (
            cd "$ROOT"
            MACOSX_DEPLOYMENT_TARGET="$MIN_MACOS" \
                cargo build --release --locked -p music-desktop
        )
        out="$ROOT/target/release/music-desktop"
    else
        (
            cd "$ROOT"
            MACOSX_DEPLOYMENT_TARGET="$MIN_MACOS" \
                cargo build --release --locked -p music-desktop --target "$triple"
        )
        out="$ROOT/target/$triple/release/music-desktop"
    fi

    [[ -x "$out" ]] || die "构建产物不存在：$out"
    printf '%s\n' "$out"
}

WORK="$(mktemp -d "${TMPDIR:-/tmp}/samewave-dmg.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

if [[ -n "$BINARY" ]]; then
    [[ -f "$BINARY" ]] || die "找不到 --binary 指定的文件：$BINARY"
    BINARY="$(cd "$(dirname "$BINARY")" && pwd)/$(basename "$BINARY")"
    cp "$BINARY" "$WORK/SameWave"
    if [[ "$ARCH_EXPLICIT" == 0 ]]; then
        BINARY_ARCHS="$(lipo -archs "$BINARY" 2>/dev/null || true)"
        case "$BINARY_ARCHS" in
            *arm64*x86_64*|*x86_64*arm64*) ARCH="universal" ;;
            *arm64*) ARCH="arm64" ;;
            *x86_64*) ARCH="x86_64" ;;
        esac
    fi
else
    case "$ARCH" in
        universal)
            ARM_BIN="$(build_for arm64)"
            X86_BIN="$(build_for x86_64)"
            lipo -create "$ARM_BIN" "$X86_BIN" -output "$WORK/SameWave"
            ;;
        arm64)
            cp "$(build_for arm64)" "$WORK/SameWave"
            ;;
        x86_64)
            cp "$(build_for x86_64)" "$WORK/SameWave"
            ;;
    esac
fi

if [[ "$ARCH" == "universal" ]]; then
    BINARY_ARCHS="$(lipo -archs "$WORK/SameWave" 2>/dev/null || true)"
    [[ "$BINARY_ARCHS" == *arm64* && "$BINARY_ARCHS" == *x86_64* ]] ||
        die "universal 产物缺少 arm64 或 x86_64：${BINARY_ARCHS:-未知}"
fi

mkdir -p "$OUTPUT_DIR"
APP="$OUTPUT_DIR/$APP_NAME.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

install -m 755 "$WORK/SameWave" "$APP/Contents/MacOS/$APP_NAME"
cp "$ROOT/assets/branding/samewave.icns" "$APP/Contents/Resources/$APP_NAME.icns"
cp "$ROOT/LICENSE" "$APP/Contents/Resources/LICENSE"
cp "$ROOT/README.md" "$APP/Contents/Resources/README.md"
cp "$HERE/Info.plist" "$APP/Contents/Info.plist"
printf 'APPL????' > "$APP/Contents/PkgInfo"

plutil -replace CFBundleIdentifier -string "$BUNDLE_ID" "$APP/Contents/Info.plist"
plutil -replace CFBundleShortVersionString -string "$MARKETING_VERSION" "$APP/Contents/Info.plist"
plutil -replace CFBundleVersion -string "$BUILD_VERSION" "$APP/Contents/Info.plist"
plutil -replace LSMinimumSystemVersion -string "$MIN_MACOS" "$APP/Contents/Info.plist"
plutil -lint "$APP/Contents/Info.plist" >/dev/null

if [[ "$SIGN" == 1 ]]; then
    if [[ -n "${APPLE_SIGNING_IDENTITY:-}" ]]; then
        codesign --force --options runtime --timestamp \
            --sign "$APPLE_SIGNING_IDENTITY" "$APP"
    else
        codesign --force --sign - "$APP"
        printf '提示：未提供 APPLE_SIGNING_IDENTITY，已使用 ad-hoc 签名；分发后 Gatekeeper 仍会拦截。\n'
    fi
    codesign --verify --deep --strict --verbose=2 "$APP"
else
    printf '提示：已跳过 codesign。\n'
fi

printf '应用包：%s\n' "$APP"
printf '架构：%s\n' "$(lipo -archs "$APP/Contents/MacOS/$APP_NAME" 2>/dev/null || file "$APP/Contents/MacOS/$APP_NAME")"

if [[ "$MAKE_DMG" == 1 ]]; then
    DMG="$OUTPUT_DIR/${APP_NAME}-${VERSION}-macos-${ARCH}.dmg"
    rm -f "$DMG" "$DMG.sha256"

    BACKGROUND="$HERE/dmg-background.png"
    if [[ ! -f "$BACKGROUND" ]]; then
        python3 "$HERE/make-background.py"
    fi

    if python3 -c 'import dmgbuild' >/dev/null 2>&1; then
        python3 -m dmgbuild \
            -s "$HERE/dmg-settings.py" \
            -D "app=$APP" \
            -D "background=$BACKGROUND" \
            --detach-retries 10 \
            "$APP_NAME" "$DMG"
    else
        printf '提示：未安装 dmgbuild，回退到无布局 DMG；建议 python3 -m pip install dmgbuild。\n'
        VOL="$WORK/volume"
        mkdir -p "$VOL"
        cp -R "$APP" "$VOL/"
        ln -s /Applications "$VOL/Applications"
        hdiutil create -volname "$APP_NAME" -srcfolder "$VOL" -ov -format UDZO "$DMG"
    fi

    hdiutil verify "$DMG" >/dev/null

    if [[ "$SIGN" == 1 && -n "${APPLE_SIGNING_IDENTITY:-}" ]]; then
        codesign --force --sign "$APPLE_SIGNING_IDENTITY" "$DMG"
    fi

    if [[ "$NOTARIZE" == 1 ]]; then
        [[ "$SIGN" == 1 && -n "${APPLE_SIGNING_IDENTITY:-}" ]] ||
            die "--notarize 需要 APPLE_SIGNING_IDENTITY，且不能与 --no-sign 同用"

        if [[ -n "${APPLE_KEYCHAIN_PROFILE:-}" ]]; then
            xcrun notarytool submit "$DMG" --keychain-profile "$APPLE_KEYCHAIN_PROFILE" --wait
        else
            : "${APPLE_ID:?--notarize 需要 APPLE_ID 或 APPLE_KEYCHAIN_PROFILE}"
            : "${APPLE_TEAM_ID:?--notarize 需要 APPLE_TEAM_ID}"
            : "${APPLE_APP_PASSWORD:?--notarize 需要 APPLE_APP_PASSWORD}"
            xcrun notarytool submit "$DMG" \
                --apple-id "$APPLE_ID" \
                --team-id "$APPLE_TEAM_ID" \
                --password "$APPLE_APP_PASSWORD" \
                --wait
        fi
        xcrun stapler staple "$DMG"
        xcrun stapler validate "$DMG"
    fi

    (
        cd "$OUTPUT_DIR"
        shasum -a 256 "$(basename "$DMG")"
    ) > "$DMG.sha256"

    printf 'DMG：%s\n' "$DMG"
    printf '校验：%s\n' "$DMG.sha256"
fi

printf '\n完成。安装：双击 DMG，把 SameWave.app 拖入 Applications。\n'
