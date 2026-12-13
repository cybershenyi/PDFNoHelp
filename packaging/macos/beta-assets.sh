#!/usr/bin/env bash
# Source after packaging/env.sh. No Git credentials or runtime downloads.
set -euo pipefail
fetch_checked() {
    local file="$1" url="$2" hash="$3"
    mkdir -p "$(dirname "$file")"
    if [[ ! -f "$file" ]]; then
        curl --fail --location --retry 2 --max-time 120 "$url" -o "$file.part"
        [[ "$(sha256 "$file.part")" = "$hash" ]] || { echo "Hash mismatch: $file" >&2; return 1; }
        mv "$file.part" "$file"
    fi
    [[ "$(sha256 "$file")" = "$hash" ]] || { echo "Hash mismatch: $file" >&2; return 1; }
}
export CRAFT_I18N_DIR="${CRAFT_I18N_DIR:-$ROOT/../_deps/craft-i18n}"
export CRAFT_FONTS_DIR="${CRAFT_FONTS_DIR:-$ROOT/../craft-fonts}"
export CRAFT_I18N_REQUIRED=1 CRAFT_FONTS_REQUIRED=1
locale_dir="$CRAFT_I18N_DIR/locales/zh-hans"
catalog="https://raw.githubusercontent.com/storytold/craft-i18n/$(cat "$ROOT/craft-i18n.rev")/locales/zh-hans"
fetch_checked "$locale_dir/common.tsv" "$catalog/common.tsv" 7d64ba52dd3c68b9fe9c854a5930d132d1a8557dd54ba67ef7c2480df82218bc
fetch_checked "$locale_dir/pdfcraft.tsv" "$catalog/pdfcraft.tsv" c60eacaef7ae8972845800bc8d1cf002a28cf3260eeed20b4159b86b73bb7aa7
fonts="$CRAFT_FONTS_DIR/fonts"
base="https://raw.githubusercontent.com/storytold/craft-fonts/b076417b5880bd4154bd22f00695b1d28c6bea83/fonts"
fetch_checked "$fonts/simplified-chinese-manifest.txt" "$base/simplified-chinese-manifest.txt" 5e42723fe7148934bff0ddf28191e59cc41b021cf82c21803a5477031a24b7c1
fetch_checked "$fonts/lxgw-wenkai-lite/LXGWWenKaiLite-Regular.ttf" "$base/lxgw-wenkai-lite/LXGWWenKaiLite-Regular.ttf" f799a538a3355877e597a0ae04050e897932c9ae7689eb9227c2953c5dd549ea
fetch_checked "$fonts/lxgw-wenkai-lite/OFL.txt" "$base/lxgw-wenkai-lite/OFL.txt" 0333a85fe077b6849f8e417acc44e8bd879442ceb681e271acf93e2d57fd4e2e
fetch_checked "$fonts/manifest.txt" "$base/manifest.txt" e825709cd46ff7abe213c141e981c0c11e098195a134951e95dada85eaea778a
while IFS='|' read -r family style file scripts license notice hash source; do
    [[ -n "$family" && "$family" != "#"* && -n "$hash" ]] || continue
    file="${file// /}"; notice="${notice// /}"; hash="${hash// /}"
    fetch_checked "$CRAFT_FONTS_DIR/$file" "${base%/fonts}/$file" "$hash"
    if [[ ! -s "$CRAFT_FONTS_DIR/$notice" ]]; then
        curl -fsSL --retry 3 --max-time 120 "${base%/fonts}/$notice" -o "$CRAFT_FONTS_DIR/$notice.part"
        mv "$CRAFT_FONTS_DIR/$notice.part" "$CRAFT_FONTS_DIR/$notice"
    fi
done < "$fonts/manifest.txt"

# Keep a verified cache outside the DMG staging tree for repeat builds.
stage_beta_models() {
    local dest="$1" cache="$ROOT/assets/models" name hash
    mkdir -p "$dest"
    fetch_checked "$cache/CC-BY-SA.txt" https://creativecommons.org/licenses/by-sa/4.0/legalcode.txt 28a9529c7d0bb4dc51f4bf5c116a3d16ef247a052f7591466768ddf563fd1cf5
    for name in text-detection.onnx text-recognition.onnx; do
        hash=$(awk -v name="\"$name\"" '$1=="file" {selected=($3==name)} selected && $1=="sha256" {gsub(/"/,"",$3);print $3; exit}' "$ROOT/ATTRIBUTION.toml")
        fetch_checked "$cache/$name" "https://ocrs-models.s3-accelerate.amazonaws.com/$name" "$hash"
        cp "$cache/$name" "$dest/$name"
        cp "$cache/CC-BY-SA.txt" "$dest/$name.LICENCE.txt"
    done
    cat >"$dest/ATTRIBUTION.txt" <<'CREDIT'
Unmodified text-detection.onnx and text-recognition.onnx by Robert Knight
(ocrs-models, trained on HierText), CC BY-SA 4.0.
https://huggingface.co/robertknight/ocrs
https://creativecommons.org/licenses/by-sa/4.0/
See the adjacent LICENCE files and Resources/ATTRIBUTION.md.
CREDIT
}
