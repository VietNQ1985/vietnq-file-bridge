function mountLingua({generate,styles}) {
  const by = id => document.getElementById(id);
  const panel = by('tab-lingua'), web = by('linguaWeb'), dock = by('linguaDock');
  const bridge = window.chrome?.webview;
  const root = dock.attachShadow({mode:'open'});
  root.innerHTML = `
  <style>
  :host{font:14px/1.5 "Segoe UI",sans-serif;color:#152641}
  *{box-sizing:border-box}
  main{padding:14px;display:grid;gap:14px}
  section{background:white;border:1px solid #dfe7f4;border-radius:17px;padding:14px;box-shadow:0 5px 18px #2147790b;min-width:0}
  header,footer,nav{display:flex;align-items:center;gap:7px;flex-wrap:wrap}
  header{justify-content:space-between}
  h3{margin:0;font-size:16px}
  button,select,textarea{font:inherit;border:1px solid #dce6f4;border-radius:10px;background:#f2f6fb;color:#182e51;padding:7px 10px}
  button,select,summary{cursor:pointer}
  button:hover{border-color:#3262ef}
  button:disabled{opacity:.55;cursor:default}
  nav{margin:10px 0 14px;gap:5px}
  nav button{font-size:12px;border-radius:18px;padding:5px 8px}
  textarea{display:block;width:100%;resize:vertical;background:#f6f8fc;margin:7px 0;min-height:68px}
  label{font-weight:600;font-size:13px}
  .blue{background:#255ef0;color:white;border-color:#255ef0;font-weight:600}
  footer button{flex:1;padding:10px 4px;font-weight:600}
  #suggest{border:1px dashed #89acff;color:#2459ea;background:#f5f8ff}
  output,small{display:block;font-size:12px;color:#526a91;margin-top:6px;overflow-wrap:anywhere}
  article{padding:10px 12px;border:1px solid #dce6f6;border-radius:14px;margin:9px 0;overflow-wrap:anywhere;white-space:pre-wrap}
  article p{margin:3px 0;color:#536c95;font-size:13px}
  article button{font-size:12px;margin:5px 4px 0 0}
  #consent{margin-top:10px;border-radius:12px;padding:12px;background:#f0f5ff;overflow-wrap:anywhere}
  #consent footer{margin-top:10px}
  #consent button{flex:1 1 100px}
  #feed{max-height:36vh;overflow:auto}
  details{border-top:1px solid #dfe7f4;padding-top:9px;margin-top:10px}
  summary{font-size:13px;color:#305ec8}
  #dot{color:#8793a6}#dot.on{color:#10ac73}
  </style>
  <main>
    <section>
      <header><h3><span id="dot">●</span> Dịch trực tiếp</h3><button id="live" class="blue">Bật dịch</button></header>
      <small id="state">Mở cuộc trò chuyện hoặc email để dịch từng tin.</small>
      <div id="consent" role="group" aria-labelledby="notice" hidden>
        <div id="notice">Khi bật dịch, Lingua sẽ gửi nội dung đang hiển thị đến Gemini, kể cả khi bạn chuyển hội thoại hoặc email trong dịch vụ này.</div>
        <footer><button id="cancel">Hủy</button><button class="blue" id="allow">Đồng ý bật dịch</button></footer>
      </div>
      <div id="feed" aria-live="polite"></div>
      <details><summary>Nâng cao</summary>
        <button id="context">Lấy nội dung</button>
        <textarea id="source" maxlength="24000" placeholder="Hoặc dán nội dung cần dịch"></textarea>
        <button id="translate">Dịch sang tiếng Việt</button> <button id="grammar">Sửa tiếng Anh</button>
        <button id="clear">Xóa nội dung</button>
      </details>
    </section>
    <section>
      <header><h3>✍️ &nbsp;Soạn &amp; Trả lời</h3>
      <select id="tone" aria-label="Giọng văn"><option>Lịch sự</option><option>Thân thiện</option><option>Ngắn gọn</option></select></header>
      <nav><button>👍 Đã nhận &amp; xử lý</button><button>📅 Hẹn phản hồi</button><button>📎 Xin thêm thông tin</button><button>✅ Xác nhận hoàn tất</button></nav>
      <label for="intent">❶ &nbsp;Ý trả lời (tiếng Việt · Ctrl+Enter để dịch nhanh)</label>
      <textarea id="intent" rows="3" maxlength="4000" placeholder="Ví dụ: Tôi sẽ kiểm tra lại và phản hồi vào sáng mai."></textarea>
      <footer><button id="voice">🎙 Nói</button><button class="blue" id="draft">Dịch</button><button id="suggest">Gợi ý 3 câu</button></footer>
      <output id="status"></output><div id="results"></div>
      <details><summary>Tùy chọn trả lời</summary>
        <label><input type="checkbox" id="use" checked> Dùng ngữ cảnh đang hiển thị</label>
        <small>Dịch và gợi ý gửi nội dung đến Gemini. Chèn chỉ tạo bản nháp trong ô trống.</small>
      </details>
    </section>
  </main>`;
  const $ = key => root.getElementById(key);
  const source=$('source'), intent=$('intent'), status=$('status'), feed=$('feed'), results=$('results');
  const buttons=[...panel.querySelectorAll('[data-service]')];
  let id=1, live=false, epoch=0, busy=false, pending=null, last='', timer, speech;
  const cache=new Map();
  const post=(op,extra={})=>bridge?.postMessage('lingua:'+JSON.stringify({op,id,...extra}));
  const active=()=>panel.classList.contains('active') && !document.querySelector('dialog:modal');
  const split=by('linguaSplit'), space=by('linguaSpace');
  const widthKey='tentamus.lingua.dockWidth';
  let preferred=0, drag=null;
  try { preferred=Number(localStorage.getItem(widthKey))||0; } catch {}
  // Settings stay in the desktop viewer. Only services previously opened are restored.
  const noticePanel=by('linguaNotices'), bell=by('linguaBell');
  const prefsKey='tentamus.lingua.notifications.v1';
  const prefs={enabled:15,seen:0,sound:true,preview:false};
  try{Object.assign(prefs,JSON.parse(localStorage.getItem(prefsKey)||'{}'))}catch{}
  const services=['Outlook','WhatsApp','Microsoft Teams','Zalo Web'];
  const badges=services.map((name,index)=>{
    const badge=document.createElement('span');
    badge.className='linguaBadge';
    badge.hidden=true;
    buttons.find(b=>+b.dataset.service===index).append(badge);
    return badge;
  });
  function configure(restore=false){
    if(!bridge)return;
    try{localStorage.setItem(prefsKey,JSON.stringify(prefs))}catch{}
    post('notifySettings',{enabled:prefs.enabled,sound:prefs.sound,preview:prefs.preview,background:!!(prefs.enabled & prefs.seen)});
    if(restore)services.forEach((_,index)=>{
      if(prefs.seen & prefs.enabled & (1<<index))post('warm',{id:index});
    });
  }
  function watchOpened(){
    if(bridge && active() && !(prefs.seen & (1<<id))){
      prefs.seen|=1<<id;
      configure();
    }
  }
  function displayCount(badge,count){
    badge.hidden=!count;
    badge.textContent=count>99?'99+':String(count||'');
    badge.title=count+' chưa đọc';
  }
  const wa=document.createElement('div');
  wa.hidden=true;
  wa.style.cssText='margin-top:6px;border-top:1px solid #dbe5fa;padding-top:6px';
  wa.innerHTML='<strong>Thông báo gốc WhatsApp</strong> · web.whatsapp.com <button class="btn sm" type="button" id="waAllow">Cấp quyền</button> <button class="btn sm" type="button" id="waBlock">Chặn</button> <span role="status" id="waState"></span>';
  noticePanel.append(wa);
  let waTimer;
  function showPermission(state,changed=false){
    clearTimeout(waTimer);
    const waiting=state==='waiting';
    by('waAllow').disabled=waiting||state==='granted';
    by('waBlock').disabled=waiting||state==='denied';
    const label={waiting:'Đang xử lý…',granted:'Đã cấp quyền.',denied:'Đã chặn.',default:'Chưa cấp quyền.'};
    by('waState').textContent=(label[state]||'Chưa xác nhận được quyền. Hãy tải lại WhatsApp và thử lại.')+
      (changed?' Bấm Tải lại để làm mới WhatsApp.':'');
    layout();
  }
  function permission(mode='check'){
    wa.hidden=id!==1||noticePanel.hidden;
    if(wa.hidden)return;
    showPermission('waiting');
    waTimer=setTimeout(()=>showPermission('error'),8000);
    post('waPermission',{mode});
  }
  by('waAllow').onclick=()=>permission('allow');
  by('waBlock').onclick=()=>permission('block');
  bell.disabled=!bridge;
  bell.onclick=()=>{
    noticePanel.hidden=!noticePanel.hidden;
    permission();
    bell.setAttribute('aria-expanded',String(!noticePanel.hidden));
    layout();
  };
  noticePanel.querySelectorAll('[data-notice]').forEach(input=>{
    const key=input.dataset.notice;
    const bit=1<<Number(key);
    input.checked=key in prefs ? prefs[key] : !!(prefs.enabled & bit);
    input.onchange=()=>{
      if(key in prefs)prefs[key]=input.checked;
      else prefs.enabled=input.checked ? prefs.enabled|bit : prefs.enabled&~bit;
      configure(true);
      by('linguaNoticeStatus').textContent='Đã lưu.';
    };
  });
  by('linguaTest').onclick=()=>post('testNotice');
  bridge?.addEventListener('message',e=>{
    const index=e.data?.lingua, data=e.data?.data;
    if(!Number.isInteger(index)||!services[index]||!data)return;
    if(Array.isArray(data.counts)){
      badges.forEach((badge,i)=>displayCount(badge,data.counts[i]));
      displayCount(by('linguaTotal'),data.counts.reduce((sum,n)=>sum+n,0));
    }
    if(data.openService){
      if(!panel.classList.contains('active'))document.querySelector('[data-tab="lingua"]').click();
      choose(index);
    }
    if(data.noticeError || 'testNotice' in data){
      by('linguaNoticeStatus').textContent=data.testNotice?'Đã gửi thử cho '+services[index]+'. Nếu chưa thấy, kiểm tra Thông báo Windows.':'Không gửi được. Kiểm tra cài đặt thông báo Windows.';
    }
  });
  configure(true);
  function sizeDock(save=false){
    const room=space.clientWidth;
    if(!room || dock.hidden)return;
    const max=Math.max(0,room-split.offsetWidth-Math.min(320,Math.round(room*0.45)));
    const min=Math.min(310,max);
    const normal=Math.min(490,Math.max(330,Math.round(room*0.35)));
    const width=Math.max(min,Math.min(max,Math.round(preferred||normal)));
    dock.style.setProperty('--lingua-width',width+'px');
    split.setAttribute('aria-valuemin',min);
    split.setAttribute('aria-valuemax',max);
    split.setAttribute('aria-valuenow',width);
    split.setAttribute('aria-valuetext',width+' px');
    if(save){
      preferred=preferred ? width : 0;
      try {
        if(preferred)localStorage.setItem(widthKey,String(width));
        else localStorage.removeItem(widthKey);
      } catch {}
    }
  }
  split.onpointerdown=e=>{
    if(e.button!==0 || drag)return;
    e.preventDefault();
    split.focus({preventScroll:true});
    split.setPointerCapture(e.pointerId);
    drag={id:e.pointerId,x:e.clientX,width:dock.offsetWidth,previous:preferred};
    split.classList.add('dragging');
  };
  split.onpointermove=e=>{
    if(drag?.id!==e.pointerId)return;
    preferred=Math.max(1,drag.width+drag.x-e.clientX);
    sizeDock();
  };
  function finish(e){
    if(drag?.id!==e.pointerId)return;
    // The last move can be coalesced while the native WebView is resizing.
    if(e.type==='pointerup')preferred=Math.max(1,drag.width+drag.x-e.clientX);
    if(e.type==='pointercancel')preferred=drag.previous;
    drag=null;
    split.classList.remove('dragging');
    sizeDock(true);
    layout();
  }
  split.onpointerup=split.onpointercancel=split.onlostpointercapture=finish;
  split.ondblclick=()=>{preferred=0;sizeDock(true)};
  split.onkeydown=e=>{
    if(!['ArrowLeft','ArrowRight','Home','End','Enter'].includes(e.key))return;
    e.preventDefault();
    preferred=({ArrowLeft:dock.offsetWidth+24,ArrowRight:dock.offsetWidth-24,
      Home:1,End:space.clientWidth,Enter:0})[e.key];
    sizeDock(true);
  };
  new ResizeObserver(()=>sizeDock()).observe(space);
  function layout(){
    const r=web.getBoundingClientRect();
    if(!active() || !r.width || !r.height) return post('hide');
    watchOpened();
    post('show',{l:r.left/innerWidth,r:r.right/innerWidth,t:r.top/innerHeight,b:r.bottom/innerHeight});
  }
  function closeConsent(){
    $('consent').hidden=true;
    $('live').hidden=false;
  }
  function stop(){
    closeConsent();
    live=false; epoch++; busy=false; pending=null; clearTimeout(timer);
    $('live').textContent='Bật dịch'; $('dot').className='';
    $('state').textContent='Dịch tự động đang tắt.';
    speech?.abort(); speech=null;
  }
  function clear(){
    stop(); cache.clear(); last=''; source.value=intent.value=status.textContent='';
    feed.replaceChildren(); results.replaceChildren();
  }
  function choose(next){
    if(id!==next) clear();
    id=next;
    wa.hidden=id!==1;
    buttons.forEach(b=>b.setAttribute('aria-pressed',String(+b.dataset.service===id)));
    web.textContent='Đang mở '+buttons.find(b=>+b.dataset.service===id).textContent.trim()+'…';
    layout();
    permission();
  }
  buttons.forEach(b=>b.onclick=()=>choose(+b.dataset.service));
  by('linguaReload').onclick=()=>{clear();layout();post('reload')};
  by('linguaToggle').onclick=()=>{
    split.hidden=dock.hidden=!dock.hidden;
    sizeDock();
    if(dock.hidden) stop();
    by('linguaToggle').textContent=dock.hidden?'Hiện trợ lý':'Ẩn trợ lý';layout();
  };
  function add(parent,tag,text){
    const el=document.createElement(tag);el.textContent=text;parent.append(el);return el;
  }
  function show(item,index,mode){
    const card=add(results,'article','');
    if(mode==='suggest') add(card,'strong',styles[index]+'\n');
    add(card,'div',item.text);
    if(item.vi!==item.text) add(card,'p',item.vi);
    add(card,'button','Sao chép').onclick=async()=>{
      try{await navigator.clipboard.writeText(item.text);status.textContent='Đã sao chép.'}
      catch{status.textContent='Chọn bản dịch và nhấn Ctrl+C.'}
    };
    if(bridge) add(card,'button','Chèn bản nháp').onclick=()=>post('insert',{text:item.text});
  }
  async function run(mode,text){
    const token=++epoch;
    busy=true; results.replaceChildren();status.textContent='Đang xử lý…';
    const data={mode,source:text,target:mode==='translate'?'Vietnamese':'English'};
    if(['suggest','draft'].includes(mode)) Object.assign(data,{intent:intent.value.trim(),tone:$('tone').value});
    try{
      if(!text && mode!=='draft' && !(mode==='suggest' && intent.value.trim())) throw Error('Mở hội thoại hoặc nhập nội dung ở Nâng cao.');
      const items=await generate(data);
      if(token!==epoch)return;
      status.textContent='Kiểm tra nội dung trước khi dùng.';
      items.forEach((item,i)=>show(item,i,mode));
    }catch(e){if(token===epoch)status.textContent=e.message}
    finally{if(token===epoch)busy=false}
  }
  async function render(lines){
    const key=JSON.stringify(lines);
    if(key===last)return;
    if(id===0) feed.scrollTop=0;
    last=key;
    const missing=[...new Set(lines.filter(line=>!cache.has(line)))];
    const token=epoch;
    function draw(){
      const previousTop=feed.scrollTop;
      const follow=feed.scrollHeight-feed.clientHeight-previousTop<12;
      feed.replaceChildren();
      for(const line of lines){
        const card=add(feed,'article','');
        if(cache.get(line)!==line.trim()) add(card,'p',line);
        add(card,'div',cache.get(line)||'Đang dịch…');
      }
      feed.scrollTop=id===0 ? previousTop : follow?feed.scrollHeight:previousTop;
    }
    draw();
    if(!missing.length)return;
    busy=true;
    try{
      const items=await generate({mode:'batch',source:missing,target:'Vietnamese'});
      if(token!==epoch)return;
      missing.forEach((line,i)=>cache.set(line,items[i].vi));
      draw();
      while(cache.size>120)cache.delete(cache.keys().next().value);
    }catch(e){if(token===epoch){stop();last='';feed.replaceChildren();$('state').textContent=e.message}}
    finally{if(token===epoch)busy=false}
  }
  function read(action){
    if(pending)return;
    pending=action;
    post('read',{live:action==='live',action});
    timer=setTimeout(()=>{pending=null;$('state').textContent='Không đọc được nội dung. Hãy tải lại dịch vụ.'},6000);
  }
  $('live').onclick=()=>{
    if(live){stop();last='';return}
    $('live').hidden=true;
    $('consent').hidden=false;
    $('cancel').focus({preventScroll:true});
    $('consent').scrollIntoView({block:'nearest'});
  };
  $('cancel').onclick=()=>{closeConsent();$('live').focus()};
  root.addEventListener('keydown',event=>{
    if(event.key==='Escape'&&!$('consent').hidden){
      event.stopPropagation();
      $('cancel').click();
    }
  });
  $('allow').onclick=()=>{
    if($('consent').hidden || dock.hidden || !active())return;
    closeConsent();
    $('live').focus();
    live=true;last='';$('live').textContent='Tạm dừng';$('dot').className='on';$('state').textContent='Đang chờ tin nhắn…';read('live');
  };
  setInterval(()=>{if(active() && live && !busy && !pending && !document.hidden)read('live')},3000);
  $('context').onclick=()=>read('context');
  $('clear').onclick=clear;
  $('grammar').onclick=()=>run('grammar',source.value);
  $('translate').onclick=()=>run('translate',source.value);
  for(const mode of ['draft','suggest']) $(mode).onclick=()=>{
    if(mode==='draft'&&!intent.value.trim()){intent.focus();return}
    if(bridge && $('use').checked){
      if(pending){status.textContent='Đang lấy nội dung, vui lòng thử lại.';return}
      read(mode);
    }else run(mode,$('use').checked?source.value:'');
  };
  root.addEventListener('input',()=>{epoch++;busy=false;last='';results.replaceChildren();status.textContent=''});
  intent.onkeydown=e=>{if(e.ctrlKey&&e.key==='Enter'){e.preventDefault();$('draft').click()}};
  const phrases=['Tôi đã nhận được thông tin và sẽ xử lý.','Tôi sẽ kiểm tra và phản hồi sớm.','Bạn vui lòng cung cấp thêm thông tin được không?','Tôi xác nhận công việc đã hoàn tất.'];
  root.querySelectorAll('nav button').forEach((b,i)=>b.onclick=()=>{intent.value=phrases[i];intent.dispatchEvent(new Event('input',{bubbles:true}));intent.focus()});
  $('voice').onclick=()=>{
    const Speech=window.SpeechRecognition||window.webkitSpeechRecognition;
    if(!Speech){status.textContent='Đặt con trỏ vào ô nhập và nhấn Windows + H để nói.';intent.focus();return}
    speech=new Speech();speech.lang='vi-VN';
    speech.onresult=e=>{intent.value=e.results[0][0].transcript;intent.dispatchEvent(new Event('input',{bubbles:true}))};
    speech.onerror=()=>{status.textContent='Hãy dùng Windows + H để nhập bằng giọng nói.';intent.focus()};
    speech.start();
  };
  if(!bridge){
    web.textContent='Mở ứng dụng Windows để đăng nhập và sử dụng Lingua.';
    $('live').disabled=$('context').disabled=true;
    buttons.forEach(b=>b.disabled=true);return;
  }
  bridge.addEventListener('message',event=>{
    if(event.data?.lingua!==id||!active())return;
    const data=event.data.data;
    if(data?.counts||data?.openService||data?.noticeError||data?.testNotice!==undefined)return;
    if(data?.error){web.textContent=$('state').textContent=data.error;return}
    if(id===1 && typeof data?.waPermission==='string'){showPermission(data.waPermission,data.changed);return}
    if(data?.ready){web.textContent='';if(id===1)permission();return}
    if(typeof data?.inserted==='boolean'){
      status.textContent=data.inserted?'Đã chèn bản nháp.':'Hãy mở một ô trả lời trống hoặc sao chép thủ công.';return;
    }
    const action=pending;
    if(!action || event.data.action!==action)return;
    clearTimeout(timer); pending=null;
    const text=data?.text||'';
    if(action==='draft'||action==='suggest'){
      if(!text && action==='suggest' && !intent.value.trim()){
        status.textContent='Chưa đọc được hội thoại. Hãy chọn đoạn tin nhắn hoặc nhập ý trả lời.';
        return;
      }
      run(action,text);return;
    }
    if(!text){
      $('state').textContent=data?.oversized?'Chọn đoạn ngắn hơn 24.000 ký tự.':'Mở một cuộc trò chuyện hoặc email để lấy nội dung.';
      if(id===0 && !data?.oversized)$('state').textContent='Chưa nhận diện được thân thư Outlook. Hãy mở rộng thư hoặc chọn đoạn cần dịch trong Nâng cao.';
      if(action==='live'){feed.replaceChildren();last=''; if(id===2 && !data?.oversized)$('state').textContent='Đang chờ tin nhắn Teams hiển thị…'}
      return;
    }
    source.value=text;
    if(action==='live'&&live){
      $('state').textContent='Đang dịch tự động · '+data.messages.length+(id===0?' đoạn email':' mục');
      render(data.messages);
    }else $('state').textContent='Đã lấy nội dung.';
  });
  new ResizeObserver(layout).observe(web);
  new MutationObserver(()=>{if(!active())clear();layout()}).observe(panel,{attributes:true,attributeFilter:['class']});
  document.querySelectorAll('dialog').forEach(d=>new MutationObserver(layout).observe(d,{attributes:true,attributeFilter:['open']}));
  window.addEventListener('resize',layout);
  window.addEventListener('pagehide',()=>post('hide'));
  choose(1);
}
