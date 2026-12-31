(()=>{
const d=document.getElementById('recordCheck');
d.innerHTML='<style>#recordCheck{overflow:auto}#recordCheck details{padding:10px;margin:8px 0;border:1px solid var(--border);border-radius:9px}#recordCheck summary{cursor:pointer;font-weight:600}#recordCheck section{display:flex;flex-wrap:wrap;gap:8px;margin:10px 0}#recordCheck label{display:grid;gap:4px}#recordCheck button,#recordCheck input{padding:7px;border:1px solid var(--border);border-radius:6px;background:var(--surface);color:var(--text)}#recordCheck button{cursor:pointer}#recordCheck td{padding:5px;overflow-wrap:anywhere}.rc-report{flex:none;border:1px solid var(--border);border-radius:12px;padding:12px;background:var(--surface);overflow-wrap:anywhere;font-size:13px;line-height:1.5}.rc-report article{padding:9px 0;border-top:1px solid var(--border)}.rc-report button{margin:5px 0;max-width:100%;white-space:normal;overflow-wrap:anywhere}.rc-report small{display:block;color:var(--muted)}</style><div id="rcMsg" role="status"></div>'+
'<div id="rcInfo"></div><details id="rcLib"><summary>Nâng cao · Thư viện quy tắc Excel</summary><section><input id="rcRoot" style="flex:1" placeholder="Thư mục mạng dùng chung"><button id="rcBrowse">Chọn</button><button id="rcConnect">Kết nối</button><button id="rcSync">Đồng bộ</button></section>'+
'<small>Chọn thư mục cha của Tentamus_RecordLibrary. Quản trị viên có thể khởi tạo thư viện trong thư mục trống. Chỉ chia sẻ quy tắc, không đưa hồ sơ lên thư viện.</small>'+
'<details id="rcAdmin" hidden><summary>Quản trị giám sát</summary><small>Mỗi dòng nhập Bộ phận | DOMAIN\\user. Cần phân quyền ghi trên máy chủ cho từng bộ phận.</small><textarea id="rcRoles" rows="4" style="width:100%"></textarea><button id="rcSave">Lưu phân quyền</button></details>'+
'<details id="rcNew"><summary>Đề xuất quy tắc Excel</summary><small>Một quy tắc cho một cột kết quả. Mã mẫu nằm dưới dòng tiêu đề. Để trống phương pháp nếu áp dụng chung trong bộ phận.</small><section id="rcFields"></section><button id="rcSubmit">Gửi duyệt</button></details><div id="rcRules"></div></details>';
const el=k=>document.getElementById('rc'+k),msg=t=>el('Msg').textContent=t;
const fields={dept:'Bộ phận',param:'Mã chỉ tiêu',method:'Phương pháp',sheet:'Tên sheet',sample:'Cột mã mẫu',row:'Dòng tiêu đề',result:'Cột kết quả',header:'Tiêu đề cột kết quả'};
const inputs={};
for(const [k,label] of Object.entries(fields)){
 const l=document.createElement('label'),i=inputs[k]=document.createElement('input');
 l.textContent=label;i.size=16;i.placeholder=({sample:'A',result:'B',row:'1',sheet:'Result',header:'Calcium'})[k]||'';l.append(i);el('Fields').append(l);
}
function table(id,headers,rows){
 const t=document.createElement('table'),tr=t.createTHead().insertRow(),body=t.createTBody();
 for(const h of headers){const th=document.createElement('th');th.textContent=h;tr.append(th)}
 for(const row of rows){const r=body.insertRow();for(const v of row){const c=r.insertCell();if(v instanceof Node)c.append(v);else c.textContent=v??''}}
 el(id).replaceChildren(t);return t;
}
function button(label,fn){const b=document.createElement('button');b.textContent=label;b.onclick=()=>Promise.resolve().then(fn).catch(e=>msg(e.message));return b}
function lines(id){return el(id).value.split(/\r?\n/).filter(x=>x.trim()).map(x=>x.split('|').map(y=>y.trim()))}
function show(v){
 el('Root').value=v.root;el('Admin').hidden=!v.admin;
 el('Info').textContent=[v.user,v.admin?'Quản trị viên':'',v.root?'Đồng bộ '+(v.time||'chưa thành công'):'Chưa kết nối thư viện Excel',v.warning].filter(Boolean).join(' · ');
 el('Info').hidden=!el('Excel').checked&&!v.warning;
 el('Info').style.color=v.warning||!v.root?'#934600':'#046447';
 el('Roles').value=v.roles.map(r=>r.dept+' | '+r.user).join('\n');
 table('Rules',['Bộ phận','Chỉ tiêu / PP','Sheet · Mẫu · Kết quả','Người đề xuất','Trạng thái','Thao tác'],v.rules.map(r=>{
 const active=r.status==='Đã duyệt';
 return [r.dept,[r.param,r.method].filter(Boolean).join(' / '),r.sheet+' · '+r.sample+' · '+r.result+r.row+' = '+r.header,r.author,[r.status,r.by,r.date].filter(Boolean).join(' · '),r.manage&&!v.offline?button(active?'Ngưng':'Duyệt',()=>run('decision',{id:r.id,active:!active})):'' ]
 }))
}

const viewer=document.createElement('dialog');
viewer.style.cssText='width:min(94vw,1100px);height:90vh;padding:0;border:0;border-radius:12px';
viewer.innerHTML='<div style="position:sticky;top:0;background:#eef6f4;padding:12px;display:flex;gap:10px;align-items:center"><button>‹</button><strong style="flex:1"></strong><button>›</button><button>Xác nhận có kết quả</button><button>Đóng ×</button></div><img alt="Trang hồ sơ" style="display:block;width:100%">';
document.body.append(viewer);
let previewId=0;
async function preview(x,items,report,page=x.page){
 const id=++previewId;
 const [prev,next,approve,close]=viewer.querySelectorAll('button'),title=viewer.querySelector('strong'),img=viewer.querySelector('img');
 close.onclick=()=>viewer.close();prev.disabled=next.disabled=approve.disabled=true;
 approve.hidden=x.rank===3;title.textContent='Đang mở trang '+page;img.hidden=true;
 if(!viewer.open)viewer.showModal();
 try{
 const v=await(await bridgeFetch('/api/pdf/rename/preview',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({path:x.path,page:page-1,zoom:1.5,fitWidth:1400})},45000)).json();
 if(id!==previewId)return;
 if(!v.ok||!v.image)throw Error(v.error||'Không mở được PDF');
 title.textContent=x.sample+' · '+x.param+' · Trang '+(v.page+1)+'/'+v.pageCount+' · '+(x.value||'Đối chiếu kết quả gốc');
 img.src=v.image;img.hidden=false;viewer.scrollTop=0;
 prev.disabled=v.page===0;next.disabled=v.page+1>=v.pageCount;
 prev.onclick=()=>preview(x,items,report,v.page);next.onclick=()=>preview(x,items,report,v.page+2);
 approve.disabled=false;
 approve.onclick=()=>{
 if(!confirm('Xác nhận trang '+(v.page+1)+' có kết quả cho '+x.sample+' / '+x.param+'? Chỉ áp dụng cho báo cáo lần này.'))return;
 if(v.page+1!==x.page)x.value='';
 x.page=v.page+1;x.rank=3;x.status='Đủ';x.reason='Trang '+x.page+' · Người dùng xác nhận';viewer.close();results(items,report)
 };
 }catch(e){title.textContent=e.message}
}

function node(tag,text,parent){
 const n=document.createElement(tag);n.textContent=text;parent.append(n);return n
}
function results(items,report){
 const count=items.filter(x=>x.rank===3).length;
 report.replaceChildren();
 node('strong','Kiểm tra hồ sơ · '+count+'/'+items.length+' đủ',report);
 node('small',[2,1,0].map(n=>items.filter(x=>x.rank===n).length+' '+['chưa tìm thấy','chưa xác minh','cần kiểm tra'][n]).join(' · '),report);
 const exportBtn=button('Xuất Excel',()=>{
   const table=document.createElement('table');
   for(const row of [['Mã mẫu','Chỉ tiêu','Tên','Bộ phận','Phương pháp','Trạng thái','Kết quả','Vị trí / Lý do','Hồ sơ'],...items.map(x=>[x.sample,x.param,x.name,x.dept,x.method,x.status,x.value,x.reason,x.path])]){
    const tr=table.insertRow();for(const val of row)tr.insertCell().textContent=val||''
   }
   return exportTableToExcel(table,'Kiem_tra_ho_so')
 });
 exportBtn.className='btn sm';report.append(exportBtn);
 for(const x of items){
 const entry=node('article','',report);
 node('strong',x.sample+' · '+[x.param,x.name!==x.param?x.name:''].filter(Boolean).join(' · '),entry);
 const status=node('div',x.status+(x.value?' · '+x.value:''),entry);
 status.style.color=['#b42318','#76448a','#965400','#047449'][x.rank];
 node('small',x.reason,entry);
 if(x.path){
 const link=button((x.page?'Trang '+x.page+' · ':'')+x.path.split(/[\\/]/).pop(),async()=>{
 try{if(x.page)await preview(x,items,report);else await bridgeFetch('/api/open',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({path:x.path})})}
 catch(e){node('small',e.message,entry)}
 });
 link.className='btn sm';link.title=x.path;entry.append(link)
 }
 }
 if(report.isConnected)geminiMessages.scrollTop=report.offsetTop-geminiMessages.offsetTop;
}
async function api(body){
 const res=await bridgeFetch('/api/records/coverage',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)},body.op==='scan'?0:300000);
 const v=await res.json();if(!v.ok)throw Error(v.error||'Không kiểm tra được hồ sơ');return v
}
let busy=false;
async function run(op,data={}){
 if(busy)return;busy=true;msg('Đang đồng bộ…');
 try{const v=await api({op,...data});show(v);msg(v.warning||'')}
 catch(e){msg(e.message)}finally{busy=false}
}
el('Connect').onclick=()=>run('connect',{root:el('Root').value});
el('Sync').onclick=()=>run('sync');
el('Save').onclick=()=>run('roles',{roles:lines('Roles').map(([dept,user])=>({dept,user}))});
el('Submit').onclick=()=>{const rule=Object.fromEntries(Object.entries(inputs).map(([k,i])=>[k,i.value.trim()]));rule.row=Number(rule.row);for(const k of ['sample','result'])rule[k]=rule[k].toUpperCase();run('submit',rule)};

el('Browse').onclick=async()=>{try{const r=await(await bridgeFetch('/api/browse-folder',{},120000)).json();if(r.ok)el('Root').value=r.path}catch(e){msg(e.message)}};
el('Lib').ontoggle=()=>{if(el('Lib').open)run('sync')};
const actions=['coverageBtn','geminiCoverageBtn'].map(id=>document.getElementById(id));
async function openCoverage(){
 if(actions[0].disabled)return;
 if(!previewBody.classList.contains('gemini-open'))openGeminiPane(true);
 geminiSettings.classList.remove('open');
 const report=node('div','Đang kiểm tra hồ sơ…',geminiMessages);
 report.className='rc-report';report.setAttribute('role','status');
 geminiMessages.scrollTop=geminiMessages.scrollHeight;
 actions.forEach(b=>b.disabled=true);
 try{
 const active=searchCodeInput.value.trim()||code;
 const all=allChk.checked;
 const source=gridRows.length?gridRows:(currentRowInfo?[{...currentRowInfo,sample_code:currentRowInfo.sample_code||active}]:[]);
 const cfg=await(await bridgeFetch('/api/ping',{},10000)).json();
 if(!report.isConnected)return;
 const rows=source.filter(r=>r.sample_code&&(cfg.coverageAll||r.sample_code===active)).map(r=>{
 const name=stripHtml(r.ten_param||'').trim();
 return {sample:r.sample_code,param:r.ma_param||name,dept:r.department||'',method:r.method_code||r.giao_thuc||'',name}
 });
 if(!rows.length||rows.some(r=>!r.param))throw Error('Chọn dòng có mã mẫu và chỉ tiêu trên Arito rồi bấm Kiểm tra hồ sơ.');
 const folder=(cfg.templateFolder||pathInput.value).trim().replace(/^"|"$/g,'');
 if(!folder)throw Error('Chưa khai báo Folder mẫu trong Cài đặt chung.');
 const ai=!!cfg.coverageAi&&confirm('Cho phép gửi toàn bộ PDF chưa xác minh cùng các dòng Arito liên quan đến Gemini? Bấm Hủy để chỉ quét trên máy.');
 report.textContent='Đang kiểm tra '+rows.length+' dòng · '+(cfg.coverageAll?'Cả lưới Arito':active)+'…';
 const v=await api({op:'scan',folder,template:true,all,rows,ai,excel:!!cfg.coverageExcel});
 if(!report.isConnected)return;
 results(v.items,report);
 if(cfg.coverageExcel&&v.warning)node('small',v.warning,report);
 }catch(e){report.textContent=e.message}
 finally{actions.forEach(b=>b.disabled=false)}
}
actions.forEach(b=>b.onclick=openCoverage);
const refresh=()=>{if(!el('Lib').open&&!busy)api({op:'sync'}).catch(()=>{})};
setTimeout(refresh,4500);setInterval(refresh,900000);
})();
