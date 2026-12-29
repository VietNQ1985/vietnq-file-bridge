importScripts('extension_updates.js');
const UPDATE_ALARM = 'tentamus-check-installed-extension';
async function start() {
  await chrome.alarms.create(UPDATE_ALARM, { periodInMinutes: 1 });
  await TentamusExtensionUpdates.check();
}
chrome.runtime.onInstalled.addListener(start);
chrome.runtime.onStartup.addListener(start);
chrome.alarms.onAlarm.addListener(alarm => {
  if (alarm.name === UPDATE_ALARM) void TentamusExtensionUpdates.check();
});
// Recreate the alarm if the browser discarded it, including worker restarts.
void start();

chrome.commands.onCommand.addListener(async (command, tab) => {
  if (command !== 'translate-selection' || !tab?.id || !/^https?:/.test(tab.url)) return;
  await chrome.scripting.executeScript({target: {tabId: tab.id}, files: ['translation.js']});
});

chrome.runtime.onMessage.addListener((message, sender, respond) => {
  if (message?.type !== 'tentamus-translation' || !sender.tab || sender.id !== chrome.runtime.id) return;
  fetch('http://127.0.0.1:47892/api/gemini/raw', {
    method: 'POST', headers: {'Content-Type':'application/json'},
    body: JSON.stringify(message.body)
  }).then(r => r.json()).then(respond, () => respond({ok:false, error:'Hãy mở Tentamus Lab Assistant rồi thử lại.'}));
  return true;
});
