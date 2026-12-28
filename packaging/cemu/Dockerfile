# Build environment for Omoio's Cemu on Linux. The packages are the ones the
# fork's BUILD.md and .github/workflows/build.yml name, plus what a bare
# ubuntu:22.04 lacks and GitHub's runner image already has.
FROM ubuntu:22.04

ENV DEBIAN_FRONTEND=noninteractive

RUN apt-get update -qq && apt-get install -y --no-install-recommends \
        clang-15 llvm-15 freeglut3-dev libgcrypt20-dev libglm-dev libgtk-3-dev \
        libpulse-dev libsecret-1-dev libsystemd-dev libudev-dev nasm ninja-build \
        libbluetooth-dev libusb-1.0-0-dev libtool autoconf automake autoconf-archive \
        build-essential pkg-config git curl ca-certificates zip unzip tar zstd \
        python3 patchelf file bison flex gettext perl \
        libwayland-dev libwayland-bin wayland-protocols libxkbcommon-dev libegl1-mesa-dev \
        libgl1-mesa-dev libglu1-mesa-dev libx11-dev libxext-dev libxrandr-dev libxi-dev \
        libxcursor-dev libxinerama-dev libxss-dev libxrender-dev libxfixes-dev libxtst-dev \
        libasound2-dev libibus-1.0-dev \
    && rm -rf /var/lib/apt/lists/*

# The workflow builds with CMake 3.29, newer than ubuntu:22.04's.
RUN curl -sSfL -o /tmp/cmake.tar.gz \
        https://github.com/Kitware/CMake/releases/download/v3.29.0/cmake-3.29.0-linux-x86_64.tar.gz \
    && echo "f06258f52c5649752dfb10c4c2e1d8167c760c8826f078c6f5c332fa9d976bf8  /tmp/cmake.tar.gz" | sha256sum -c - \
    && tar -xzf /tmp/cmake.tar.gz -C /opt && rm /tmp/cmake.tar.gz

ENV PATH=/opt/cmake-3.29.0-linux-x86_64/bin:$PATH
