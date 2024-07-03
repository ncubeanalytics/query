#!/bin/bash

set -eEuo pipefail

if [[ "${TRACE:-0}" == "1" ]]; then
    set -x
fi

cd "$(dirname "$0")"/..

source scripts/helpers.sh

VERSION="${1:-$(pkg_version)}"

echo "Tagging ${VERSION}"
git tag -a "v${VERSION}" -m "ncube query ${VERSION}"
git push --tags

echo "Building ${VERSION}"
git stash
./scripts/build.sh $VERSION
git stash pop
echo "Pushing ${VERSION}"
./scripts/push.sh $VERSION
