/* Function visibility and the last screen belong to the local application config. */
(() => {
  const el=id=>document.getElementById(id);
  const cacheKey='tentamus_workspace_v1';
  const featureNames=[
    ['search','Hồ sơ & Kết quả'],['explorer','Explorer'],['rawobs','Quan trắc gốc (ISO 17025)'],['m1a','M1A ↔ ĐKKN OCR'],['tool','Copy / Shortcut hàng loạt'],
    ['sign','Ký điện tử PDF'],['merge','Nối / Gộp PDF'],['rename','Đổi tên PDF BCKQ'],
    ['records','Đổi tên (Excel–PDF)'],['micro','Đổi tên PDF Vi sinh'],['gemini','Gemini AI']
  ];
  const pdfIds=['sign','merge','rename','records','micro'];
  const defaults={hiddenFeatures:[],lastTab:'esign',lastPdfTab:'rename',lastSettingsTab:'gen',sidebarCollapsed:false};
  let config={...defaults},ready=false,restoring=true,tail=Promise.resolve(),lastNavigation='';
  const enabled=id=>!config.hiddenFeatures.includes(id);
  async function api(body) {
    const options=body===undefined?{}:{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body),keepalive:true};
    const response=await fetch(BRIDGE_URL+'/api/workspace',options);
    const data=await response.json();
    if(!response.ok||!data.ok)throw Error(data.error||'Chưa lưu được cấu hình giao diện.');
    return data.workspace;
  }
  function cache() {try{localStorage.setItem(cacheKey,JSON.stringify(config));}catch(_){}}
  function enqueue(patch) {
    const task=tail.catch(()=>{}).then(()=>api(patch));
    tail=task;
    return task;
  }
  function choices() {
    const parent=el('featureChoices');parent.replaceChildren();
    for(const [id,name] of featureNames) {
      const label=document.createElement('label'),box=document.createElement('input');
      box.type='checkbox';box.dataset.feature=id;box.checked=enabled(id);
      box.onchange=()=>el('featuresStatus').textContent='Có thay đổi chưa lưu.';
      label.append(box,document.createTextNode(name));parent.append(label);
    }
  }
  function activeNavigation() {
    return {
      lastTab:document.querySelector('.tab-btn.active')?.dataset.tab||'settings',
      lastPdfTab:document.querySelector('.pdf-sub-btn.primary')?.dataset.pdfsub||config.lastPdfTab,
      lastSettingsTab:document.querySelector('.sd-tab.active')?.dataset.sdtab||config.lastSettingsTab,
      sidebarCollapsed:el('appSidebar').classList.contains('collapsed')
    };
  }
  function remember() {
    if(!ready||restoring)return;
    const next=activeNavigation(),key=JSON.stringify(next);
    if(key===lastNavigation)return;
    lastNavigation=key;Object.assign(config,next);cache();
    enqueue(next).catch(error=>{el('featuresStatus').textContent=error.message;});
  }
  function visibleTab(tab) {
    if(tab==='settings')return true;
    return tab==='esign'?pdfIds.some(enabled):enabled(tab);
  }
  function navigate(tab,pdf,settings) {
    if(!visibleTab(tab))tab=['search','explorer','rawobs','m1a','tool','esign','settings'].find(visibleTab);
    if(tab==='esign'&&!enabled(pdf))pdf=pdfIds.find(enabled);
    document.querySelector('.tab-btn[data-tab="'+tab+'"]')?.click();
    if(tab==='esign')document.querySelector('.pdf-sub-btn[data-pdfsub="'+pdf+'"]')?.click();
    if(tab==='settings')switchSettingsTab(settings||'gen');
  }
  function visibility() {
    for(const id of ['search','explorer','rawobs','m1a','tool'])document.querySelector('.tab-btn[data-tab="'+id+'"]').hidden=!enabled(id);
    for(const id of pdfIds)document.querySelector('.pdf-sub-btn[data-pdfsub="'+id+'"]').hidden=!enabled(id);
    const pdfNav=document.querySelector('.tab-btn[data-tab="esign"]');
    pdfNav.hidden=!pdfIds.some(enabled);
    pdfNav.querySelector('.nav-desc').textContent=pdfIds.filter(enabled).map(id=>({sign:'Ký số',merge:'Nối PDF',rename:'BCKQ',records:'Excel–PDF',micro:'Vi sinh'})[id]).join(' · ');
    el('toggleGeminiBtn').hidden=!enabled('gemini');
    document.body.classList.toggle('workspace-hide-gemini',!enabled('gemini'));
    document.body.classList.toggle('workspace-hide-sign',!enabled('sign'));
    if(!enabled('gemini'))openGeminiPane(false);
    const current=activeNavigation();
    if(!visibleTab(current.lastTab)||(current.lastTab==='esign'&&!enabled(current.lastPdfTab)))navigate(current.lastTab,current.lastPdfTab,current.lastSettingsTab);
  }
  async function saveFeatures() {
    await readyPromise;
    const hiddenFeatures=[...document.querySelectorAll('#featureChoices input')].filter(box=>!box.checked).map(box=>box.dataset.feature);
    if(JSON.stringify(hiddenFeatures)!==JSON.stringify(config.hiddenFeatures)){
      const saved=await enqueue({hiddenFeatures});
      config.hiddenFeatures=saved.hiddenFeatures;cache();visibility();choices();remember();await tail;
    }
    el('featuresStatus').textContent='Đã lưu chức năng hiển thị trên máy này.';
  }
  // Capture also covers keyboard shortcuts and native host requests that call click().
  document.addEventListener('click',event=>{
    if(!ready)return;
    const button=event.target.closest('.tab-btn,.pdf-sub-btn,#toggleGeminiBtn,#quickSignPdfBtn');
    if(!button)return;
    if(button.dataset.tab==='esign'){
      const current=document.querySelector('.pdf-sub-btn.primary')?.dataset.pdfsub;
      if(!enabled(current))document.querySelector('.pdf-sub-btn[data-pdfsub="'+pdfIds.find(enabled)+'"]')?.click();
    }
    const feature=button.dataset.tab==='esign'?(pdfIds.some(enabled)?null:'esign'):
      button.dataset.pdfsub||({toggleGeminiBtn:'gemini',quickSignPdfBtn:'sign'})[button.id]||button.dataset.tab;
    if(feature&&feature!=='settings'&&(button.hidden||!enabled(feature))){
      event.preventDefault();event.stopImmediatePropagation();
      TentamusStatus.notice('Bật lại trong Cấu hình → Chức năng hiển thị.','blocked','Chức năng đang ẩn');
    }
  },true);
  const observer=new MutationObserver(()=>remember());
  for(const button of document.querySelectorAll('.tab-btn,.pdf-sub-btn,.sd-tab'))observer.observe(button,{attributes:true,attributeFilter:['class']});
  observer.observe(el('appSidebar'),{attributes:true,attributeFilter:['class']});
  el('featuresShowAll').onclick=()=>{
    for(const box of document.querySelectorAll('#featureChoices input'))box.checked=true;
    el('featuresStatus').textContent='Có thay đổi chưa lưu.';
  };
  const presets={
    lab:['search','rawobs','tool','records','micro','gemini'],
    reporting:['search','rawobs','sign','merge','rename','records','micro','gemini'],
    receiving:['m1a','sign','merge','rename','gemini'],
    cs:['search','rawobs','m1a','merge','rename','gemini'],
    qa:['search','rawobs','records','micro','rename','sign','merge','gemini'],
    all:featureNames.map(x=>x[0])
  };
  for(const btn of document.querySelectorAll('[data-preset]')){
    btn.onclick=()=>{
      const allowed=presets[btn.dataset.preset]||presets.all;
      for(const box of document.querySelectorAll('#featureChoices input')){
        box.checked=allowed.includes(box.dataset.feature);
      }
      saveFeatures().catch(e=>{el('featuresStatus').textContent=e.message;});
    };
  }
  async function reload() {
    await tail.catch(()=>{});
    const saved=await api();config={...defaults,...saved};cache();
    visibility();choices();remember();
  }
  const readyPromise=(async()=>{
    try{config={...defaults,...await api()};}
    catch(error){
      try{const cached=JSON.parse(localStorage.getItem(cacheKey));if(Array.isArray(cached?.hiddenFeatures))config={...defaults,...cached};}catch(_){}
      el('featuresStatus').textContent=error.message;
    }
    choices();ready=true;
    const sidebar=el('appSidebar');sidebar.classList.toggle('collapsed',config.sidebarCollapsed);
    el('sidebarToggle').textContent=config.sidebarCollapsed?'▶':'◀';
    visibility();
    const params=new URLSearchParams(location.search),requested=params.get('tab');
    const pdf=pdfIds.includes(requested)?requested:requested==='esign'?'sign':config.lastPdfTab;
    const tab=pdfIds.includes(requested)||requested==='esign'?'esign':['search','explorer','rawobs','m1a','tool','settings'].includes(requested)?requested:config.lastTab;
    navigate(tab,pdf,params.get('sub')||config.lastSettingsTab);
    restoring=false;remember();
  })();
  window.TentamusWorkspace={ready:readyPromise,saveFeatures,reload,flush:()=>tail};
  window.addEventListener('tentamus-config-changed',()=>reload().catch(error=>el('featuresStatus').textContent=error.message));
})();
