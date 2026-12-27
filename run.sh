#!/bin/sh
# run.sh <job> <rounds> [each]
cd "$(dirname "$0")" && [ speed -nt speed.mm ] || xcrun clang++ -std=gnu++17 -O2 -fobjc-arc speed.mm -o speed -framework Foundation -framework Metal || exit 1
./speed "$@"
