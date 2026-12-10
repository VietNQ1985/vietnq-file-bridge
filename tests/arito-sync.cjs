const fs=require('node:fs'),path=require('node:path'),vm=require('node:vm'),assert=require('node:assert/strict');
const source=fs.readFileSync(process.argv[2]||path.join(__dirname,'../extension/arito_hook.js'),'utf8');
const settle=()=>new Promise(resolve=>setImmediate(resolve));
const reply=(status=200,ok=true)=>({ok:status>=200&&status<300,json:async()=>({ok})});
function scenario(responses=[],pollResponses=[]){
 let now=100000,timerId=0,needsSync=false;const timers=new Map(),posts=[];
 const rows=[{sample_code:'TEST-SAMPLE-1',ten_param:'Test parameter',xid:'test-row',status:0}];
 const directory={options:{controller:'zcnkqkn',inputFields:['xid']},
  grid:()=>({_currRow:0,data:{obj:{ColumnNames:['sample_code','ten_param','xid','kq_ghi_nhan']},count:()=>rows.length}}),
  valGrid(...args){assert.equal(args.length,3,'Sync must never write a grid value');return rows[args[0]]?.[args[1]]??'';},
  request(){throw Error('No Save/request calls in a read-only sync test');}};
 const jquery=()=>({fdir:()=>directory});jquery.fn={fdir(){}};
 const element=()=>({style:{},append(){},appendChild(){},addEventListener(){}});
 const context=vm.createContext({AbortController,Date:class extends Date{static now(){return now}},
  jQuery:jquery,location:{href:'https://test.arito.vn/?id=zcnkqkn',origin:'https://test.arito.vn'},
  document:{hidden:false,body:element(),createElement:element,addEventListener(){},querySelector:()=>null,querySelectorAll:()=>[{offsetParent:{}}]},
  addEventListener(){},setTimeout(fn,delay){const id=++timerId;timers.set(id,{fn,delay});return id;},clearTimeout:id=>timers.delete(id),setInterval:()=>++timerId,
  fetch(url,options){
   if(url.endsWith('/api/sync/pending-apply')){assert.equal(options.cache,'no-store');const action=pollResponses.shift();if(action)return action(options);}
   if(!url.endsWith('/api/sync/state'))return Promise.resolve({ok:true,json:async()=>({ok:true,desktop:true,hasPending:false,needsSync})});
   posts.push({body:JSON.parse(options.body),signal:options.signal});
   const action=responses.shift();if(!action)needsSync=false;return action?action(options):Promise.resolve(reply());
  }});
 context.window=context;
 vm.runInContext(source.replace('window.__vietnqOpenTool = openTool;','window.__testPushSync = pushSyncState; window.__testPollSync = pollPendingApplyFromMonitor2; window.__vietnqOpenTool = openTool;'),context);
 return {posts,rows,push:force=>context.__testPushSync(force),poll:()=>context.__testPollSync(),restart:()=>needsSync=true,hidden:value=>context.document.hidden=value,advance:ms=>now+=ms,
  expire(){const timer=[...timers.values()].find(item=>item.delay===3000);assert(timer,'A hanging request must have a deadline');now+=3001;timer.fn();}};
}
(async()=>{
 for(const failure of [()=>Promise.reject(Error('app offline')),()=>Promise.resolve(reply(503)),()=>Promise.resolve(reply(200,false))]){
  const test=scenario([failure]);test.push(true);await settle();test.push(false);await settle();
  assert.equal(test.posts.length,2,'The same Sample Code must retry after a failed/unacknowledged POST');
  assert.equal(test.posts[1].body.code,'TEST-SAMPLE-1');
 }
 const reconnect=scenario();reconnect.push(false);await settle();reconnect.push(false);await settle();
 reconnect.advance(5000);reconnect.push(false);await settle();
 assert.equal(reconnect.posts.length,1,'Do not post unchanged full grids periodically');
 reconnect.restart();reconnect.poll();await settle();await settle();
 assert.equal(reconnect.posts.length,2,'The existing bridge poll must restore an unchanged code after restart');
 reconnect.rows[0].sample_code='TEST-SAMPLE-2';reconnect.push(false);await settle();
 assert.equal(reconnect.posts.at(-1).body.code,'TEST-SAMPLE-2','A row change must send immediately');
 const background=scenario();background.hidden(true);background.restart();background.poll();await settle();background.push(false);await settle();
 assert.equal(background.posts.length,0,'A hidden Arito tab must not replace the current sample');
 background.hidden(false);background.poll();await settle();await settle();assert.equal(background.posts.length,1);
 const empty=scenario();empty.rows[0].sample_code='';empty.push(true);await settle();assert.equal(empty.posts.length,0,'Never publish an empty loading row as the selected sample');
 let latePoll;
 const polling=scenario([], [()=>new Promise(resolve=>latePoll=resolve)]);polling.restart();polling.poll();await settle();polling.expire();await settle();
 polling.poll();await settle();await settle();assert.equal(polling.posts.length,1,'A stalled bridge poll must not prevent reconnecting');
 latePoll({ok:true,json:async()=>({ok:true,needsSync:true,hasPending:false})});await settle();await settle();
 assert.equal(polling.posts.length,1,'A late poll must not re-apply an obsolete reconnect response');
 let late;
 const stalled=scenario([()=>new Promise(resolve=>late=resolve)]);stalled.push(true);await settle();
 stalled.push(false);assert.equal(stalled.posts.length,1,'Only one current request may run');
 stalled.expire();assert(stalled.posts[0].signal.aborted);
 stalled.rows[0].sample_code='TEST-SAMPLE-NEW';stalled.push(false);await settle();
 assert.equal(stalled.posts.length,2,'Timeout must release the publisher for the current row');
 late(reply());await settle();stalled.push(false);await settle();
 assert.equal(stalled.posts.length,2,'A late ACK must not replace the new acknowledged Sample Code');
 console.log('PASS actual Arito hook: failed ACK retry, bridge restart, row change, hidden/empty rows, timeout and late reply; no ERP writes');
})().catch(error=>{console.error(error);process.exitCode=1});
