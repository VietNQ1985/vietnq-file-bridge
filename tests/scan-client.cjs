const assert=require('node:assert/strict');
const Client=require('../assets/scan_client.js');
let requests=[],oldResolve;
const response=value=>({ok:true,json:async()=>value});
global.fetch=async(url,options={})=>{
  requests.push({url,body:options.body&&JSON.parse(options.body)});
  if(url.endsWith('/cancel'))return response({ok:true});
  if(url.endsWith('/start')){
    const body=JSON.parse(options.body);
    if(body.folder==='old')return new Promise(resolve=>{oldResolve=()=>resolve(response({ok:true,jobId:'old'}));});
    return response({ok:true,jobId:body.folder});
  }
  const id=new URL('http://localhost'+url).searchParams.get('id');
  const cursor=Number(new URL('http://localhost'+url).searchParams.get('cursor'));
  if(id==='broken')throw Error('simulated connection loss');
  if(cursor===0)return response({ok:true,done:false,cursor:1,hasMore:true,events:[{kind:'append',items:[{path:'first.pdf'}]}]});
  return response({ok:true,done:true,cursor:2,hasMore:false,events:[{kind:'patch',item:{path:'first.pdf',status:'ready'}}],result:{ok:true,id}});
};
(async()=>{
  const client=new Client('/api/list');const updates=[];
  const old=client.run({folder:'old'},page=>updates.push({old:true,page}));
  await new Promise(resolve=>setImmediate(resolve));
  const fresh=await client.run({folder:'new'},page=>updates.push({page}));
  oldResolve();await old;
  assert.equal(fresh.id,'new');assert(!updates.some(u=>u.old),'late old response must not touch the new folder');
  assert(updates.some(u=>u.page.events?.[0]?.kind==='append'));
  assert(updates.some(u=>u.page.events?.[0]?.kind==='patch'));
  const starts=requests.filter(r=>r.url.endsWith('/start'));assert(starts[1].body.generation>starts[0].body.generation);
  assert(requests.some(r=>r.url.endsWith('/cancel')&&r.body.generation===starts[0].body.generation));
  const previous=requests.filter(r=>r.url.endsWith('/cancel')).length;
  await assert.rejects(client.run({folder:'broken'},()=>{}),/connection loss/);
  assert(requests.filter(r=>r.url.endsWith('/cancel')).length>previous,'polling failure must stop the server job');
  console.log('PASS incremental results, late-response suppression, generation ordering and cancellation after connection loss');
})().catch(error=>{console.error(error);process.exitCode=1;});
