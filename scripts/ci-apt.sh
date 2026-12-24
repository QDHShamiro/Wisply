#!/usr/bin/env bash
# ci-apt.sh <packages>: installs Linux packages. A mirror that hangs costs a few minutes, not the whole job.
set -u
for try in 1 2 3; do
  # apt stays with a mirror that sends a few bytes a second. After one try the packages come from Ubuntu itself.
  [ "$try" = 2 ] && sudo find /etc/apt -type f \( -name '*.txt' -o -name '*.list' -o -name '*.sources' \) \
    -exec sed -i 's|http://azure\.archive\.ubuntu\.com|http://archive.ubuntu.com|' {} +
  sudo timeout 180 apt-get update -qq -o Acquire::http::Timeout=30 &&
    sudo timeout 300 apt-get install -y -qq --no-install-recommends -o Acquire::http::Timeout=30 "$@" && exit 0
  sudo dpkg --configure -a
done
echo "::error::the Linux packages did not install in three tries"
exit 1
