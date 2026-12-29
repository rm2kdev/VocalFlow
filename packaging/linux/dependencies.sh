#!/usr/bin/env bash
# Build dependencies for Ubuntu 24.04
set -euo pipefail
sudo apt-get update
sudo apt-get install -y build-essential pkg-config cmake clang libclang-dev \
  libasound2-dev libgtk-3-dev libayatana-appindicator3-dev libxdo-dev \
  libatspi2.0-dev libfontconfig1-dev libxkbcommon-x11-dev libwayland-dev \
  libx11-xcb-dev libxrandr-dev libxcb-shape0-dev libxcb-xfixes0-dev \
  libvulkan-dev libssl-dev libdbus-1-dev
