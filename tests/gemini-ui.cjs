const fs=require('node:fs'),path=require('node:path'),vm=require('node:vm'),assert=require('node:assert/strict');
const html=fs.readFileSync(path.join(__dirname,'../assets/viewer_v2.html'),'utf8');
const classes=()=>{const set=new Set();return{add:v=>set.add(v),remove:v=>set.delete(v),contains:v=>set.has(v),toggle(v,on){if(on===undefined)on=!set.has(v);on?set.add(v):set.delete(v);return on;}}};
const element=()=>({classList:classes(),dataset:{},textContent:'',setAttribute(){},focus(){},remove(){}});
const slice=(a,b)=>{const first=html.indexOf(a),last=html.indexOf(b,first);assert(first>=0&&last>first);return html.slice(first,last);};
(async()=>{
 const messages=[],requests=[],nodes=new Map();const get=id=>{if(!nodes.has(id))nodes.set(id,element());return nodes.get(id);};
 const context=vm.createContext({geminiBusy:false,bridgeOnline:true,geminiHasKey:true,geminiInput:{value:'MANUAL QUESTION'},geminiHistory:[],geminiHistoryFile:'',previewVersion:1,geminiSelectedModel:'fixed',
  byId:get,document:{createElement:element},geminiMessages:{append(){},scrollHeight:0,scrollTop:0},geminiModelSelect:{value:'test'},
  appendGeminiMsg:(role,text)=>messages.push({role,text}),geminiSettings:element(),
  validateGeminiDocument:async()=>({body:{filePath:'test.pdf'},version:1,input:{source:'local'}}),formatRowInfoText:()=>'',currentRowInfo:{},refreshCacheBadge(){},updateGeminiUiState(){},
  TentamusStatus:{time:()=>'',resultDetails:()=>({})},
  geminiClient:{begin:()=>({task:{update(){},elapsed:()=>0},current:()=>true,finish(){},async fetch(route,body){requests.push({route,body:JSON.parse(JSON.stringify(body))});return {ok:true,text:'RESULT'};}})}
 });
 vm.runInContext(slice('async function sendGeminiPrompt(', 'toggleGeminiBtn.onclick ='),context);
 await context.sendGeminiPrompt('INTERNAL INSTRUCTIONS','ARITO CONTEXT','Trích xuất KQ');
 assert.equal(requests[0].body.prompt,'INTERNAL INSTRUCTIONS');assert.equal(requests[0].body.rowInfoText,'ARITO CONTEXT');
 assert.equal(messages[0].text,'Trích xuất KQ');assert(!messages.some(m=>m.text.includes('INTERNAL INSTRUCTIONS')));
 get('geminiRowWrap').hidden=true;
 await context.sendGeminiPrompt();assert.equal(requests[1].body.prompt,'MANUAL QUESTION');assert(messages.some(m=>m.role==='user'&&m.text==='MANUAL QUESTION'));
 const calls=[];context.geminiQuickPrompts=[{label:'Extract',prompt:'P1'},{label:'Single',prompt:'P2'},{label:'Summary',prompt:'P3'},{label:'All files',prompt:'P4'}];
 context.sendGeminiPrompt=(...args)=>calls.push(args);context.buildSampleRowsText=()=>'ROWS';
 vm.runInContext(slice('function applyQuickPromptsFromConfig()', 'window.selectSample ='),context);context.applyQuickPromptsFromConfig();
 get('quickPrompt1').onclick();get('quickPrompt2').onclick();get('quickPrompt3').onclick();
 assert.deepEqual(calls.map(x=>[x[0],x[2]]),[['P1','Extract'],['P2','Single'],['P3','Summary']]);assert.equal(calls[1][1],'ROWS');assert.equal(get('compareAllFilesBtn').textContent,'All files');
 const storage=new Map([['tentamus_preview_hidden','1']]),layoutNodes=new Map();const node=id=>{if(!layoutNodes.has(id))layoutNodes.set(id,element());return layoutNodes.get(id);};
 const body=node('previewBody'),toggle=node('toggleGeminiBtn');node('tab-search').classList.add('preview-full');
 const layout=vm.createContext({previewBody:body,toggleGeminiBtn:toggle,byId:node,localStorage:{getItem:k=>storage.get(k),setItem:(k,v)=>storage.set(k,v)},
  bridgeOnline:false,geminiSettings:element(),geminiInput:element(),updateGeminiContextBar(){},updateGeminiUiState(){}});
 vm.runInContext(slice('async function openGeminiPane(', '// ================= GEMINI PROMPT EXECUTION'),layout);
 assert(body.classList.contains('preview-hidden'));assert(body.classList.contains('gemini-open'));assert(!node('tab-search').classList.contains('preview-full'));
 assert.equal(node('togglePreviewBtn').textContent,'Hiện xem file');
 layout.setFilePreviewHidden(false);assert.equal(storage.get('tentamus_preview_hidden'),'0');assert(!body.classList.contains('preview-hidden'));
 layout.setFilePreviewHidden(true);assert.equal(storage.get('tentamus_preview_hidden'),'1');
 await layout.openGeminiPane(false);assert(!body.classList.contains('preview-hidden'));assert(!body.classList.contains('gemini-open'));
 for(const i of [1,2,3,4])assert(html.includes(`id="sdP${i}Txt"`));
 assert(html.indexOf('id="sdP4Lbl"')<html.indexOf('id="sdP3Lbl"'),'Show bulk comparison before summary while retaining legacy storage slots');
 console.log('PASS four prompt mappings, private prompt execution, visible manual questions, preview-only hiding, persistence and close/restore');
})().catch(error=>{console.error(error);process.exitCode=1});
