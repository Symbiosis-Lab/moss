# Compile-time env for a moss binary the e2e suite drives: source it before the build.
# Read by scripts/e2e-local.sh and by the Windows VM build.

# tauri-driver passes no runtime env to the app (option_env! in Rust); without it
# the binary bakes in the production URL and the suite talks to prod seta.
export MOSS_SETA_URL=https://staging.mosspub.com
# The registry-client spec serves a static fixture on this port (tests/e2e/helpers/registry-fixture.ts).
export MOSS_REGISTRY_ORIGIN=http://127.0.0.1:4478/moss-registry
# The fixture's test signing key (FIXTURE_PUBKEY there), honoured only beside the origin above.
export MOSS_REGISTRY_PUBKEY=RWS0swFMPUjTcEeb2gSWYggrAJlhCU+HZbQbTUTCNuMWXgIkkN7N/Dmu
