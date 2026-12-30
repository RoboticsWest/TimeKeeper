{
  description = "TimeKeeper: check-ins and attendance for Robotics West";

  inputs = {
    infra.url = "github:RoboticsWest/infra";
    rw-brand = {
      url = "github:RoboticsWest/rw-brand/v1.0.0";
      flake = false;
    };
  };

  outputs =
    {
      self,
      infra,
      rw-brand,
    }:
    let
      pkgs = infra.inputs.nixpkgs.legacyPackages.x86_64-linux;
      brand = infra.lib.rwBrand rw-brand;
      wasm-bindgen = pkgs.buildWasmBindgenCli rec {
        src = pkgs.fetchCrate {
          pname = "wasm-bindgen-cli";
          version = "0.2.131";
          hash = "sha256-Yd6yWYGO9K0GapVloCYjBDmGPNhjQ4GjwfguNRld5pI=";
        };
        cargoDeps = pkgs.rustPlatform.fetchCargoVendor {
          inherit src;
          inherit (src) pname version;
          hash = "sha256-Loul5MW8UXz7aZ9CMRUAqIhjeqxedHDc4tMFcZFhZME=";
        };
      };
      dx = pkgs.dioxus-cli.overrideAttrs (
        final: _: {
          version = "0.7.10";
          src = pkgs.fetchCrate {
            pname = "dioxus-cli";
            inherit (final) version;
            hash = "sha256-kPzo5zRSVs46SjiDRKpKxca8kPcWUgqc/LMKQsk0sC8=";
          };
          cargoDeps = pkgs.rustPlatform.fetchCargoVendor {
            inherit (final) src;
            hash = "sha256-cvBVIkIqBjXFifYNpL2DqZpQcBaX/59Xw0ZJKUvUcIs=";
          };
          doCheck = false;
          postInstall = "";
        }
      );
    in
    {
      packages.x86_64-linux.default = infra.lib.rustPackage self {
        pname = "timekeeper";
        nativeBuildInputs = [
          dx
          wasm-bindgen
          pkgs.binaryen
          pkgs.tailwindcss_4
          pkgs.makeWrapper
        ];
        preBuild = ''
          export HOME=$TMPDIR NO_DOWNLOADS=1
          cp -r ${brand}/v1 client/brand
          chmod -R u+w client/brand
          dx build --release --platform web -p client
        '';
        postInstall = ''
          mkdir -p $out/share/timekeeper
          cp -r target/dx/client/release/web/public $out/share/timekeeper/web
          wrapProgram $out/bin/timekeeper --set-default TIMEKEEPER_WEB_DIR $out/share/timekeeper/web
        '';
        meta.mainProgram = "timekeeper";
      };
    };
}
