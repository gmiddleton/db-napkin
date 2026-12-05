#!/usr/bin/env bash
# Build a signed apt repository holding DB Napkin's .deb, ready to serve as
# static files (GitHub Actions publishes it to GitHub Pages).
#
#   ./scripts/build-apt-repo.sh <package.deb> <output-dir>
#
# Signs with the secret key in the gpg keyring: APT_SIGNING_KEY_ID if set,
# otherwise the only one there. The key must have no passphrase.
#
# Layout of <output-dir>:
#   db-napkin.sources                apt source with the key built in (users download this)
#   db-napkin.asc                    the public key on its own
#   dists/stable/{Release,InRelease,Release.gpg}
#   dists/stable/main/binary-<arch>/Packages{,.gz}
#   pool/main/d/db-napkin/db-napkin_<version>_<arch>.deb
set -euo pipefail

fail() { echo "build-apt-repo: $*" >&2; exit 1; }

[ $# -eq 2 ] || fail "usage: $0 <package.deb> <output-dir>"
deb=$1
out=$2
url=${APT_REPO_URL:-https://gmiddleton.github.io/db-napkin/apt}

[ -f "$deb" ] || fail "$deb not found"
for tool in dpkg-deb dpkg-scanpackages gpg gzip sha256sum; do
  command -v "$tool" >/dev/null || fail "$tool is missing (it's in the dpkg-dev and gnupg packages)"
done

key=${APT_SIGNING_KEY_ID:-}
if [ -z "$key" ]; then
  keys=$(gpg --batch --list-secret-keys --with-colons | awk -F: '$1 == "fpr" { print $10; exit }')
  [ -n "$keys" ] || fail "no secret key in the gpg keyring to sign with"
  key=$keys
fi

package=$(dpkg-deb -f "$deb" Package)
version=$(dpkg-deb -f "$deb" Version)
arch=$(dpkg-deb -f "$deb" Architecture)
suite=stable
component=main

rm -rf "$out"
pool="pool/$component/${package:0:1}/$package"
mkdir -p "$out/$pool" "$out/dists/$suite/$component/binary-$arch"
cp "$deb" "$out/$pool/${package}_${version}_${arch}.deb"

cd "$out"
index="dists/$suite/$component/binary-$arch/Packages"
dpkg-scanpackages --multiversion pool /dev/null > "$index" 2>/dev/null
gzip -9nk "$index"

release="dists/$suite/Release"
{
  echo "Origin: DB Napkin"
  echo "Label: DB Napkin"
  echo "Suite: $suite"
  echo "Codename: $suite"
  echo "Date: $(LC_ALL=C date -Ru)"
  echo "Architectures: $arch"
  echo "Components: $component"
  echo "Description: DB Napkin, a scratchpad for sketching database tables"
  echo "SHA256:"
  for file in "$index" "$index.gz"; do
    name=${file#dists/$suite/}
    printf ' %s %s %s\n' "$(sha256sum "$file" | cut -d' ' -f1)" "$(stat -c %s "$file")" "$name"
  done
} > "$release"

gpg --batch --yes --local-user "$key" --clearsign --output "dists/$suite/InRelease" "$release"
gpg --batch --yes --local-user "$key" --armor --detach-sign --output "dists/$suite/Release.gpg" "$release"

gpg --batch --armor --export "$key" > db-napkin.asc
[ -s db-napkin.asc ] || fail "couldn't export the public key $key"

# A deb822 source with the key inside it, so installing is one download.
# In a multi-line field, each line is indented and a blank line is " .".
{
  echo "Types: deb"
  echo "URIs: $url"
  echo "Suites: $suite"
  echo "Components: $component"
  echo "Architectures: $arch"
  echo "Signed-By:"
  sed -e 's/^$/./' -e 's/^/ /' db-napkin.asc
} > db-napkin.sources

echo "Built the apt repository for $package $version ($arch) in $out, signed with $key"
