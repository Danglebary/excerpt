{
  description = "excerpt: its development shell, a shell for profiling, and its binary as a package.";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    { nixpkgs, rust-overlay, ... }:
    let
      systems = [
        "aarch64-darwin"
        "aarch64-linux"
        "x86_64-linux"
      ];
      tool = (builtins.fromJSON (builtins.readFile ./.claude-plugin/marketplace.json)).name;
      pkgsFor =
        system:
        import nixpkgs {
          inherit system;
          overlays = [ rust-overlay.overlays.default ];
        };
      toolchainFor = pkgs: pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
      shellFor =
        system: extraPackages:
        let
          pkgs = pkgsFor system;
        in
        pkgs.mkShell {
          TOOL_SHELL = tool;
          CARGO_NET_GIT_FETCH_WITH_CLI = "true";
          packages = [
            (toolchainFor pkgs)
            pkgs.git
            pkgs.just
          ]
          ++ extraPackages;
        };
      packageFor =
        system:
        let
          pkgs = pkgsFor system;
          toolchain = toolchainFor pkgs;
          rustPlatform = pkgs.makeRustPlatform {
            cargo = toolchain;
            rustc = toolchain;
          };
          fileset = pkgs.lib.fileset;
          manifest = builtins.fromTOML (builtins.readFile ./Cargo.toml);
        in
        rustPlatform.buildRustPackage {
          pname = tool;
          version = manifest.workspace.package.version;
          src = fileset.toSource {
            root = ./.;
            fileset = fileset.unions [
              ./Cargo.toml
              ./Cargo.lock
              ./crates
            ];
          };
          cargoLock = {
            lockFile = ./Cargo.lock;
            outputHashes."claude-code-transcript-0.1.0" = "sha256-2XdZlgKdsKRRgc8UWKqV5L1oferi/HuzAvEghqN5YQU=";
          };
          cargoBuildFlags = [ "--package=${tool}-cli" ];
          doCheck = false;
          meta.mainProgram = tool;
        };
    in
    {
      devShells = nixpkgs.lib.genAttrs systems (system: {
        default = shellFor system [ ];
        profile = shellFor system [ (pkgsFor system).samply ];
      });
      packages = nixpkgs.lib.genAttrs systems (system: {
        default = packageFor system;
      });
    };
}
