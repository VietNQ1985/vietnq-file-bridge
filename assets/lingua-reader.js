function linguaAction(request) {
  if (location.protocol !== 'https:') return null;
  // LinguaHub src/page-scripts/chat-dom-reader.ts selectors, limited to visible bodies.
  const services = {
    'web.whatsapp.com': {
      rows: ['#main [data-pre-plain-text]', '#main .message-in, #main .message-out'],
      body: '.selectable-text',
      composer: '#main footer [contenteditable="true"]'
    },
    'teams.microsoft.com': {
      composer: '[data-tid="ckeditor"] [contenteditable="true"], [contenteditable="true"].ck-editor__editable'
    },
    'outlook.office.com': {
      composer: '[contenteditable="true"][role="textbox"][aria-multiline="true"]'
    }
  };
  services['chat.zalo.me'] = {
    rows: ['#messageViewScroll .chat-item','#messageView .chat-item', '.message-view .message-item', '[id^="message-frame_"]'],
    body: '[data-component="message-text-content"], .text, .text-content, .message-content, .text-message',
    composer: '#richInput[contenteditable="true"]'
  };
  const domain = location.hostname.replace(/^outlook(?:-\w+)?\.cloud\.microsoft$/, 'outlook.office.com').replace(/^outlook\.(live|office365)\.com$/, 'outlook.office.com')
    .replace(/^teams\.(live\.com|cloud\.microsoft)$/, 'teams.microsoft.com');
  const service = services[domain];
  function visible(node) {
    const rect = node.getBoundingClientRect();
    const view = node.ownerDocument.defaultView;
    return rect.height && rect.width && rect.bottom > 0 && rect.right > 0 &&
      rect.top < view.innerHeight && rect.left < view.innerWidth && (node.checkVisibility?.({visibilityProperty:true,opacityProperty:true}) ?? true);
  }
  // LinguaHub chat-dom-reader: use the message viewport, not the chat list.
  function readTeams(page) {
    const panes = [
      '#chat-pane-list',
      '[data-tid="message-pane-list-viewport"]', '[data-tid="message-pane-body"]',
      '[data-tid="chat-pane-messageList"]', '[data-tid="chat-pane-message-list"]',
      '[data-tid="message-pane-list"]', '[data-tid="chat-pane"] [role="log"]',
      '[role="main"] [role="log"]', '[role="log"]', '[data-tid="chat-pane"]'
    ];
    const excluded = 'nav,aside,[role="navigation"],[role="tree"],[role="listbox"],[aria-hidden="true"],[hidden],[contenteditable="true"],[role="textbox"],[data-tid="chat-list"],[data-tid="chat-list-item"]';
    const eligible = node => !node.closest(excluded) && visible(node);
    const pane = panes.map(sel => [...page.querySelectorAll(sel)].find(eligible)).find(Boolean);
    const scope = pane || page;
    const clip = pane?.getBoundingClientRect();
    const inView = node => {
      if (!eligible(node)) return false;
      const r = node.getBoundingClientRect();
      return !clip || (r.bottom > clip.top && r.top < clip.bottom && r.left < clip.right && r.right > clip.left);
    };
    // Desktop Teams exposes #chat-pane-list > … > #message-body-N > #content-N.
    // Prefer these stable IDs over generic list items and navigation previews.
    const nativeRows = [...scope.querySelectorAll('[id^="message-body-"]')].filter(inView);
    if (nativeRows.length) {
      const lines = [];
      for (const item of nativeRows.slice(-60)) {
        const content = item.querySelector('[id^="content-"]') || item;
        if (!inView(content)) continue;
        const text = content.innerText?.trim();
        if (!text) continue;
        const author = item.querySelector('[data-tid="message-author-name"],[data-tid="message-author"]')?.innerText?.trim();
        lines.push(author ? author+': '+text : text);
      }
      if (lines.length) return lines.slice(-15);
    }
    const body = ['[data-tid="messageBodyContent"]','[data-tid="message-body"]',
      '[data-tid*="messageBody" i]', '[data-tid="message-content"]',
      '.message-body-content','[id^="content-"]'];
    const row = ['[data-tid="chat-pane-message"]','[data-tid="message"]',
      '[data-message-id]','[data-tid="chat-pane-message-wrapper"]','[id^="chat-pane-message-"]'];
    if (pane) row.push('[role="listitem"]','[role="article"]');
    const bubbles = [...scope.querySelectorAll(row.join(','))].filter(inView);
    const bodies = [...scope.querySelectorAll(body.slice(0,pane ? body.length : -1).join(','))].filter(inView);
    const candidates = [...bubbles,...bodies.filter(b => !bubbles.some(r => r.contains(b)))];
    const outer = candidates.filter(n => !candidates.some(p => p !== n && p.contains(n)))
      .sort((a,b) => a.getBoundingClientRect().top-b.getBoundingClientRect().top);
    const lines = [];
    for (const bubble of outer.slice(-60)) {
      let nodes = [];
      for (const selector of [...body,'[dir="auto"]']) {
        nodes = bubble.matches(selector) ? [bubble] : [...bubble.querySelectorAll(selector)].filter(inView);
        if (nodes.length) break;
      }
      if (!nodes.length && (!pane || bubble.querySelector(body.join(',')))) continue;
      const text = (nodes.length ? nodes : [bubble])
        .filter(n => !nodes.some(child => child!==n && n.contains(child)))
        .map(n => n.innerText || '').join('\n').split('\n').map(s=>s.trim()).filter(Boolean).join('\n');
      if (!text) continue;
      const author = bubble.querySelector('[data-tid="message-author-name"],[data-tid="message-author"]')?.innerText?.trim();
      lines.push(author && !text.startsWith(author) ? author+': '+text : text);
    }
    return lines.slice(-15);
  }

  function teamsContext() {
    const pages = [document];
    for (const frame of document.querySelectorAll('iframe')) {
      if (visible(frame) && frame.contentDocument?.location.origin === location.origin) pages.push(frame.contentDocument);
    }
    for (const page of pages) {
      const lines = readTeams(page);
      if (lines.length) return lines;
      for (const el of page.querySelectorAll('teams-app,teams-chat,chat-pane,[data-tid="chat-pane"],[role="main"]')) {
        if (el.shadowRoot && visible(el)) {
          const nested = readTeams(el.shadowRoot);
          if (nested.length) return nested;
        }
      }
    }
    return [];
  }
  // Outlook Web: only expanded mail in the reading pane, never inbox previews.
  function outlookContext() {
    const blocked = 'nav,aside,[hidden],[aria-hidden="true"],[contenteditable]:not([contenteditable="false"]),[role="textbox"],[role="listbox"],[role="option"],[role="tree"],[role="navigation"],[role="toolbar"],#MailList,[data-app-section="MailList"],[data-testid*="attachment" i]';
    const shown = n => !n.closest(blocked) && visible(n);
    const panes = ['#ReadingPaneContainerId','#ReadingPane','[id*="ReadingPane" i]',
      '[data-app-section="ReadingPane"]','[data-testid="reading-pane"]','main[aria-label]','[role="main"]'];
    const selectors = ['[id^="UniqueMessageBody"]','[data-testid="message-body"]',
      '[data-app-section="MessageBody"]','[role="document"][aria-label]',
      '[role="document"]','.allowTextSelection'];
    function extract(scope) {
      for (const selector of selectors) {
        if (scope===document && selector==='.allowTextSelection') continue;
        const found = [...scope.querySelectorAll(selector)].filter(n =>
          (shown(n) || (!n.closest(blocked) && !n.getBoundingClientRect().height &&
            [...n.children].some(shown))) && !n.querySelector('[role="listbox"],#MailList,[contenteditable="true"]'));
        const bodies = found.filter(n=>!found.some(other=>other!==n && other.contains(n)));
        const texts = bodies.slice(-10).map(n=>n.innerText?.trim()).filter(Boolean);
        if (texts.length) return texts;
      }
      return [];
    }
    const pane = panes.map(sel=>[...document.querySelectorAll(sel)].find(shown)).find(Boolean);
    let texts = extract(pane || document);
    if (!texts.length && pane) {
      for (const frame of pane.querySelectorAll('iframe')) {
        if (!shown(frame)) continue;
        const doc = frame.contentDocument;
        if (!doc?.body) continue;
        texts = extract(doc);
        if (!texts.length && frame.matches('[id*="MessageBody" i],[data-testid="message-body"]') && shown(doc.body))
          texts = [doc.body.innerText.trim()].filter(Boolean);
        if (texts.length) break;
      }
      if (!texts.length) texts = extract(document);
    }
    const parts = [];
    for (let text of texts) {
      while (text.length>3500) {
        const split = Math.max(text.lastIndexOf('\n',3500),text.lastIndexOf(' ',3500));
        const end = split>1800 ? split : 3500;
        parts.push(text.slice(0,end));
        text=text.slice(end).trimStart();
      }
      if (text) parts.push(text);
    }
    return parts;
  }
  function readContext() {
    if (request.id === 0) return outlookContext();
    if (request.id === 2) return teamsContext();
    for (const selector of service.rows) {
      const lines = [...document.querySelectorAll(selector)].filter(visible).slice(-15).map(row => {
        // WhatsApp places the quoted preview before the actual reply.
        const body = service.body === '.selectable-text'
          ? [...row.querySelectorAll(service.body)].filter(el =>
              !el.parentElement.closest('.selectable-text') &&
              !el.closest('[data-testid*="quoted"], [data-testid*="reply-context"], blockquote') &&
              el.innerText.trim()).at(-1)
          : service.body ? row.querySelector(service.body) : row;
        const text = body?.innerText.trim();
        const author = row.getAttribute('data-pre-plain-text') || row.querySelector('[data-tid="message-author-name"]')?.innerText;
        const prefix = row.closest('.message-out') ? 'Tôi: ' : author ? author + ' ' : row.closest('.message-in') ? 'Đối tác: ' : '';
        return text ? prefix + text : '';
      }).filter(Boolean);
      if (lines.length) return lines;
    }
    return [];
  }


  if (!service || ['outlook.office.com','web.whatsapp.com','teams.microsoft.com','chat.zalo.me'][request.id] !== domain) return null;
  if (request.op === 'read') {
    const selected = !request.live && window.getSelection()?.toString().trim();
    const messages = selected ? [selected] : readContext();
    const text = messages.join('\n\n');
    return {messages: text.length <= 24000 ? messages : [], text: text.length <= 24000 ? text : '', oversized: text.length > 24000};
  }
  const fields = [...document.querySelectorAll(service.composer)].filter(visible);
  if (fields.length !== 1 || fields[0].innerText.trim() || !request.text) return {inserted:false};
  const field = fields[0];
  field.focus();
  return {inserted: document.activeElement === field && document.execCommand('insertText',false,request.text)};
}
