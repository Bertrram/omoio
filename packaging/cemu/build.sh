#!/usr/bin/env bash
# Builds Omoio's Cemu for Linux and packs it as cemu-2.6-4-linux-x64.tar.zst.
#
#   ./build.sh WORKDIR
#
# WORKDIR gets the source, the build tree and out/ with the archive. Docker does
# the work, in ubuntu:22.04. JOBS, MEMORY, CPUS and DOCKER can be set.
set -euo pipefail

TAG=v2.6-4
COMMIT=6e2cc9c8a5cf1f355d52e42641876b4efcfba22f
REPOSITORY=https://github.com/Bertrram/Cemu
NAME=Cemu_2.6-4
ARCHIVE=cemu-2.6-4-linux-x64.tar.zst

# Libraries every desktop distro has with GTK 3, a sound server and a graphics
# driver. Anything else the program needs goes in lib/ beside it.
SYSTEM_LIBRARIES='^(ld-linux.*|lib(c|m|dl|rt|pthread|resolv|util)\.so.*|lib(stdc\+\+|gcc_s|atomic)\.so.*'
SYSTEM_LIBRARIES+='|libX[A-Za-z0-9]*\.so.*|libX11-xcb\.so.*|libxcb.*|libxkbcommon.*'
SYSTEM_LIBRARIES+='|lib(gtk-3|gdk-3|gdk_pixbuf-2\.0|glib-2\.0|gobject-2\.0|gio-2\.0|gmodule-2\.0|gthread-2\.0)\.so.*'
SYSTEM_LIBRARIES+='|lib(pango|pangocairo|pangoft2)-1\.0\.so.*|libcairo(-gobject)?\.so.*|libharfbuzz\.so.*|libatk.*|libatspi\.so.*'
SYSTEM_LIBRARIES+='|lib(fontconfig|freetype|fribidi|epoxy|expat|png16|z|bz2|lzma|zstd|ffi|pcre2-8|uuid)\.so.*'
SYSTEM_LIBRARIES+='|lib(GL|GLX|EGL|GLdispatch|vulkan|drm|gbm)\.so.*|libwayland-.*'
SYSTEM_LIBRARIES+='|lib(pulse|udev|systemd|dbus-1)\.so.*)$'

build_inside_the_container() {
    local jobs=${JOBS:-3}
    export HOME=/work/home VCPKG_MAX_CONCURRENCY=$jobs
    mkdir -p "$HOME" /work/out
    local source=/work/source

    if [ ! -d "$source/.git" ]; then
        git clone --depth 1 --branch "$TAG" "$REPOSITORY" "$source"
    fi
    cd "$source"
    if [ "$(git rev-parse HEAD)" != "$COMMIT" ]; then
        echo "$source is not at $TAG ($COMMIT)" >&2
        exit 1
    fi
    git submodule update --init --recursive --depth 1 \
        dependencies/ZArchive dependencies/cubeb dependencies/Vulkan-Headers dependencies/imgui
    # vcpkg needs its history to find the baseline and the pinned versions.
    git submodule update --init dependencies/vcpkg

    # The clone is this script's own, so it is put back before patching.
    git checkout -q -- src
    git apply /recipe/patches/*.patch

    cmake -S . -B build -G Ninja \
        -DCMAKE_BUILD_TYPE=release \
        -DCMAKE_C_COMPILER=/usr/bin/clang-15 \
        -DCMAKE_CXX_COMPILER=/usr/bin/clang++-15 \
        -DEMULATOR_VERSION_MAJOR=2 -DEMULATOR_VERSION_MINOR=6 \
        -DVCPKG_OVERLAY_TRIPLETS=/recipe/triplets \
        "-DVCPKG_INSTALL_OPTIONS=--clean-buildtrees-after-build;--clean-packages-after-build"
    cmake --build build -j "$jobs"

    package "$source"
}

package() {
    local source=$1 stage=/work/stage
    local folder=$stage/$NAME
    rm -rf "$stage"
    mkdir -p "$folder/lib" "$folder/licences"
    cp "$source/bin/Cemu_release" "$folder/Cemu"
    cp -r "$source/bin/gameProfiles" "$source/bin/resources" "$folder/"
    cp "$source/LICENSE.txt" "$folder/LICENSE.txt"
    cp -r /recipe/patches "$folder/patches"
    {
        echo "Cemu 2.6, built for Omoio. Mozilla Public License 2.0, see LICENSE.txt."
        echo
        echo "Source: $REPOSITORY/tree/$TAG (commit $COMMIT, branch omoio-portal-ipc)"
        echo
        echo "Changed for Linux by these patches, which are in the patches folder:"
        for patch in /recipe/patches/*.patch; do echo "  $(basename "$patch")"; done
        echo
        echo "The libraries in lib/ are Ubuntu 22.04's, unchanged; see licences/."
    } > "$folder/SOURCE.txt"
    strip --strip-all "$folder/Cemu"

    local queue=("$folder/Cemu") needed path package
    declare -A seen=()
    while [ ${#queue[@]} -gt 0 ]; do
        local file=${queue[0]}
        queue=("${queue[@]:1}")
        for needed in $(patchelf --print-needed "$file"); do
            [[ $needed =~ $SYSTEM_LIBRARIES ]] && continue
            [ -n "${seen[$needed]:-}" ] && continue
            seen[$needed]=1
            # Both pipelines read to the end: one cut short fails under pipefail.
            path=$(ldconfig -p | awk -v name="$needed" '$1 == name && /x86-64/ && !found++ { print $NF }')
            [ -n "$path" ] || { echo "cannot find $needed" >&2; exit 1; }
            cp -L "$path" "$folder/lib/$needed"
            chmod 644 "$folder/lib/$needed"
            queue+=("$folder/lib/$needed")
            # dpkg knows the file under /lib or /usr/lib, not always the one ldconfig names.
            package=$(dpkg -S "*/$(basename "$(readlink -f "$path")")" 2>/dev/null | cut -d: -f1 | sed -n 1p) || package=
            [ -z "$package" ] || cp "/usr/share/doc/$package/copyright" "$folder/licences/$package.txt"
        done
    done

    local library
    for library in "$folder"/lib/*; do
        [ -e "$library" ] || continue
        patchelf --set-rpath '$ORIGIN' "$library"
    done
    patchelf --set-rpath '$ORIGIN/lib' "$folder/Cemu"

    tar --sort=name --owner=0 --group=0 --numeric-owner -C "$stage" -cf - "$NAME" \
        | zstd -19 -T0 -q -f -o "/work/out/$ARCHIVE"
    chmod 644 "/work/out/$ARCHIVE" # zstd keeps what it reads from a pipe private
    (cd /work/out && sha256sum "$ARCHIVE" > "$ARCHIVE.sha256")
    echo "built /work/out/$ARCHIVE"
}

if [ "${1:-}" = "--inside" ]; then
    build_inside_the_container
    exit
fi

[ $# -eq 1 ] || { echo "usage: $0 WORKDIR" >&2; exit 2; }
recipe=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$1"
work=$(cd "$1" && pwd)
read -r -a docker <<< "${DOCKER:-docker}"
available=$(nproc)
cpus=${CPUS:-$((available < 3 ? available : 3))}
"${docker[@]}" build -t omoio-cemu-build "$recipe"
"${docker[@]}" run --rm --name omoio-cemu-build \
    --memory="${MEMORY:-4g}" --cpus="$cpus" --user "$(id -u):$(id -g)" \
    -e JOBS="${JOBS:-3}" -v "$recipe:/recipe:ro" -v "$work:/work" \
    omoio-cemu-build /recipe/build.sh --inside
