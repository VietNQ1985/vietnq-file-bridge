const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const path = require('node:path');
const root = path.resolve(__dirname,'..');
const html = fs.readFileSync(path.join(root,'assets/viewer_v2.html'),'utf8');
const script = fs.readFileSync(path.join(root,'assets/standalone_ocr.js'),'utf8');
assert.match(html, /data-tab="standalone-ocr"/);
assert.match(html, /#tab-standalone-ocr\{[^}]*flex-direction:column/);
assert.match(html, /class="ocr-card ocr-result"/);
assert.match(html, /#standOcrOutput\{[^}]*width:100%/);
assert.match(html, /\.ocr-actions>\.btn\{[^}]*flex:0 0 auto/);
const input = html.match(/<input id="standOcrFiles"[^>]*>/)[0];
assert.match(input, /multiple/);
assert.doesNotMatch(html.match(/<input id="standOcrGemini"[^>]*>/)[0], /\bchecked\b/);
assert.doesNotMatch(input, /accept/);
const elements = {};
class Element {
  constructor() { this.value = ''; this.children = []; this.files = []; this.handlers = {}; this.textContent = ''; }
  addEventListener(name,handler) { this.handlers[name] = handler; }
  fire(name) { return this.handlers[name](); }
  append(child) { this.children.push(child); }
  replaceChildren() { this.children = []; }
  click() { this.clicked = true; }
  remove() {}
  removeAttribute(name) { delete this[name]; }
  setAttribute(name, value) { this[name] = value; }
}
const get = id => elements[id] ||= new Element();
const network = [];
let encodeCount = 0, copied = '', saved;
const normalBitmap = () => ({width:6000,height:4800,close(){}});
let onRequest, saveMode = 'cancel', previewFails = false;
const revoked = []; let objectId = 0;
vm.runInNewContext(script, {
  URLSearchParams, Set, Blob, Error, Promise, setTimeout: () => 0,
  URL:{createObjectURL(blob){ saved = blob; return 'blob:test'+(++objectId); }, revokeObjectURL(url){ revoked.push(url); }},
  navigator:{clipboard:{writeText: async text => { copied = text; }}},
  document:{getElementById:get,body:new Element(),createElement(tag){
    if (tag !== 'canvas') return new Element();
    return {getContext:()=>({fillRect(){},drawImage(){}}),toBlob(cb){
      assert.equal(this.width,3800); assert.equal(this.height,3040);
      encodeCount++;
      cb(new Blob(['normalized'], {type:'image/png'}));
    }};
  }},
  async createImageBitmap(file) {
    if (file.name.endsWith('.tiff')) throw Error('unsupported');
    return normalBitmap();
  },
  async fetch(url,init) {
    network.push([url,init]);
    assert.equal(init.mode,'same-origin');
    assert.equal(init.headers['Content-Type'],'application/octet-stream');
    await onRequest?.(url);
    if (url.includes('/preview?')) {
      assert.equal(await init.body.text(),'%PDF-fake');
      if (previewFails) return {ok:false,json:async()=>({error:'Không dựng được PDF.'})};
      return {ok:true,headers:{get:key=>({'Content-Type':'image/png','X-OCR-Page':url.at(-1),'X-OCR-Page-Count':'2'})[key]},blob:async()=>new Blob(['fake-png'],{type:'image/png'})};
    }
    if (url.includes('/save?')) {
      assert.equal(await init.body.text(),'%PDF-fake');
      assert.equal(new URLSearchParams(url.split('?')[1]).get('stem'),'Phiếu mẫu');
      return {ok:saveMode !== 'error',json:async()=>saveMode === 'cancel' ? {ok:true,cancelled:true} : saveMode === 'error' ? {ok:false,error:'Thư mục chỉ đọc'} : {ok:true,path:'C:/OCR/Phiếu mẫu-OCR.pdf'}};
    }
    if (url.includes('output=pdf')) {
      assert(!url.includes('gemini='));
      return {ok:true,headers:{get:()=> 'application/pdf'},blob:async()=>new Blob(['%PDF-fake'],{type:'application/pdf'})};
    }
    if (url.includes('ext=bin')) return {ok:false,json:async()=>({ok:false,error:'Định dạng không hỗ trợ.'})};
    return {ok:true,json:async()=>({ok:true,text:'Kết quả: 0.10',mode:url.includes('ext=pdf')?'mixed':'text',warnings:[],geminiPages:url.includes('gemini=1')?1:0})};
  }
});
const file = (name, type='') => Object.assign(new Blob(['synthetic'],{type}),{name});
(async () => {
  const files = get('standOcrFiles'), start = get('standOcrStart');
  assert(start.disabled);
  get('standOcrLang').value = 'vie+eng';
  get('standOcrForce').checked = true;
  files.files = [file('Mẫu.pdf','application/pdf'),file('Không hỗ trợ.bin'),file('Ảnh.webp','image/webp'),file('Scan.tiff','image/tiff'),file('Bảng.xlsx')];
  files.fire('change');
  assert(!start.disabled);
  assert.equal(get('standOcrList').children[0].textContent, 'Mẫu.pdf');
  await start.fire('click');
  assert.equal(network.length,4);
  assert.equal(network[0][0],'/api/standalone-ocr?ext=pdf&lang=vie%2Beng&force=1');
  assert.equal(network[2][0],'/api/standalone-ocr?ext=png&lang=vie%2Beng&force=1');
  assert.equal(encodeCount,1);
  assert.match(get('standOcrStatus').textContent,/3\/5.*2 lỗi/);
  assert.match(get('standOcrOutput').value,/=== Ảnh\.webp ===\nKết quả: 0\.10/);
  assert.match(get('standOcrList').children[3].textContent,/chưa mở được/);
  await get('standOcrCopy').fire('click');
  assert.equal(copied,get('standOcrOutput').value);
  get('standOcrSave').fire('click');
  assert((await saved.text()).includes('Kết quả: 0.10'));
  files.files = [file('Đầu.txt'),file('Sau.txt')]; files.fire('change');
  onRequest = async () => get('standOcrStop').fire('click');
  await start.fire('click');
  assert.equal(network.length,5);
  assert.match(get('standOcrStatus').textContent,/1\/2.*Đã dừng/);
  assert(network.every(([url])=>!url.includes('gemini=')));
  get('standOcrGemini').checked=true;
  get('standOcrGemini').fire('change');
  assert.equal(get('standOcrGeminiHelp').hidden,false);
  onRequest=undefined;
  files.files=[file('Scan.pdf','application/pdf'),file('File.docx')];files.fire('change');
  await start.fire('click');
  assert(network[5][0].includes('gemini=1') && !network[6][0].includes('gemini='));
  assert.match(get('standOcrList').children[0].textContent,/Gemini/);
  const layout = get('standOcrLayout');
  assert(layout.disabled);
  files.files=[file('Phiếu mẫu.pdf','application/pdf')]; files.fire('change');
  assert(!layout.disabled);
  await layout.fire('click');
  assert.equal(network[7][0],'/api/standalone-ocr?ext=pdf&lang=vie%2Beng&force=1&output=pdf');
  assert.equal(get('standOcrPdfResult').hidden,false);
  const preview = get('standOcrPreview'), savePdf = get('standOcrSavePdf');
  previewFails=true;
  await preview.fire('click');
  assert.match(get('standOcrPreviewStatus').textContent,/vẫn có thể lưu/);
  assert(!savePdf.disabled);
  previewFails=false;
  await preview.fire('click');
  await preview.fire('click');
  assert.equal(get('standOcrPage').textContent,'Trang 1 / 2');
  assert.equal(saved.type,'image/png');
  assert(get('standOcrPrev').disabled);
  await get('standOcrNext').fire('click');
  assert.equal(get('standOcrPage').textContent,'Trang 2 / 2');
  assert(get('standOcrNext').disabled);
  assert.equal(revoked.length,1);
  await savePdf.fire('click');
  assert.match(get('standOcrSaveStatus').textContent,/Đã hủy lưu/);
  saveMode='error'; await savePdf.fire('click');
  assert.match(get('standOcrSaveStatus').textContent,/Thư mục chỉ đọc/);
  saveMode='save'; await savePdf.fire('click');
  assert.match(get('standOcrSaveStatus').textContent,/Đã lưu: C:\/OCR\/Phiếu mẫu-OCR.pdf/);
  assert(network.slice(7).every(([url])=>!url.includes('gemini=')));
  files.files=[file('Bảng.xlsx')]; files.fire('change');
  assert(layout.disabled);
  assert(get('standOcrPdfResult').hidden && savePdf.disabled && revoked.length === 2);
  files.files = Array.from({length:31},() => file('Mẫu.txt')); files.fire('change');
  assert(start.disabled);
  assert.match(get('standOcrStatus').textContent,/tối đa 30/);
  console.log('PASS standalone OCR: unrestricted multiselect, mixed success, local request, normalized image, stop, copy and TXT');
})().catch(error => { console.error(error); process.exitCode = 1; });
