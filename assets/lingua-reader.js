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
      rows: ['[data-tid="chat-pane-message"]', '[data-tid="message"]', '[data-message-id]'],
      body: '[data-tid="messageBodyContent"], [data-tid="message-body"], .message-body-content',
      composer: '[data-tid="ckeditor"] [contenteditable="true"], [contenteditable="true"].ck-editor__editable'
    },
    'outlook.office.com': {
      rows: ['[id^="UniqueMessageBody"]', '[data-testid="message-body"]', '[role="document"][aria-label]'],
      composer: '[contenteditable="true"][role="textbox"][aria-multiline="true"]'
    }
  };
  services['chat.zalo.me'] = {
    rows: ['#messageView .chat-item', '.message-view .message-item', '[id^="message-frame_"]'],
    body: '.text, .text-content, .message-content, .text-message',
    composer: '#richInput[contenteditable="true"]'
  };
  const domain = location.hostname.replace(/^outlook\.(live|office365)\.com$/, 'outlook.office.com')
    .replace(/^teams\.(live\.com|cloud\.microsoft)$/, 'teams.microsoft.com');
  const service = services[domain];
  function visible(node) {
    const rect = node.getBoundingClientRect();
    return rect.height && rect.width && rect.bottom > 0 && rect.right > 0 &&
      rect.top < innerHeight && rect.left < innerWidth && node.checkVisibility({visibilityProperty:true,opacityProperty:true});
  }
  function readContext() {
    for (const selector of service.rows) {
      const lines = [...document.querySelectorAll(selector)].filter(visible).slice(-15).map(row => {
        const body = service.body ? row.querySelector(service.body) : row;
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
