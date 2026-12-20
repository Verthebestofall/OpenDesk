# Releasing and auto-update

## How auto-update works

1. Each release on GitHub holds `OpenDesk-Setup.exe`, `OpenDesk-Setup.exe.sig` and
   `latest.json`.
2. When OpenDesk starts, the [Tauri updater plugin](https://v2.tauri.app/plugin/updater/)
   downloads `https://github.com/Verthebestofall/OpenDesk/releases/latest/download/latest.json`.
3. If `latest.json` names a newer version, the app downloads that installer and checks
   its signature against the public key in `apps/desktop/src-tauri/tauri.conf.json`
   (`plugins.updater.pubkey`). A file that fails the check is never run.
4. The installer runs in passive mode (a small progress window, no questions), then
   OpenDesk restarts on the new version.

The app shows a banner for each step. Users can turn off automatic installs in
**Settings > Updates**; the app then offers an "Update now" button instead.

The updater fetches without signing in to GitHub, so **the repository must be public**
for installed copies to see new releases.

## One-time setup: the signing key

Update signatures use a minisign key pair made by `npx tauri signer generate`. The public
half is committed in `tauri.conf.json`. The private half must be stored as a repository
secret:

- **Settings > Secrets and variables > Actions > New repository secret**
- Name `TAURI_SIGNING_PRIVATE_KEY`, value: the full contents of the private key file.
- The key has no password. If you make a new key with a password, also add
  `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.

Keep a backup of the private key somewhere safe and offline. If it is lost, installed
copies can no longer be updated: you would have to ship a new public key and ask everyone
to reinstall by hand.

## Publishing a version

1. Bump the version in all three places, keeping them equal:
   `apps/desktop/src-tauri/tauri.conf.json`, `apps/desktop/src-tauri/Cargo.toml` and
   `apps/desktop/package.json`. Run `cargo check` so `Cargo.lock` follows.
2. Update `CHANGELOG.md`, commit, and merge to `main`.
3. The **Release** workflow runs on every push to `main`. If there is no release yet for
   that version, it builds and signs the installer and publishes release `v<version>`,
   marked latest. Installed copies pick it up the next time they start. Pushes that
   don't change the version skip the build.

Pushing a tag `v<version>` by hand also works; the workflow stops if the tag doesn't
match the version in `tauri.conf.json`, or if the signing secret is missing.

Windows SmartScreen will warn about the installer until it is Authenticode-signed
(planned for Phase 8). That is separate from the updater signature.
