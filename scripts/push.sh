#!/bin/bash

set -eEuo pipefail

if [[ "${TRACE-0}" == "1" ]]; then
    set -x
fi

cd "$(dirname "$0")"/..

source scripts/helpers.sh

VERSION="${1:-$(pkg_version)}"
IMAGE=$(image_name)

export DOCKER_BUILDKIT=1

REGISTRY_PATH="ghcr.io/ncubeanalytics"
FULL_IMAGE="${REGISTRY_PATH}/${IMAGE}:${VERSION}"

echo "## Pushing image ${FULL_IMAGE}"
docker tag $IMAGE:$VERSION "$FULL_IMAGE"
docker push "$FULL_IMAGE"
