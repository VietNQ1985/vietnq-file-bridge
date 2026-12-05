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
