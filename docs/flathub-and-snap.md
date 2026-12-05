# Flathub and the Snap Store

DB Napkin is ready to publish on Flathub (Flatpak) and the Snap Store, which also feeds Ubuntu's App Center. These are the steps that need your accounts.

Both builds run from source. Both stores keep the app up to date themselves, so a Flatpak or snap copy doesn't check GitHub for updates and shows no update bar (see `install_method` in `src/update.rs`).

What the stores show comes from `packaging/linux/io.github.gmiddleton.DBNapkin.metainfo.xml`: the description, screenshots and release notes. Each release adds a `<release>` entry at the top (`cargo test` checks it).

The app ID is `io.github.gmiddleton.DBNapkin`. It names the window, the .desktop file, the icon and the metadata, and Flathub can't change it after publishing.

## Snap Store (and Ubuntu's App Center)

The recipe is `snap/snapcraft.yaml`.

1. **Sign in** at <https://snapcraft.io> with an Ubuntu One account (create one if needed).
2. **Register the name:** **My snaps → Register a snap name**, and enter `db-napkin`.
3. **Connect GitHub:** open <https://snapcraft.io/db-napkin/builds>, sign in to GitHub there and pick `gmiddleton/db-napkin`. Every push to `main` is then built for amd64 and arm64 and released to the **edge** channel.
4. **Try it** from edge:

   ```bash
   sudo snap install db-napkin --edge
   ```

5. **Fill in the listing** at <https://snapcraft.io/db-napkin/listing>: category **Development**, screenshots (use the ones in `docs/screenshots/`), and the contact link. Then make it public.
6. **Release to stable:** on <https://snapcraft.io/db-napkin/releases>, promote the edge build to **stable**. It then shows up in the App Center's search (allow a few hours) and installs with `sudo snap install db-napkin`.

For each later release, promote the new edge build to stable. Strict confinement and the `home` and `removable-media` plugs are approved automatically; no manual review is needed.

To build it yourself, install `snapcraft` (`sudo snap install snapcraft --classic`) and run `snapcraft` in the repository. It builds in a container (LXD).

## Flathub

The manifest is `packaging/flatpak/io.github.gmiddleton.DBNapkin.yml`. Flathub keeps its own copy in a repository of its own, built from a release's git tag.

Before submitting, build and try it locally:

```bash
./scripts/build-flatpak.sh
flatpak run io.github.gmiddleton.DBNapkin
```

Then check it with Flathub's linter:

```bash
flatpak install -y flathub org.flatpak.Builder
flatpak run --command=flatpak-builder-lint org.flatpak.Builder manifest packaging/flatpak/io.github.gmiddleton.DBNapkin.yml
```

### Submitting

1. **Release first.** Flathub builds a tagged release, so the version you submit must be on GitHub's releases page.
2. **Fork** <https://github.com/flathub/flathub>, and make a branch from its **`new-pr`** branch (not `master`).
3. **Add two files** at the top of the branch:
   - `io.github.gmiddleton.DBNapkin.yml`: a copy of the manifest, with the `type: dir` source replaced by the release (the commented-out lines show how):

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

4. **Open a pull request** against `new-pr`, titled `Add io.github.gmiddleton.DBNapkin`, and work through its checklist. Comment `bot, build` to have Flathub build it. Reviewers may ask for changes. They check the [requirements](https://docs.flathub.org/docs/for-app-authors/requirements) and [quality guidelines](https://docs.flathub.org/docs/for-app-authors/metainfo-guidelines/quality-guidelines).
5. **After it's merged**, Flathub creates <https://github.com/flathub/io.github.gmiddleton.DBNapkin> and invites you to it. Accept the invitation within a week.
6. **Verify the app:** sign in to <https://flathub.org> with GitHub, then use the developer portal to verify `io.github.gmiddleton`. The app then shows a verified tick.

### Each release afterwards

Open a pull request on `flathub/io.github.gmiddleton.DBNapkin` that changes `tag` and `commit` to the new release and replaces `cargo-sources.json` (regenerate it if `Cargo.lock` changed). Flathub builds the pull request for you to test, and publishes it when you merge.

The permissions (`finish-args`) are only a window, the GPU and the clipboard. Files go through the desktop's file dialog, and there's no network access because the update check is off in a Flatpak. If a later feature needs more, Flathub reviewers will ask why.
