#!/usr/bin/env bash
# Reicht die winget-Manifeste einer Version als Pull Request bei microsoft/winget-pkgs ein: legt
# bei Bedarf den Fork unter dem Konto des Tokens an, schreibt die Manifeste als einen Commit auf
# einen eigenen Branch des Forks und öffnet den Pull Request – für ein neues Paket genauso wie
# für eine neue Version. .github/workflows/publish.yml ruft es nach jedem Release auf; die
# Einrichtung steht in docs/plan/RELEASE.md, Abschnitt „winget“.
#
# Aufruf: packaging/winget/submit.sh VERSION ORDNER [--dry-run]
#
#   VERSION    Version ohne „v“, z. B. 1.0.0
#   ORDNER     die gefüllten Manifeste (packaging/fill-manifests.sh legt sie unter
#              OUT/winget/manifests/r/rellit/Franko/VERSION ab)
#   --dry-run  prüfen und zeigen, nichts anlegen
#
#   GH_TOKEN   klassisches Personal Access Token mit den Scopes public_repo und workflow
#              (Secret WINGET_TOKEN); der Pull Request kommt von dessen Konto.
#
# Braucht gh, python3 und base64 (auf den GitHub-Runnern vorhanden).

set -euo pipefail

version=${1:?Aufruf: submit.sh VERSION ORDNER [--dry-run]}
dir=${2:?Aufruf: submit.sh VERSION ORDNER [--dry-run]}
dry_run=false
[ "${3:-}" = --dry-run ] && dry_run=true

id=rellit.Franko
upstream=microsoft/winget-pkgs
target="manifests/r/rellit/Franko/$version"
branch="$id-$version"

shopt -s nullglob
files=("$dir"/*.yaml)
if [ ${#files[@]} -lt 3 ]; then
    echo "keine vollständigen Manifeste in $dir" >&2
    exit 2
fi
if grep -n '@[A-Z0-9_]*@' "${files[@]}"; then
    echo "Platzhalter übrig (siehe oben)" >&2
    exit 2
fi
for f in "${files[@]}"; do
    if ! grep -q "^PackageVersion: \"$version\"$" "$f"; then
        echo "$f gehört nicht zu Version $version" >&2
        exit 2
    fi
done

exists() { gh api "$1" --silent > /dev/null 2>&1; }

if exists "repos/$upstream/contents/$target"; then
    echo "winget hat $id $version schon."
    exit 0
fi
open=$(gh pr list --repo "$upstream" --state open --search "$id $version in:title" \
    --json url --jq '.[].url')
if [ -n "$open" ]; then
    echo "Es gibt schon einen offenen Pull Request: $open"
    exit 0
fi
# Titel wie in der Vorlage von winget-pkgs.
if exists "repos/$upstream/contents/manifests/r/rellit/Franko"; then
    title="Update: $id to $version"
else
    title="New package: $id version $version"
fi

body=$(mktemp)
trap 'rm -f "$body" "$body.json"' EXIT
release="https://github.com/rellit/franko/releases/tag/v$version"
cat > "$body" <<EOF
## 📖 Description

$title – [Franko](https://franko-mail.org/en/), a lean IMAP mail client (MIT). Installers: the
MSI files (x64, arm64) of the [GitHub release $version]($release); per-machine, silent with
\`msiexec /qn\`, upgrades over the fixed UpgradeCode.

Submitted by the release workflow of [rellit/franko](https://github.com/rellit/franko)
(\`packaging/winget/submit.sh\`); the manifests were checked against the 1.28 JSON schemas.

## ✅ Checklist

- [ ] Signed the [Contributor License Agreement](https://cla.opensource.microsoft.com)
- [ ] Linked to an issue (if applicable)

## 📦 Manifest Checklist

- [x] Checked that there aren't other open [pull requests](https://github.com/microsoft/winget-pkgs/pulls) for the same manifest update/change
- [x] This PR only modifies one (1) manifest
- [ ] Validated manifest locally with \`winget validate --manifest <path>\` ([validation guide](https://github.com/microsoft/winget-pkgs/blob/master/doc/ValidationFailureGuide.md))
- [ ] Tested manifest locally with \`winget install --manifest <path>\`
- [x] Manifest conforms to the [1.28 schema](https://github.com/microsoft/winget-pkgs/tree/master/doc/manifest/schema/1.28.0)
EOF

if $dry_run; then
    echo "Probelauf – würde einreichen: $title"
    for f in "${files[@]}"; do echo "  $target/${f##*/}"; done
    cat "$body"
    exit 0
fi

owner=$(gh api user --jq .login)
fork="$owner/winget-pkgs"
if ! exists "repos/$fork"; then
    echo "Lege den Fork $fork an …"
    gh api --method POST "repos/$upstream/forks" -F default_branch_only=true --silent
    for _ in $(seq 1 30); do
        exists "repos/$fork" && break
        sleep 10
    done
fi

# Ein Commit auf dem neuesten Stand von winget-pkgs: Forks teilen die Objekte mit dem Original,
# der Fork muss dafür nicht aktuell sein.
base=$(gh api "repos/$upstream/git/ref/heads/master" --jq .object.sha)
base_tree=$(gh api "repos/$upstream/git/commits/$base" --jq .tree.sha)
python3 - "$base_tree" "$target" "${files[@]}" > "$body.json" <<'EOF'
import json, pathlib, sys
base_tree, target, *files = sys.argv[1:]
tree = [
    {"path": f"{target}/{pathlib.Path(f).name}", "mode": "100644", "type": "blob",
     "content": pathlib.Path(f).read_text(encoding="utf-8")}
    for f in files
]
print(json.dumps({"base_tree": base_tree, "tree": tree}))
EOF
tree=$(gh api --method POST "repos/$fork/git/trees" --input "$body.json" --jq .sha)
commit=$(gh api --method POST "repos/$fork/git/commits" -f message="$title" -f tree="$tree" \
    -f "parents[]=$base" --jq .sha)
if exists "repos/$fork/git/ref/heads/$branch"; then
    gh api --method PATCH "repos/$fork/git/refs/heads/$branch" -f sha="$commit" -F force=true --silent
else
    gh api --method POST "repos/$fork/git/refs" -f ref="refs/heads/$branch" -f sha="$commit" --silent
fi

gh pr create --repo "$upstream" --base master --head "$owner:$branch" \
    --title "$title" --body-file "$body"
