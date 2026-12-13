# CLAUDE.md

@AGENTS.md

## Branch rule (top priority)

Every commit goes **straight to `the-culling-branch`** and is pushed with
`git push origin the-culling-branch`. Do not commit to `main`, create other
branches (not even `claude/...` branches of cloud sessions) or open pull
requests unless the user asks for it explicitly. `git pull --ff-only` before
each push; never `--force`.
