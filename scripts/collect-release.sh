#!/usr/bin/env bash
# Copies the packages into one folder under plain names and writes SHA256SUMS.
#
# Usage: bash scripts/collect-release.sh PACKAGES_DIR OUT_DIR
#
# PACKAGES_DIR is target/release/bundle, or the downloaded packages of a CI run. OUT_DIR must not
# exist yet. Publishing the files is a separate step that a person does.
set -euo pipefail

if [ "$#" -ne 2 ]; then
    echo "usage: bash scripts/collect-release.sh PACKAGES_DIR OUT_DIR" >&2
    exit 2
fi
packages=$1
out=$2
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
version=$(sed -n 's/^version = "\([^"]*\)"$/\1/p' "$root/Cargo.toml" | head -n 1)

mkdir "$out"
found=0
while IFS= read -r -d '' file; do
    case "$file" in
        *.deb) name="linux-x64.deb" ;;
        *.rpm) name="linux-x64.rpm" ;;
        *) name="windows-x64-setup.exe" ;;
    esac
    case "$(basename "$file")" in
        *"$version"*) ;;
        *) echo "error: $file is not version $version" >&2; exit 1 ;;
    esac
    target="$out/sample-library-index-$version-$name"
    [ ! -e "$target" ] || { echo "error: two packages for $name" >&2; exit 1; }
    cp "$file" "$target"
    found=$((found + 1))
done < <(find "$packages" -type f \( -name '*.deb' -o -name '*.rpm' -o -name '*-setup.exe' \) -print0)
[ "$found" -gt 0 ] || { echo "error: no packages in $packages" >&2; exit 1; }
(cd "$out" && sha256sum -- * > SHA256SUMS && cat SHA256SUMS)
