#![windows_subsystem = "windows"]
use eframe::egui;
use tokio_util::sync::CancellationToken;
pub static SERVER_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static CAPTURE_READY: AtomicBool = AtomicBool::new(false);
static HOST_ERROR: std::sync::Mutex<Option<&'static str>> = std::sync::Mutex::new(None);
static BACKEND_ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static SHOW_WINDOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
pub static EXIT_REQUESTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
mod input_handler;
mod pairing;
mod startup;
mod webrtc_server;
pub mod boss_key;
pub static GLOBAL_CANCEL: std::sync::OnceLock<std::sync::Mutex<Option<CancellationToken>>> = std::sync::OnceLock::new();
use windows_capture::{
    capture::{Context, GraphicsCaptureApiHandler},
    frame::Frame,
    graphics_capture_api::InternalCaptureControl,
    monitor::Monitor,
    settings::{
        ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
        MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
    },
};

use openh264::encoder::Encoder;
use openh264::formats::YUVSource;
use std::sync::atomic::{AtomicBool, Ordering};

pub static VIDEO_SENDER: std::sync::OnceLock<std::sync::Mutex<Option<tokio::sync::broadcast::Sender<Vec<u8>>>>> = std::sync::OnceLock::new();

/// When set to true, the capture loop will request a keyframe on the next encode tick.
/// The WebRTC signaling handler sets this whenever a new client connects.
pub static FORCE_KEYFRAME: AtomicBool = AtomicBool::new(false);

/// Battery Optimization: Tracks the last time screen changed or a gesture was received (UNIX timestamp seconds)
pub static LAST_ACTIVITY_TIME: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Battery Optimization: Pauses the encoder when the mobile app goes into the background
pub static STREAM_PAUSED: AtomicBool = AtomicBool::new(false);

pub struct MyYuvSource {
    width: usize,
    height: usize,
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
}

use rayon::prelude::*;

impl MyYuvSource {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            y: vec![0; width * height],
            u: vec![0; (width / 2) * (height / 2)],
            v: vec![0; (width / 2) * (height / 2)],
        }
    }

    pub fn update_from_bgra(&mut self, bgra: &[u8], stride_bytes: usize) {
        let width = self.width;
        let u_width = width / 2;
        let v_width = width / 2;

        let y_rows = self.y.par_chunks_exact_mut(width * 2);
        let u_rows = self.u.par_chunks_exact_mut(u_width);
        let v_rows = self.v.par_chunks_exact_mut(v_width);

        y_rows.zip(u_rows).zip(v_rows).enumerate().for_each(|(row_pair, ((y_chunk, u_row), v_row))| {
            let row0 = row_pair * 2;
            let row1 = row0 + 1;
            
            let src_row0 = &bgra[row0 * stride_bytes .. row0 * stride_bytes + width * 4];
            let src_row1 = &bgra[row1 * stride_bytes .. row1 * stride_bytes + width * 4];
            
            let (y_row0, y_row1) = y_chunk.split_at_mut(width);

            for col in 0..width {
                // Row 0
                let b = src_row0[col * 4] as i32;
                let g = src_row0[col * 4 + 1] as i32;
                let r = src_row0[col * 4 + 2] as i32;
                
                let y = (( 66 * r + 129 * g +  25 * b + 128) >> 8) +  16;
                y_row0[col] = y.clamp(0, 255) as u8;
                
                if col % 2 == 0 {
                    let u = ((-38 * r -  74 * g + 112 * b + 128) >> 8) + 128;
                    let v = ((112 * r -  94 * g -  18 * b + 128) >> 8) + 128;
                    
                    u_row[col / 2] = u.clamp(0, 255) as u8;
                    v_row[col / 2] = v.clamp(0, 255) as u8;
                }

                // Row 1 (Y only)
                let b = src_row1[col * 4] as i32;
                let g = src_row1[col * 4 + 1] as i32;
                let r = src_row1[col * 4 + 2] as i32;
                
                let y = (( 66 * r + 129 * g +  25 * b + 128) >> 8) +  16;
                y_row1[col] = y.clamp(0, 255) as u8;
            }
        });
    }
}

impl YUVSource for MyYuvSource {
    fn dimensions(&self) -> (usize, usize) { (self.width, self.height) }
    fn strides(&self) -> (usize, usize, usize) { (self.width, self.width / 2, self.width / 2) }
    fn y(&self) -> &[u8] { &self.y }
    fn u(&self) -> &[u8] { &self.u }
    fn v(&self) -> &[u8] { &self.v }
}

struct SharedFrameState {
    yuv: Option<MyYuvSource>,
    is_new: bool,
}

struct CaptureHandler {
    shared_frame: std::sync::Arc<std::sync::Mutex<SharedFrameState>>,
    last_frame_time: std::time::Instant,
}

impl CaptureHandler {
    fn new(shared_frame: std::sync::Arc<std::sync::Mutex<SharedFrameState>>) -> Self {
        Self {
            shared_frame,
            last_frame_time: std::time::Instant::now(),
        }
    }
}

impl GraphicsCaptureApiHandler for CaptureHandler {
    type Flags = std::sync::Arc<std::sync::Mutex<SharedFrameState>>;
    type Error = Box<dyn std::error::Error + Send + Sync>;

    fn new(ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
        println!("Capture started on monitor.");
        Ok(Self::new(ctx.flags))
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        _capture_control: InternalCaptureControl,
    ) -> Result<(), Self::Error> {
        if !SERVER_RUNNING.load(Ordering::Acquire) {
            return Ok(());
        }

        // Enforce a strict 60 FPS cap for capture (16ms)
        if self.last_frame_time.elapsed().as_millis() < 16 {
            return Ok(());
        }
        self.last_frame_time = std::time::Instant::now();

        let width = frame.width() as usize;
        let height = frame.height() as usize;

        let mut buffer = match frame.buffer() {
            Ok(b) => b,
            Err(e) => { eprintln!("[ERROR] frame.buffer() failed: {:?}", e); return Ok(()); }
        };
        let buffer_slice = buffer.as_raw_buffer();
        if buffer_slice.is_empty() {
            return Ok(());
        }
        let stride_bytes = buffer_slice.len() / height;

        // try_lock prevents backpressure/stalls on the Windows capture pipeline
        if let Ok(mut state) = self.shared_frame.try_lock() {
            let mut needs_init = state.yuv.is_none();
            if let Some(yuv) = &state.yuv {
                if yuv.width != width || yuv.height != height {
                    println!("[INFO] Resolution changed from {}x{} to {}x{}", yuv.width, yuv.height, width, height);
                    needs_init = true;
                }
            }

            if needs_init {
                state.yuv = Some(MyYuvSource::new(width, height));
            }

            if let Some(yuv) = state.yuv.as_mut() {
                yuv.update_from_bgra(buffer_slice, stride_bytes);
                state.is_new = true;
                
                // Update activity time because the screen pixels changed
                if let Ok(sys_time) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
                    crate::LAST_ACTIVITY_TIME.store(sys_time.as_secs(), std::sync::atomic::Ordering::Relaxed);
                }
            }
        }

        Ok(())
    }

    fn on_closed(&mut self) -> Result<(), Self::Error> {
        println!("Capture session closed.");
        Ok(())
    }
}


fn get_tailnet_ip() -> Option<std::net::Ipv4Addr> {
    // Do not search the working directory or PATH for an executable.
    let path = std::path::Path::new(r"C:\Program Files\Tailscale\tailscale.exe");
    let output = std::process::Command::new(path).args(["ip", "-4"]).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let ip = std::str::from_utf8(&output.stdout).ok()?.trim().parse().ok()?;
    pairing::is_tailnet_ipv4(ip).then_some(ip)
}

// Older installs could launch the app at Windows sign-in. Remove that entry
// on upgrade; screen sharing must always be started from the local window.
fn remove_legacy_auto_start() {
    use winreg::enums::*;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(run_key) = hkcu.open_subkey_with_flags(r"Software\Microsoft\Windows\CurrentVersion\Run", KEY_WRITE) {
        let _ = run_key.delete_value("AntigravityRemoteDesktop");
    }
}

struct RemoteDesktopHostApp {
    pairing_code: Option<String>,
    host_ip: Option<std::net::Ipv4Addr>,
    error: Option<&'static str>,
    _tray: Option<tray_icon::TrayIcon>,
}

impl Default for RemoteDesktopHostApp {
    fn default() -> Self {
        remove_legacy_auto_start();

        use tray_icon::{TrayIconBuilder, menu::{Menu, MenuItem}};

        let tray_menu = Menu::new();
        let show_item = MenuItem::new("Show / Hide Window", true, None);
        let stop_item = MenuItem::new("Stop Server & Exit", true, None);
        let show_id = show_item.id().clone();
        let stop_id = stop_item.id().clone();
        tray_menu.append(&show_item).ok();
        tray_menu.append(&stop_item).ok();

        let icon_pixels: Vec<u8> = (0..16*16).flat_map(|_| [0u8, 180u8, 80u8, 255u8]).collect();
        let icon = tray_icon::Icon::from_rgba(icon_pixels, 16, 16).expect("failed to create tray icon");

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(tray_menu))
            .with_tooltip("Efficient Host")
            .with_icon(icon)
            .build()
            .ok();

        std::thread::spawn(move || {
            use tray_icon::menu::MenuEvent;
            loop {
                if let Ok(event) = MenuEvent::receiver().try_recv() {
                    if event.id == show_id {
                        // Signal the window to show itself on next repaint
                        SHOW_WINDOW.store(true, std::sync::atomic::Ordering::Relaxed);
                    } else if event.id == stop_id {
                        SERVER_RUNNING.store(false, std::sync::atomic::Ordering::Relaxed);
                        if let Some(lock) = GLOBAL_CANCEL.get() {
                            if let Ok(mut opt) = lock.lock() {
                                if let Some(token) = opt.take() {
                                    token.cancel();
                                }
                            }
                        }
                        EXIT_REQUESTED.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        });
        
        Self {
            host_ip: None,
            pairing_code: None,
            error: None,
            _tray: tray,
        }
    }
}

impl eframe::App for RemoteDesktopHostApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let is_running = SERVER_RUNNING.load(Ordering::Acquire);
        let ready = is_running && CAPTURE_READY.load(Ordering::Acquire);
        let active = BACKEND_ACTIVE.load(Ordering::Acquire);

        // If tray requested show, make window visible
        if SHOW_WINDOW.load(std::sync::atomic::Ordering::Relaxed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            SHOW_WINDOW.store(false, std::sync::atomic::Ordering::Relaxed);
        }

        // If tray requested full exit
        if EXIT_REQUESTED.load(std::sync::atomic::Ordering::Relaxed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        // Intercept window close (X button)
        if ctx.input(|i| i.viewport().close_requested()) {
            if is_running {
                // If server is running, hide it to the tray
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            } else {
                // If server is stopped, let it fully close
                EXIT_REQUESTED.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
        
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Efficient Host");
            ui.add_space(20.0);
            
            ui.horizontal(|ui| {
                ui.label("Status: ");
                if ready {
                    ui.label(egui::RichText::new("Ready to pair").color(egui::Color32::GREEN));
                } else if is_running {
                    ui.label("Starting display capture…");
                } else if active {
                    ui.label("Stopping capture and closing the connection…");
                } else {
                    ui.label("Stopped");
                }
            });

            ui.add_space(10.0);
            
            if ready {
                if let Some(ip) = self.host_ip {
                    ui.label(format!("Host Tailscale IPv4: {ip}"));
                }
                if let Some(code) = &self.pairing_code {
                    ui.label("One-use pairing code (expires after five minutes):");
                    ui.monospace(code);
                    if ui.button("Hide pairing code").clicked() {
                        self.pairing_code = None;
                    }
                }
            } else if !is_running {
                self.pairing_code = None;
                ui.label("Start sharing manually on your private Tailscale network.");
                let capture_error = HOST_ERROR.lock().ok().and_then(|value| *value);
                if let Some(error) = self.error.or(capture_error) {
                    ui.label(error);
                }
            }

            ui.add_space(20.0);
            if is_running {
                if ui.button("⏹ STOP SERVER").clicked() {
                    SERVER_RUNNING.store(false, std::sync::atomic::Ordering::Relaxed);
                    if let Some(mut opt) = GLOBAL_CANCEL.get().unwrap().lock().ok() {
                        if let Some(token) = opt.take() {
                            token.cancel();
                        }
                    }
                }
            } else if ui.add_enabled(!BACKEND_ACTIVE.load(Ordering::Acquire), egui::Button::new("▶ START SERVER")).clicked() {
                self.error = None;
                if let Ok(mut error) = HOST_ERROR.lock() {
                    *error = None;
                }
                if let Some(ip) = get_tailnet_ip() {
                    if let Some(code) = pairing::generate_code() {
                        match std::net::TcpListener::bind((ip, 8080)).and_then(|listener| {
                            listener.set_nonblocking(true)?;
                            Ok(listener)
                        }) {
                            Ok(listener) => {
                                self.host_ip = Some(ip);
                                self.pairing_code = Some(code.clone());
                                let token = CancellationToken::new();
                                let lock = GLOBAL_CANCEL.get_or_init(|| std::sync::Mutex::new(None));
                                if let Ok(mut slot) = lock.lock() {
                                    *slot = Some(token.clone());
                                    BACKEND_ACTIVE.store(true, Ordering::Release);
                                    SERVER_RUNNING.store(true, Ordering::Release);
                                    if std::thread::Builder::new()
                                        .name("efficient-host".to_owned())
                                        .spawn(move || start_backend(listener, code, token))
                                        .is_err()
                                    {
                                        *slot = None;
                                        SERVER_RUNNING.store(false, Ordering::Release);
                                        BACKEND_ACTIVE.store(false, Ordering::Release);
                                        self.error = Some("Could not start the host worker. Try again.");
                                    }
                                }
                            }
                            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                                self.error = Some("Port 8080 is already in use. Close any other Efficient Host window.");
                            }
                            Err(_) => self.error = Some("Could not bind to the Tailscale interface. Check that Tailscale is connected."),
                        }
                    } else {
                        self.error = Some("Could not generate a pairing code.");
                    }
                } else {
                    self.error = Some("Start Tailscale on this PC before sharing.");
                }
            }

            ui.add_space(10.0);
            ui.separator();
            if is_running {
                ui.small("Close window (X) to minimize to tray. Right-click tray icon to exit.");
            } else {
                ui.small("Close window (X) to fully exit the app.");
            }
        });
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([420.0, 320.0])
            .with_always_on_top()
            .with_close_button(true),
        ..Default::default()
    };
    eframe::run_native(
        "Efficient Host",
        options,
        Box::new(|_cc| Ok(Box::new(RemoteDesktopHostApp::default()))),
    )
}

fn start_backend(listener: std::net::TcpListener, code: String, cancel_token: CancellationToken) {
    let outcome = match tokio::runtime::Runtime::new() {
        Ok(rt) => rt.block_on(async_backend(listener, code, cancel_token)),
        Err(_) => Err("Could not start the host runtime."),
    };
    if let Err(message) = outcome {
        if let Ok(mut error) = HOST_ERROR.lock() {
            *error = Some(message);
        }
    }
    CAPTURE_READY.store(false, Ordering::Release);
    SERVER_RUNNING.store(false, Ordering::Release);
    BACKEND_ACTIVE.store(false, Ordering::Release);
}

async fn async_backend(
    listener: std::net::TcpListener,
    code: String,
    cancel_token: CancellationToken,
) -> Result<(), &'static str> {
    // Initialize activity time
    if let Ok(sys_time) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        LAST_ACTIVITY_TIME.store(sys_time.as_secs(), std::sync::atomic::Ordering::Relaxed);
    }

    if !SERVER_RUNNING.load(Ordering::Acquire) { return Ok(()); }
    let monitors = Monitor::enumerate().map_err(|_| "Could not enumerate Windows displays.")?;
    let target_monitor = monitors.first().cloned()
        .ok_or("No active display found. Wake or connect a monitor and try again.")?;
    let shared_frame = std::sync::Arc::new(std::sync::Mutex::new(SharedFrameState {
        yuv: None,
        is_new: false,
    }));
    let settings = Settings::new(
        target_monitor,
        CursorCaptureSettings::WithCursor,
        DrawBorderSettings::Default,
        SecondaryWindowSettings::Default,
        MinimumUpdateIntervalSettings::Default,
        DirtyRegionSettings::Default,
        ColorFormat::Bgra8,
        std::sync::Arc::clone(&shared_frame),
    );
    let capture = CaptureHandler::start_free_threaded(settings)
        .map_err(|_| "Windows could not start display capture. Unlock the desktop and try again.")?;
    use startup::CaptureStartup;
    let status = startup::wait_for_capture(
        &cancel_token,
        std::time::Duration::from_secs(12),
        || capture.is_finished(),
        || shared_frame.lock().is_ok_and(|frame| frame.yuv.is_some()),
    ).await;
    if status != CaptureStartup::Ready {
        let stopped = capture.stop()
            .map_err(|_| "Windows could not stop display capture. Close the host and reopen it.");
        return stopped.and(match status {
            CaptureStartup::Stopped => Ok(()),
            CaptureStartup::CaptureClosed => Err("Windows display capture closed before the first frame."),
            CaptureStartup::NoFrames => Err("No video frames arrived. Keep the Windows desktop unlocked and try again."),
            CaptureStartup::Ready => Ok(()),
        });
    }

    // Initialize the InputHandler and wrap it in an Arc<Mutex> for thread-safe cross-task sharing
    let input_handler = std::sync::Arc::new(tokio::sync::Mutex::new(input_handler::InputHandler::new()));

    // Initialize the Video Frame Broadcast Channel with a tiny buffer to avoid latency buildup
    let (tx, _rx) = tokio::sync::broadcast::channel(30);
    // Store the new sender in the global slot (update it every time we restart)
    let sender_lock = VIDEO_SENDER.get_or_init(|| std::sync::Mutex::new(None));
    {
        let mut guard = sender_lock.lock().unwrap();
        *guard = Some(tx);
    }

    // Spawn the dedicated encoder pacer thread (30 FPS heartbeat loop)
    let encoder_shared_frame = std::sync::Arc::clone(&shared_frame);
    STREAM_PAUSED.store(false, Ordering::Release);
    FORCE_KEYFRAME.store(true, Ordering::Release);
    let encoder_cancel = cancel_token.clone();
    let encoder_worker = std::thread::spawn(move || {
        let mut encoder: Option<openh264::encoder::Encoder> = None;
        let mut frame_count: u64 = 0;
        let target_interval_active = std::time::Duration::from_millis(33); // ~30 FPS
        let target_interval_idle = std::time::Duration::from_millis(200);  // ~5 FPS

        loop {
            let start_time = std::time::Instant::now();

            if encoder_cancel.is_cancelled() || !crate::SERVER_RUNNING.load(Ordering::Acquire) { return; }
            if STREAM_PAUSED.load(std::sync::atomic::Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(500));
                // When the stream resumes, ensure the first frame is a clean keyframe
                // so the phone's H.264 decoder can immediately decode it.
                FORCE_KEYFRAME.store(true, Ordering::Relaxed);
                continue;
            }

            {
                // Scope for mutex lock
                let mut state = encoder_shared_frame.lock().unwrap();
                let _is_new = state.is_new;
                state.is_new = false;
                
                if let Some(yuv) = &mut state.yuv {
                    if encoder.is_none() {
                        let config = openh264::encoder::EncoderConfig::new()
                            .usage_type(openh264::encoder::UsageType::ScreenContentRealTime)
                            .rate_control_mode(openh264::encoder::RateControlMode::Quality)
                            .max_frame_rate(openh264::encoder::FrameRate::from_hz(30.0));

                        match Encoder::with_api_config(openh264::OpenH264API::from_source(), config) {
                            Ok(enc) => encoder = Some(enc),
                            Err(e) => {
                                eprintln!("[ERROR] Failed to create OpenH264 encoder: {:?}", e);
                            }
                        }
                    }

                    if let Some(enc) = encoder.as_mut() {
                        frame_count += 1;
                        let need_keyframe = frame_count % 300 == 1 || FORCE_KEYFRAME.swap(false, Ordering::Relaxed);

                        if need_keyframe {
                            enc.force_intra_frame();
                        }

                        // Encode the frame (if it hasn't changed, OpenH264 skips it incredibly fast)
                        match enc.encode(yuv) {
                            Ok(bitstream) => {
                                let frame_data = bitstream.to_vec();
                                if !frame_data.is_empty() {
                                    if let Some(sender_lock) = crate::VIDEO_SENDER.get() {
                                        if let Ok(guard) = sender_lock.lock() {
                                            if let Some(tx) = guard.as_ref() {
                                                let _ = tx.send(frame_data);
                                            }
                                        }
                                    }
                                }
                            }
                            Err(e) => {
                                eprintln!("[ERROR] H264 encode failed: {:?}", e);
                            }
                        }
                    }
                }
            }

            let elapsed = start_time.elapsed();
            
            // Check idle throttling (5 seconds of no activity)
            let current_time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
            let last_activity = LAST_ACTIVITY_TIME.load(std::sync::atomic::Ordering::Relaxed);
            let target_interval = if current_time > last_activity + 5 {
                target_interval_idle
            } else {
                target_interval_active
            };

            if elapsed < target_interval {
                std::thread::sleep(target_interval - elapsed);
            }
        }
    });

    CAPTURE_READY.store(true, Ordering::Release);

    let outcome = tokio::select! {
        _ = cancel_token.cancelled() => Ok(()),
        result = webrtc_server::WebRtcSignalingServer::start(listener, input_handler, code, cancel_token.clone()) => {
            result.map_err(|_| "The signaling listener stopped unexpectedly. Start sharing again.")
        },
        _ = async {
            while !capture.is_finished() {
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
        } => Err("Windows display capture ended. Unlock the desktop and start sharing again."),
    };

    CAPTURE_READY.store(false, Ordering::Release);
    cancel_token.cancel();
    // stop() posts a shutdown message and joins the capture thread even if the screen is idle.
    let stopped = capture.stop().map_err(|_| "Windows could not stop display capture. Close the host and reopen it.");
    let encoded = encoder_worker.join().map_err(|_| "The encoder stopped unexpectedly. Reopen Efficient Host.");
    if let Some(mut slot) = VIDEO_SENDER.get().and_then(|slot| slot.lock().ok()) {
        *slot = None;
    }
    stopped.and(encoded).and(outcome)
}
