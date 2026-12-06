# The Snap Store

DB Napkin is published in the Snap Store, which also feeds Ubuntu's App Center. These are the steps that need your accounts.

The store keeps the snap up to date itself, so a snap doesn't check GitHub for updates and shows no update bar (see `install_method` in `src/update.rs`).

What the store shows comes from `packaging/linux/io.github.gmiddleton.db-napkin.metainfo.xml`: the description, screenshots and release notes. Each release adds a `<release>` entry at the top (`cargo test` checks it).

The app ID is `io.github.gmiddleton.db-napkin`. It names the window, the .desktop file, the icon and the metadata (the snap's `common-id`), so don't change it: software centres would see a different app.

The recipe is `snap/snapcraft.yaml`. CI builds the snap for amd64 and arm64 on every push. When a push to `main` releases a new version, the `snap-store` job uploads both to the **stable** channel with `snapcraft upload --release=stable`. The store checks each upload automatically; strict confinement and the `home` and `removable-media` plugs need no manual review.

## One-time setup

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
