# rust-glass fork — upstream pin

- **Upstream:** https://github.com/MasterKPG/rust-glass (MIT OR Apache-2.0)
- **Pinned revision:** `92ca11a5902f4804cac4dda4d287b0f44c18914d` (tag `v0.4.0`)
- **Fork delta:** `../rust-glass-fork.patch` (generated with
  `git diff` inside this directory; applies cleanly onto the pinned
  revision, verified 2026-12-16). Keep the delta < 500 changed lines
  (plan §8 / F8); current: ~106 changed lines.

This directory is vendored as plain files (its own `.git` is
`.gitignore`d, so the outer repo is self-contained). To re-sync the
patch against the working tree:

```sh
cd rust-glass && git add -A . ':(exclude)UPSTREAM.md' && \
  git diff --cached > ../rust-glass-fork.patch && git reset -q
```

To audit: `git apply --check ../rust-glass-fork.patch` on a pristine
`git clone -b v0.4.0` of upstream.
