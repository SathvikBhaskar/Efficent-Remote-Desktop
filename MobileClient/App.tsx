import React, { useState, useRef, useEffect } from 'react';
import {
  SafeAreaView,
  StyleSheet,
  View,
  Text,
  TextInput,
  StatusBar,
  useWindowDimensions,
  Button,
  TouchableOpacity,
  Keyboard,
  ScrollView,
  AppState,
  AppStateStatus,
} from 'react-native';
import AsyncStorage from '@react-native-async-storage/async-storage';
import Clipboard from '@react-native-clipboard/clipboard';
import { RTCPeerConnection, RTCSessionDescription, RTCView, MediaStream } from 'react-native-webrtc';
import { GestureHandlerRootView, Gesture, GestureDetector } from 'react-native-gesture-handler';
import DocumentPicker from 'react-native-document-picker';
export default function App() {
  const [hostIp, setHostIp] = useState('100.x.y.z');
  const [pinCode, setPinCode] = useState('');
  const [remoteStream, setRemoteStream] = useState<MediaStream | null>(null);
  const [status, setStatus] = useState('Disconnected');
  const dataChannelRef = useRef<any>(null);
  const startTouchRef = useRef<any>(null);
  const lastMoveTimeRef = useRef<number>(0);

  const { width: windowWidth, height: windowHeight } = useWindowDimensions();

  // Load saved connection details on startup
  useEffect(() => {
    const loadSettings = async () => {
      try {
        const savedIp = await AsyncStorage.getItem('savedHostIp');
        const savedPin = await AsyncStorage.getItem('savedPinCode');
        if (savedIp) setHostIp(savedIp);
        if (savedPin) setPinCode(savedPin);
      } catch (e) {
        console.error('Failed to load settings', e);
      }
    };
    loadSettings();
  }, []);

  const connectToHost = async () => {
    // Save details for next time
    try {
      await AsyncStorage.setItem('savedHostIp', hostIp);
      await AsyncStorage.setItem('savedPinCode', pinCode);
    } catch (e) {
      console.error('Failed to save settings', e);
    }

    setStatus('Connecting...');
    try {
      const pc = new RTCPeerConnection({ iceServers: [] });

      // Force the SDP offer to include a video media line
      pc.addTransceiver('video', { direction: 'recvonly' });

      // Data Channel for gestures
      const dataChannel = pc.createDataChannel('gestures');
      (dataChannel as any).onopen = () => console.log('Data channel opened!');
      (dataChannel as any).onmessage = (event: any) => {
        try {
          const msg = JSON.parse(event.data);
          if (msg.type === 'clipboard_data') {
            Clipboard.setString(msg.text);
            console.log('Copied text to phone clipboard from PC!');
          }
        } catch (e) {
          // ignore parsing errors
        }
      };
      dataChannelRef.current = dataChannel;

      // Listen for incoming video track
      // IMPORTANT: event.streams[0] is unreliable with recvonly transceivers.
      // We construct the MediaStream manually from the track instead.
      (pc as any).ontrack = (event: any) => {
        console.log('ontrack fired! kind:', event.track.kind, 'streams count:', event.streams.length);
        if (event.track.kind === 'video') {
          console.log('Got video track, building stream manually...');
          // Try streams[0] first, fall back to building our own
          if (event.streams && event.streams[0]) {
            console.log('Using event.streams[0]');
            setRemoteStream(event.streams[0]);
          } else {
            console.log('No streams in event, constructing MediaStream from track');
            const newStream = new MediaStream([event.track]);
            setRemoteStream(newStream);
          }
          setStatus('Connected ✓');
        }
      };

      (pc as any).oniceconnectionstatechange = () => {
        console.log('ICE state:', pc.iceConnectionState);
      };

      (pc as any).onconnectionstatechange = () => {
        console.log('Connection state:', pc.connectionState);
        if (pc.connectionState === 'disconnected' || pc.connectionState === 'failed' || pc.connectionState === 'closed') {
          setRemoteStream(null);
          setStatus('Disconnected');
        }
      };

      // Create offer
      const offer = await pc.createOffer({});
      await pc.setLocalDescription(offer);

      // Wait for ICE gathering to complete before sending the offer
      await new Promise<void>((resolve) => {
        if (pc.iceGatheringState === 'complete') {
          resolve();
        } else {
          (pc as any).onicegatheringstatechange = () => {
            if (pc.iceGatheringState === 'complete') {
              resolve();
            }
          };
          setTimeout(() => resolve(), 5000); // 5 second timeout to allow Tailscale DERP candidates to gather on mobile data
        }
      });

      // Send to Rust host with PIN
      const currentOffer = await pc.localDescription;
      const response = await fetch(`http://${hostIp}:8080/offer?pin=${encodeURIComponent(pinCode)}`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/sdp' },
        body: currentOffer?.sdp || offer.sdp,
      });

      if (!response.ok) {
        throw new Error(`Host Agent returned HTTP ${response.status}`);
      }

      const answerSdp = await response.text();
      console.log('Got SDP answer, length:', answerSdp.length);

      await pc.setRemoteDescription(new RTCSessionDescription({
        type: 'answer',
        sdp: answerSdp,
      }));

      console.log('Remote description set. Waiting for track...');

    } catch (error) {
      console.error(error);
      setStatus(`Connection Failed: ${error}`);
    }
  };

  // --- Gesture Translation Layer ---
  const [lastGesture, setLastGesture] = useState('No gesture yet');

  const sendGesture = (payload: any) => {
    const state = dataChannelRef.current ? dataChannelRef.current.readyState : 'null';
    setLastGesture(`State: ${state} | ${payload.action}`);
    if (dataChannelRef.current && dataChannelRef.current.readyState === 'open') {
      dataChannelRef.current.send(JSON.stringify(payload));
    }
  };

  const [isLocked, setIsLocked] = useState(false);
  const [isMenuOpen, setIsMenuOpen] = useState(false);
  const [isLeftMenuOpen, setIsLeftMenuOpen] = useState(false);
  const [isAppDrawerOpen, setIsAppDrawerOpen] = useState(false);
  const [isBossKeyActive, setIsBossKeyActive] = useState(false);

  const beamFile = async () => {
    try {
      const res = await DocumentPicker.pick({
        type: [DocumentPicker.types.allFiles],
      });
      const file = res[0];
      
      const formData = new FormData();
      formData.append('file', {
        uri: file.uri,
        name: file.name,
        type: file.type,
      } as any);

      setLastGesture(`Beaming ${file.name}...`);
      const response = await fetch(`http://${hostIp}:8080/upload`, {
        method: 'POST',
        body: formData,
        headers: {
          'Content-Type': 'multipart/form-data',
        },
      });

      if (response.ok) {
        setLastGesture(`Beamed ${file.name} successfully!`);
      } else {
        setLastGesture(`Failed to beam file.`);
      }
    } catch (err) {
      if (!DocumentPicker.isCancel(err)) {
        console.error(err);
      }
    }
  };

  const toggleBossKey = () => {
    setIsBossKeyActive(!isBossKeyActive);
    sendGesture({ action: 'toggle_boss_key' });
  };

  const [isKeyboardVisible, setIsKeyboardVisible] = useState(false);
  const [keyboardHeight, setKeyboardHeight] = useState(0);
  const inputRef = useRef<TextInput>(null);

  const [isZoomMode, setIsZoomMode] = useState(false);
  const [isRightClickMode, setIsRightClickMode] = useState(false);
  const isRightClickRef = useRef(false);

  const toggleRightClick = () => {
    const nextVal = !isRightClickMode;
    setIsRightClickMode(nextVal);
    isRightClickRef.current = nextVal;
  };

  const [zoomScale, setZoomScale] = useState(1);
  const [zoomTx, setZoomTx] = useState(0);
  const [zoomTy, setZoomTy] = useState(0);
  const zoomGestureRef = useRef<any>({
    initialDistance: 0,
    initialScale: 1,
    initialTx: 0,
    initialTy: 0,
    lastPanX: 0,
    lastPanY: 0,
    lastTouchCount: 0,
  });

  const isLandscape = windowWidth > windowHeight;

  useEffect(() => {
    const showSub = Keyboard.addListener('keyboardDidShow', (e) => {
      setIsKeyboardVisible(true);
      setKeyboardHeight(e.endCoordinates.height);
    });
    const hideSub = Keyboard.addListener('keyboardDidHide', () => {
      setIsKeyboardVisible(false);
      setKeyboardHeight(0);
      inputRef.current?.blur();
    });
    return () => { showSub.remove(); hideSub.remove(); };
  }, []);

  // --- Battery Optimization: AppState & Keep-Alive ---
  useEffect(() => {
    const appStateSub = AppState.addEventListener('change', (nextAppState: AppStateStatus) => {
      if (nextAppState === 'background' || nextAppState === 'inactive') {
        sendGesture({ action: 'pause_stream' });
      } else if (nextAppState === 'active') {
        sendGesture({ action: 'resume_stream' });
      }
    });

    const pingTimer = setInterval(() => {
      if (dataChannelRef.current && dataChannelRef.current.readyState === 'open') {
        dataChannelRef.current.send(JSON.stringify({ action: 'ping' }));
      }
    }, 3000);

    return () => {
      appStateSub.remove();
      clearInterval(pingTimer);
    };
  }, []);

  const [inputText, setInputText] = useState('');

  const toggleKeyboard = () => {
    inputRef.current?.focus();
  };

  const pushClipboardToPC = async () => {
    const text = await Clipboard.getString();
    sendGesture({ action: 'set_clipboard', text });
  };

  const handleTextChange = (text: string) => {
    // Find common prefix
    let commonPrefixLength = 0;
    const minLength = Math.min(inputText.length, text.length);
    while (commonPrefixLength < minLength && inputText[commonPrefixLength] === text[commonPrefixLength]) {
      commonPrefixLength++;
    }

    // Characters that were deleted (from the end of the previous text)
    const deletedCount = inputText.length - commonPrefixLength;
    for (let i = 0; i < deletedCount; i++) {
      sendGesture({ action: 'key', key: 'Backspace' });
    }

    // Characters that were added
    const newChars = text.slice(commonPrefixLength);
    if (newChars.length > 0) {
      sendGesture({ action: 'type_bulk', text: newChars });
    }
    
    setInputText(text);
  };

  const handleKeyPress = ({ nativeEvent }: any) => {
    // Only use onKeyPress for Backspace/Enter when the input is completely empty,
    // otherwise let onChangeText handle it via diffing.
    if (nativeEvent.key === 'Backspace' && inputText.length === 0) {
      sendGesture({ action: 'key', key: 'Backspace' });
    } else if (nativeEvent.key === 'Enter' && inputText.length === 0) {
      sendGesture({ action: 'key', key: 'Enter' });
    }
  };

  const [viewSize, setViewSize] = useState({ width: 0, height: 0 });

  const getDynamicStyles = () => ({
    iconBtn: {
      width: 40,
      height: 40,
      borderRadius: 20,
    },
    iconText: {
      fontSize: 18,
    },
  });
  const dynStyles = getDynamicStyles();

  const getNormalizedCoords = (locationX: number, locationY: number) => {
    const vw = viewSize.width || windowWidth;
    const vh = viewSize.height || windowHeight;
    const videoRatio = 1920 / 1080;
    const screenRatio = vw / vh;

    // Apply inverse zoom transform to get the real video coordinate
    const cx = vw / 2;
    const cy = vh / 2;
    const invX = (locationX - cx - zoomTx) / zoomScale + cx;
    const invY = (locationY - cy - zoomTy) / zoomScale + cy;

    let videoWidth, videoHeight, offsetX, offsetY;
    
    if (screenRatio > videoRatio) {
      videoHeight = vh;
      videoWidth = vh * videoRatio;
      offsetX = (vw - videoWidth) / 2;
      offsetY = 0;
    } else {
      videoWidth = vw;
      videoHeight = vw / videoRatio;
      offsetX = 0;
      offsetY = (vh - videoHeight) / 2;
    }

    let x = (invX - offsetX) / videoWidth;
    let y = (invY - offsetY) / videoHeight;

    // Clamp between 0 and 1 so out-of-bounds touches map to the edge
    x = Math.max(0, Math.min(1, x));
    y = Math.max(0, Math.min(1, y));

    return { x, y };
  };

  const getDistance = (touches: any[]) => {
    const dx = touches[0].locationX - touches[1].locationX;
    const dy = touches[0].locationY - touches[1].locationY;
    return Math.sqrt(dx * dx + dy * dy);
  };

  const handleZoomGrant = (e: any) => {
    const touches = e.nativeEvent.touches;
    const zg = zoomGestureRef.current;
    zg.lastTouchCount = touches.length;
    if (touches.length === 2) {
      zg.initialDistance = getDistance(touches);
      zg.initialScale = zoomScale;
      zg.initialTx = zoomTx;
      zg.initialTy = zoomTy;
    } else if (touches.length === 1) {
      zg.lastPanX = touches[0].locationX;
      zg.lastPanY = touches[0].locationY;
    }
  };

  const handleZoomMove = (e: any) => {
    const touches = e.nativeEvent.touches;
    const zg = zoomGestureRef.current;
    const vw = viewSize.width || windowWidth;
    const vh = viewSize.height || windowHeight;

    if (touches.length === 2) {
      if (zg.lastTouchCount !== 2) {
        zg.initialDistance = getDistance(touches);
        zg.initialScale = zoomScale;
        zg.initialTx = zoomTx;
        zg.initialTy = zoomTy;
      } else {
        const distance = getDistance(touches);
        let newScale = zg.initialScale * (distance / zg.initialDistance);
        newScale = Math.max(1, Math.min(newScale, 5));
        const maxTx = (vw * newScale - vw) / 2;
        const maxTy = (vh * newScale - vh) / 2;
        setZoomScale(newScale);
        setZoomTx((prev) => Math.max(-maxTx, Math.min(prev, maxTx)));
        setZoomTy((prev) => Math.max(-maxTy, Math.min(prev, maxTy)));
      }
    } else if (touches.length === 1) {
      if (zg.lastTouchCount !== 1) {
        zg.lastPanX = touches[0].locationX;
        zg.lastPanY = touches[0].locationY;
      } else {
        const dx = touches[0].locationX - zg.lastPanX;
        const dy = touches[0].locationY - zg.lastPanY;
        const maxTx = (vw * zoomScale - vw) / 2;
        const maxTy = (vh * zoomScale - vh) / 2;
        setZoomTx((prev) => Math.max(-maxTx, Math.min(prev + dx, maxTx)));
        setZoomTy((prev) => Math.max(-maxTy, Math.min(prev + dy, maxTy)));
        zg.lastPanX = touches[0].locationX;
        zg.lastPanY = touches[0].locationY;
      }
    }
    zg.lastTouchCount = touches.length;
  };

  const handleGrant = (e: any) => {
    if (isLocked) return;
    const { locationX, locationY, touches } = e.nativeEvent;
    
    if (touches.length >= 2) return;

    const { x, y } = getNormalizedCoords(locationX, locationY);
    const now = Date.now();

    if (startTouchRef.current && startTouchRef.current.lastTap) {
       const lastTap = startTouchRef.current.lastTap;
       const dx = locationX - lastTap.x;
       const dy = locationY - lastTap.y;
       if (now - lastTap.time < 500 && Math.sqrt(dx*dx + dy*dy) < 60) {
          if (startTouchRef.current.timer) clearTimeout(startTouchRef.current.timer);
          const btn = isRightClickRef.current ? 'right' : 'left';
          if (isRightClickRef.current) {
             isRightClickRef.current = false;
             setIsRightClickMode(false);
          }
          // OMIT move here! Forcing the second click to happen at the exact same pixel 
          // as the first click guarantees Windows will register it as a double-click.
          sendGesture({ action: 'mousedown', button: btn });
          startTouchRef.current = { ...startTouchRef.current, isMousedown: true, buttonPressed: btn };
          return;
       }
    }

    if (startTouchRef.current?.timer) clearTimeout(startTouchRef.current.timer);
    
    // Delay mousedown by 200ms to check for a 2nd finger (scroll)
    const timer = setTimeout(() => {
       const btn = isRightClickRef.current ? 'right' : 'left';
       if (isRightClickRef.current) {
          isRightClickRef.current = false;
          setIsRightClickMode(false);
       }
       sendGesture({ action: 'move', x, y });
       sendGesture({ action: 'mousedown', button: btn });
       if (startTouchRef.current) {
           startTouchRef.current.isMousedown = true;
           startTouchRef.current.buttonPressed = btn;
       }
    }, 200);
    
    startTouchRef.current = { 
      ...(startTouchRef.current || {}), 
      isMousedown: false,
      startX: locationX,
      startY: locationY,
      timer
    };
  };

  const handleMove = (e: any) => {
    if (isLocked) return;
    const { touches } = e.nativeEvent;
    
    if (touches.length >= 2) {
      if (startTouchRef.current?.timer) {
         clearTimeout(startTouchRef.current.timer);
         startTouchRef.current.timer = undefined;
      }
      
      if (startTouchRef.current?.isMousedown) {
         const btn = startTouchRef.current.buttonPressed || 'left';
         sendGesture({ action: 'mouseup', button: btn });
         startTouchRef.current.isMousedown = false;
      }
      
      if (startTouchRef.current) {
         startTouchRef.current.isTwoFinger = true;
      }
      
      const y1 = touches[0].pageY;
      const y2 = touches[1].pageY;
      const avgY = (y1 + y2) / 2;
      
      if (!startTouchRef.current?.scrollAvgY) {
         startTouchRef.current = { ...(startTouchRef.current || {}), scrollAvgY: avgY, isTwoFinger: true };
      } else {
         const dy = avgY - startTouchRef.current.scrollAvgY;
         const tickThreshold = 8; // Adjust for scroll sensitivity
         if (Math.abs(dy) >= tickThreshold) {
            const ticks = Math.round(dy / tickThreshold); 
            sendGesture({ action: 'scroll', y: ticks });
            // Preserve the remainder so no finger movement is lost
            startTouchRef.current.scrollAvgY += ticks * tickThreshold;
         }
      }
      return;
    }

    const { locationX, locationY } = e.nativeEvent;
    
    // Deadzone check: prevent cursor from jumping immediately if they are slightly 
    // adjusting their first finger while placing down their second finger for scrolling.
    if (!startTouchRef.current?.hasMoved) {
       const startX = startTouchRef.current?.startX ?? locationX;
       const startY = startTouchRef.current?.startY ?? locationY;
       const dx = locationX - startX;
       const dy = locationY - startY;
       if (Math.sqrt(dx*dx + dy*dy) < 15) {
          return; // Still in deadzone
       }
       if (startTouchRef.current) startTouchRef.current.hasMoved = true;
    }

    const nowTime = Date.now();
    if (nowTime - lastMoveTimeRef.current > 30) {
       const { x, y } = getNormalizedCoords(locationX, locationY);
       sendGesture({ action: 'move', x, y });
       lastMoveTimeRef.current = nowTime;
    }
  };

  const handleRelease = (e: any) => {
    if (isLocked) return;
    
    if (startTouchRef.current?.isTwoFinger) {
       if (e.nativeEvent.touches.length === 0) {
           startTouchRef.current = null;
       }
       return;
    }

    const { locationX, locationY } = e.nativeEvent;
    const { x, y } = getNormalizedCoords(locationX, locationY);

    if (startTouchRef.current?.timer) {
       clearTimeout(startTouchRef.current.timer);
       const btn = isRightClickRef.current ? 'right' : 'left';
       if (isRightClickRef.current) {
          isRightClickRef.current = false;
          setIsRightClickMode(false);
       }
       // Fast tap! Send move, mousedown, and mouseup instantly
       sendGesture({ action: 'move', x, y });
       sendGesture({ action: 'mousedown', button: btn });
       sendGesture({ action: 'mouseup', button: btn });
    } else if (startTouchRef.current?.isMousedown) {
       const btn = startTouchRef.current.buttonPressed || 'left';
       sendGesture({ action: 'mouseup', button: btn });
    }

    startTouchRef.current = { 
      lastTap: { time: Date.now(), x: locationX, y: locationY },
      isMousedown: false,
      scrollAvgY: undefined
    };
  };

  const handleTerminate = (e: any) => {
    if (isLocked) return;
    if (startTouchRef.current?.timer) clearTimeout(startTouchRef.current.timer);
    if (startTouchRef.current?.isMousedown) {
       const btn = startTouchRef.current.buttonPressed || 'left';
       sendGesture({ action: 'mouseup', button: btn });
    }
    startTouchRef.current = null;
  };

  return (
    <GestureHandlerRootView style={styles.container}>
      <StatusBar hidden={true} />
      {remoteStream ? (
        // --- WebRTC Receiver & Gesture Surface ---
        <View style={styles.videoContainer}>
          <Text pointerEvents="none" style={{ color: 'lime', fontSize: 12, backgroundColor: 'black', padding: 2, textAlign: 'center' }}>
            {lastGesture}
          </Text>
          <View 
            style={{ flex: 1, marginBottom: keyboardHeight }}
            onLayout={(e) => setViewSize({ width: e.nativeEvent.layout.width, height: e.nativeEvent.layout.height })}
          >
            <View style={[styles.rtcWrapper, { transform: [{ translateX: zoomTx }, { translateY: zoomTy }, { scale: zoomScale }] }]}>
              <RTCView 
                streamURL={remoteStream.toURL()} 
                style={styles.rtcView} 
                objectFit="contain" 
              />
            </View>
            
            {/* TOUCH OVERLAY & DEBUG TEXT */}
            <View 
              style={[StyleSheet.absoluteFill, { backgroundColor: 'transparent' }]}
            onStartShouldSetResponder={() => true}
            onResponderTerminationRequest={() => true}
            onResponderGrant={isZoomMode ? handleZoomGrant : handleGrant}
            onResponderMove={isZoomMode ? handleZoomMove : handleMove}
            onResponderRelease={isZoomMode ? undefined : handleRelease}
            onResponderTerminate={isZoomMode ? undefined : handleTerminate}
          />
          </View>
          
          <TextInput
            ref={inputRef}
            style={styles.hiddenInput}
            value={inputText}
            onChangeText={handleTextChange}
            onKeyPress={handleKeyPress}
            onEndEditing={() => setInputText('')}
            autoCapitalize="none"
            multiline={true}
            disableFullscreenUI={true}
          />
          
          {/* Secondary Action Toolbar: Zoom & Lock & Right Click */}
          {!isKeyboardVisible && (
            <View style={[styles.actionContainer, isLandscape ? { 
              bottom: 4,
              left: 20,
              right: 'auto',
              maxHeight: windowHeight - 16,
              maxWidth: 'auto',
              paddingVertical: 8,
              paddingHorizontal: 6,
              flexDirection: 'column-reverse',
              gap: 10,
            } : { 
              bottom: 90,
              left: 16,
              right: 'auto',
              maxHeight: 'auto',
              maxWidth: windowWidth - 32,
              paddingVertical: 6,
              paddingHorizontal: 8,
              flexDirection: 'row',
              gap: 12,
            }]}>
              <TouchableOpacity onPress={() => setIsLeftMenuOpen(!isLeftMenuOpen)} style={[styles.iconButton, dynStyles.iconBtn, { backgroundColor: isLeftMenuOpen ? 'rgba(33, 150, 243, 0.6)' : 'rgba(255, 255, 255, 0.2)' }]}>
                <Text style={[styles.iconText, dynStyles.iconText]}>☰</Text>
              </TouchableOpacity>
              
              {isLeftMenuOpen && (
                <ScrollView
                  contentContainerStyle={{
                    flexDirection: isLandscape ? 'column-reverse' : 'row',
                    gap: isLandscape ? 10 : 12,
                  }}
                  showsVerticalScrollIndicator={false}
                  showsHorizontalScrollIndicator={false}
                  horizontal={!isLandscape}
                >
                  <TouchableOpacity onPress={() => { setZoomScale(1); setZoomTx(0); setZoomTy(0); }} style={[styles.iconButton, dynStyles.iconBtn, { backgroundColor: Math.abs(zoomScale - 1) > 0.01 ? 'rgba(255, 69, 58, 0.5)' : 'rgba(255, 255, 255, 0.2)' }]}>
                    <Text style={[styles.iconText, { fontSize: isLandscape ? 14 : 16 }]}>1x</Text>
                  </TouchableOpacity>
                  <TouchableOpacity onPress={() => setIsLocked(!isLocked)} style={[styles.iconButton, dynStyles.iconBtn, { backgroundColor: isLocked ? 'rgba(255, 69, 58, 0.2)' : 'rgba(255, 255, 255, 0.1)' }]}>
                    <Text style={[styles.iconText, dynStyles.iconText]}>{isLocked ? "🔒" : "🔓"}</Text>
                  </TouchableOpacity>
                  <TouchableOpacity onPress={toggleRightClick} style={[styles.iconButton, dynStyles.iconBtn, { backgroundColor: isRightClickMode ? 'rgba(52, 199, 89, 0.5)' : 'rgba(255, 255, 255, 0.1)' }]}>
                    <Text style={[styles.iconText, dynStyles.iconText]}>🖱️</Text>
                  </TouchableOpacity>
                  <TouchableOpacity onPress={() => setIsZoomMode(!isZoomMode)} style={[styles.iconButton, dynStyles.iconBtn, { backgroundColor: isZoomMode ? 'rgba(255, 193, 7, 0.4)' : 'rgba(255, 255, 255, 0.1)' }]}>
                    <Text style={[styles.iconText, dynStyles.iconText]}>🔍</Text>
                  </TouchableOpacity>
                  <TouchableOpacity onPress={() => sendGesture({ action: 'alt_tab' })} style={[styles.iconButton, dynStyles.iconBtn, { backgroundColor: 'rgba(255, 255, 255, 0.1)' }]}>
                    <Text style={[styles.iconText, dynStyles.iconText]}>↹</Text>
                  </TouchableOpacity>
                  <TouchableOpacity onPress={() => setIsAppDrawerOpen(!isAppDrawerOpen)} style={[styles.iconButton, dynStyles.iconBtn, { backgroundColor: isAppDrawerOpen ? 'rgba(255, 193, 7, 0.6)' : 'rgba(255, 255, 255, 0.2)' }]}>
                    <Text style={[styles.iconText, dynStyles.iconText]}>🚀</Text>
                  </TouchableOpacity>

                </ScrollView>
              )}
            </View>
          )}

          {!isKeyboardVisible && (
            <View style={[styles.actionContainer, { 
              bottom: isLandscape ? 8 : 16,
              maxHeight: isLandscape ? windowHeight - 32 : 'auto',
              maxWidth: isLandscape ? 'auto' : windowWidth - 32,
              paddingVertical: isLandscape ? 8 : 6,
              paddingHorizontal: isLandscape ? 6 : 8,
              flexDirection: isLandscape ? 'column-reverse' : 'row-reverse',
              gap: isLandscape ? 10 : 12,
            }]}>
              <TouchableOpacity onPress={() => setIsMenuOpen(!isMenuOpen)} style={[styles.iconButton, dynStyles.iconBtn, { backgroundColor: isMenuOpen ? 'rgba(255, 69, 58, 0.2)' : 'rgba(10, 132, 255, 0.4)' }]}>
                <Text style={[styles.iconText, dynStyles.iconText]}>{isMenuOpen ? "✖" : "🛠"}</Text>
              </TouchableOpacity>

              {isMenuOpen && (
                <ScrollView 
                  contentContainerStyle={{ 
                    flexDirection: isLandscape ? 'column-reverse' : 'row-reverse',
                    gap: isLandscape ? 10 : 12,
                  }}
                  showsVerticalScrollIndicator={false}
                  showsHorizontalScrollIndicator={false}
                  horizontal={!isLandscape}
                >
                  <TouchableOpacity onPress={() => { toggleBossKey(); }} style={[styles.iconButton, dynStyles.iconBtn, { backgroundColor: isBossKeyActive ? 'rgba(52, 199, 89, 0.5)' : 'rgba(255, 255, 255, 0.2)' }]}>
                    <Text style={[styles.iconText, dynStyles.iconText]}>🕵️</Text>
                  </TouchableOpacity>
                  <TouchableOpacity onPress={toggleKeyboard} style={[styles.iconButton, dynStyles.iconBtn]}>
                    <Text style={[styles.iconText, dynStyles.iconText]}>⌨️</Text>
                  </TouchableOpacity>
                  <TouchableOpacity onPress={() => sendGesture({ action: 'paste' })} style={[styles.iconButton, dynStyles.iconBtn]}>
                    <Text style={[styles.iconText, dynStyles.iconText]}>📝</Text>
                  </TouchableOpacity>
                  <TouchableOpacity onPress={() => sendGesture({ action: 'copy' })} style={[styles.iconButton, dynStyles.iconBtn]}>
                    <Text style={[styles.iconText, dynStyles.iconText]}>📋</Text>
                  </TouchableOpacity>
                  <TouchableOpacity onPress={() => sendGesture({ action: 'key', key: 'Backspace' })} style={[styles.iconButton, dynStyles.iconBtn]}>
                    <Text style={[styles.iconText, dynStyles.iconText]}>⌫</Text>
                  </TouchableOpacity>
                  <TouchableOpacity onPress={() => sendGesture({ action: 'ctrl_a' })} style={[styles.iconButton, dynStyles.iconBtn]}>
                    <Text style={[styles.iconText, dynStyles.iconText]}>⒜</Text>
                  </TouchableOpacity>
                </ScrollView>
              )}
            </View>
          )}
          {isAppDrawerOpen && (
            <View style={{ position: 'absolute', bottom: isLandscape ? 80 : 100, left: 20, backgroundColor: 'rgba(30,30,30,0.95)', padding: 15, borderRadius: 12, borderWidth: 1, borderColor: '#444' }}>
              <Text style={{color:'#aaa', marginBottom: 10, fontSize: 12, fontWeight: 'bold', alignSelf: 'center'}}>APP DRAWER</Text>
              <TouchableOpacity style={{flexDirection: 'row', alignItems: 'center', marginBottom: 15}} onPress={() => { sendGesture({action: 'launch_app', text: 'brave'}); setIsAppDrawerOpen(false); }}>
                <Text style={{fontSize: 20, marginRight: 10}}>🦁</Text>
                <Text style={{color:'white', fontSize: 16, fontWeight: '500'}}>Brave</Text>
              </TouchableOpacity>
              <TouchableOpacity style={{flexDirection: 'row', alignItems: 'center', marginBottom: 15}} onPress={() => { sendGesture({action: 'launch_app', text: 'whatsapp'}); setIsAppDrawerOpen(false); }}>
                <Text style={{fontSize: 20, marginRight: 10}}>💬</Text>
                <Text style={{color:'white', fontSize: 16, fontWeight: '500'}}>WhatsApp</Text>
              </TouchableOpacity>
              <TouchableOpacity style={{flexDirection: 'row', alignItems: 'center', marginBottom: 15}} onPress={() => { sendGesture({action: 'launch_app', text: 'telegram'}); setIsAppDrawerOpen(false); }}>
                <Text style={{fontSize: 20, marginRight: 10}}>✈️</Text>
                <Text style={{color:'white', fontSize: 16, fontWeight: '500'}}>Telegram</Text>
              </TouchableOpacity>
              <TouchableOpacity style={{flexDirection: 'row', alignItems: 'center', marginBottom: 15}} onPress={() => { sendGesture({action: 'launch_app', text: 'vscode'}); setIsAppDrawerOpen(false); }}>
                <Text style={{fontSize: 20, marginRight: 10}}>💻</Text>
                <Text style={{color:'white', fontSize: 16, fontWeight: '500'}}>VS Code</Text>
              </TouchableOpacity>
              <TouchableOpacity style={{flexDirection: 'row', alignItems: 'center'}} onPress={() => { sendGesture({action: 'launch_app', text: 'explorer'}); setIsAppDrawerOpen(false); }}>
                <Text style={{fontSize: 20, marginRight: 10}}>📁</Text>
                <Text style={{color:'white', fontSize: 16, fontWeight: '500'}}>Explorer</Text>
              </TouchableOpacity>
            </View>
          )}
          
          {isKeyboardVisible && (
            <View style={[styles.keyboardToolbar, { bottom: keyboardHeight }]}>
              <ScrollView 
                horizontal 
                showsHorizontalScrollIndicator={false} 
                contentContainerStyle={styles.toolbarScroll}
                keyboardShouldPersistTaps="always"
              >
                <TouchableOpacity onPress={() => sendGesture({ action: 'win_key' })} style={styles.toolbarSmallBtn}>
                  <Text style={styles.iconText}>🪟</Text>
                </TouchableOpacity>
                <TouchableOpacity onPress={pushClipboardToPC} style={styles.toolbarSmallBtn}>
                  <Text style={styles.iconText}>📤</Text>
                </TouchableOpacity>
                <TouchableOpacity onPress={() => sendGesture({ action: 'get_clipboard' })} style={styles.toolbarSmallBtn}>
                  <Text style={styles.iconText}>📥</Text>
                </TouchableOpacity>
                <TouchableOpacity onPress={() => sendGesture({ action: 'undo' })} style={styles.toolbarSmallBtn}>
                  <Text style={styles.iconText}>↩️</Text>
                </TouchableOpacity>
                <TouchableOpacity onPress={() => sendGesture({ action: 'ctrl_a' })} style={styles.toolbarSmallBtn}>
                  <Text style={styles.iconText}>⒜</Text>
                </TouchableOpacity>
                <TouchableOpacity onPress={() => sendGesture({ action: 'copy' })} style={styles.toolbarSmallBtn}>
                  <Text style={styles.iconText}>📋</Text>
                </TouchableOpacity>
                <TouchableOpacity onPress={() => sendGesture({ action: 'paste' })} style={styles.toolbarSmallBtn}>
                  <Text style={styles.iconText}>📝</Text>
                </TouchableOpacity>
                <TouchableOpacity onPress={() => sendGesture({ action: 'shift_enter' })} style={styles.toolbarBtn}>
                  <Text style={styles.toolbarText}>⇧↵ Shift+Enter</Text>
                </TouchableOpacity>
                <TouchableOpacity onPress={() => { Keyboard.dismiss(); inputRef.current?.blur(); }} style={[styles.toolbarSmallBtn, { backgroundColor: 'rgba(255, 69, 58, 0.2)' }]}>
                  <Text style={styles.iconText}>❌</Text>
                </TouchableOpacity>
              </ScrollView>
            </View>
          )}
        </View>
      ) : (
        // --- Tailscale Handshake UI ---
        <View style={styles.setupContainer}>
          <Text style={styles.title}>Remote Desktop Client</Text>
          <Text style={styles.subtitle}>Direct Peer-to-Peer over Tailscale</Text>
          <Text style={styles.status}>Status: {status}</Text>
          <TextInput
            style={styles.input}
            value={hostIp}
            onChangeText={setHostIp}
            placeholder="Host Tailscale IP (e.g. 100.x.y.z)"
            placeholderTextColor="#888"
            keyboardType="numbers-and-punctuation"
          />
          <TextInput
            style={styles.input}
            value={pinCode}
            onChangeText={setPinCode}
            placeholder="4-Digit PIN"
            placeholderTextColor="#888"
            keyboardType="number-pad"
            secureTextEntry={true}
            maxLength={4}
          />
          <Button title="Connect" onPress={connectToHost} color="#2196F3" />
        </View>
      )}
    </GestureHandlerRootView>
  );
}

const styles = StyleSheet.create({
  container: {
    flex: 1,
    backgroundColor: '#121212',
  },
  setupContainer: {
    flex: 1,
    justifyContent: 'center',
    alignItems: 'center',
    padding: 24,
  },
  title: {
    fontSize: 28,
    color: '#ffffff',
    marginBottom: 8,
    fontWeight: 'bold',
  },
  subtitle: {
    fontSize: 14,
    color: '#bbbbbb',
    marginBottom: 32,
  },
  status: {
    color: '#ff9800',
    marginBottom: 20,
    fontWeight: '600',
  },
  input: {
    width: '100%',
    height: 54,
    backgroundColor: '#2c2c2c',
    color: '#ffffff',
    borderRadius: 8,
    paddingHorizontal: 16,
    marginBottom: 24,
    fontSize: 16,
  },
  videoContainer: {
    flex: 1,
    backgroundColor: '#000',
  },
  rtcWrapper: {
    flex: 1,
  },
  rtcView: {
    flex: 1,
  },
  hiddenInput: {
    position: 'absolute',
    top: 0,
    left: 0,
    width: 1,
    height: 1,
    opacity: 0,
    zIndex: -1,
    color: '#ffffff',
  },

  actionContainer: {
    position: 'absolute',
    bottom: 30,
    right: 16,
    backgroundColor: 'rgba(28, 28, 30, 0.85)',
    borderRadius: 32,
    alignItems: 'center',
    shadowColor: '#000',
    shadowOffset: { width: 0, height: 4 },
    shadowOpacity: 0.3,
    shadowRadius: 5,
    elevation: 8,
  },
  iconButton: {
    width: 48,
    height: 48,
    alignItems: 'center',
    justifyContent: 'center',
    backgroundColor: 'rgba(255, 255, 255, 0.1)',
    borderRadius: 24,
  },
  iconText: {
    fontSize: 22,
    color: '#ffffff',
  },
  keyboardToolbar: {
    position: 'absolute',
    left: 0,
    right: 0,
    height: 56,
    backgroundColor: '#1C1C1E',
    borderTopWidth: 1,
    borderTopColor: '#2C2C2E',
    shadowColor: '#000',
    shadowOffset: { width: 0, height: -2 },
    shadowOpacity: 0.4,
    shadowRadius: 6,
    elevation: 10,
  },
  toolbarScroll: {
    flexDirection: 'row',
    alignItems: 'center',
    paddingHorizontal: 12,
    gap: 12, // Space between buttons
  },
  toolbarSmallBtn: {
    width: 40,
    height: 40,
    borderRadius: 20,
    backgroundColor: 'rgba(255, 255, 255, 0.1)',
    alignItems: 'center',
    justifyContent: 'center',
    marginRight: 12,
  },
  toolbarBtn: {
    paddingHorizontal: 24,
    paddingVertical: 10,
    backgroundColor: '#0A84FF',
    borderRadius: 24,
    flexDirection: 'row',
    alignItems: 'center',
    shadowColor: '#0A84FF',
    shadowOffset: { width: 0, height: 2 },
    shadowOpacity: 0.4,
    shadowRadius: 4,
    elevation: 4,
    marginRight: 12,
  },
  toolbarText: {
    color: '#ffffff',
    fontSize: 16,
    fontWeight: '700',
    letterSpacing: 0.5,
  },
});
