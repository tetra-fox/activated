{
  description = "the \"Activate Windows\" watermark as a Wayland overlay";

  inputs.ci.url = "github:tetra-fox/ci";

  outputs = {
    self,
    ci,
  }: let
    eachSystem = ci.lib.eachSystem ["x86_64-linux" "aarch64-linux"];

    cargoToml = builtins.fromTOML (builtins.readFile ./Cargo.toml);

    nativeDeps = pkgs: [pkgs.pkg-config];
    deps = pkgs: [pkgs.freetype pkgs.fontconfig];
  in {
    packages = eachSystem (pkgs: {
      default = pkgs.rustPlatform.buildRustPackage {
        pname = cargoToml.package.name;
        inherit (cargoToml.package) version;
        src = self;
        cargoLock.lockFile = ./Cargo.lock;
        nativeBuildInputs = nativeDeps pkgs;
        buildInputs = deps pkgs;
        meta = {
          inherit (cargoToml.package) description;
          license = pkgs.lib.licenses.agpl3Plus;
          mainProgram = "activated";
          platforms = pkgs.lib.platforms.linux;
        };
      };
    });

    devShells = eachSystem (pkgs: {
      default = pkgs.mkShell {
        packages =
          [
            (ci.lib.toolchain pkgs ./rust-toolchain.toml)
            pkgs.just
          ]
          ++ nativeDeps pkgs;
        buildInputs = deps pkgs;
      };
    });

    homeManagerModules.default = import ./nix/home-manager.nix {inherit self;};

    formatter = ci.formatter;
  };
}
