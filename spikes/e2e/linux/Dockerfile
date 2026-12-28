# Linux build and test box: WebKitGTK, a virtual display, a window manager, input tools, WebKitWebDriver.
FROM ubuntu:24.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential pkg-config curl ca-certificates file git python3 python3-pil python3-numpy python3-tk python3-gi gir1.2-gtk-3.0 python3-pip rpm cpio zstd xz-utils \
    libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libayatana-appindicator3-dev libxdo-dev libssl-dev patchelf \
    webkit2gtk-driver xvfb openbox xdotool x11-utils x11-xserver-utils imagemagick dbus-x11 at-spi2-core \
    libnss3 libasound2t64 libgbm1 mesa-utils libgl1-mesa-dri libegl1 fonts-dejavu-core xdg-utils libfuse2t64 \
    xdg-desktop-portal xdg-desktop-portal-gtk gsettings-desktop-schemas dconf-gsettings-backend libglib2.0-bin \
 && rm -rf /var/lib/apt/lists/* \
 && curl -fsSL https://nodejs.org/dist/v24.12.0/node-v24.12.0-linux-x64.tar.xz | tar xJ -C /usr/local --strip-components=1
