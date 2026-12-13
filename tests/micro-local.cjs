const fs = require('fs');
const path = require('path');
const vm = require('vm');
const assert = require('assert');
const crypto = require('crypto');

class Element {
  constructor(tag = 'div') {
    this.tagName = tag;
    this.children = [];
    this.style = {};
    this.dataset = {};
    this.listeners = {};
    this.value = '';
    this.hidden = false;
    this.disabled = false;
    this.checked = false;
    this.clientWidth = 800;
    this.classList = {
      contains: () => false,
      toggle() {},
      add() {},
      remove() {}
    };
  }
  after(node) { this.next = node; }
  append(...nodes) { this.children.push(...nodes); }
  replaceChildren(...nodes) { this.children = nodes; }
  setAttribute() {}
  removeAttribute() {}
  addEventListener(name, handler) { this.listeners[name] = handler; }
  getBoundingClientRect() { return { width: 800, height: 500, left: 0, top: 0 }; }
  querySelectorAll() { return []; }
}

const elements = new Map();
function element(id) {
  if (!elements.has(id)) elements.set(id, new Element());
  return elements.get(id);
}
const payloads = [];
let savedPreference = false, rejectPreference = false;
const candidate = {
  path: 'C:/local-test.pdf',
  oldName: 'local-test.pdf',
  name: 'DL-Coliforms-MPN-ISO 4831-2006-01122026.pdf',
  nameSource: 'local-ocr',
  ocrInfo: {printedCodes:['29-123456'],penSamples:[{suggestion:'?9-876543',preview:'data:image/png;base64,cGVu'}]},
  datePreview: 'data:image/png;base64,cHJldmlldw==',
  requiresReview: true,
  dateNeedsReview: true,
  fields: {
    mode: 'DL',
    analyte: 'Coliforms',
    unit: 'MPN',
    method: 'ISO 4831-2006',
    date: '01122026'
  }
};
const context = {
  document: {
    getElementById: element,
    createElement: tag => new Element(tag),
    createDocumentFragment: () => new Element('fragment'),
    querySelectorAll: () => []
  },
  localStorage: { getItem: () => null, setItem() {} },
  crypto,
  BRIDGE_URL: '',
  BridgeScanClient: class {
    async run(payload) {
      assert.equal('useLocalVision' in payload, false);
      payloads.push(payload);
      return { ok: true, items: [{...structuredClone(candidate),path:payload.files[0]}] };
    }
    cancel() {}
  },
  bridgeFetch: async (url, opts) => {
    if (url === '/api/records/micro-preference') {
      if (rejectPreference) throw Error('offline');
      if (opts.method === 'POST') savedPreference = JSON.parse(opts.body).enabled;
      return {ok: true, json: async () => ({ok:true,enabled:savedPreference})};
    }
    return ({
    ok: true,
    json: async () => ({
      ok: true, page: 0, pageCount: 1, canUndo: false, image: 'local-test'
    })
  }); },
  Image: class { async decode() {} },
  MutationObserver: class { observe() {} },
  ResizeObserver: class { observe() {} },
  addEventListener() {},
  setTimeout,
  clearTimeout,
  console,
  structuredClone
};
context.window = context;
context.globalThis = context;
vm.createContext(context);
vm.runInContext(
  fs.readFileSync(path.join(__dirname, '../assets/micro_records.js'), 'utf8'),
  context
);

(async () => {
  const checkbox = element('microUseGemini');
  assert.strictEqual(await context.TentamusMicroRecords.geminiEnabled(), false);
  checkbox.checked = true;
  await checkbox.onchange();
  assert.strictEqual(savedPreference, true);
  await context.TentamusMicroRecords.addPdf([candidate.path]);
  assert.equal(payloads[0].useGemini, true);
  checkbox.checked = false;
  checkbox.onchange(); // a scan must wait for a pending change
  await context.TentamusMicroRecords.addPdf(['C:/second.pdf']);
  assert.equal(payloads[1].useGemini, false);
  assert.strictEqual(savedPreference, false);
  rejectPreference = true;
  checkbox.checked = true;
  await checkbox.onchange();
  assert.strictEqual(await context.TentamusMicroRecords.geminiEnabled(), false);
  rejectPreference = false;
  const row = context.TentamusMicroRecords.rows()[0];
  assert.equal(row.checked, false);
  assert.equal(element('microSave').disabled, true);
  assert.equal(element('microDateReview').hidden, false);
  assert.equal(element('microDateImage').src, candidate.datePreview);
  const samples = element('microReadInfo').next;
  assert.equal(samples.open, false);
  assert.match(samples.children[0].textContent, /1 mã in.*1 dòng viết tay/);
  assert.equal(samples.children[1].textContent, '29-123456');
  assert.match(samples.children[2].children[0].textContent, /[?]9-876543/);
  assert.equal(samples.children[2].children[1].src, 'data:image/png;base64,cGVu');
  assert.equal(row.name, candidate.name);
  assert.equal(element('microFieldDate').value, '01122026');
  element('microSelectAll').checked = true;
  element('microSelectAll').onchange();
  assert.equal(row.name, candidate.name);
  assert.equal(element('microSave').disabled, true);
  assert.equal(row.checked, false);
  element('microFieldUnit').listeners.input();
  assert.equal(row.requiresReview, true);
  assert.equal(row.checked, false);
  element('microFieldDate').value = '31/02/2026';
  element('microFieldDate').listeners.input();
  assert.equal(row.checked, false);
  assert.equal(row.name, '');
  element('microFieldDate').value = '02/12/2026';
  element('microFieldDate').listeners.input();
  assert.equal(row.requiresReview, false);
  assert.equal(row.checked, true);
  assert(row.name.endsWith('02122026.pdf'));
  assert.equal(element('microSave').disabled, false);
  const waiting = context.TentamusMicroRecords.rows()[1];
  assert.equal(waiting.requiresReview, true);
  element('microSelectAll').checked = false;
  element('microSelectAll').onchange();
  assert.equal(row.checked, false);
  element('microSelectAll').checked = true;
  element('microSelectAll').onchange();
  assert.equal(row.checked, true);
  assert.equal(waiting.checked, false);
  assert.equal(element('microSelectAll').checked, true);
  const one = element('microRows').children[0].children[1].children[0];
  one.checked = true;
  one.onchange();
  assert.equal(waiting.checked, true);
  one.checked = false;
  one.onchange();
  const tool=context.TentamusMicroRecords;
  const editedName=row.name;
  await tool.openFile('C:\\SECOND.pdf');
  assert.equal(tool.current().path,'C:/second.pdf');
  assert.equal(payloads.length,2);
  await tool.openFile('C:\\Lab\\CT-LCT-VS\\third.pdf');
  assert.equal(tool.current().path,'C:\\Lab\\CT-LCT-VS\\third.pdf');
  assert.equal(payloads.length,3);
  assert.equal(payloads[2].microOnly,true);
  assert.equal(payloads[2].useGemini,false);
  assert.equal(tool.current().checked,false);
  await tool.openFile(candidate.path);
  assert.equal(tool.current().name,editedName);
  assert.equal(tool.rows().length,3);
  assert.equal(payloads.length,3);
  // A repeat scan after switching off must discard any prior Gemini status.
  row.geminiRepair = {resolved:true,fields:['date']};
  row.model = 'previous';
  row.aiNote = 'previous';
  await element('microAnalyze').onclick();
  assert.strictEqual(payloads[3].useGemini, false);
  assert.strictEqual(row.geminiRepair, null);
  assert.strictEqual(row.aiNote, '');
  assert.strictEqual(row.model, '');
  assert.strictEqual(row.checked, false);
  checkbox.checked = true;
  await checkbox.onchange();
  await element('microAnalyzeAll').onclick();
  assert.strictEqual(payloads[4].useGemini, true);
  assert.strictEqual(payloads[4].forceRefresh, true);
  // A new view must honor the saved per-account value even when its checkbox starts off.
  checkbox.checked = false;
  vm.runInContext(fs.readFileSync(path.join(__dirname, '../assets/micro_records.js'), 'utf8'),context);
  assert.strictEqual(await context.TentamusMicroRecords.geminiEnabled(), true);
  assert.strictEqual(checkbox.checked, true);
  console.log('PASS per-user opt-in, reload, repeat scans, review, date validation and Explorer handoff');
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
