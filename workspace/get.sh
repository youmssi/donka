#!/usr/bin/env bash
# Every Donka repository in one folder, in one command (DNK-108).
#
#   gh api -H 'Accept: application/vnd.github.raw' 'repos/youmssi/donka/contents/workspace/get.sh?ref=develop' | bash
#   bash get.sh [folder] [--branch <branch>] [--with-forks]
#
# Studio's repository (donka) is private: sign in first with the GitHub CLI (`gh auth login`),
# with an account that can read it; the script then clones through it. It clones what is
# missing and brings up to date what is there (a fast-forward of a clean checkout; a checkout
# with local changes is only fetched). A repository that cannot be cloned is skipped with a
# message; without donka, the script stops.
# Then: cd <folder> && ./donka-local
set -euo pipefail

OWNER="youmssi"
# The products, then the forks of the engine and of the editor Studio builds with (--with-forks).
REPOS=(donka donka-runtime donka-cli fieldkit donka-docs donka-scorecard)
FORKS=(zen jdm-editor)

folder="donka-workspace"
branch="develop"
with_forks=false
while [ $# -gt 0 ]; do
  case "$1" in
    --branch) branch="${2:?--branch needs a branch}"; shift 2 ;;
    --with-forks) with_forks=true; shift ;;
    -h|--help) sed -n '2,13p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    -*) echo "get.sh: unknown option $1" >&2; exit 2 ;;
    *) folder="$1"; shift ;;
  esac
done

case "${LANG:-}${LC_ALL:-}" in fr*|*fr_*) fr=true ;; *) fr=false ;; esac
say() { if $fr; then echo "$2"; else echo "$1"; fi; }

command -v git >/dev/null || { say "Git is needed: https://git-scm.com" "Git est nécessaire : https://git-scm.com" >&2; exit 1; }
use_gh=false
if command -v gh >/dev/null && gh auth status >/dev/null 2>&1; then use_gh=true; fi

mkdir -p "$folder"
cd "$folder"
root="$(pwd)"

clone() {
  local repo="$1" ref="$2"
  if [ -d "$repo/.git" ]; then
    if [ -z "$(git -C "$repo" status --porcelain)" ]; then
      if git -C "$repo" fetch -q origin && git -C "$repo" merge -q --ff-only "@{upstream}" 2>/dev/null; then
        say "  up to date  $repo" "  à jour      $repo"
      else
        say "  fetched     $repo (not fast-forward: merge it yourself)" "  récupéré    $repo (pas en avance rapide : fusionne-le toi-même)"
      fi
    else
      git -C "$repo" fetch -q origin
      say "  fetched     $repo (it has local changes)" "  récupéré    $repo (il a des modifications locales)"
    fi
    return 0
  fi
  local ok=false
  if $use_gh; then
    gh repo clone "$OWNER/$repo" "$repo" -- -q --branch "$ref" >/dev/null 2>&1 \
      || gh repo clone "$OWNER/$repo" "$repo" -- -q >/dev/null 2>&1 && ok=true
  else
    GIT_TERMINAL_PROMPT=0 git clone -q --branch "$ref" "https://github.com/$OWNER/$repo.git" "$repo" 2>/dev/null \
      || GIT_TERMINAL_PROMPT=0 git clone -q "https://github.com/$OWNER/$repo.git" "$repo" 2>/dev/null && ok=true
  fi
  if $ok && [ -d "$repo/.git" ]; then
    say "  cloned      $repo" "  cloné       $repo"
  else
    rm -rf "$repo"
    say "  skipped     $repo (no access: sign in with \`gh auth login\` and run this again)" \
        "  ignoré      $repo (pas d'accès : connecte-toi avec \`gh auth login\` puis relance)"
  fi
}

say "Donka workspace in $root" "Espace Donka dans $root"
for repo in "${REPOS[@]}"; do clone "$repo" "$branch"; done
if $with_forks; then for repo in "${FORKS[@]}"; do clone "$repo" main; done; fi

[ -d donka/.git ] || {
  say "Studio's repository (donka) is needed and private: sign in with \`gh auth login\`, with an account that can read it, and run this again." \
    "Le dépôt de Studio (donka) est nécessaire et privé : connecte-toi avec \`gh auth login\`, avec un compte qui peut le lire, puis relance." >&2
  exit 1
}
ln -sf donka/workspace/donka-local donka-local
echo
say "Next:  cd $folder && ./donka-local" "Ensuite :  cd $folder && ./donka-local"
