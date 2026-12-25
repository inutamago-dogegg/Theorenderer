#!/usr/bin/env bash
# Mac・Linuxの配布版をtarget/に作る。Windowsはdist.mjs。先にcargo build -p theorenderer --release --lockedを済ませる。
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' crates/app/Cargo.toml | head -1)
target=$(rustc -vV | sed -n 's/^host: //p')
exe=target/release/theorenderer
if grep -q THEORENDERER_REPLAY "$exe"; then
    echo "試験用の機能が入っています" >&2
    exit 1
fi
stage=$(mktemp -d "$PWD/target/package-XXXXXX")
trap 'rm -rf "$stage"' EXIT

licenses() {
    mkdir -p "$1"
    cargo metadata --format-version 1 --locked --filter-platform "$target" | python3 -c '
import json, pathlib, shutil, sys
out = pathlib.Path(sys.argv[1])
index, apache, bare = [], None, []
for p in json.load(sys.stdin)["packages"]:
    if not p["source"]:
        continue
    index.append(" ".join(str(p[k]) for k in ("name", "version", "license", "repository")))
    found = False
    for f in pathlib.Path(p["manifest_path"]).parent.iterdir():
        if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT", "UNLICENSE")):
            shutil.copyfile(f, out / "-".join((p["name"], p["version"], f.name)))
            found = True
            if p["name"] == "ahash" and f.name == "LICENSE-APACHE":
                apache = f
    if not found:
        bare.append(p)
# 許諾文を同梱しない部品には、同じApache-2.0の文を付ける。
for p in bare:
    name = p["name"] + "-" + p["version"]
    if "Apache-2.0" in (p["license"] or "") and apache:
        shutil.copyfile(apache, out / (name + "-Apache-2.0.txt"))
    else:
        print("許諾文なし:", name, p["license"], file=sys.stderr)
(out / "index.txt").write_text("\n".join(sorted(index)) + "\n", encoding="utf-8")
' "$1"
}

case "$(uname -s)" in
Darwin)
    app="$stage/disk/Theorenderer.app/Contents"
    mkdir -p "$app/MacOS" "$app/Resources"
    cp "$exe" "$app/MacOS/"
    licenses "$app/Resources/licenses"
    cat >"$app/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Theorenderer</string>
<key>CFBundleIdentifier</key><string>jp.theorenderer.desktop</string>
<key>CFBundleExecutable</key><string>theorenderer</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>CFBundleDevelopmentRegion</key><string>ja</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
    # 証明書のない仮の署名。Appleシリコンでは署名がないと起動できない。
    codesign --force --sign - "$stage/disk/Theorenderer.app"
    codesign --verify --strict "$stage/disk/Theorenderer.app"
    ln -s /Applications "$stage/disk/Applications"
    hdiutil create -quiet -ov -volname Theorenderer -srcfolder "$stage/disk" -format UDZO \
        "target/Theorenderer-$version-mac-$(uname -m | sed s/aarch64/arm64/).dmg"
    ;;
Linux)
    name="Theorenderer-$version-linux-$(uname -m)"
    mkdir "$stage/$name"
    cp "$exe" "$stage/$name/"
    licenses "$stage/$name/licenses"
    tar -C "$stage" -czf "target/$name.tar.gz" "$name"
    ;;
*)
    echo "Windowsではnode tests/dist.mjsを使います" >&2
    exit 1
    ;;
esac
ls -l target/Theorenderer-"$version"-*
