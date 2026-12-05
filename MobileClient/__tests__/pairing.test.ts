import { pairingTarget } from '../pairing';

const testCode = 'A'.repeat(32);

test('accepts a Tailscale address without including the code in the URL', () => {
  expect(pairingTarget(' 100.64.0.0 ', testCode)).toEqual({
    url: 'http://100.64.0.0:8080/offer',
    code: 'a'.repeat(32),
  });
});

test('rejects malformed, non-tailnet and non-IPv4 hosts', () => {
  for (const address of [
    '0.0.0.0',
    '127.0.0.1',
    '192.0.2.1',
    '100.63.255.255',
    '100.128.0.0',
    '100.64.0.256',
    '100.064.0.0',
    '100.64.0.0:443',
    '100.64.0.0/path',
    'example.test',
  ]) {
    expect(pairingTarget(address, testCode)).toBeNull();
  }
});

test('rejects legacy PINs and invalid codes', () => {
  expect(pairingTarget('100.64.0.0', '1111')).toBeNull();
  expect(pairingTarget('100.64.0.0', 'q'.repeat(32))).toBeNull();
});
