# Android client notes

The Android client renders the host’s WebRTC video stream. Its touch surface maps taps, drags, and scrolling to desktop input. The toolbar also includes a keyboard, a view-only interaction lock, and zoom controls.

## Reading the implementation

- [Connection and video rendering](MobileClient/App.tsx)
- [Host transport and message handling](host_agent/src/webrtc_server.rs)
- [Windows pointer and keyboard adapter](host_agent/src/input_handler.rs)

This is a source prototype, not a hardened remote-access application. Do not expose the host to the public Internet or use it on an untrusted network. No APK is published. See the [verification record](docs/verification.md) for the review scope and remaining checks.
