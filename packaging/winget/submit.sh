#!/usr/bin/env bash
# Reicht die winget-Manifeste einer Version als Pull Request bei microsoft/winget-pkgs ein: legt
# bei Bedarf den Fork unter dem Konto des Tokens an, schreibt die Manifeste als einen Commit auf
# einen eigenen Branch des Forks und öffnet den Pull Request – für ein neues Paket genauso wie
# für eine neue Version. Ein offener Pull Request für dieselbe Version wird aktualisiert statt
# neu geöffnet; offene Pull Requests für ältere Versionen schließt es danach mit Verweis auf den
# neuen (sonst stapeln sich je Release weitere, solange winget keinen übernommen hat). Gibt es
# schon einen für eine neuere Version, reicht es nichts ein. .github/workflows/publish.yml ruft
# es nach jedem Release auf; die Einrichtung steht in docs/plan/RELEASE.md, Abschnitt „winget“.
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
owner=$(gh api user --jq .login)
fork="$owner/winget-pkgs"

# Eigene offene Pull Requests für das Paket, je Zeile „Nummer Version“ (aus dem Branch-Namen).
prs=$(gh pr list --repo "$upstream" --state open --author "$owner" --search "$id in:title" \
    --limit 100 --json number,headRefName \
    --jq ".[] | select(.headRefName | startswith(\"$id-\")) | \"\(.number) \(.headRefName | ltrimstr(\"$id-\"))\"")
current=""
older=()
while read -r number v; do
    [ -n "$number" ] || continue
    if [ "$v" = "$version" ]; then
        current=$number
    elif [ "$(printf '%s\n%s\n' "$v" "$version" | sort -V | tail -n1)" = "$v" ]; then
        echo "Es gibt schon einen offenen Pull Request für die neuere Version $v: #$number"
        exit 0
    else
        older+=("$number $v")
    fi
done <<< "$prs"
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

- [x] Signed the [Contributor License Agreement](https://cla.opensource.microsoft.com)
- [ ] Linked to an issue (if applicable)

## 📦 Manifest Checklist

- [x] Checked that there aren't other open [pull requests](https://github.com/microsoft/winget-pkgs/pulls) for the same manifest update/change
- [x] This PR only modifies one (1) manifest
- [ ] Validated manifest locally with \`winget validate --manifest <path>\` ([validation guide](https://github.com/microsoft/winget-pkgs/blob/master/doc/ValidationFailureGuide.md))
- [ ] Tested manifest locally with \`winget install --manifest <path>\`
- [x] Manifest conforms to the [1.28 schema](https://github.com/microsoft/winget-pkgs/tree/master/doc/manifest/schema/1.28.0)
EOF

if $dry_run; then
    if [ -n "$current" ]; then
        echo "Probelauf – würde Pull Request #$current aktualisieren: $title"
    else
        echo "Probelauf – würde einreichen: $title"
    fi
    for f in "${files[@]}"; do echo "  $target/${f##*/}"; done
    for entry in "${older[@]}"; do echo "würde #${entry% *} (Version ${entry#* }) schließen"; done
    cat "$body"
    exit 0
fi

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

if [ -n "$current" ]; then
    # Der neue Commit steht schon im Pull Request; der Titel folgt, falls winget das Paket
    # inzwischen hat („Update“ statt „New package“).
    gh pr edit "$current" --repo "$upstream" --title "$title" > /dev/null
    number=$current
    echo "Pull Request #$number aktualisiert: https://github.com/$upstream/pull/$number"
else
    url=$(gh pr create --repo "$upstream" --base master --head "$owner:$branch" \
        --title "$title" --body-file "$body")
    echo "$url"
    number=${url##*/}
fi

for entry in "${older[@]}"; do
    n=${entry% *}
    v=${entry#* }
    echo "Schließe #$n (Version $v) …"
    gh pr close "$n" --repo "$upstream" --comment "Superseded by #$number (version $version)."
    gh api --method DELETE "repos/$fork/git/refs/heads/$id-$v" --silent \
        || echo "Branch $id-$v im Fork nicht gelöscht" >&2
done
