#!/bin/sh
# Builds "Void.app" (a normal macOS app) in dist/.
# Usage: ./bundle.sh              -> builds target/release/void-rift with cargo
#        BIN=path/to/binary ./bundle.sh -> uses an existing binary (e.g. universal)
set -e
cd "$(dirname "$0")"

VERSION=$(awk '
  /^\[package\]/ { in_package = 1; next }
  /^\[/          { in_package = 0 }
  in_package && /^version[[:space:]]*=/ { split($0, parts, "\""); print parts[2]; exit }
' Cargo.toml)
if [ -z "$VERSION" ]; then
  echo "No se pudo leer la versión de Cargo.toml" >&2
  exit 1
fi

if [ -z "${BIN:-}" ]; then
  cargo build --release
  BIN="target/release/void-rift"
fi
if [ ! -f "$BIN" ]; then
  echo "No se encontró el binario: $BIN" >&2
  exit 1
fi

APP="dist/Void.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/void-rift"
cp assets/Void.icns "$APP/Contents/Resources/Void.icns"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Void</string>
  <key>CFBundleDisplayName</key><string>Void</string>
  <key>CFBundleIdentifier</key><string>app.void-rift.Void</string>
  <key>CFBundleExecutable</key><string>void-rift</string>
  <key>CFBundleIconFile</key><string>Void</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSServices</key>
  <array>
    <dict>
      <key>NSMenuItem</key>
      <dict><key>default</key><string>Nueva pestaña de Void en la carpeta</string></dict>
      <key>NSMessage</key><string>openTab</string>
      <key>NSRequiredContext</key>
      <dict><key>NSTextContent</key><string>FilePath</string></dict>
      <key>NSSendTypes</key>
      <array><string>NSFilenamesPboardType</string><string>public.plain-text</string></array>
    </dict>
  </array>
</dict>
</plist>
PLIST
# Firma estable con el certificado "Void Code Signing" del llavero: así macOS
# reconoce cada versión como la misma app (Homebrew no avisa que cambió el
# firmante y el permiso del llavero se conserva). Sin certificado, ad-hoc.
SIGN_ID="${VOID_SIGN_ID:-Void Code Signing}"
if security find-certificate -c "$SIGN_ID" >/dev/null 2>&1; then
  codesign --force --sign "$SIGN_ID" "$APP" >/dev/null 2>&1 || { echo "Falló la firma con $SIGN_ID" >&2; exit 1; }
else
  codesign --force --sign - "$APP" >/dev/null 2>&1 || true
fi
echo "Built $APP"
