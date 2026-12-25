# Making a release

1. Change `version` in `Cargo.toml` and run `cargo check`, which updates `Cargo.lock`.
2. Add a section `## vX.Y.Z` to `CHANGELOG.md`. It becomes the text of the release.
3. If a dependency was added or removed, update `THIRD-PARTY-LICENSES.txt`.
4. Merge to `main`.
5. On GitHub, open [Actions, Release](https://github.com/themorajr/tackback/actions/workflows/release.yml),
   choose **Run workflow** and run it on `main`. Pushing the tag `vX.Y.Z` does the same.

GitHub Actions then checks that the version is new and has a changelog section, runs every test,
and publishes the exe that was tested. If anything fails, nothing is published.
