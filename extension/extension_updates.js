/* Shared by the MV3 worker and popup; reads only this extension's own files. */
(() => {
  const NAME = 'Tentamus Lab Assistant';
  let checking = false;
  let reloading = false;
  function newer(a, b) {
    const x = String(a).split('.').map(Number), y = String(b).split('.').map(Number);
    if (x.some(n => !Number.isInteger(n) || n < 0) || y.some(n => !Number.isInteger(n) || n < 0)) return false;
    for (let i = 0; i < Math.max(x.length, y.length); i++) {
      if ((x[i] || 0) !== (y[i] || 0)) return (x[i] || 0) > (y[i] || 0);
    }
    return false;
  }
  async function check() {
    if (checking || reloading) return false;
    checking = true;
    try {
      const current = chrome.runtime.getManifest();
      const stateResponse = await fetch(chrome.runtime.getURL('update-state.json'), { cache: 'no-store' });
      if (!stateResponse.ok) return false;
      const state = await stateResponse.json();
      if (state.ready !== true) return false;
      const response = await fetch(chrome.runtime.getURL('manifest.json'), { cache: 'no-store' });
      if (!response.ok) return false;
      const disk = await response.json();
      // Setup publishes this file last, after all extension files are verified.
      if (state.version !== disk.version || disk.name !== NAME || disk.manifest_version !== 3 || !(newer(disk.version, current.version) || (state.rollback === true && newer(current.version, disk.version)))) return false;
      reloading = true;
      chrome.runtime.reload();
      return true;
    } catch (_) {
      reloading = false;
      // A concurrent atomic publish or a stopped browser can be retried later.
      return false;
    } finally { checking = false; }
  }
  globalThis.TentamusExtensionUpdates = { check, newer, state: () => ({ checking, reloading }) };
})();
