#![windows_subsystem = "windows"]
use eframe::egui;
use tokio_util::sync::CancellationToken;
pub static SERVER_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static SHOW_WINDOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
pub static EXIT_REQUESTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
mod input_handler;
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

/// Multi-Monitor: Tracks the active monitor index to capture
pub static CURRENT_MONITOR_INDEX: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
pub static CHANGE_MONITOR_REQUESTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);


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
        if crate::CHANGE_MONITOR_REQUESTED.swap(false, std::sync::atomic::Ordering::Relaxed) {
            println!("Monitor change requested, stopping capture session...");
            _capture_control.stop();
            return Ok(());
        }

        if !crate::SERVER_RUNNING.load(std::sync::atomic::Ordering::Relaxed) {
            println!("Server stopped, stopping capture session...");
            _capture_control.stop();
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


fn get_host_ip() -> String {
    // 1. Try Tailscale first
    if let Ok(output) = std::process::Command::new("tailscale").args(["ip", "-4"]).output() {
        if output.status.success() {
            let ip = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !ip.is_empty() { return format!("{} (Tailscale)", ip); }
        }
    }
    if let Ok(output) = std::process::Command::new("C:\\Program Files\\Tailscale\\tailscale.exe").args(["ip", "-4"]).output() {
        if output.status.success() {
            let ip = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !ip.is_empty() { return format!("{} (Tailscale)", ip); }
        }
    }
    // 2. Try parsing ipconfig for any valid IPv4
    if let Ok(output) = std::process::Command::new("ipconfig").output() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut fallback_ip = None;
        for line in stdout.lines() {
            if line.contains("IPv4 Address") || line.contains("IPv4") {
                if let Some(ip_part) = line.split(":").nth(1) {
                    let ip = ip_part.trim().to_string();
                    if ip.starts_with("100.") {
                        return format!("{} (Tailscale)", ip);
                    } else if ip.starts_with("192.168.") || ip.starts_with("10.") || ip.starts_with("172.") {
                        fallback_ip = Some(format!("{} (Wi-Fi/LAN)", ip));
                    }
                }
            }
        }
        if let Some(ip) = fallback_ip {
            return ip;
        }
    }
    "Offline / No Network".to_string()
}

fn check_auto_start() -> bool {
    use winreg::enums::*;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(run_key) = hkcu.open_subkey(r#"Software\Microsoft\Windows\CurrentVersion\Run"#) {
        let val: Result<String, _> = run_key.get_value("AntigravityRemoteDesktop");
        return val.is_ok();
    }
    false
}

fn set_auto_start(enable: bool) {
    use winreg::enums::*;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(run_key) = hkcu.open_subkey_with_flags(r#"Software\Microsoft\Windows\CurrentVersion\Run"#, KEY_WRITE) {
        if enable {
            if let Ok(exe_path) = std::env::current_exe() {
                let _ = run_key.set_value("AntigravityRemoteDesktop", &exe_path.to_string_lossy().to_string());
            }
        } else {
            let _ = run_key.delete_value("AntigravityRemoteDesktop");
        }
    }
}

fn get_config_path() -> std::path::PathBuf {
    if let Ok(mut path) = std::env::current_exe() {
        path.set_file_name("efficent_config.txt");
        path
    } else {
        std::path::PathBuf::from("efficent_config.txt")
    }
}

fn load_pin() -> String {
    std::fs::read_to_string(get_config_path()).unwrap_or_else(|_| "1234".to_string()).trim().to_string()
}

fn save_pin(pin: &str) {
    let _ = std::fs::write(get_config_path(), pin);
}

struct RemoteDesktopHostApp {
    host_ip: String,
    pin: String,
    _tray: Option<tray_icon::TrayIcon>,
}

impl Default for RemoteDesktopHostApp {
    fn default() -> Self {
        let pin = load_pin();
        
        let auto_start = check_auto_start();
        if auto_start {
            SERVER_RUNNING.store(true, std::sync::atomic::Ordering::Relaxed);
            let token = CancellationToken::new();
            GLOBAL_CANCEL.get_or_init(|| std::sync::Mutex::new(None));
            if let Some(lock) = GLOBAL_CANCEL.get() {
                if let Ok(mut opt) = lock.lock() {
                    *opt = Some(token.clone());
                }
            }
            let current_pin = pin.clone();
            std::thread::spawn(move || {
                start_backend(current_pin, token);
            });
        }
        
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
            host_ip: get_host_ip(),
            pin,
            _tray: tray,
        }
    }
}

impl eframe::App for RemoteDesktopHostApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let is_running = SERVER_RUNNING.load(std::sync::atomic::Ordering::Relaxed);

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
                if is_running {
                    ui.label(egui::RichText::new("ONLINE").color(egui::Color32::GREEN));
                } else {
                    ui.label(egui::RichText::new("OFFLINE").color(egui::Color32::RED));
                }
            });

            ui.add_space(10.0);
            
            if is_running {
                ui.label(format!("🔑 PIN: {}", self.pin));
            } else {
                ui.horizontal(|ui| {
                    ui.label("🔑 PIN: ");
                    if ui.text_edit_singleline(&mut self.pin).changed() {
                        save_pin(&self.pin);
                    }
                });
            }
            ui.label(format!("🌐 Host IP: {}", self.host_ip));
            
            ui.add_space(10.0);
            let mut auto_start = check_auto_start();
            if ui.checkbox(&mut auto_start, "Start with Windows").changed() {
                set_auto_start(auto_start);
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
            } else {
                if ui.button("▶ START SERVER").clicked() {
                    SERVER_RUNNING.store(true, std::sync::atomic::Ordering::Relaxed);
                    let current_pin = self.pin.clone();
                    let token = CancellationToken::new();
                    GLOBAL_CANCEL.get_or_init(|| std::sync::Mutex::new(None));
                    if let Some(lock) = GLOBAL_CANCEL.get() {
                        if let Ok(mut opt) = lock.lock() {
                            *opt = Some(token.clone());
                        }
                    }
                    std::thread::spawn(move || {
                        start_backend(current_pin, token);
                    });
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
            .with_inner_size([320.0, 260.0])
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

pub fn start_backend(pin: String, cancel_token: CancellationToken) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let _ = async_backend(pin, cancel_token).await;
    });
}

async fn async_backend(pin: String, cancel_token: CancellationToken) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    println!("============================================");
    println!("🔐 CONNECTION PIN: {}", pin);
    println!("============================================");

    // Initialize activity time
    if let Ok(sys_time) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        LAST_ACTIVITY_TIME.store(sys_time.as_secs(), std::sync::atomic::Ordering::Relaxed);
    }

    if !crate::SERVER_RUNNING.load(std::sync::atomic::Ordering::Relaxed) { return Ok(()); } // fixed below
        let monitors = Monitor::enumerate()?;
    println!("Found {} monitors.", monitors.len());
    
    let shared_frame = std::sync::Arc::new(std::sync::Mutex::new(SharedFrameState {
        yuv: None,
        is_new: false,
    }));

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
    std::thread::spawn(move || {
        let mut encoder: Option<openh264::encoder::Encoder> = None;
        let mut frame_count: u64 = 0;
        let target_interval_active = std::time::Duration::from_millis(33); // ~30 FPS
        let target_interval_idle = std::time::Duration::from_millis(200);  // ~5 FPS

        loop {
            let start_time = std::time::Instant::now();

            if !crate::SERVER_RUNNING.load(std::sync::atomic::Ordering::Relaxed) { return; }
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

    // Start the WebRTC signaling server in a background task
    let signaling_input_handler = std::sync::Arc::clone(&input_handler);
    tokio::spawn(async move {
        if let Err(e) = webrtc_server::WebRtcSignalingServer::start(signaling_input_handler, pin, cancel_token.clone()).await {
            eprintln!("Signaling server failed: {}", e);
        }
    });

    let main_shared_frame = std::sync::Arc::clone(&shared_frame);

    // Block the main thread with an infinite loop to restart capture sessions upon monitor change
    loop {
        let active_idx = CURRENT_MONITOR_INDEX.load(std::sync::atomic::Ordering::Relaxed);
        if !crate::SERVER_RUNNING.load(std::sync::atomic::Ordering::Relaxed) { return Ok(()); } // fixed below
        
        let monitors = match Monitor::enumerate() {
            Ok(m) => m,
            Err(e) => {
                eprintln!("Failed to enumerate monitors: {:?}. Retrying in 1s...", e);
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                continue;
            }
        };
        
        if monitors.is_empty() {
            eprintln!("No monitors found! Retrying in 1s...");
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            continue;
        }

        let target_monitor = monitors.get(active_idx % monitors.len()).cloned().unwrap_or_else(|| monitors[0].clone());
        println!("Targeting Monitor {} (out of {}) for capture...", active_idx % monitors.len(), monitors.len());

        let settings = Settings::new(
            target_monitor,
            CursorCaptureSettings::WithCursor, 
            DrawBorderSettings::WithoutBorder,
            SecondaryWindowSettings::Default,
            MinimumUpdateIntervalSettings::Default,
            DirtyRegionSettings::Default,
            ColorFormat::Bgra8,
            std::sync::Arc::clone(&main_shared_frame),
        );

        match CaptureHandler::start(settings) {
            Ok(_) => {
                println!("Capture session ended gracefully (likely monitor switch).");
            }
            Err(e) => {
                eprintln!("Capture session error: {:?}. Retrying in 1s...", e);
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            }
        }
    }
}
