{ lib
, rustPlatform
, pkg-config
, makeWrapper
, alsa-lib
, wayland
, libxkbcommon
, libGL
, vulkan-loader
, libx11
, libxcursor
, libxi
, libxrandr
}:

rustPlatform.buildRustPackage {
  pname = "navely";
  version = "0.1.0";

  src = lib.cleanSource ../.;
  cargoLock.lockFile = ../Cargo.lock;

  nativeBuildInputs = [ pkg-config makeWrapper ];
  buildInputs = [
    alsa-lib
    wayland
    libxkbcommon
    libx11
    libxcursor
    libxi
    libxrandr
  ];

  # winit, wgpu and x11-dl load these libraries at run time, so they must be
  # on the library path of the wrapped binary.
  postFixup = ''
    wrapProgram $out/bin/navely \
      --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath [
        wayland
        libxkbcommon
        libx11
        libxcursor
        libxi
        libxrandr
        libGL
        vulkan-loader
      ]}
  '';

  meta = with lib; {
    description = "Navely — a Navidrome media player (egui + wgpu)";
    homepage = "https://github.com/999avelyzzzz/Navely";
    license = licenses.mit;
    mainProgram = "navely";
    platforms = platforms.linux;
  };
}
