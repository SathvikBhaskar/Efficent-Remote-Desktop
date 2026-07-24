# 📱 Efficent Remote Desktop - Mobile App Documentation

This document serves as the comprehensive user manual for all gestures, toolbars, buttons, and features available in the React Native mobile app for controlling your PC.

---

## 🖱️ Touch Screen Gestures
The main video surface translates your phone's touch events seamlessly into PC mouse inputs.

* **One-finger tap:** Left click on the PC.
* **One-finger long press:** Right click on the PC.
* **One-finger drag:** Moves the PC mouse cursor. The movement uses absolute coordinates perfectly mapped to the video frame, ignoring any black bars.
* **Two-finger drag:** Vertical scrolling (simulates the PC mouse wheel).
* **Pinch-to-zoom:** *(Only works when Zoom Mode is enabled)* Zooms into the video feed.
* **One-finger pan:** *(Only works when Zoom Mode is enabled)* Pans around the zoomed-in video without moving the PC mouse.

---

## 🛠️ Main Floating Toolbar
Located in the bottom right corner (or bottom left in landscape mode), this expandable action button (FAB) reveals the core feature set.

* **🛠 / ✖ (Menu Toggle):** Expands or collapses the main toolbar options.
* **⌨️ (Keyboard):** Opens your phone's native keyboard so you can type text directly to the PC.
* **↹ (Alt-Tab):** Instantly triggers the `Alt+Tab` shortcut on your PC to switch between active windows.
* **💼 (Boss Key):** Instantly blacks out the physical monitor of your PC, protecting your privacy from anyone walking by. You can continue to view and control the PC normally from your phone!
* **🖱️ (Right-Click Mode):** Toggles manual right-click mode. When active, your next tap will act as a right-click instead of a left-click.

---

## 🔍 Secondary Action Toolbar
Located slightly above the main toolbar, this provides quick access to view controls and safety features.

* **🔍 (Zoom Mode):** Toggles Zoom Mode. 
  * *When ON (Yellow):* Pinching will zoom the video, and dragging will pan around the video. PC mouse movement is safely disabled.
  * *When OFF:* Dragging moves the PC mouse, and pinching is disabled.
* **🔓 / 🔒 (Interaction Lock):** Toggles safety lock.
  * *When Locked (Red):* All touch gestures (clicks, mouse movement, scrolling) are completely ignored. This prevents accidental clicks on your PC when you are just holding your phone, walking, or putting it in your pocket.
* **1x (Reset Zoom):** Instantly snaps the video back to its original 100% size and perfectly centers it on your screen.

---

## ⌨️ Keyboard Macro Toolbar
When you tap the Keyboard (⌨️) button, your phone's keyboard appears. A special row of buttons will appear right above your keyboard for executing quick shortcuts while typing:

* **⒜ (Select All):** Sends `Ctrl+A`.
* **📋 (Copy):** Sends `Ctrl+C`.
* **📝 (Paste):** Sends `Ctrl+V`.
* **⌫ (Backspace):** Sends the Backspace key.
* **⇧↵ (Shift+Enter):** Sends the `Shift + Enter` shortcut. This is incredibly useful for adding new lines in chat applications (like Discord, Slack, or WhatsApp) without accidentally sending the message early.
* **❌ (Close):** Dismisses the keyboard and hides this toolbar.

---

## 🔌 Connection Screen
The first screen you see when you launch the application.

* **Host IP Input:** The local network IP address, Tailscale VPN IP, or `127.0.0.1` (if using ADB reverse via USB).
* **PIN Input:** The 4-digit security PIN configured in the host agent's GUI window. This prevents unauthorized access to your PC.
* **Connect Button:** Initiates the WebRTC connection, validates the PIN, starts the H.264 hardware-accelerated video stream, and opens the ultra-low latency WebRTC DataChannels for mouse and keyboard input.
