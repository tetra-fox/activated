default:
    @just --list

test:
    cargo test

lint:
    cargo fmt --all --check
    cargo clippy --all-targets -- -D warnings

# the package as a nix user gets it
flake-check:
    nix flake check -L
    nix build --no-link -L .#default

# the gate for every push; ci.yml runs its halves side by side
ci: lint test flake-check
