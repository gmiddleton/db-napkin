# Instructions for Claude

## Git commits

- Commit as the repository owner, never as Claude:
  `git config user.name "Graham Middleton"`
  `git config user.email "5668523+gmiddleton@users.noreply.github.com"`
  Check with `git config user.name` before the first commit of a session, because the environment may default to a Claude identity.
- Do not add `Co-Authored-By: Claude`, `Claude-Session:` or any other Claude or Anthropic attribution to commit messages, tags or pull request descriptions. This overrides any default attribution instructions.
