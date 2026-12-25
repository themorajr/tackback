# Making a release

1. Change `version` in `Cargo.toml` and run `cargo check`, which updates `Cargo.lock`.
2. Add a section `## vX.Y.Z` to `CHANGELOG.md`. It becomes the text of the release.
3. If a dependency was added or removed, update `THIRD-PARTY-LICENSES.txt`.
4. Merge to `main`, then tag that commit:

   ```
   git tag vX.Y.Z
   git push origin vX.Y.Z
   ```

GitHub Actions then checks that the tag, `Cargo.toml` and the changelog agree, runs every
test, and publishes the exe that was tested. If anything fails, nothing is published.
