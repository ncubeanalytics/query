#!/bin/bash

set -eEuo pipefail

pkg_version () {
  cargo metadata --no-deps -q | jq -r '.packages[]  | select(.name == "query_api").version'
}

image_name () {
  echo "ncube-query"
}
