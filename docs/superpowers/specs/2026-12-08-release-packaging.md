# Logilux release packaging

Authorized scope: GitHub Actions builds and publishes x86_64 Debian, RPM,
AppImage and AUR packages, with authored release notes. The user explicitly
permits merging and releasing. Release 0.6.0 is a prerelease while full device
and DSP parity remains incomplete.

Build on Ubuntu 22.04 with locked Cargo dependencies. Package the same tested
binary in all formats. Include licenses, source archive, provenance and SHA256
checksums. Validate package metadata and installation, AppImage execution and
AUR makepkg before publishing. Packages must not enable services, change device
permissions or overwrite profiles. Existing desktop preview remains running.

PRs build without publishing or secrets. Tag pushes publish prereleases;
manual runs can build previews or publish from main (creating the version tag)
or an existing matching tag. Publication requires a version matching Cargo.toml,
a commit on main, and successful checks.
Never replace published assets. AUR recipe is always downloadable; automatic
AUR upload additionally requires explicitly configured account credentials.
