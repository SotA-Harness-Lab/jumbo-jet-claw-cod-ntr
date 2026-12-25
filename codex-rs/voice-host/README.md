# codex-voice-host

The helper process that carries a voice call: WebRTC negotiation, the
microphone and the speaker. The TUI starts it through `VoiceHost` of
`codex-realtime-webrtc` and talks to it over the helper's stdin and stdout.
Audio never crosses that pipe.

`codex-voice-host --build-commit` prints the commit the helper was built from
and exits. Any other argument exits with status 2.

## Build

- CMake and a C compiler, for the Opus encoder (`opus` 0.4.0 builds its bundled
  `opusic-sys`).
- On Linux, the ALSA development files where pkg-config finds them
  (`libasound2-dev` on Debian and Ubuntu). macOS uses CoreAudio.
- The GStreamer 1.28 libraries of [`third_party/voice`](../../third_party/voice/README.md), which says
  how to build them and link the helper against them.
- Set `STABLE_GIT_COMMIT` to the commit when building. Without it the helper
  reports `dev`, and the packaging script below refuses it.

Audio devices exist on macOS and on Linux with glibc. On Linux with musl the
helper negotiates transport only, and needs none of these libraries.

## Protocol

A frame is a big-endian u32 length followed by at most 128 KiB of JSON. The
parent sends requests in this order, `listDevices` and `inspectAudio` at any
time after `ready`:

| Request | Reply | Meaning |
| --- | --- | --- |
| `hello` with `protocol: 1` and the helper's exact `buildCommit` | `ready` | The two are the same build. |
| `initializeRuntime`, once | `runtimeReady` | GStreamer and its seven plugins are loaded from the package. No audio session yet. |
| `startTransport` | `offer` with the SDP | The peer connection is created and candidates gathered. |
| `applyAnswer` with the SDP | `transportReady`, or `transportTimedOut` | The ordered `oai-events` data channel is open. |
| `listDevices` with `kind` (`input` or `output`) | `deviceList` | Device names and channel counts; opens no stream. |
| `openDevices` with a `selection` | `devicesOpened` | Microphone and speaker are open, muted and suppressed. |
| `setAudioControls` | `audioControlsApplied` | Mute and suppression changed; audio queued before the change is dropped. |
| `inspectAudio` | `audioState` | Microphone and speaker peak levels. |
| `close` | `closed` | The peer is torn down; the helper then exits. |

- An SDP is at most 64 KiB and never appears in diagnostics.
- Unknown fields, a different build, requests out of order and oversized frames
  end the helper without echoing the input. So do missing or invalid runtime
  files, a device error and a queue overflow.
- The helper exits when its stdin closes.
- `VoiceHost` waits 5 seconds for most replies, 20 for the offer and the
  answer, and 30 for `runtimeReady`, and ends the helper when one is late.

## Audio

Captured audio is resampled to 48 kHz (Rubato), passed through echo
cancellation, noise suppression and gain control (Sonora), and sent as 20 ms
Opus frames over RTP.

Device callbacks are requested at 80 ms on Linux at 48 kHz, 50 ms on Linux at
other rates, and 10 ms elsewhere. Before capture starts, the helper checks the
opened stream's reported period against the 8,192-frame limit and the
processing deadline. A device whose range is unknown or incompatible is
rejected.

After unmute, capture starts with the first buffer recorded wholly after the
change, so the first moments of speech can be lost.

## Package layout

`VoiceHost` runs only
`<PACKAGE>/codex-resources/voice/bin/codex-voice-host`, and the helper loads
its libraries only from that `voice` directory:

| Platform | GStreamer library | Plugins |
| --- | --- | --- |
| macOS | `lib/libgstreamer-1.0.0.dylib` | `plugins/libgst<NAME>.dylib` |
| Linux | `lib/libgstreamer-1.0.so.0` | `lib/gstreamer-1.0/libgst<NAME>.so` |

The plugins are `app`, `audioconvert`, `audioresample`, `coreelements`, `opus`,
`rtp` and `rtpmanager`. The GStreamer plugin search paths are set empty and its
registry is pointed at the null device, so no plugin of the system is loaded.

`third_party/voice/assemble_package.py` copies an existing package into a new
directory and adds the helper and a prepared runtime:

```sh
python3 third_party/voice/assemble_package.py --package <PACKAGE_DIR> \
  --helper <HELPER_BINARY> --voice-target <TARGET_TRIPLE> \
  --build-commit <COMMIT> --runtime <PREPARED_RUNTIME_DIR> --output <NEW_DIR>
```

- `<NEW_DIR>` must not exist.
- The package's version must end in `+<COMMIT>`; with
  `--release-version <VERSION>` it must equal that version instead.
- The helper's target must be the package's, except that a Linux musl package
  takes the GNU helper of the same architecture.
- The runtime holds `runtime.json` and the files it lists. Their hashes are
  checked, unlisted files are not copied, and the package's `manifest.json`
  records every runtime file.

The hashes show that the files are the ones the runtime was prepared with, not
who built them.

## Tests

`just test -p codex-voice-host` runs the lifecycle and transport tests, which
need no audio device. Two tests need a runtime prepared for the host platform.
From `codex-rs`:

```sh
CODEX_TEST_VOICE_RUNTIME=<PREPARED_RUNTIME_DIR> just test -p codex-voice-host --test installed_client
CODEX_TEST_VOICE_RUNTIME=<PREPARED_RUNTIME_DIR> just test -p codex-voice-host --test packaged_runtime --run-ignored all
```

`packaged_runtime` copies the runtime and the helper to a new place and checks
initialization, close and the rejection of a second `initializeRuntime`. It
does not test the microphone or the speaker.
