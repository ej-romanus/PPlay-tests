#!/bin/sh
# Gets what is needed to build PPlay for Windows on Linux and to try it there: the compiler, Wine and a screen for it.
set -e
apt-get install -y wine xvfb mesa-vulkan-drivers libgl1-mesa-dri x11-apps imagemagick >/dev/null
rustup target add x86_64-pc-windows-gnullvm x86_64-pc-windows-msvc
[ -d /opt/llvm-mingw ] || { mkdir -p /opt/llvm-mingw; curl -sL https://github.com/mstorsjo/llvm-mingw/releases/download/20261215/llvm-mingw-20261215-ucrt-ubuntu-22.04-x86_64.tar.xz | tar xJ -C /opt/llvm-mingw --strip-components=1; }
