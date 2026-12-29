#!/usr/bin/env bash
# Compile the shaders for OpenGL, Vulkan, Direct3D and Metal. Run it again after
# a change to one of them, and commit what it writes.
set -euo pipefail
cd "$(dirname "$0")/../assets/shaders"
qsb=${QSB:-$(command -v qsb || command -v qsb-qt6 || echo /usr/lib/qt6/bin/qsb)}
for shader in *.frag; do
    "$qsb" --glsl "100 es,120,150,300 es" --hlsl 50 --msl 12 -o "$shader.qsb" "$shader"
done
