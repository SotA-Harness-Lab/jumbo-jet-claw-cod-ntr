# Native hardware test

`tests/hardware.rs` exercises the macOS provider with a real persisted Secure
Enclave key: it creates and reloads the key, verifies a signature, cancels an
authentication request, and signs a new challenge with the same key. It is
ignored by default.

You need:

- a physical Touch ID Mac with fingerprints enrolled and the lid open;
- a signed development `.app` used for nothing else, with a valid provisioning
  profile and Keychain Sharing entitlements, and its Apple Development signing
  identity.

Run one copy at a time: the test reserves the key namespace
`codex-user-verification-hardware-test` and removes that namespace's key before
and after.

The test executable itself needs the profile and the entitlements, so it is
packed into a bundle of its own. From the repository root, in Bash, with
`TEMPLATE_APP` set to the development `.app` and `SIGNING_IDENTITY` to its
signing identity:

```bash
set -euo pipefail
: "${TEMPLATE_APP:?Set the path to the isolated signed development app}"
: "${SIGNING_IDENTITY:?Set its Apple Development identity}"
run_dir=$(mktemp -d)
app="$run_dir/HardwareTest.app"
(cd codex-rs && cargo build --locked -p codex-user-verification --test hardware \
  --message-format=json) > "$run_dir/build.jsonl"
binary=$(jq -r 'select(.reason == "compiler-artifact" and .target.name == "hardware" and .executable != null) | .executable' "$run_dir/build.jsonl")
mkdir -p "$app/Contents/MacOS"
cp "$binary" "$app/Contents/MacOS/hardware"
cp "$TEMPLATE_APP/Contents/Info.plist" "$app/Contents/Info.plist"
cp "$TEMPLATE_APP/Contents/embedded.provisionprofile" "$app/Contents/embedded.provisionprofile"
/usr/libexec/PlistBuddy -c 'Set :CFBundleExecutable hardware' "$app/Contents/Info.plist"
codesign -d --xml --entitlements - "$TEMPLATE_APP" > "$run_dir/entitlements.plist"
codesign --force --options runtime --entitlements "$run_dir/entitlements.plist" \
  --sign "$SIGNING_IDENTITY" "$app"
codesign --verify --strict "$app"
echo "Test bundle: $app"
"$app/Contents/MacOS/hardware" --ignored --exact \
  persisted_key_signing_cancellation_and_retry --nocapture --test-threads=1
```

Three prompts appear:

1. Authenticate the first with Touch ID, then remove your finger.
2. Leave the **cancellation** prompt untouched, and watch that it appears and
   closes on its own. Interrupting it early fails the test.
3. Authenticate the **retry signing** prompt once.

The test asserts both signatures, the cancellation result and the key's
removal. That the prompt was visibly dismissed is for you to confirm.

If cancellation has not returned ten seconds after it was issued, the test
exits with a failure. Then stop any test process still running and remove the
reserved key with the same bundle:

```bash
CODEX_HARDWARE_TEST_CLEANUP=1 "$app/Contents/MacOS/hardware" --ignored --exact \
  persisted_key_signing_cancellation_and_retry --nocapture --test-threads=1
```

The test covers the native provider only, not app-server routing, UI state or
recovery with the lid closed.
