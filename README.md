# Efficient Remote Desktop

**A Windows screen-streaming and remote-input prototype with an Android client.**

The Rust host captures a Windows display, encodes video with OpenH264, and sends it to an Android app over WebRTC. The React Native client sends touch and keyboard input back over a WebRTC data channel. The repository keeps the original `Efficent-Remote-Desktop` URL.

> **Status: source prototype.** No published APK or Windows executable is available. The checked-in code shows the implementation; a Windows-to-Android session has not been verified as part of this review. Do not expose the host to the public Internet or an untrusted network.

## Architecture

```mermaid
flowchart LR
  Capture["Windows display capture"] --> Encoder["Rust host · OpenH264"]
  Encoder -->|"WebRTC video track"| Phone["Android client · React Native"]
  Phone -->|"WebRTC data channel · touch and keys"| Input["Windows input adapter"]
  Phone -. "Session setup" .-> Signal["Host signaling service"]
```

| Engineering work | Where to look |
| --- | --- |
| Display capture, H.264 encoding, and active/idle frame pacing | [Rust host](host_agent/src/main.rs) |
| Session setup, video track, and input message handling | [WebRTC transport](host_agent/src/webrtc_server.rs) |
| Touch-to-pointer mapping and Android video rendering | [React Native client](MobileClient/App.tsx) |
| Applying pointer and keyboard events on Windows | [Input adapter](host_agent/src/input_handler.rs) |

The host slows its encoder loop when input is idle. That is a code-level behavior, not a measured battery saving or frame rate.

## Safety and pairing

The host starts sharing only when someone at the PC clicks **Start Server**. It binds signaling to the address reported by the installed Windows Tailscale client; it does not fall back to LAN or all network interfaces. The Android client accepts only a Tailscale-range IPv4 and a new, one-use pairing code from the host. The code expires after five minutes and is not persisted or included in the request URL. Stop the host and start sharing again for a new code.

Use only a private Tailscale network between devices you control. Signaling uses HTTP inside the Tailscale tunnel and has no separate application TLS. WebRTC media and input are negotiated separately; the exact live route was not verified. File transfer and remote app launch were removed. Older clones and builds are unaffected by these changes and should not be used.

## Build from source

- **Windows host:** From `host_agent/`, run `cargo build --locked --release` with a Windows Rust toolchain.
- **Android client:** Install the [React Native Android development prerequisites](https://reactnative.dev/docs/set-up-your-environment). From `MobileClient/`, run `npm ci` and then `npm run android` on a development machine with an Android SDK and test device.

These are source-build instructions. The Android release is unsigned; no public binary is offered. Do not port-forward or run this prototype on an untrusted network.

## Evidence and next milestone

See the [verification record](docs/verification.md) for what was checked and what remains unverified. A useful next milestone is a short, uncut Windows-to-Android demo that identifies the devices and connection path, followed by measured latency and frame pacing. No performance numbers are claimed here.

[MIT license](LICENSE)
