%global debug_package %{nil}

Name:           zarinotes
Version:        %{zarinotes_version}
Release:        1%{?dist}
Summary:        Offline Markdown writer
License:        GPL-3.0-or-later
URL:            https://github.com/ZariTen/ZariNotes
BuildArch:      x86_64
Requires:       fontconfig, freetype, libglvnd-glx, libglvnd-egl, vulkan-loader
Requires:       libwayland-client, libxkbcommon, libxkbcommon-x11
Requires:       libX11, libXcursor, libXrandr, libXi, libXinerama, libxcb, libXext
Recommends:     xdg-desktop-portal, wl-clipboard, xclip

%description
Edit Markdown notes stored in a local folder.

%install
mkdir -p "%{buildroot}"
cp -a "%{zarinotes_root}/." "%{buildroot}/"

%files
%license %{_licensedir}/%{name}/LICENSE
%{_bindir}/zarinotes
%{_datadir}/applications/zarinotes.desktop
%{_datadir}/icons/hicolor/scalable/apps/zarinotes.svg