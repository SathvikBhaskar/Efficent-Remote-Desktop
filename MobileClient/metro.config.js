const { getDefaultConfig, mergeConfig } = require('@react-native/metro-config');
const path = require('path');
const fs = require('fs');

/**
 * Metro configuration
 * https://reactnative.dev/docs/metro
 *
 * @type {import('@react-native/metro-config').MetroConfig}
 */

// When building from the X: virtual drive, Metro can't scan the drive root.
// We resolve the real project root and add X: as a watch folder so bundles resolve correctly.
const realRoot = __dirname;
const watchFolders = [];

// If running under a virtual drive (e.g. X:\android\gradlew), add the drive root
try {
  const xRoot = 'X:\\';
  if (fs.existsSync(xRoot)) {
    watchFolders.push(xRoot);
  }
} catch (e) {}

const config = {
  watchFolders,
  resolver: {
    nodeModulesPaths: [path.resolve(realRoot, 'node_modules')],
  },
};

module.exports = mergeConfig(getDefaultConfig(realRoot), config);
