{
  description = "the \"Activate Windows\" watermark as an overlay on Wayland and macOS";

  inputs.ci.url = "github:tetra-fox/ci";

  outputs = {
    self,
    ci,
  }: let
    eachSystem = ci.lib.eachSystem ci.lib.systems;

    cargoToml = builtins.fromTOML (builtins.readFile ./Cargo.toml);

    nativeDeps = pkgs: [pkgs.pkg-config];
    # macos looks fonts up through core text, which its sdk brings
    deps = pkgs: [pkgs.freetype] ++ pkgs.lib.optional pkgs.stdenv.hostPlatform.isLinux pkgs.fontconfig;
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
          license = pkgs.lib.licenses.gpl3Plus;
          mainProgram = "activated";
          platforms = pkgs.lib.platforms.linux ++ pkgs.lib.platforms.darwin;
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
