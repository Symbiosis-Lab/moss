# terrarium

An internal harness for exercising moss's plugin-facing UI surfaces — job
windows, advisories, and sync status — without needing a real external service.

It is **not a user-facing plugin** and is never published: it is absent from
`build-config.toml`, so moss does not bundle it and the release workflow does not
publish it, and it is `"private": true` so it is not published to npm either. It
exists so those surfaces can be driven deterministically while developing moss.

## Usage

It is a workspace member, so dependencies come from the repository root:

```bash
pnpm install
pnpm --filter @symbiosis-lab/moss-plugin-terrarium run build
```

Then symlink `dist/` into a test project's `.moss/plugins/terrarium/` and open
the folder in moss.

## Network access

None. The harness renders local fixtures only and makes no outbound requests.

## License

MIT — see [LICENSE](../LICENSE).
