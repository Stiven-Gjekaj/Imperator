#!/bin/zsh
# commit.sh "message" files...   commits only these files
cd /Users/stiven/Documents/Works/Coding/Imperator; m="$1"; shift
for i in 1 2 3 4 5; do [[ -e .git/index.lock ]] && sleep 1; done
git add -- "$@" && git commit -qm "$m" -- "$@" && git log --oneline -1
