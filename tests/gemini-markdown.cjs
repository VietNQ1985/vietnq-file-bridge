const fs=require('node:fs'),path=require('node:path'),vm=require('node:vm'),assert=require('node:assert/strict');
const html=fs.readFileSync(path.join(__dirname,'../assets/viewer_v2.html'),'utf8');
const escape=html.slice(html.indexOf('function escapeHtml('),html.indexOf('function stripHtml('));
const renderer=html.slice(html.indexOf('function renderSimpleMarkdown('),html.indexOf('// Lazy-load SheetJS'));
const context=vm.createContext({});vm.runInContext(escape+renderer,context);
const render=text=>context.renderSimpleMarkdown(text);

for(const br of ['<br>','<BR/>','<br />','&lt;br&gt;','&lt;BR /&gt;']){
  const output=render(`| Chỉ tiêu | KQ${br}Arito | LOD/LOQ | Trạng thái |\n|---|---|---|---|\n| pH | 7.1${br}bd_ket_qua: 7.10 | LOD: <0.3${br}LOQ: ≤1 | KHỚP |`);
  assert(output.includes('<th>KQ<br>Arito</th>'),'Header line breaks must render');
  assert(output.includes('<td>7.1<br>bd_ket_qua: 7.10</td>'),'Breaks must stay inside the same result cell');
  assert(output.includes('<td>LOD: &lt;0.3<br>LOQ: ≤1</td>'),'Comparison signs and results must survive');
  assert.equal((output.match(/<tr/g)||[]).length,2,'A break must not create another table row');
  assert(output.includes('class="row-match"'));assert(output.includes('g-status-ok'));
}
const mismatch=render('| Chỉ tiêu | Kết luận |\n|---|---|\n| **Amonia** | SAI LỆCH<br>ND/KPH; >1; ≥2 |');
assert(mismatch.includes('<strong>Amonia</strong>'));assert(mismatch.includes('row-mismatch'));
assert(mismatch.includes('g-status-err'));assert(mismatch.includes('<br>ND/KPH; &gt;1; ≥2'));
const unsafe=render('| KQ |\n|---|\n| <script>alert(1)</script><img src=x onerror=alert(1)><br onclick=alert(1)> |');
assert(!/<(?:script|img)\b/i.test(unsafe));assert(!/<br\s+onclick/i.test(unsafe));
assert(unsafe.includes('&lt;br onclick=alert(1)&gt;'),'Only bare line-break tags may render');
assert(render('**Kết quả**<br>7.10').includes('<strong>Kết quả</strong><br>7.10'));
assert.equal(render(''),'<p></p>');
console.log('PASS Gemini Markdown: line breaks in headers/cells, row boundaries, numeric signs, badges and HTML escaping');
