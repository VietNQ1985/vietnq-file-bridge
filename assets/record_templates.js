/* Config editor and AI draft workflow. Only Save writes persistent rules. */
(()=>{
 const $=id=>document.getElementById(id),dlg=$('recordTemplateDialog'),scanner=new BridgeScanClient('/api/records',BRIDGE_URL);
 let settings=null,defaults=null,revision='',index=0,loaded=false,busy=false,generation=0,jobRunning=false;
 const clone=x=>JSON.parse(JSON.stringify(x)),split=s=>s.split(';').map(s=>s.trim()).filter(Boolean);
 async function api(path,body,timeout=30000,partial=false){const r=await bridgeFetch(path,body===undefined?{}:{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)},timeout),v=await r.json();if(!r.ok||(!partial&&v.ok===false))throw Error(v.error||'Không thực hiện được.');return v;}
 function say(text,error=false){$('rtStatus').textContent=text;$('rtStatus').dataset.error=error;}
 function active(){return settings?.templates[index];}
 function commit(){if(!active())return null;const t=JSON.parse($('rtJson').value);if(!t||typeof t!=='object'||Array.isArray(t))throw Error('JSON mẫu phải là một object.');settings.templates[index]=t;return t;}
 function list(){if(!settings)return;$('rtList').replaceChildren(...settings.templates.map((t,i)=>new Option((t.enabled?'✓ ':'○ ')+(t.name||t.id||'Mẫu mới'),String(i),false,index===i)));}
 const excel=()=>({sheets:['Sheet1'],codeRanges:['A2:A100'],printArea:'',lastRow:null,resultLabels:'',resultColumns:[],resultRows:[],resultPattern:''});
 const pdf=()=>({source:'text',containsAny:['Dấu hiệu trong hồ sơ'],resultPattern:'',requireNumber:false});
 function formatFields(f){if(!f)return '';return [f.mode&&'Loại: '+f.mode,f.analyte&&'Chỉ tiêu: '+f.analyte,f.unit&&'ĐVT: '+f.unit,f.method&&'PP: '+f.method,f.date&&'Ngày: '+f.date,f.formCode&&'Biểu mẫu: '+f.formCode].filter(Boolean).join(' · ');}
 function fill(){list();const t=active();$('rtFields').hidden=!t;if(!t){$('rtJson').value='';return;}
  for(const [id,key]of [['rtName','name'],['rtId','id'],['rtFilename','filenameTemplate'],['rtCodePattern','codePattern'],['rtCodesSeparator','codesSeparator'],['rtElementsSeparator','elementsSeparator'],['rtPrompt','prompt']])$(id).value=t[key]??'';
  for(const[id,key]of [['rtEnabled','enabled'],['rtUpper','uppercaseCodes'],['rtRequireElements','requireElements']])$(id).checked=!!t[key];$('rtElements').value=(t.elements||[]).join('; ');
  $('rtExcelEnabled').checked=!!t.excel;$('rtExcelFields').hidden=!t.excel;const x=t.excel||excel();
  for(const[id,key]of [['rtSheets','sheets'],['rtCodes','codeRanges'],['rtColumns','resultColumns'],['rtRows','resultRows']])$(id).value=(x[key]||[]).join('; ');
  for(const[id,key]of [['rtPrintArea','printArea'],['rtLabels','resultLabels'],['rtResultPattern','resultPattern']])$(id).value=x[key]||'';
  $('rtLastColumn').value=x.lastRow?.column||'';$('rtLastFirst').value=x.lastRow?.first||1;$('rtLastMax').value=x.lastRow?.last||500;$('rtStop').checked=x.lastRow?.stopAtBlank!==false;
  $('rtPdfEnabled').checked=!!t.pdf;$('rtPdfFields').hidden=!t.pdf;const p=t.pdf||pdf();$('rtPdfSource').value=p.source||'table';$('rtMarkers').value=(p.containsAny||[]).join('; ');$('rtPdfRegex').value=p.resultPattern||'';$('rtPdfNumber').checked=!!p.requireNumber;
  if($('rtPdfExtractFields')){$('rtPdfExtractFields').checked=!!p.extractFields;$('rtPdfMetaFields').hidden=!p.extractFields;$('rtPdfDefaultMode').value=p.defaultMode||'';$('rtPdfDefaultAnalyte').value=p.defaultAnalyte||'';$('rtPdfDefaultUnit').value=p.defaultUnit||'';$('rtPdfDefaultMethod').value=p.defaultMethod||'';$('rtPdfColonRep').value=p.methodColonReplacement||'';$('rtPdfDateFormat').value=p.dateFormat||'ddMMyyyy';}
  $('rtJson').value=JSON.stringify(t,null,2);
 }
 function changed(){try{const t=commit();if(!t)return;
  for(const[id,key]of [['rtName','name'],['rtId','id'],['rtFilename','filenameTemplate'],['rtCodePattern','codePattern'],['rtCodesSeparator','codesSeparator'],['rtElementsSeparator','elementsSeparator'],['rtPrompt','prompt']])t[key]=$(id).value;
  for(const[id,key]of [['rtEnabled','enabled'],['rtUpper','uppercaseCodes'],['rtRequireElements','requireElements']])t[key]=$(id).checked;t.elements=split($('rtElements').value);
  t.excel=$('rtExcelEnabled').checked?(t.excel||excel()):null;$('rtExcelFields').hidden=!t.excel;
  if(t.excel){const x=t.excel;for(const[id,key]of [['rtSheets','sheets'],['rtCodes','codeRanges'],['rtColumns','resultColumns']])x[key]=split($(id).value);x.resultRows=split($('rtRows').value).map(Number);
   for(const[id,key]of [['rtPrintArea','printArea'],['rtLabels','resultLabels'],['rtResultPattern','resultPattern']])x[key]=$(id).value.trim();x.lastRow=$('rtLastColumn').value.trim()?{column:$('rtLastColumn').value.trim().toUpperCase(),first:Number($('rtLastFirst').value),last:Number($('rtLastMax').value),stopAtBlank:$('rtStop').checked}:null;}
  t.pdf=$('rtPdfEnabled').checked?(t.pdf||pdf()):null;$('rtPdfFields').hidden=!t.pdf;if(t.pdf){t.pdf.source=$('rtPdfSource').value;t.pdf.containsAny=split($('rtMarkers').value);t.pdf.resultPattern=$('rtPdfRegex').value;t.pdf.requireNumber=$('rtPdfNumber').checked;
   if($('rtPdfExtractFields')){const ef=$('rtPdfExtractFields').checked;$('rtPdfMetaFields').hidden=!ef;t.pdf.extractFields=ef;if(ef){t.pdf.defaultMode=$('rtPdfDefaultMode').value;t.pdf.defaultAnalyte=$('rtPdfDefaultAnalyte').value.trim();t.pdf.defaultUnit=$('rtPdfDefaultUnit').value.trim();t.pdf.defaultMethod=$('rtPdfDefaultMethod').value.trim();t.pdf.methodColonReplacement=$('rtPdfColonRep').value;t.pdf.dateFormat=$('rtPdfDateFormat').value;}else{for(const k of ['extractFields','defaultMode','defaultAnalyte','defaultUnit','defaultMethod','methodColonReplacement','dateFormat'])delete t.pdf[k];}}}
  $('rtJson').value=JSON.stringify(t,null,2);list();say('Bản nháp đã thay đổi, chưa lưu. Chạy thử trên file mẫu để kiểm tra.');
 }catch(e){say('JSON chưa hợp lệ: '+e.message,true);}}
 for(const n of dlg.querySelectorAll('#rtFields input,#rtFields textarea,#rtFields select,#rtPrompt'))if(n.id!=='rtJson')n.addEventListener('input',changed);
 $('rtJson').oninput=()=>say('JSON đã sửa, chưa lưu. Bấm Đọc JSON, Chạy thử hoặc Lưu.');$('rtApplyJson').onclick=()=>{try{commit();fill();say('Đã đọc bản nháp JSON. Config sử dụng chưa thay đổi.');}catch(e){say(e.message,true);}};
 function setBusy(value,job=false){busy=value;jobRunning=job;for(const n of dlg.querySelectorAll('button,input,textarea,select'))n.disabled=value;$('rtClose').disabled=false;$('rtCancel').disabled=false;$('rtCancel').hidden=!value||!job;}
 async function work(fn,job=false){if(busy)return;const token=++generation;setBusy(true,job);try{return await fn(token);}catch(e){if(token===generation)say(e.message,true);}finally{if(token===generation)setBusy(false);}}
 async function load(){return work(async token=>{const data=await api('/api/records/templates',undefined,30000,true);if(token!==generation)return;defaults=data.defaults;settings=clone(data.settings||defaults);revision=data.revision;index=0;loaded=true;fill();$('rtConfigPath').textContent='Lưu trong '+data.configPath+' · có bản .bak.';say(data.ok?'Đã tải config. Thay đổi chỉ áp dụng sau khi bấm Lưu.':data.error+' Đang xem mẫu mặc định để sửa; chưa ghi đè config.',!data.ok);});}
 function currentActiveRow(){const microVisible=document.getElementById('pdfsub-micro')?.style.display!=='none';return (microVisible&&globalThis.TentamusMicroRecords?.current())||globalThis.TentamusRecords?.current()||(microVisible?null:globalThis.TentamusMicroRecords?.current());}
 async function open(){if(!dlg.open)dlg.showModal();if(!$('rtSample').value&&currentActiveRow())$('rtSample').value=currentActiveRow().path;if(!loaded)await load();}
 function cancel(){++generation;scanner.cancel();setBusy(false);say('Đã dừng. Config và bản nháp hiện tại được giữ nguyên.');}
 $('rtCancel').onclick=cancel;$('rtClose').onclick=()=>{if(busy&&jobRunning)cancel();dlg.close();};dlg.addEventListener('cancel',()=>{if(busy&&jobRunning)cancel();});
 $('recordTemplates').onclick=open;$('recordTemplatesSettings').onclick=open;$('rtReload').onclick=load;
 $('rtList').onchange=()=>{const next=Number($('rtList').value);try{commit();index=next;fill();}catch(e){$('rtList').value=String(index);say(e.message,true);}};
 function uniqueId(base){let n=1,id=base.slice(0,54);while(settings.templates.some(t=>t.id===id)){id=base.slice(0,50)+'_'+(++n);}return id;}
 $('rtNew').onclick=()=>{try{commit();const t={id:uniqueId('mau_moi'),name:'Mẫu mới',enabled:true,prompt:'',codePattern:defaults.templates[0].codePattern,uppercaseCodes:true,filenameTemplate:'{codes}_Record.pdf',codesSeparator:' ',elementsSeparator:' ',requireElements:false,elements:[],excel:excel(),pdf:null};settings.templates.push(t);index=settings.templates.length-1;fill();say('Mẫu mới chưa lưu. Chọn file mẫu, chỉnh vùng đọc hoặc dùng Gemini tạo config.');}catch(e){say(e.message,true);}};
 $('rtClone').onclick=()=>{try{const old=commit();if(!old)return;const t=clone(old);t.id=uniqueId(old.id+'_copy');t.name=old.name+' (bản sao)';settings.templates.push(t);index=settings.templates.length-1;fill();say('Đã nhân bản vào bản nháp, chưa lưu.');}catch(e){say(e.message,true);}};
 for(const[id,direction]of [['rtUp',-1],['rtDown',1]])$(id).onclick=()=>{try{commit();const next=index+direction;if(next<0||next>=settings.templates.length)return;[settings.templates[index],settings.templates[next]]=[settings.templates[next],settings.templates[index]];index=next;fill();say('Đã đổi ưu tiên trong bản nháp, chưa lưu.');}catch(e){say(e.message,true);}};
 $('rtUseCurrent').onclick=()=>{const row=currentActiveRow();if(row){$('rtSample').value=row.path;say('Đã chọn file đang xem.');}else say('Chọn file trong danh sách hoặc dùng nút Chọn Excel/PDF.',true);};
 for(const[id,url]of [['rtPickExcel','/api/records/pick-excel'],['rtPickPdf','/api/pick-pdf-files']])$(id).onclick=()=>work(async token=>{const r=await api(url,undefined,0);if(token!==generation)return;if(r.paths?.length){$('rtSample').value=r.paths[0];say(r.paths.length>1?'Dùng file đầu tiên đã chọn làm mẫu.':'Đã chọn file mẫu.');}});
 function sample(){const path=$('rtSample').value.trim();if(!path)throw Error('Chọn hoặc nhập đường dẫn file mẫu .xlsx / .pdf.');return path;}
 function showPreview(result){const p=result.preview,f=formatFields(p.fields);$('rtExtracted').textContent=p.inputLines!==undefined?'Dòng theo bố cục:\n'+p.inputLines+'\n\nChữ PDF gốc:\n'+p.inputText:'File Excel: đối chiếu địa chỉ ô trong workbook.';$('rtPreview').textContent=(result.valid?'Nhận diện được mẫu':'Cần chỉnh lại config')+'\nTên: '+(p.name||'(chưa xác định)')+'\nSheet: '+(p.sheet||'PDF')+'\nVùng in: '+(p.range||'—')+'\nMã mẫu: '+(p.codes||[]).join(' · ')+'\nChỉ tiêu: '+(p.elements||[]).join(' · ')+(f?'\nTrường tách được: '+f:'')+(p.warning?'\nLưu ý: '+p.warning:'');}
 $('rtTest').onclick=()=>work(async token=>{const t=commit(),path=sample();if(!t)throw Error('Chọn mẫu cần thử.');say('Đang chạy thử config trên file mẫu…');const r=await scanner.run({operation:'template-test',settings,templateId:t.id,path},()=>{});if(token!==generation||!r)return;if(!r.ok)throw Error(r.error);showPreview(r);say(r.valid?'Config đã đọc được dữ liệu. Kiểm tra tên và vùng in rồi Lưu để dùng.':'Chưa nhận diện đủ. Chỉnh config hoặc prompt rồi thử lại.',!r.valid);},true);
 $('rtGenerate').onclick=()=>work(async token=>{const t=commit(),path=sample();if(!t)throw Error('Chọn hoặc thêm mẫu mới.');if(!t.prompt?.trim())throw Error('Nhập mô tả quy tắc / prompt cho mẫu.');say('Gemini đang tạo bản nháp config… Có thể bấm Dừng.');const r=await scanner.run({operation:'template-draft',template:t,prompt:t.prompt,path},()=>{});if(token!==generation||!r)return;if(!r.ok)throw Error(r.error);settings.templates[index]=r.template;fill();$('rtPreview').textContent='Bản nháp do Gemini tạo.\n'+(r.notes||'')+'\nChạy thử config để đối chiếu tên, chỉ tiêu và vùng in.';say(r.message);},true);
 $('rtSave').onclick=()=>work(async token=>{commit();const r=await api('/api/records/templates',{settings,revision});if(token!==generation)return;settings=r.settings;revision=r.revision;fill();say('Đã lưu config. Dùng cho file mới hoặc bấm Đọc lại; không cần cập nhật phần mềm.');window.dispatchEvent(new Event('tentamus-record-templates-changed'));});
 function download(name,data){const url=URL.createObjectURL(new Blob([JSON.stringify(data,null,2)],{type:'application/json;charset=utf-8'})),a=document.createElement('a');a.href=url;a.download=name;a.click();setTimeout(()=>URL.revokeObjectURL(url),2000);}
 $('rtExport').onclick=()=>{try{commit();download('Tentamus_Record_Templates.json',settings);say('Đã xuất config mẫu và prompt.');}catch(e){say(e.message,true);}};
 $('rtImportBtn').onclick=()=>$('rtImport').click();$('rtImport').onchange=async()=>{const file=$('rtImport').files[0];if(!file)return;try{if(file.size>256*1024)throw Error('File mẫu vượt 256 KB.');const parsed=JSON.parse((await file.text()).replace(/^\uFEFF/,'')),table=parsed.settings?.recordTemplates||parsed;if(table.schemaVersion!==1||!Array.isArray(table.templates)||table.templates.length>64)throw Error('Không đúng JSON config mẫu.');settings=clone(table);index=0;fill();say('Đã nhập vào bản nháp. Config đang sử dụng chưa thay đổi; Chạy thử / Lưu để áp dụng.');}catch(e){say(e.message,true);}finally{$('rtImport').value='';}};

 /* ================= SIMPLE 3-STEP TEMPLATE WIZARD (#quickTemplateDlg) ================= */
 const qtDlg=$('quickTemplateDlg');
 let qtBusy=false,qtJobRunning=false,quickDraft=null;
 function slugifyId(text){
  const s=String(text||'').normalize('NFD').replace(/[\u0300-\u036f]/g,'').replace(/[đĐ]/g,'d').toLowerCase().replace(/[^a-z0-9]+/g,'_').replace(/^_+|_+$/g,'');
  return (s||'mau_moi').slice(0,48);
 }
 function qtSay(text,error=false){if(!$('qtStatus'))return;$('qtStatus').textContent=text;$('qtStatus').dataset.error=error;}
 function setQtBusy(value,job=false){
  qtBusy=value;qtJobRunning=job;
  if(!qtDlg)return;
  for(const n of qtDlg.querySelectorAll('button,input,textarea'))n.disabled=value;
  $('qtClose').disabled=false;
  $('qtCancelBtn').disabled=false;
  $('qtCancelBtn').hidden=!value||!job;
  if(!value&&!quickDraft)$('qtSaveBtn').disabled=true;
 }
 async function qtWork(fn,job=false){
  if(qtBusy)return;
  const token=++generation;setQtBusy(true,job);
  try{return await fn(token);}
  catch(e){if(token===generation)qtSay(e.message,true);}
  finally{if(token===generation)setQtBusy(false);}
 }
 async function ensureLoaded(){
  if(loaded&&settings&&defaults)return;
  const data=await api('/api/records/templates',undefined,30000,true);
  defaults=data.defaults;settings=clone(data.settings||defaults);revision=data.revision;loaded=true;
 }
 async function openQuick(prefillPath=''){
  if(!qtDlg)return;
  quickDraft=null;
  if($('qtResult'))$('qtResult').hidden=true;
  if($('qtSaveBtn'))$('qtSaveBtn').disabled=true;
  const cur=currentActiveRow();
  const initialPath=(typeof prefillPath==='string'&&prefillPath.trim())||(cur?.path)||'';
  $('qtPath').value=initialPath;
  if(initialPath&&!$('qtName').value.trim()){
   $('qtName').value=initialPath.split(/[\\/]/).pop().replace(/\.(xlsx|pdf)$/i,'');
  }
  qtSay(initialPath?'Đã điền sẵn file mẫu. Nhập ví dụ tên PDF rồi bấm Tự học & Kiểm tra.':'Chọn 1 file Excel (.xlsx) hoặc PDF (.pdf) mẫu và ví dụ tên PDF muốn xuất.');
  if(!qtDlg.open)qtDlg.showModal();
 }
 if(qtDlg){
  const cancelQuick=()=>{++generation;scanner.cancel();setQtBusy(false);qtSay('Đã dừng xử lý. Anh có thể sửa lại ví dụ hoặc chọn file khác.');};
  $('qtCancelBtn').onclick=cancelQuick;
  $('qtClose').onclick=()=>{if(qtBusy&&qtJobRunning)cancelQuick();qtDlg.close();};
  qtDlg.addEventListener('cancel',()=>{if(qtBusy&&qtJobRunning)cancelQuick();});
  $('qtPickExcel').onclick=()=>qtWork(async token=>{
   const r=await api('/api/records/pick-excel',undefined,0);
   if(token!==generation||!r.paths?.length)return;
   $('qtPath').value=r.paths[0];
   if(!$('qtName').value.trim())$('qtName').value=r.paths[0].split(/[\\/]/).pop().replace(/\.xlsx$/i,'');
   qtSay('Đã chọn file Excel mẫu. Hãy nhập tên mẫu và ví dụ tên PDF.');
  });
  if($('qtPickPdf'))$('qtPickPdf').onclick=()=>qtWork(async token=>{
   const r=await api('/api/pick-pdf-files',undefined,0);
   if(token!==generation||!r.paths?.length)return;
   $('qtPath').value=r.paths[0];
   if(!$('qtName').value.trim())$('qtName').value=r.paths[0].split(/[\\/]/).pop().replace(/\.pdf$/i,'');
   qtSay('Đã chọn file PDF mẫu. Hãy nhập tên mẫu và ví dụ tên PDF muốn đổi.');
  });
  $('qtUseCurrent').onclick=()=>{
   const cur=currentActiveRow();
   if(!cur){qtSay('Hiện chưa chọn file nào trong danh sách bên trái.',true);return;}
   $('qtPath').value=cur.path;
   if(!$('qtName').value.trim())$('qtName').value=cur.oldName.replace(/\.(xlsx|pdf)$/i,'');
   qtSay('Đã chọn file đang xem làm mẫu.');
  };
  for(const chip of qtDlg.querySelectorAll('.qt-chip')){
   chip.onclick=()=>{$('qtExample').value=chip.dataset.example||'';};
  }
  $('qtLearnBtn').onclick=()=>qtWork(async token=>{
   const path=$('qtPath').value.trim();
   if(!path)throw Error('Bước 1: Vui lòng chọn 1 file mẫu (.xlsx hoặc .pdf).');
   const isPdf=/\.pdf$/i.test(path),isExcel=/\.xlsx$/i.test(path);
   if(!isPdf&&!isExcel)throw Error('Chỉ hỗ trợ file mẫu .xlsx hoặc .pdf.');
   const example=$('qtExample').value.trim();
   if(!example)throw Error('Bước 2: Hãy nhập ví dụ tên file PDF muốn xuất hoặc bấm 1 nút gợi ý bên dưới.');
   await ensureLoaded();
   if(token!==generation)return;
   const name=$('qtName').value.trim()||path.split(/[\\/]/).pop().replace(/\.(xlsx|pdf)$/i,'')||(isPdf?'Mẫu PDF mới':'Mẫu Excel mới');
   const baseTpl=isPdf?{
    id:uniqueId(slugifyId(name)),
    name,
    enabled:true,
    prompt:`Tên mẫu: ${name}\nVí dụ / quy tắc mong muốn: ${example}`,
    codePattern:defaults.templates[0].codePattern,
    uppercaseCodes:true,
    filenameTemplate:'{mode}-{analyte}-{unit}-{method}-{date}.pdf',
    codesSeparator:' ',
    elementsSeparator:' ',
    requireElements:false,
    elements:[],
    excel:null,
    pdf:{source:'text',containsAny:[],resultPattern:'',requireNumber:false,extractFields:true,methodColonReplacement:'-',dateFormat:'ddMMyyyy'}
   }:{
    id:uniqueId(slugifyId(name)),
    name,
    enabled:true,
    prompt:`Tên mẫu: ${name}\nVí dụ / quy tắc mong muốn: ${example}`,
    codePattern:defaults.templates[0].codePattern,
    uppercaseCodes:true,
    filenameTemplate:'{codes}_{elements}_Record.pdf',
    codesSeparator:' ',
    elementsSeparator:' ',
    requireElements:false,
    elements:[],
    excel:excel(),
    pdf:null
   };
   const fullPrompt=isPdf
    ?`Đây là mẫu PDF hồ sơ mới tên "${name}". Yêu cầu đặt tên & trích xuất: ${example}. Hãy nhận diện dấu hiệu đặc trưng (như mã biểu mẫu TM/... hoặc tiêu đề), chọn filenameTemplate phù hợp (có thể dùng {mode}, {analyte}, {unit}, {method}, {date}, {form_code}, {codes}, {elements}), và bật pdf.extractFields=true nếu cần tách DL/DT, chỉ tiêu, ĐVT (MPN/CFU), phương pháp và ngày góc trên trái.`
    :`Đây là mẫu biểu mới tên "${name}". Yêu cầu đặt tên & đọc dữ liệu: ${example}. Hãy đọc cấu trúc file Excel và ưu tiên giữ Print Area sẵn có nếu hợp lệ.`;
   qtSay(isPdf?'Đang nhờ AI phân tích cấu trúc file PDF và tạo quy tắc… (có thể bấm Dừng)':'Đang nhờ AI phân tích cấu trúc file Excel và tạo quy tắc… (có thể bấm Dừng)');
   const draftRes=await scanner.run({operation:'template-draft',template:baseTpl,prompt:fullPrompt,path},()=>{});
   if(token!==generation||!draftRes)return;
   if(!draftRes.ok)throw Error(draftRes.error||'Không tạo được bản nháp mẫu từ AI.');
   const candidate={...draftRes.template,name,enabled:true};
   qtSay('Đang chạy thử quy tắc vừa học trên file mẫu để kiểm tra…');
   const trialSettings=clone(settings);
   trialSettings.templates=[candidate,...trialSettings.templates];
   const testRes=await scanner.run({operation:'template-test',settings:trialSettings,templateId:candidate.id,path,useGemini:isPdf},()=>{});
   if(token!==generation||!testRes)return;
   if(!testRes.ok)throw Error(testRes.error||'Chạy thử bản nháp thất bại.');
   quickDraft=candidate;
   const p=testRes.preview||{},fText=formatFields(p.fields);
   $('qtResult').hidden=false;
   $('qtResult').dataset.valid=String(!!testRes.valid);
   $('qtBadge').textContent=testRes.valid
    ?'✅ Đã học xong mẫu và kiểm tra thành công! Bấm Lưu mẫu để sử dụng ngay.'
    :'⚠ Đã tạo bản nháp nhưng dữ liệu đọc được chưa đầy đủ (có thể chỉnh lại mô tả hoặc dùng Chỉnh nâng cao).';
   $('qtResName').textContent=p.name||'(Chưa ghép được tên PDF)';
   $('qtResSheet').textContent=isPdf?(p.scanned?'PDF scan (Vision/OCR)':'PDF có sẵn text'):`${p.sheet||'—'} · Vùng in: ${p.range||'Chưa xác định'}`;
   $('qtResCodes').textContent=(p.codes||[]).join(' · ')||'(Không dùng / chưa thấy mã mẫu)';
   $('qtResElements').textContent=fText||(p.elements||[]).join(' · ')||'(Không áp dụng / Chưa thấy chỉ tiêu)';
   $('qtResNote').textContent=[draftRes.notes,p.warning].filter(Boolean).join(' · ');
   $('qtSaveBtn').disabled=false;
   qtSay(testRes.valid?'Sẵn sàng! Kiểm tra tên PDF phía trên rồi bấm 💾 Lưu mẫu này & Áp dụng.':'Đã có bản nháp — có thể thử mô tả rõ hơn hoặc bấm 💾 Lưu / Chỉnh nâng cao.',!testRes.valid);
  },true);

  $('qtSaveBtn').onclick=()=>qtWork(async token=>{
   if(!quickDraft)throw Error('Hãy bấm Tự học & Kiểm tra trước khi lưu.');
   await ensureLoaded();
   if(token!==generation)return;
   const next=clone(settings);
   next.templates=[clone(quickDraft),...next.templates.filter(t=>t.id!==quickDraft.id)];
   const r=await api('/api/records/templates',{settings:next,revision});
   if(token!==generation)return;
   settings=r.settings;revision=r.revision;index=0;loaded=true;
   if(dlg.open)fill();
   const savedName=quickDraft.name;
   quickDraft=null;
   qtDlg.close();
   window.dispatchEvent(new CustomEvent('tentamus-record-templates-changed',{detail:{autoReanalyze:true,templateName:savedName}}));
  });

  $('qtOpenAdvanced').onclick=async()=>{
   const draftToInspect=quickDraft?clone(quickDraft):null;
   const samplePath=$('qtPath').value.trim();
   qtDlg.close();
   await open();
   if(samplePath)$('rtSample').value=samplePath;
   if(draftToInspect&&settings){
    settings.templates=[draftToInspect,...settings.templates.filter(t=>t.id!==draftToInspect.id)];
    index=0;fill();
    say('Đã chuyển bản nháp từ hướng dẫn nhanh sang trình chỉnh nâng cao (chưa lưu).');
   }
  };
 }
 if($('recordQuickLearn'))$('recordQuickLearn').onclick=()=>openQuick();
 globalThis.TentamusRecordTemplates={open,openQuick,reload:load,settings:()=>clone(settings),isBusy:()=>busy};
})();
