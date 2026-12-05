# Flathub and the Snap Store

DB Napkin is ready to publish on Flathub (Flatpak) and the Snap Store, which also feeds Ubuntu's App Center. These are the steps that need your accounts.

Both builds run from source. Both stores keep the app up to date themselves, so a Flatpak or snap copy doesn't check GitHub for updates and shows no update bar (see `install_method` in `src/update.rs`).

What the stores show comes from `packaging/linux/io.github.gmiddleton.db-napkin.metainfo.xml`: the description, screenshots and release notes. Each release adds a `<release>` entry at the top (`cargo test` checks it).

The app ID is `io.github.gmiddleton.db-napkin`. It names the window, the .desktop file, the icon and the metadata, and Flathub can't change it after publishing. Flathub requires an `io.github.<user>.<repo>` ID to name the real repository (`github.com/gmiddleton/db-napkin`), which its linter checks.

## Snap Store (and Ubuntu's App Center)

The recipe is `snap/snapcraft.yaml`. CI builds the snap for amd64 and arm64 on every push. When a push to `main` releases a new version, the `snap-store` job uploads both to the **stable** channel with `snapcraft upload --release=stable`. The store checks each upload automatically; strict confinement and the `home` and `removable-media` plugs need no manual review.

### One-time setup

1. **Sign in** at <https://snapcraft.io> with an Ubuntu One account, and register the name `db-napkin` (**My snaps → Register a snap name**). Done.
2. **Make a store login for CI**, on a computer with snapcraft (`sudo snap install snapcraft --classic`). It can only upload and release `db-napkin`, and it expires after a year:

   ```bash
   snapcraft export-login --snaps=db-napkin --acls package_access,package_push,package_update,package_release --expires "$(date -d '+1 year' +%Y-%m-%d)" snapcraft-login.txt
   ```

   It asks for your Ubuntu One email and password, and a second factor if you have one.

3. **Store it as a secret:** on GitHub, **Settings → Secrets and variables → Actions → New repository secret**, named `SNAPCRAFT_STORE_CREDENTIALS`, with the whole contents of `snapcraft-login.txt`. Then delete the file.
4. **Publish:** release a new version, or run the **Build** workflow on `main` from the Actions tab. The `snap-store` job uploads any architecture whose current version isn't in the store yet.
5. **Fill in the listing** at <https://snapcraft.io/db-napkin/listing>: category **Development**, screenshots (use the ones in `docs/screenshots/`), and the contact link. The App Center finds it in search a few hours after the first stable release, and it installs with `sudo snap install db-napkin`.

Until the secret is set, the `snap-store` job only leaves a warning on the run. Releases are not affected.

Don't also connect the repository to the store's own build service (snapcraft.io/db-napkin/builds): it would build every push again and release it to edge.

When the login expires (a year from step 2), the job fails at the upload. Make a new one and replace the secret.

To build it yourself, install `snapcraft` and run `snapcraft pack` in the repository. It builds in a container (LXD).

## Flathub

The manifest is `packaging/flatpak/io.github.gmiddleton.db-napkin.yml`. Flathub keeps its own copy in a repository of its own, built from a release's git tag.

Before submitting, build and try it locally:

```bash
./scripts/build-flatpak.sh
flatpak run io.github.gmiddleton.db-napkin
```

Then check it with Flathub's linter:

```bash
flatpak install -y flathub org.flatpak.Builder
flatpak run --command=flatpak-builder-lint org.flatpak.Builder manifest packaging/flatpak/io.github.gmiddleton.db-napkin.yml
```

### Submitting

1. **Release first.** Flathub builds a tagged release, so the version you submit must be on GitHub's releases page.
2. **Fork** <https://github.com/flathub/flathub>, and make a branch from its **`new-pr`** branch (not `master`).
3. **Add two files** at the top of the branch:
   - `io.github.gmiddleton.db-napkin.yml`: a copy of the manifest, with the `type: dir` source replaced by the release (the commented-out lines show how):

     ```yaml
     - type: git
       url: https://github.com/gmiddleton/db-napkin.git
       tag: v2.11.0
       commit: <the full commit ID the tag points to>
     ```

   - `cargo-sources.json`, made from that release's `Cargo.lock`:

     ```bash
     python3 scripts/flatpak-cargo-sources.py Cargo.lock > cargo-sources.json
     ```

4. **Open a pull request** against `new-pr`, titled `Add io.github.gmiddleton.db-napkin`, and work through its checklist. Comment `bot, build` to have Flathub build it. Reviewers may ask for changes. They check the [requirements](https://docs.flathub.org/docs/for-app-authors/requirements) and [quality guidelines](https://docs.flathub.org/docs/for-app-authors/metainfo-guidelines/quality-guidelines).
5. **After it's merged**, Flathub creates <https://github.com/flathub/io.github.gmiddleton.db-napkin> and invites you to it. Accept the invitation within a week.
6. **Verify the app:** sign in to <https://flathub.org> with GitHub, then use the developer portal to verify `io.github.gmiddleton`. The app then shows a verified tick.

### Each release afterwards

Open a pull request on `flathub/io.github.gmiddleton.db-napkin` that changes `tag` and `commit` to the new release and replaces `cargo-sources.json` (regenerate it if `Cargo.lock` changed). Flathub builds the pull request for you to test, and publishes it when you merge.

The permissions (`finish-args`) are only a window, the GPU and the clipboard. Files go through the desktop's file dialog, and there's no network access because the update check is off in a Flatpak. If a later feature needs more, Flathub reviewers will ask why.
