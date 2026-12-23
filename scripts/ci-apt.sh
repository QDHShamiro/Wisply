#!/usr/bin/env bash
# ci-apt.sh <packages>: installs Linux packages. A mirror that hangs costs a few minutes, not the whole job.
set -u
for _ in 1 2 3; do
  sudo timeout 240 apt-get update -qq &&
    sudo timeout 420 apt-get install -y -qq --no-install-recommends "$@" && exit 0
  sudo dpkg --configure -a
done
echo "::error::the Linux packages did not install in three tries"
exit 1
