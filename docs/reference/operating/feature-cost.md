# What a feature adds to a download

For a substantial feature, compare the same build with and without the change. Record the cost in the review alongside the benefit, who receives it and why it belongs in the default install. The Mac release summary tracks each chip separately and shows both the universal installer and what existing users download. The Linux CLI check measures the command line independently.

## Read a release comparison

The Mac release job retains `mac-size.json` as the `mac-size` workflow artifact. Its summary compares with [the reference build](../../../scripts/mac-size-base.json). The initial reference is the measured v0.15.34-rc.8 universal release candidate. Its compiler version, linker map and single-chip disk images are unavailable. A dash means no comparable measurement. To compare two downloaded reports directly, run the following command.

```sh
python3 scripts/mac_size.py --base before/mac-size.json --current after/mac-size.json
```

The executable contains the code and constants. The search engines are already counted inside the constants. Shared packs live alongside the executable in the app. The app and its compressed disk image describe the same installation. Never add these rows together. Linked symbol totals group the live symbols the linker assigned to each object. Inlining can move bytes between groups, and headers, padding and signatures are outside them.

## Attribute a change

1. Choose two commits that differ by the feature alone. Keep the toolchain, target, release profile, signing mode, frontend inputs and fixtures fixed. Record the lockfile diff. For a multi-feature release, isolate the relevant change before assigning a cost to it.
2. Compare the executable and compressed update on the same chip. Check the app resources and the final DMG separately. Look for newly embedded payloads, repeated assets and overlapping dependencies. Confirm suspected costs by removing the change in a scratch checkout and rebuilding.
3. Measure startup, peak memory, first build, edit rebuild and generated site bytes where the feature affects them. Repeat against identical input and cache state. Record the median and range. Leave unmeasured fields explicitly unknown.
4. Record both commits, feature, measured deltas, performance results, user benefit, alternatives and decision together in the review. Retain the reports with the decision. A new baseline comes from a verified release artifact with a reason for the change.

The CLI's existing size check still requires accepting growth or tightening a reduction beyond its tolerance on the measured CI artifact. Check duplicate search payloads on a thin executable with `python3 scripts/mac_size.py --check-search <binary>`. A change to the supported language set or pack inventory needs a corresponding update to the expected count and a check of the generated files.
