#!/bin/sh
# Builds Omoio's AppImage, .deb and .rpm in a container of Ubuntu 22.04.
#
#   packaging/linux/build.sh [source folder] [out folder]
#
# The source is this tree unless one is named; the packages go to <out>
# (<source>/out). Cargo's registry and build output are kept in <out>/cache,
# so a second build is quicker. DOCKER says how to call docker ("sudo docker"),
# JOBS how many crates are built at once (1, as the release build needs much
# memory), and MEMORY and CPUS the container's limits (5g and up to 3 CPUs).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
source=$(cd "${1:-$here/../..}" && pwd)
mkdir -p "${2:-$source/out}"
out=$(cd "${2:-$source/out}" && pwd)
docker=${DOCKER:-docker}
available=$(nproc)
cpus=${CPUS:-$((available < 3 ? available : 3))}

resource=$source/src-tauri/resources/emulators/cemu-2.6-4-linux-x64.tar.zst
if [ ! -f "$resource" ] || [ ! -f "$resource.sha256" ]; then
    echo "Put cemu-2.6-4-linux-x64.tar.zst and its .sha256 in $(dirname "$resource") first." >&2
    echo "See packaging/cemu for how to build it." >&2
    exit 1
fi
(cd "$(dirname "$resource")" && sha256sum -c "$(basename "$resource").sha256")

$docker build -t omoio-build "$source/packaging/linux"

# A copy of the sources, so the build leaves nothing in the tree.
work=$out/cache
rm -rf "$work/source"
mkdir -p "$work/source" "$work/cargo" "$work/home" "$work/target"
tar -C "$source" --exclude=./node_modules --exclude=./dist --exclude=./out --exclude=./src-tauri/target \
    --exclude=./src-tauri/gen --exclude=./.git -cf - . | tar -C "$work/source" -xf -
# The static and C libraries are only for phones, and cost much time and memory
# to link. Cargo can't leave them out per system, so the copy does.
sed -i 's/^crate-type = .*/crate-type = ["rlib"]/' "$work/source/src-tauri/Cargo.toml"

if $docker --version 2>/dev/null | grep -qi podman; then
    set -- --security-opt label=disable
    [ "$(id -u)" -ne 0 ] && set -- --userns=keep-id "$@"
else
    set -- --user "$(id -u):$(id -g)"
fi

$docker run --rm --memory="${MEMORY:-5g}" --cpus="$cpus" "$@" \
    -v "$work:/work" -w /work/source \
    -e HOME=/work/home -e CARGO_HOME=/work/cargo -e CARGO_TARGET_DIR=/work/target \
    -e CARGO_BUILD_JOBS="${JOBS:-1}" -e APPIMAGE_EXTRACT_AND_RUN=1 \
    omoio-build sh -euc '
        rm -rf /work/target/release/bundle
        npm ci --no-audit --no-fund
        npx tauri icon Images/Icon/omoio-icon-1024.png
        npx tauri build --bundles deb,rpm,appimage
        # Bundled Ubuntu 22.04 libwayland-* clashes with host Mesa/EGL on
        # newer distros (e.g. Fedora 45: EGL_BAD_PARAMETER in WebKitWebProcess).
        appdir=/work/target/release/bundle/appimage/Omoio.AppDir
        appimage=$(ls /work/target/release/bundle/appimage/*.AppImage)
        rm -f "$appdir"/usr/lib/libwayland-*.so*
        chmod a+rX "$appdir/AppRun.wrapped"
        OUTPUT="$appimage" /work/home/.cache/tauri/linuxdeploy-plugin-appimage.AppImage --appdir "$appdir"
    '

cp "$work"/target/release/bundle/deb/*.deb "$work"/target/release/bundle/rpm/*.rpm \
    "$work"/target/release/bundle/appimage/*.AppImage "$out"/
(cd "$out" && sha256sum ./*.deb ./*.rpm ./*.AppImage > SHA256SUMS && cat SHA256SUMS)
