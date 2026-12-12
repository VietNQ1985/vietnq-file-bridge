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
const candidate = {
  path: 'C:/local-test.pdf',
  oldName: 'local-test.pdf',
  name: 'DL-Coliforms-MPN-ISO 4831-2006-01122026.pdf',
  nameSource: 'local-ocr',
  datePreview: 'data:image/png;base64,cHJldmlldw==',
  requiresReview: true,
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
  bridgeFetch: async () => ({
    ok: true,
    json: async () => ({
      ok: true, page: 0, pageCount: 1, canUndo: false, image: 'local-test'
    })
  }),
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
  element('microUseGemini').checked = true;
  await context.TentamusMicroRecords.addPdf([candidate.path]);
  assert.equal(payloads[0].useGemini, true);
  element('microUseGemini').checked = false;
  await context.TentamusMicroRecords.addPdf(['C:/second.pdf']);
  assert.equal(payloads[1].useGemini, false);
  const row = context.TentamusMicroRecords.rows()[0];
  assert.equal(row.checked, false);
  assert.equal(element('microSave').disabled, true);
  assert.equal(element('microDateReview').hidden, false);
  assert.equal(element('microDateImage').src, candidate.datePreview);
  assert.equal(element('microFieldDate').value, '01122026');
  element('microSelectAll').checked = true;
  element('microSelectAll').onchange();
  assert.equal(row.name, candidate.name);
  assert.equal(element('microSave').disabled, false);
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
  console.log('PASS local OCR, review, date validation and Explorer handoff without losing edits or rescanning');
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
