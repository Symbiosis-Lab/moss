# Testing a release's updates before publishing it

Use this whenever a release changes how updates are signed: a new updater key, a new signing setup, a new platform. It proves two things before anyone presses Publish: that apps already installed will accept the new release, and that the new release will accept the one after it.

The app asks a fixed address for updates (`plugins.updater.endpoints` in `crates/moss-desktop/tauri.conf.json`, GitHub's `releases/latest/download/latest-v2.json`). The updater trusts only its built-in TLS roots, so no proxy or test certificate can stand in for GitHub. Until a release is published, the test uses stand-in builds that differ from the real ones in one setting: the update address.

## 1. Check the files (automatic)

`scripts/verify-update-manifest.sh <latest.json> <files-dir> <pubkey-b64> <last-version>` checks a manifest the way the updater does, using `minisign`. For every platform it verifies the signature against the key (key id, the signature over the file, the signed trusted comment) and that the trusted comment names the manifest's version. It fails when a URL names a file that is not in `<files-dir>` or when the version is not above `<last-version>`. The key is a `plugins.updater.pubkey` value, base64 as it appears in `tauri.conf.json`.

`release.yml` works out once, in its `prepare` job, which key installed apps trust: the one in the last published release's `tauri.conf.json`, not the one being built. Every leg signs with that key (`scripts/sign-update.sh` refuses any other), the check runs before the draft release is created, and a release whose update files installed apps would reject stops there. A release whose own `tauri.conf.json` names a different key stops too: moving to another key needs its own signing step first.

Two manifests are published. Apps from 0.15.36 on ask for `latest-v2.json`. Apps up to 0.15.35 ask for `latest.json`, and they do not all trust the same key: up to 0.15.32 it is `78A8A7FB6895BF72`, in 0.15.35 it is `5951B58424939C3D`. A manifest holds one signature per platform, so `latest.json` can update only one of the two groups at a time. Never point a later app at it.

0.15.37 is signed with both keys. Its `latest-0.15.37.json` carries the old one's signatures, and its `latest.json` starts as 0.15.36's, so v0.15.36 must be published before 0.15.37's release run. 72 hours after 0.15.36 is published, `.github/workflows/update-turns.yml` replaces that `latest.json` with 0.15.37's old-key manifest, whether or not `UPDATE_TURNS` is on; until then moss 0.15.32 and older cannot update. Every later release carries the old-key manifest, checked by `scripts/frozen-update-manifest.sh`. For two days in every nine, until 180 days after 0.15.37, the same workflow puts 0.15.36's manifest there for apps still on 0.15.35, once the repository variable `UPDATE_TURNS` is `on`; until then its runs on those days warn that it is not. Never delete, rename or replace a file of v0.15.36 or v0.15.37: both manifests name them. The tests are `scripts/__tests__/verify-update-manifest.test.mjs` and `update-turns.test.mjs`.

To run it on a release candidate, download its `release-files` artifact (a candidate's `latest.json` is in it, never uploaded to the release):

```sh
gh run download <run-id> -R Symbiosis-Lab/moss -n release-files -D rc-files
bash scripts/verify-update-manifest.sh rc-files/latest.json rc-files "<pubkey of the last release>" "<last release tag>"
```

Then check by hand:

- The Mac app is signed with the expected Developer ID certificate: `codesign -dv --verbose=4 moss.app` names it, and its SHA-1 matches.
- It is notarized and stapled: `spctl -a -vv moss.app` and `xcrun stapler validate moss.app`.
- The app carries the next updater key: `grep -c <new pubkey-b64> moss.app/Contents/MacOS/moss` is not 0.
- The public manifest is unchanged: `curl -sL https://github.com/Symbiosis-Lab/moss/releases/latest/download/latest.json | jq .version` still names the last release.

## 2. Rehearse real updates (nothing published)

**Stand-in of the installed release.** Build the release that apps run today from its tag, with one config overlay that changes only where it looks for updates, and nothing else (same key, same identifier):

```json
{
  "bundle": { "createUpdaterArtifacts": false },
  "plugins": {
    "updater": {
      "endpoints": ["http://<host>:8765/latest.json"],
      "dangerousInsecureTransportProtocol": true
    }
  }
}
```

```sh
pnpm tauri build --config stand-in.json -- --profile release-optimized
```

`createUpdaterArtifacts: false` lets the build run without a signing key; it changes nothing the app does. `<host>` is the address the test machine reaches the server at (a VM reaches its host at its gateway address).

**Local server.** Copy the candidate's files and point its manifest's URLs at the server. The signatures stay as they are: they cover the bytes, not the address.

```sh
jq --arg base "http://<host>:8765" '.platforms |= map_values(.url |= ($base + "/" + (split("/") | last)))' \
  rc-files/latest.json > serve/latest.json
cp rc-files/update-* rc-files/moss-* serve/
python3 -m http.server 8765 --bind 0.0.0.0 -d serve
```

**Each platform.** Back up the app's data first. The stand-in must be offered the candidate, download it, verify it, install it and restart. Afterwards: the new version and certificate show, the site data is intact, and a plugin installs from the catalog. On Linux, test the `.deb` and the AppImage; on Windows, the installer. A platform not tested is listed as not covered.

**Must fail:**

- A changed update file: append a byte to one in `serve/`; the stand-in refuses it.
- An update signed with a key the installed release does not trust: the stand-in refuses it.

**The release after.** Build a stand-in of the candidate the same way (its source, the same overlay). Build a throwaway next version (`"version": "<next>-rehearsal"` in the overlay, with `createUpdaterArtifacts` left on) signed with the next updater key (`TAURI_SIGNING_PRIVATE_KEY`), serve it, and check the candidate's stand-in installs it and refuses a changed copy.

## 3. After publishing

- Run the script against the public `latest-v2.json`, the key the previous release trusts and the previous release's tag. For `latest.json` run `scripts/frozen-update-manifest.sh <version> <out>` and compare: 0.15.36 in the first 72 hours after it was published and in its turns, 0.15.37 otherwise.
- `update-turns.yml` must be on develop before 0.15.37 is published. Start it by hand right afterwards; it must end green and say that `latest.json` is 0.15.36's already. After the 72 hours, read the public `latest.json`: it names 0.15.37.
- If a swap fails, the run is red and the next one, within six hours, tries again. By hand: `scripts/frozen-update-manifest.sh 0.15.37 latest.json`, then `gh release upload <the Latest tag> latest.json --clobber`, then compare the public file.
- A real installed copy of the previous release offers the new one and restarts into it.
- `moss desktop install` works from the command line.
- To roll back, mark the release as a pre-release: `releases/latest` then points at the previous one again.
- The download counts of the `update-*` files show how many apps have updated.
