// Adapted from LinguaHub workspace-unread-dom.ts. No message history or Gemini requests.
function unreadSnapshot(id, preview) {
  const hosts = [
    ['outlook.office.com','outlook.live.com','outlook.office365.com','outlook.cloud.microsoft'],
    ['web.whatsapp.com'],['teams.microsoft.com','teams.live.com','teams.cloud.microsoft'],['chat.zalo.me']
  ];
  if(location.protocol!=='https:' || !hosts[id]?.includes(location.hostname)) return null;
  const title = document.title.match(/^\s*[(\[]\s*(\d{1,6})\+?\s*[)\]]/);
  const selectors = [
    '[role="treeitem"][aria-label], [data-folder-name], [data-testid="inbox-unread-count"], [data-folder-id] [title]',
    '[data-testid="icon-unread-count"],[data-testid="unread-count"],[aria-label*="unread message" i],[aria-label*="tin nhắn chưa đọc" i]',
    '[data-tid*="badge" i],[data-testid*="badge" i],[aria-label*="unread" i],[aria-label*="chưa đọc" i],[data-tid*="app-bar"] .fui-Badge',
    '.z-noti-badge,.unread-count,.unread-badge,.nav-item .badge,.leftbar .badge,#message-tab .badge,[class*="unread-count"],[class*="unread-badge"],[class*="__unread"],[aria-label*="chưa đọc" i]'
  ];
  const aggregate='nav,[role="navigation"],.leftbar,.left-menu,#main-tab,.nav-tabs,[data-tid="app-bar"],[data-tid="app-bar-static"]';
  const excluded='[hidden],[aria-hidden="true"],[contenteditable="true"],[role="log"],#chat-pane-list,[data-tid="chat-pane-messageList"],#main [data-id],.message-view,#chatView,[role="document"],[id^="UniqueMessageBody"]';
  const counts=[];
  for(const el of document.querySelectorAll(selectors[id])){
    if(el.closest(excluded)||!el.getClientRects().length||!el.checkVisibility({visibilityProperty:true,opacityProperty:true}))continue;
    const label=el.getAttribute('aria-label')||el.title||'';
    if(/mark.+unread|đánh dấu.+chưa đọc/i.test(label))continue;
    const raw=el.childElementCount===0 ? el.textContent.trim() : '';
    let count=/^\d{1,6}\+?$/.test(raw)?parseInt(raw,10):Number(label.match(/(?:^|\D)(\d{1,6})\+?\s*(?:unread|(?:tin nhắn |thư |mục )?chưa đọc)/i)?.[1]);
    if(id===0){
      const mailCount=label.match(/(?:^|[^0-9.,])([0-9][0-9., ]*)\s+(?:unread|(?:thư |mục )?chưa đọc)/i);
      if(mailCount)count=Number(mailCount[1].replace(/\D/g,''));
      const row=el.closest('[role="treeitem"],[data-folder-name]')||el;
      const folder=row.getAttribute('data-folder-name')||row.getAttribute('aria-label')||row.innerText||'';
      if(!el.matches('[data-testid="inbox-unread-count"]')&&!/^(inbox|hộp thư đến|hộp thư)(?:\s|,|$)/i.test(folder.trim()))continue;
      if(!count)count=Number(row.innerText?.trim().match(/^(?:inbox|hộp thư(?: đến)?)\s*\(?([0-9., ]+)\+?\)?$/i)?.[1]?.replace(/\D/g,''));
    }
    if(!count && id!==0 && !el.matches('button,[role="button"],input,[role="tab"]') &&
      (/unread|chưa đọc/i.test(label)||/unread[-_]?badge|__unread/.test(el.className))) count=1;
    if(count>0)counts.push({el,count});
  }
  const leaves=counts.filter(x=>!counts.some(y=>x!==y&&x.el.contains(y.el)));
  const totals=leaves.filter(x=>id===0||x.el.closest(aggregate));
  const count=Math.min(999999,title?Number(title[1]):totals.length?Math.max(...totals.map(x=>x.count)):leaves.reduce((n,x)=>n+x.count,0));
  let snippet='';
  if(preview && count){
    const row=id===0 ? document.querySelector('#MailList [data-is-unread="true"],[role="option"][aria-label*="unread" i],[role="option"][aria-label*="chưa đọc" i]') :
      leaves.map(x=>x.el.closest('[role="row"],[role="listitem"],[role="treeitem"],.conv-item')).find(Boolean);
    snippet=row?.querySelector('[data-testid="last-msg"],[data-tid*="last-message"],[data-tid*="preview"],[data-testid="subject"],.conv-item-title__name,.truncate')?.innerText?.trim().slice(0,100)||'';
  }
  return {count,snippet};
}
