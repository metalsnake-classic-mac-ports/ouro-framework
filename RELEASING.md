# Releasing a port that uses ouro-framework

The ports take the framework's crates (`ouro-ui`, `ouro-play`, `ouro-pack`)
by path, from `../ouro-framework` next to them. That keeps working on both at once simple (a change here is in
the ports at the next build). A path dependency has no source in a port's
`Cargo.lock`, so the file reads the same wherever the framework comes from.
It does list the framework's version and its crates' dependencies: when one of
those changes here, the next build of a port rewrites the port's `Cargo.lock`.
Commit that in the port right away (`build: update the lock file`).

A build from a port's archive alone (Homebrew, CI) has no
`../ouro-framework`, so it brings the framework itself: the framework's
archive at the tag the port was released with, unpacked into the port's
folder as `ouro-framework/`, and the port's `Cargo.toml` pointed there. With
that, `cargo install --locked` builds as at home (tried 2026-11-20 with
S.C.Out: its `git archive` and the framework's, `--locked`, built and ran).

(A git dependency was tried first and dropped: with a local `[patch]` for
working on both, every local build rewrites `Cargo.lock` between the git
source and the path, and `--locked` fails on the path form.)

## Steps

1. The framework: everything the port needs committed; a tag
   (`git tag v0.1.0`), pushed with the repository
   (`metalsnake-classic-mac-ports/ouro-framework`, public).
2. The port: `FRAMEWORK_REF` in `.github/workflows/windows.yml` raised to that
   tag, and `Cargo.lock` matching it (the workflow builds with `--locked`:
   check with `cargo check --locked` and the framework at the tag). Then
   release as before (CHANGELOG, version, tag); its README or CHANGELOG names
   the framework tag it was built with.
3. The formula in the tap (`homebrew-games`), besides the port's `url`:

   ```ruby
   resource "ouro-framework" do
     url "https://github.com/metalsnake-classic-mac-ports/ouro-framework/archive/refs/tags/v0.1.0.tar.gz"
     sha256 "..." # curl -L <url> | shasum -a 256
   end

   def install
     (buildpath/"ouro-framework").install resource("ouro-framework")
     inreplace "Cargo.toml", "../ouro-framework/", "ouro-framework/"
     system "cargo", "install", *std_cargo_args(path: "crates/scout")
   end
   ```

   (`crates/scout` for S.C.Out, `crates/harry` for Harry, `crates/quagmire`
   for Quagmire.) The `head` build takes the same resource: a head build
   of the port with the framework's tag, so a port's `master` that needs a
   newer framework needs a new framework tag first.
4. A CI of a port checks out both repositories side by side, as at home.

## A Windows test build without a release

The ports' `windows.yml`, started by hand without a tag, builds the port's
branch with the framework's `main` as pushed (`FRAMEWORK_REF` counts only for
a release) and keeps the zip as a workflow artifact; nothing is published.
`--version`, the artifact and the folder in the zip carry the build's date and
the port's commit (`0.3.0+test.20261224.e8b3385`; the workflow sets `OURO_BUILD`).
The version in `Cargo.toml` stays: packs are checked against it, and a
pre-release such as `0.4.0-test` would not satisfy `>=0.3.0`.

```sh
gh workflow run windows.yml --ref main -R metalsnake-classic-mac-ports/Ouro-Quagmire
gh run download <run id> -R metalsnake-classic-mac-ports/Ouro-Quagmire
```

(`--ref master` for S.C.Out; not a tag: that would be a release build.) It
fails on `--locked` when the port's `Cargo.lock` is behind the framework:
update the lock file in the port then.

## The version

One version for all crates (`workspace.package.version`), raised with
each tag: 0.x while the screens still change; a change a port must follow
(a field, a function's arguments) raises the minor version.
