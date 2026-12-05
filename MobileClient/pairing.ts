export function pairingTarget(address: string, pairingCode: string) {
  const parts = address.trim().split('.');
  if (
    parts.length !== 4 ||
    !parts.every(part => /^(0|[1-9][0-9]{0,2})$/.test(part) && Number(part) <= 255)
  ) {
    return null;
  }

  const [first, second] = parts.map(Number);
  const code = pairingCode.trim().toLowerCase();
  if (first !== 100 || second < 64 || second > 127 || !/^[0-9a-f]{32}$/.test(code)) {
    return null;
  }

  return { url: `http://${parts.join('.')}:8080/offer`, code };
}
