const st = document.getElementById('st');
void globalThis.TentamusExtensionUpdates?.check();
async function checkBridge() {
  st.textContent = 'Đang kiểm tra…';
  st.classList.remove('on');
  try {
    const res = await fetch('http://127.0.0.1:47892/api/ping');
    const data = await res.json();
    if (data && data.ok) {
      st.textContent = 'Bridge ON v' + (data.version || '');
      st.classList.add('on');
      return;
    }
  } catch (_) {}
  st.textContent = 'Bridge OFF';
}
document.getElementById('openTab').onclick = () => chrome.tabs.create({ url: 'http://127.0.0.1:47892/' });
document.getElementById('openDesktop').onclick = async () => {
  try {
    const response = await fetch('http://127.0.0.1:47892/api/desktop/open', {
      method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ view: 'current' })
    });
    const data = await response.json();
    if (data.ok) { window.close(); return; }
  } catch (_) {}
  st.textContent = 'Hãy mở EXE bản 4.7.0 trở lên';
};
document.getElementById('recheck').onclick = checkBridge;
checkBridge();
