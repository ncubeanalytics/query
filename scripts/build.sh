#!/bin/bash

set -eEuo pipefail

if [[ "${TRACE:-0}" == "1" ]]; then
    set -x
fi

cd "$(dirname "$0")"/..

source scripts/helpers.sh

VERSION="${1:-$(pkg_version)}"
IMAGE=$(image_name)

export DOCKER_BUILDKIT=1
echo "## Building image ${IMAGE}:${VERSION}"
docker build -t $IMAGE:latest .
docker tag $IMAGE:latest $IMAGE:$VERSION
