use axum::{
    routing::post,
    Router,
    extract::{DefaultBodyLimit, State},
    http::{header, HeaderMap, StatusCode},
};
use serde::Deserialize;
use std::sync::Arc;
use tokio::sync::Mutex;
use webrtc::api::APIBuilder;
use webrtc::peer_connection::configuration::RTCConfiguration;
use webrtc::peer_connection::peer_connection_state::RTCPeerConnectionState;
use webrtc::peer_connection::sdp::session_description::RTCSessionDescription;
use webrtc::data_channel::data_channel_message::DataChannelMessage;
use webrtc::data_channel::RTCDataChannel;
use webrtc::track::track_local::track_local_static_sample::TrackLocalStaticSample;
use webrtc::track::track_local::TrackLocal;
use webrtc::rtp_transceiver::rtp_codec::RTCRtpCodecCapability;
use webrtc::api::media_engine::{MediaEngine, MIME_TYPE_H264};

use crate::input_handler::InputHandler;

// The incoming gesture format from the React Native app
#[derive(Deserialize, Debug)]
pub struct GesturePayload {
    pub action: String,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub button: Option<String>,
    pub key: Option<String>,
    pub text: Option<String>,
}

#[derive(Clone)]
pub struct ServerState {
    pub input_handler: Arc<Mutex<InputHandler>>,
    pairing: Arc<crate::pairing::Pairing>,
    cancel: tokio_util::sync::CancellationToken,
}

pub struct WebRtcSignalingServer;

impl WebRtcSignalingServer {
    pub async fn start(
        listener: std::net::TcpListener,
        input_handler: Arc<Mutex<InputHandler>>,
        code: String,
        cancel_token: tokio_util::sync::CancellationToken,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let state = ServerState {
            input_handler,
            pairing: Arc::new(crate::pairing::Pairing::new(code)),
            cancel: cancel_token.clone(),
        };
        let app = Router::new()
            .route("/offer", post(Self::handle_offer))
            .layer(DefaultBodyLimit::max(64 * 1024))
            .with_state(state);

        let listener = tokio::net::TcpListener::from_std(listener)?;
        axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                cancel_token.cancelled().await;
            })
            .await?;
        Ok(())
    }

    async fn handle_offer(
        State(state): State<ServerState>,
        headers: HeaderMap,
        offer_sdp: String,
    ) -> Result<String, StatusCode> {
        let code = headers.get(header::AUTHORIZATION)
            .and_then(|header| header.to_str().ok())
            .and_then(|header| header.strip_prefix("Bearer "));
        if state.cancel.is_cancelled()
            || !code.is_some_and(|value| state.pairing.accept(value))
        {
            return Err(StatusCode::UNAUTHORIZED);
        }

        println!("Received WebRTC offer!");
        crate::STREAM_PAUSED.store(false, std::sync::atomic::Ordering::Relaxed);
        crate::FORCE_KEYFRAME.store(true, std::sync::atomic::Ordering::Relaxed);

        // 1. Initialize the WebRTC API with H264 codec
        let mut m = MediaEngine::default();
        m.register_default_codecs().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let api = APIBuilder::new().with_media_engine(m).build();

        let config = RTCConfiguration {
            ice_servers: vec![],
            ..Default::default()
        };

        // 2. Create Peer Connection
        let peer_connection = Arc::new(api.new_peer_connection(config).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?);

        let session_cancel = state.cancel.clone();
        let input_cancel = state.cancel.clone();
        // 3. Data Channel handler (gestures from phone)
        peer_connection.on_data_channel(Box::new(move |d: Arc<RTCDataChannel>| {
            println!("New DataChannel {} {}", d.label(), d.id());

            let input_handler_clone = Arc::clone(&state.input_handler);
            let channel_cancel = input_cancel.clone();

            Box::pin(async move {
                d.on_open(Box::new(move || {
                    println!("DataChannel is now OPEN on the Rust side!");
                    Box::pin(async {})
                }));
                
                d.on_close(Box::new(move || {
                    println!("DataChannel is CLOSED.");
                    Box::pin(async {})
                }));

                d.on_error(Box::new(move |err| {
                    println!("DataChannel ERROR: {:?}", err);
                    Box::pin(async {})
                }));

                let d_clone = Arc::clone(&d);
                d.on_message(Box::new(move |msg: DataChannelMessage| -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> {
                    let d_for_task = Arc::clone(&d_clone);
                    if channel_cancel.is_cancelled() {
                        return Box::pin(async {});
                    }
                    let msg_str = String::from_utf8(msg.data.to_vec()).unwrap_or_default();
                    // println!("Received raw WebRTC data: {}", msg_str); // DIAGNOSTIC PRINT

                    match serde_json::from_str::<GesturePayload>(&msg_str) {
                        Ok(gesture) => {
                            // Update activity time for battery optimization
                            if let Ok(sys_time) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
                                crate::LAST_ACTIVITY_TIME.store(sys_time.as_secs(), std::sync::atomic::Ordering::Relaxed);
                            }

                            if gesture.action == "pause_stream" {
                                crate::STREAM_PAUSED.store(true, std::sync::atomic::Ordering::Relaxed);
                                println!("Stream paused by mobile client.");
                            } else if gesture.action == "resume_stream" {
                                crate::STREAM_PAUSED.store(false, std::sync::atomic::Ordering::Relaxed);
                                crate::FORCE_KEYFRAME.store(true, std::sync::atomic::Ordering::Relaxed);
                                println!("Stream resumed by mobile client.");
                            } else if gesture.action == "ping" {
                                // Keep-alive ping, activity time is updated above
                            } else {
                                let handler = Arc::clone(&input_handler_clone);
                                let task_cancel = channel_cancel.clone();
                                tokio::spawn(async move {
                                    let mut h = handler.lock().await;
                                    if task_cancel.is_cancelled() { return; }
                                    match gesture.action.as_str() {
                                    "move" => {
                                        if let (Some(x), Some(y)) = (gesture.x, gesture.y) {
                                            h.move_mouse_normalized(x, y);
                                        }
                                    }
                                "mousedown" => {
                                    h.mousedown(gesture.button.as_deref().unwrap_or("left"));
                                }
                                "mouseup" => {
                                    h.mouseup(gesture.button.as_deref().unwrap_or("left"));
                                }
                                "click" => {
                                    match gesture.button.as_deref() {
                                        Some("right") => h.right_click(),
                                        _ => h.click(),
                                    }
                                }
                                "scroll" => {
                                    if let Some(y) = gesture.y {
                                        h.scroll(y as i32);
                                    }
                                }
                                "toggle_boss_key" => {
                                    h.toggle_boss_key();
                                }
                                "type" => {
                                    if let Some(key) = &gesture.key {
                                        h.type_text(key);
                                    }
                                }
                                "type_bulk" => {
                                    if let Some(text) = &gesture.text {
                                        h.type_text(text);
                                    }
                                }
                                "key" => {
                                    if let Some(key) = &gesture.key {
                                        h.press_key(key);
                                    }
                                }
                                "copy" => {
                                    h.press_ctrl_key('c');
                                }
                                "paste" => {
                                    h.press_ctrl_key('v');
                                }
                                "ctrl_a" => {
                                    h.press_ctrl_key('a');
                                }
                                "shift_enter" => {
                                    h.press_shift_enter();
                                }
                                "alt_tab" => { h.press_alt_tab(); }
                                "win_key" => { h.press_win_key(); }
                                "volume_up" => { h.press_volume_up(); }
                                "volume_down" => { h.press_volume_down(); }
                                "volume_mute" => { h.press_volume_mute(); }
                                "undo" => { h.press_ctrl_key('z'); }

                                "set_clipboard" => {
                                    if let Some(text) = &gesture.text {
                                        if let Ok(mut clipboard) = arboard::Clipboard::new() {
                                            let _ = clipboard.set_text(text.clone());
                                            println!("Set PC clipboard from phone.");
                                        }
                                    }
                                }
                                "get_clipboard" => {
                                    if let Ok(mut clipboard) = arboard::Clipboard::new() {
                                        if let Ok(text) = clipboard.get_text() {
                                            let payload = serde_json::json!({
                                                "type": "clipboard_data",
                                                "text": text
                                            });
                                            let _ = d_for_task.send_text(payload.to_string()).await;
                                            println!("Sent PC clipboard to phone.");
                                        }
                                    }
                                }
                                _ => {}
                            }
                        });
                        }
                        }
                        Err(e) => {
                            println!("Failed to parse JSON: {:?}", e);
                        }
                    }

                    Box::pin(async {})
                }));
            })
        }));

        // 4. Register Video Track
        let video_track = Arc::new(TrackLocalStaticSample::new(
            RTCRtpCodecCapability {
                mime_type: MIME_TYPE_H264.to_owned(),
                sdp_fmtp_line: "level-asymmetry-allowed=1;packetization-mode=1;profile-level-id=42e01f".to_owned(),
                ..Default::default()
            },
            "video".to_owned(),
            "webrtc-rs".to_owned(),
        ));

        let rtp_sender = peer_connection
            .add_track(Arc::clone(&video_track) as Arc<dyn TrackLocal + Send + Sync>)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        // 6. Monitor connection state
        let (done_tx, mut done_rx) = tokio::sync::mpsc::channel::<()>(1);
        peer_connection.on_peer_connection_state_change(Box::new(move |s: RTCPeerConnectionState| {
            println!("Peer Connection State: {}", s);
            // NOTE: Do NOT treat Disconnected as fatal. On mobile networks, WebRTC goes
            // Disconnected temporarily (network hiccup, phone screen dim, etc.) and then
            // self-recovers to Connected. Treating Disconnected as fatal would drop the
            // session before WebRTC has a chance to reconnect the ICE path.
            if s == RTCPeerConnectionState::Failed || s == RTCPeerConnectionState::Closed {
                let _ = done_tx.try_send(());
            }
            Box::pin(async {})
        }));

        // 7. Parse the offer, create answer, gather ICE
        let negotiated = tokio::time::timeout(std::time::Duration::from_secs(8), async {
            let session_desc = RTCSessionDescription::offer(offer_sdp)
                .map_err(|_| StatusCode::BAD_REQUEST)?;
            peer_connection.set_remote_description(session_desc).await
                .map_err(|_| StatusCode::BAD_REQUEST)?;
            let answer = peer_connection.create_answer(None).await
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            let mut gather_complete = peer_connection.gathering_complete_promise().await;
            peer_connection.set_local_description(answer).await
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            let _ = gather_complete.recv().await;
            peer_connection.local_description().await.map(|desc| desc.sdp)
                .ok_or(StatusCode::INTERNAL_SERVER_ERROR)
        }).await;
        let sdp_answer = match negotiated {
            Ok(Ok(value)) => value,
            Ok(Err(status)) => {
                let _ = peer_connection.close().await;
                return Err(status);
            }
            Err(_) => {
                let _ = peer_connection.close().await;
                return Err(StatusCode::GATEWAY_TIMEOUT);
            }
        };

        // 4.5 Listen for RTCP packets (PLI / NACK) and force Keyframes
        tokio::spawn(async move {
            let mut rtcp_buf = vec![0u8; 1500];
            let mut last_keyframe = std::time::Instant::now() - std::time::Duration::from_secs(10);
            while let Ok((_, _)) = rtp_sender.read(&mut rtcp_buf).await {
                if last_keyframe.elapsed().as_secs() >= 2 {
                    // Whenever the receiver reports packet loss, force an immediate Keyframe
                    crate::FORCE_KEYFRAME.store(true, std::sync::atomic::Ordering::Relaxed);
                    last_keyframe = std::time::Instant::now();
                }
            }
        });

        // 5. Spawn video pump from broadcast channel → WebRTC track
        let peer_done = tokio_util::sync::CancellationToken::new();
        let maybe_rx = crate::VIDEO_SENDER.get()
            .and_then(|lock| lock.lock().ok())
            .and_then(|guard| guard.as_ref().map(|tx| tx.subscribe()));
        if let Some(mut rx) = maybe_rx {
            let track_clone = Arc::clone(&video_track);

            let video_done = peer_done.clone();
            tokio::spawn(async move {
                let mut was_failing = false;
                loop {
                    let received = tokio::select! {
                        _ = video_done.cancelled() => break,
                        result = rx.recv() => result,
                    };
                    match received {
                        Ok(frame_data) => {
                            let sample = webrtc::media::Sample {
                                data: bytes::Bytes::from(frame_data),
                                duration: std::time::Duration::from_millis(33),
                                ..Default::default()
                            };
                            if let Err(_e) = track_clone.write_sample(&sample).await {
                                if !was_failing {
                                    // Only force a keyframe on the FIRST failure, not on every
                                    // subsequent one. This prevents a cascade where every failed
                                    // write triggers a 300KB+ keyframe, flooding the mobile link
                                    // and making lag/disconnections far worse.
                                    crate::FORCE_KEYFRAME.store(true, std::sync::atomic::Ordering::Relaxed);
                                    was_failing = true;
                                }
                                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                            } else {
                                // write_sample succeeded — connection is healthy
                                was_failing = false;
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_n)) => {
                            // Encoder outpaced the pump — just drop old frames and continue.
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                            eprintln!("[INFO] Video broadcast channel closed. Stopping pump.");
                            break;
                        }
                    }
                }
            });
        }

        tokio::spawn(async move {
            tokio::select! {
                _ = done_rx.recv() => {},
                _ = session_cancel.cancelled() => {},
            }
            peer_done.cancel();
            let _ = peer_connection.close().await;
        });

        Ok(sdp_answer)
    }
}
