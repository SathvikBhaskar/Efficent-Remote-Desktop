import React from 'react';
import ReactTestRenderer from 'react-test-renderer';
import { Button, Text } from 'react-native';
import AsyncStorage from '@react-native-async-storage/async-storage';
import App from '../App';

jest.mock('@react-native-async-storage/async-storage', () => ({
  removeItem: jest.fn().mockResolvedValue(undefined),
}));
jest.mock('@react-native-clipboard/clipboard', () => ({}));
jest.mock('react-native-webrtc', () => ({}));
jest.mock('react-native-gesture-handler', () => {
  const { View } = require('react-native');
  return { GestureHandlerRootView: View };
});

test('opens without an address or code and clears legacy connection data', async () => {
  let renderer!: ReactTestRenderer.ReactTestRenderer;
  await ReactTestRenderer.act(async () => {
    renderer = ReactTestRenderer.create(<App />);
  });
  expect(AsyncStorage.removeItem).toHaveBeenCalledWith('savedPinCode');
  expect(AsyncStorage.removeItem).toHaveBeenCalledWith('savedHostIp');
  await ReactTestRenderer.act(async () => {
    renderer.root.findByType(Button).props.onPress();
  });
  expect(renderer.root.findAllByType(Text).map(node => node.props.children).flat())
    .toContain('Enter a Tailscale IPv4 and the full 32-character pairing code.');
  await ReactTestRenderer.act(async () => { renderer.unmount(); });
});
