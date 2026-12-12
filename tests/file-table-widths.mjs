// node tests/file-table-widths.mjs path/to/linkedom-worker.mjs
import fs from 'node:fs';
import assert from 'node:assert/strict';
import vm from 'node:vm';
import {gunzipSync} from 'node:zlib';
import {pathToFileURL} from 'node:url';
const {parseHTML}=await import(pathToFileURL(process.argv[2]).href);
const html=fs.readFileSync(new URL('../assets/viewer_v2.html',import.meta.url),'utf8');
assert.equal(gunzipSync(fs.readFileSync(new URL('../assets/viewer_v2.html.gz',import.meta.url))).toString(),html);
const setup=html.slice(html.indexOf('// File list in Hồ sơ'),html.indexOf('filesTbody.onclick ='));
const tick=()=>new Promise(resolve=>setImmediate(resolve));
async function open(profile) {
  const {document}=parseHTML(html),byId=id=>document.getElementById(id);
  Object.defineProperty(byId('fileScroll'),'clientWidth',{value:960});
  const table=byId('fileTable');
  byId('files').innerHTML='<tr><td></td><td>1</td><td>'+('26-086402,'.repeat(40))+'Record.pdf</td></tr>';
  const bridgeFetch=async(url,init)=>{
    assert.equal(url,'/api/explorer/preferences');
    if(init.method==='POST') Object.assign(profile,JSON.parse(init.body));
    return {ok:true,json:async()=>({ok:true,...profile})};
  };
  class ResizeObserver {observe(){}}
  vm.runInNewContext(setup,{byId,bridgeFetch,ResizeObserver,document,BRIDGE_URL:'local',location:{origin:'local'}});
  await tick();
  const widths=()=>[...table.querySelectorAll('col')].map(c=>parseInt(c.style.width));
  const grips=table.querySelectorAll('.col-resizer');
  assert.equal(grips.length,7);
  async function drag(i,delta,cancel=false){
    const h=grips[i],e={button:0,clientX:500,pointerId:1,preventDefault(){}};
    h.setPointerCapture=()=>{};
    h.onpointerdown(e);h.onpointermove({...e,clientX:500+delta});
    h.onpointerup({...e,type:cancel?'pointercancel':'pointerup'});
    await tick();
    assert.equal(parseInt(table.style.width),widths().reduce((a,b)=>a+b));
  }
  return {drag,widths,grips};
}
const profile={columnWidths:{name:420}},a=await open(profile);
const baseline=a.widths();
await a.drag(2,-120);
const expected=baseline.slice();expected[2]-=120;
assert.deepEqual(a.widths(),expected);
assert.deepEqual(profile.fileTableWidths,expected);
assert.equal(profile.columnWidths.name,420);
await a.drag(3,60,true);
assert.deepEqual(a.widths(),expected);
const restored=await open(profile);
assert.deepEqual(restored.widths(),expected);
assert.deepEqual((await open({})).widths(),baseline);
for(let i=0;i<7;i++)await restored.drag(i,20);
assert.deepEqual(restored.widths(),expected.map(n=>n+20));
restored.grips[1].ondblclick({preventDefault(){}});
await tick();
assert.deepEqual((await open(profile)).widths(),baseline);
console.log('Seven columns, independent resize, cancel, per-user restore, reset and embedded assets passed.');
