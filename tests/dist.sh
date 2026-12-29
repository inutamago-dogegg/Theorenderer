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
    line = " ".join(str(p[k]) for k in ("name", "version", "license", "repository"))
    if p["license"] == "MPL-2.0":
        # 同じ版のソースの入手先も案内する。
        line += " https://crates.io/api/v1/crates/{name}/{version}/download".format(**p)
    index.append(line)
    found = False
    for f in pathlib.Path(p["manifest_path"]).parent.iterdir():
        if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT", "UNLICENSE")):
            shutil.copyfile(f, out / "-".join((p["name"], p["version"], f.name)))
            found = True
            if p["name"] == "ahash" and f.name == "LICENSE-APACHE":
                apache = f
    if not found:
        bare.append(p)
mit = """MIT License

Copyright (c) {}

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
"""
# 許諾文を同梱しない部品には、同じApache-2.0の文か、作者名を入れたMITの文を付ける。
for p in bare:
    name = p["name"] + "-" + p["version"]
    if p["license"] == "MPL-2.0":
        shutil.copyfile("tests/licenses/MPL-2.0.txt", out / (name + "-MPL-2.0.txt"))
    elif "Apache-2.0" in (p["license"] or "") and apache:
        shutil.copyfile(apache, out / (name + "-Apache-2.0.txt"))
    elif "MIT" in (p["license"] or ""):
        holder = ", ".join(p["authors"]) or p["repository"] or p["name"]
        (out / (name + "-MIT.txt")).write_text(mit.format(holder), encoding="utf-8")
    else:
        sys.exit("許諾文なし: " + name + " " + str(p["license"]))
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
    # 手書きの式を変換する道具。条件の違う libdxil.so は入れない。
    dxc="$stage/$name/dxc"
    mkdir -p "$dxc/bin" "$dxc/lib" "$stage/$name/licenses/DirectXShaderCompiler"
    cp target/dxc/bin/dxc "$dxc/bin/"
    cp target/dxc/lib/libdxcompiler.so "$dxc/lib/"
    cp target/dxc/LICENSE-LLVM.txt "$stage/$name/licenses/DirectXShaderCompiler/"
    cp tests/licenses/DXC-ThirdPartyNotices.txt "$stage/$name/licenses/DirectXShaderCompiler/ThirdPartyNotices.txt"
    echo 'RWTexture2D<float4> o:register(u0);[numthreads(1,1,1)]void main(uint3 p:SV_DispatchThreadID){o[p.xy]=1;}' >"$stage/sample.hlsl"
    "$dxc/bin/dxc" -spirv -T cs_6_0 -WX "$stage/sample.hlsl" -Fo "$stage/sample.spv"
    test -s "$stage/sample.spv"
    tar -C "$stage" -czf "target/$name.tar.gz" "$name"
    ;;
*)
    echo "Windowsではnode tests/dist.mjsを使います" >&2
    exit 1
    ;;
esac
ls -l target/Theorenderer-"$version"-*
