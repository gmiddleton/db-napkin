# The apt repository

DB Napkin's apt repository lives at <https://gmiddleton.github.io/db-napkin/apt>, on GitHub Pages. After each release, the `apt-repo` job in `.github/workflows/build.yml` downloads that release's `db-napkin_amd64.deb`, builds a signed repository from it with `scripts/build-apt-repo.sh` and publishes it. The repository only holds the latest version.

Users add it by downloading `db-napkin.sources` (see the README). That file includes the public key, and apt then checks every update against it.

## One-time setup

1. **Make a signing key**, on your own computer (not on a shared or cloud machine). It needs no passphrase, because CI signs with it unattended:

   ```bash
   export GNUPGHOME=$(mktemp -d)
   gpg --batch --passphrase '' --quick-gen-key "DB Napkin apt repository <5668523+gmiddleton@users.noreply.github.com>" ed25519 sign never
   gpg --armor --export-secret-keys > db-napkin-apt-private.asc
   ```

2. **Store it as a secret.** On GitHub, open the repository's **Settings → Secrets and variables → Actions → New repository secret**, name it `APT_SIGNING_KEY`, and paste in the whole of `db-napkin-apt-private.asc`.

3. **Keep a copy somewhere safe**, such as a password manager, then delete the file and the temporary keyring:

   ```bash
   rm -rf db-napkin-apt-private.asc "$GNUPGHOME"; unset GNUPGHOME
   ```

   If the key is lost, users have to download `db-napkin.sources` again. If it leaks, someone could sign packages that users' apt would accept, so replace it at once (see below).

4. **Turn on Pages.** Open **Settings → Pages** and, under **Build and deployment → Source**, choose **GitHub Actions**.

5. **Publish.** Release a new version, or run the **Build** workflow on `main` from the Actions tab (**Run workflow**). The `apt-repo` job publishes the latest release.

Until the secret is set, the `apt-repo` job skips publishing and leaves a warning on the run. Releases are not affected.

## Replacing the key

The key never expires, so it only needs replacing if it leaks. Make a new one (step 1), update the `APT_SIGNING_KEY` secret and publish again. Each user's `db-napkin.sources` holds its own copy of the old key, so until they download the file again, `apt update` shows them a signature error for this repository. Say so in the release notes and the README.

## Testing locally

On Debian or Ubuntu, with `dpkg-dev` and `gnupg`:

```bash
export GNUPGHOME=$(mktemp -d)
gpg --batch --passphrase '' --quick-gen-key "Test <test@example.invalid>" ed25519 sign never
./scripts/build-deb.sh
APT_REPO_URL=http://127.0.0.1:8000 ./scripts/build-apt-repo.sh dist/db-napkin_*.deb /tmp/apt-test
(cd /tmp/apt-test && python3 -m http.server 8000)
```

In another terminal:

```bash
sudo cp /tmp/apt-test/db-napkin.sources /etc/apt/sources.list.d/
sudo apt update && apt policy db-napkin
```
