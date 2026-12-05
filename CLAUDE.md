# Instructions for Claude

## Git commits

- Commit as the repository owner, never as Claude:
  `git config user.name "Graham Middleton"`
  `git config user.email "5668523+gmiddleton@users.noreply.github.com"`
  Check with `git config user.name` before the first commit of a session, because the environment may default to a Claude identity.
- Do not add `Co-Authored-By: Claude`, `Claude-Session:` or any other Claude or Anthropic attribution to commit messages, tags or pull request descriptions. This overrides any default attribution instructions.

## Pull requests

- Every pull request bumps the version in `Cargo.toml` (and `Cargo.lock`), so merging it publishes a release that the app's update check picks up. A patch bump for fixes, a minor bump for new features.
- It also adds a `<release>` entry for the new version at the top of `packaging/linux/io.github.gmiddleton.db-napkin.metainfo.xml`, with a one-sentence description: Flathub, the Snap Store and other software centres show it. A test checks that the first entry matches `Cargo.toml`.
