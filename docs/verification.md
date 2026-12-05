# Verification record

Efficient is a source prototype. Automated checks do not measure screen-sharing latency, frame rate, battery life, or the path used by a live session.

| Check | Where |
| --- | --- |
| Mobile TypeScript and Jest | [Mobile checks](https://github.com/SathvikBhaskar/Efficent-Remote-Desktop/actions/workflows/mobile-typecheck.yml) |
| Windows host compilation and Rust tests | [Windows host checks](https://github.com/SathvikBhaskar/Efficent-Remote-Desktop/actions/workflows/windows-host.yml) |
| Android APK, live Windows-to-Android connection and reconnect | Not verified. No distributable APK or executable is published. |
| Performance | Not measured. |

Before distributing the project, verify clean Windows and Android builds, then record pairing, video, pointer, typing, stop, and a fresh reconnect on devices you control. Document the network path and review Android release signing and the signaling transport separately.


## Manual stop/restart check

On a Windows desktop and Android device you control, connect both to your private
Tailscale network. Click **Start Server** and wait for **Ready to pair** before
entering the code in Android. Confirm you see the desktop. Leave the screen idle,
click **Stop Server**, and wait for **Stopped**. Start again in the same Windows
window and use the fresh code on Android. Confirm you see the screen again.
Repeat once while the desktop is active. Report the exact Windows status if startup
fails; do not share a pairing code or IP in screenshots.
