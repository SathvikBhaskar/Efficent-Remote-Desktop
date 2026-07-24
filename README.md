<div align="center">
  
  # 🚀 Efficent Remote Desktop
  
  <a href="https://github.com/readme-typing-svg">
    <img src="https://readme-typing-svg.herokuapp.com/?lines=100%25+Free+and+Open+Source;Peer-to-Peer+Privacy;Hardware+Accelerated+H.264;Built+with+Rust+%26+React+Native&center=true&width=500&height=50&color=F74C00&vCenter=true&size=22">
  </a>
  
  <p><b>A blazingly fast, privacy-first, zero-subscription remote desktop solution.</b></p>

  <p>
    <img src="https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" />
    <img src="https://img.shields.io/badge/React_Native-20232A?style=for-the-badge&logo=react&logoColor=61DAFB" alt="React Native" />
    <img src="https://img.shields.io/badge/WebRTC-333333?style=for-the-badge&logo=webrtc&logoColor=white" alt="WebRTC" />
    <img src="https://img.shields.io/badge/Windows-0078D6?style=for-the-badge&logo=windows&logoColor=white" alt="Windows" />
    <img src="https://img.shields.io/badge/Android-3DDC84?style=for-the-badge&logo=android&logoColor=white" alt="Android" />
  </p>

</div>

---

## 📖 What is Efficent Remote Desktop?

**Efficent Remote Desktop** was built from a simple but powerful need: to remotely control a Windows PC from an Android phone **WITHOUT** using any third-party server, subscription service, or cloud relay.

Existing solutions like TeamViewer or AnyDesk route your private screen data through their own infrastructure, charging expensive subscriptions for basic features. We wanted total privacy, total ownership, and incredible speed.

### ✨ Key Capabilities:
- 🏎️ **Zero-Latency Capture**: Uses the Windows Desktop Duplication API directly on the GPU.
- 📱 **Seamless Gestures**: Perfectly mapped 1:1 touch interactions via React Native.
- 🕵️ **Boss Key Privacy**: Instantly black-out the physical PC monitor while you work remotely.
- 🔋 **Battery Optimized**: Dynamically throttles to 5fps when idle and pauses entirely when the phone app is backgrounded.
- 🔌 **Tailscale Native**: Works flawlessly across the world over Tailscale's WireGuard VPN.



## 🏆 Why Efficent Remote Desktop? (Comparison)

Unlike commercial solutions that route your private screen data through third-party servers, Efficent Remote Desktop is completely peer-to-peer and self-hosted. 

| Feature | **Efficent Remote Desktop** | TeamViewer | Chrome Remote Desktop | AnyDesk |
|:---|:---:|:---:|:---:|:---:|
| **Cost** | 🟢 **100% Free & Open Source** | 🔴 Expensive Subscription | 🟢 Free | 🔴 Expensive Subscription |
| **Privacy & Routing** | 🟢 **Direct P2P / WireGuard VPN** | 🔴 Routes via 3rd-party servers | 🔴 Routes via Google servers | 🔴 Routes via 3rd-party servers |
| **Account Required?** | 🟢 **No (Local PIN only)** | 🔴 Yes | 🔴 Yes (Google Account) | 🟡 Sometimes |
| **Video Engine** | 🟢 **Hardware H.264 + WebRTC** | 🟡 Proprietary | 🟡 WebRTC (Browser) | 🟡 Proprietary |
| **"Boss Key" / Screen Blanking**| 🟢 **Built-in & Free** | 🔴 Paid feature only | 🔴 Not available | 🔴 Paid feature only |
| **Offline / LAN Mode** | 🟢 **Yes (Works without internet)** | 🔴 Requires internet to login | 🔴 Requires internet | 🟡 Yes (if configured) |

---

## 🛠️ Setup Instructions

### 1. Start the Rust Host Agent (PC)
1. **Download the pre-compiled `.exe`** from the [GitHub Releases](https://github.com/SathvikBhaskar/Efficent-Remote-Desktop/releases) tab (or build it from source via `cargo run --release`).
2. Run the `host_agent.exe`.
3. In the GUI window, type your desired **4-digit PIN** into the text box.
4. Click **▶ START SERVER**.
*Wait until the status says `ONLINE`.*

### 2. Start the Mobile Client (Phone)
1. **Download the pre-compiled `.apk`** from the [GitHub Releases](https://github.com/SathvikBhaskar/Efficent-Remote-Desktop/releases) tab and install it on your Android phone.
*(Alternatively, you can run from source via `npx react-native run-android`)*

### 3. Forward ADB Ports (If using USB/Emulator)
If testing via USB or emulator, forward the network ports:
```powershell
adb reverse tcp:8081 tcp:8081
adb reverse tcp:8080 tcp:8080
```
*(Port 8081 is for the React Native bundler, Port 8080 is for the Rust WebRTC server).*

### 4. Connect!
- Open the React Native development app on your phone.
- In the mobile app, enter the **Host IP**:
  - If using USB/Emulator with ADB reverse: `127.0.0.1`
  - If on the same Wi-Fi network: Your PC's local IP (e.g., `192.168.1.5`)
  - If using Tailscale: Your PC's Tailscale IP (e.g., `100.x.x.x`)
- Enter your **PIN**.
- Tap **Connect**.

---

## 🖐️ Toolbar & Mobile Gestures

The mobile client interprets your touches natively and beams them over a low-latency WebRTC DataChannel to the PC.

- **Tap**: Left click
- **Drag**: Moves the mouse pointer (Absolute mapped coordinates)
- **⌨️ Keyboard**: Open a hidden text input to type to your PC.
- **🔍 Zoom Mode**: Pinch to zoom in/out, drag to pan around.
- **🖱️ Right Click Mode**: Toggles the next tap to act as a right-click.
- **🔒 Lock Screen**: Freezes touch inputs to prevent accidental clicks.
- **↹ Alt-Tab**: Instantly switches windows on the host PC.
- **💼 Boss Key**: Triggers the Win32 `WDA_EXCLUDEFROMCAPTURE` overlay to blackout the physical monitor while you keep working on your phone.

---

<div align="center">
  <i>Built with ❤️ using Rust and React Native.</i>
</div>
