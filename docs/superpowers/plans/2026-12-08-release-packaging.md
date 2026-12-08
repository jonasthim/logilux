# Release packaging implementation

Spec: ../specs/2026-12-08-release-packaging.md

- [ ] Task 1: Write failing packaging/validation tests, implement shared native layout,
  portable source/binary archive, Debian/RPM metadata and generated AUR recipe.
  Verify invalid versions, licenses/layout and generated recipes.
- [ ] Task 2: Add AppImage construction and GitHub Actions build/install validation,
  checksums, guarded publication and optional AUR upload. Document setup and write
  0.6.0 notes. Run local tests and PR workflow.
- [ ] Task 3: Fresh whole-branch review; resolve important findings, merge after CI,
  delete feature branch and publish v0.6.0. Verify downloadable assets and notes.

Interfaces: native staging is shared by Debian/RPM/AppImage; AUR uses the exact
portable archive SHA256. Publication consumes only validated build artifacts.
