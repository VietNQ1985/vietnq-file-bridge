const assert=require('node:assert/strict');
const fs=require('node:fs');
const {chromium}=require(process.argv[2]||'playwright');
(async()=>{
 const browser=await chromium.launch({channel:'chrome',headless:true});
 try{
  const page=await browser.newPage();
  const reader=fs.readFileSync('assets/lingua-unread.js','utf8');
  const fixtures=[
   ['outlook.office.com','<div role="treeitem" aria-label="Inbox, 8 unread">Inbox</div><div role="treeitem" aria-label="Other, 4 unread">Other</div>',8],
   ['web.whatsapp.com','<div role="row"><span data-testid="last-msg">private sample</span><span data-testid="unread-count">3</span></div><span data-testid="unread-count">2</span>',5],
   ['teams.cloud.microsoft','<nav><span data-tid="chat-badge">4</span></nav><span aria-label="3 unread messages"></span><div id="chat-pane-list"><span data-tid="badge">22</span></div>',4],
   ['chat.zalo.me','<div class="leftbar"><b class="badge">3</b></div><div class="unread-count">2</div>',3]
  ];
  for(const [id,[host,body,count]] of fixtures.entries()){
   await page.route('https://'+host+'/**',r=>r.fulfill({contentType:'text/html',body:'<title>Service</title>'+body}));
   await page.goto('https://'+host+'/');
   const read=(preview=false)=>page.evaluate('('+reader+')('+id+','+preview+')');
   assert.deepEqual(await read(),{count,snippet:''});
   if(id===0){
     await page.locator('[role="treeitem"]').first().evaluate(n=>n.setAttribute('aria-label','Hộp thư đến, 1.250 thư chưa đọc'));
     assert.equal((await read()).count,1250);
   }
   if(id===1)assert.equal((await read(true)).snippet,'private sample');
   await page.evaluate(()=>document.title='(12) New');
   assert.equal((await read()).count,12);
   await page.evaluate(()=>{document.title='Service';document.body.innerHTML='<button aria-label="Mark as unread">1</button><span class="badge" hidden>3</span>'});
   assert.equal((await read()).count,0);
  }
  console.log('PASS unread totals, title, preview privacy, cleared counts for all 4 services');
 }finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
