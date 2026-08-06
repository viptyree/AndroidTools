#!/bin/bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
CONFIGURATION="${1:-release}"
APP_NAME="AndroidTools"
DIST_DIR="$ROOT_DIR/dist"
APP_BUNDLE="$DIST_DIR/$APP_NAME.app"
CONTENTS_DIR="$APP_BUNDLE/Contents"
MACOS_DIR="$CONTENTS_DIR/MacOS"
RESOURCES_DIR="$CONTENTS_DIR/Resources"

cd "$ROOT_DIR"

swift build -c "$CONFIGURATION" -j 1
BIN_DIR="$(swift build -c "$CONFIGURATION" --show-bin-path)"
HOST_BINARY="$BIN_DIR/$APP_NAME"
BINARY="$HOST_BINARY"
ICON="$ROOT_DIR/Support/AppIcon.icns"

if [[ ! -x "$HOST_BINARY" ]]; then
    echo "Built executable not found: $HOST_BINARY" >&2
    exit 1
fi

if [[ "$CONFIGURATION" == "release" ]]; then
    HOST_ARCH="$(uname -m)"
    SDK="$(xcrun --sdk macosx --show-sdk-path)"

    case "$HOST_ARCH" in
        x86_64)
            OTHER_ARCH="arm64"
            OTHER_TRIPLE="arm64-apple-macosx13.0"
            ;;
        arm64)
            OTHER_ARCH="x86_64"
            OTHER_TRIPLE="x86_64-apple-macosx13.0"
            ;;
        *)
            echo "Unsupported host architecture: $HOST_ARCH" >&2
            exit 1
            ;;
    esac

    OTHER_SCRATCH="$ROOT_DIR/.build-$OTHER_ARCH"
    swift build \
        -c release \
        --triple "$OTHER_TRIPLE" \
        --sdk "$SDK" \
        --scratch-path "$OTHER_SCRATCH" \
        -j 1
    OTHER_BIN_DIR="$(swift build \
        -c release \
        --triple "$OTHER_TRIPLE" \
        --sdk "$SDK" \
        --scratch-path "$OTHER_SCRATCH" \
        --show-bin-path)"
    OTHER_BINARY="$OTHER_BIN_DIR/$APP_NAME"

    if [[ ! -x "$OTHER_BINARY" ]]; then
        echo "Cross-compiled executable not found: $OTHER_BINARY" >&2
        exit 1
    fi

    UNIVERSAL_BINARY="$ROOT_DIR/.build/$APP_NAME-universal"
    lipo -create "$HOST_BINARY" "$OTHER_BINARY" -output "$UNIVERSAL_BINARY"
    BINARY="$UNIVERSAL_BINARY"
    lipo -info "$BINARY"
fi

if [[ ! -f "$ICON" ]]; then
    echo "App icon not found: $ICON" >&2
    echo "Run: swift scripts/generate-icon.swift && iconutil -c icns Support/AppIcon.iconset -o Support/AppIcon.icns" >&2
    exit 1
fi

rm -rf "$APP_BUNDLE"
mkdir -p "$MACOS_DIR" "$RESOURCES_DIR"
cp "$BINARY" "$MACOS_DIR/$APP_NAME"
cp "$ROOT_DIR/Support/Info.plist" "$CONTENTS_DIR/Info.plist"
cp "$ICON" "$RESOURCES_DIR/AppIcon.icns"

codesign --force --sign - "$APP_BUNDLE"
codesign --verify --deep --strict --verbose=2 "$APP_BUNDLE"

printf 'Built %s\n' "$APP_BUNDLE"
