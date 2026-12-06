/* Shared by the unchanged Arito folder panel and v13 PDF table. */
(function(root) {
  class BridgeScanClient {
    constructor(prefix, base='') {this.prefix=prefix;this.base=base;this.clientId=crypto.randomUUID();this.generation=0;this.controller=null;if(typeof addEventListener==='function')addEventListener('pagehide',()=>this.cancel());}
    cancel() {
      const generation=this.generation++;
      this.statusTask?.finish('cancelled',{message:'Đã dừng lượt quét cũ'});this.statusTask=null;
      this.controller?.abort();this.controller=null;
      if(generation) fetch(this.base+this.prefix+'/cancel',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({clientId:this.clientId,generation}),keepalive:true}).catch(()=>{});
    }
    async run(payload,onUpdate) {
      this.cancel();const generation=++this.generation;const controller=new AbortController();this.controller=controller;
      const statusTask=root.TentamusStatus?.begin(this.prefix.includes('/records')?(payload.operation==='template-draft'?'Gemini tạo bản nháp mẫu':payload.operation==='template-test'?'Chạy thử config mẫu':payload.operation==='export'?'Xuất Excel thành PDF':'Đọc biên bản thử nghiệm'):this.prefix.includes('/pdf/')?'Quét và đọc PDF':'Quét thư mục',{source:'file'});this.statusTask=statusTask;
      const current=()=>generation===this.generation&&!controller.signal.aborted;
      const request=async(path,body)=>{
        const deadline=new AbortController();const abort=()=>deadline.abort();controller.signal.addEventListener('abort',abort,{once:true});
        const timer=setTimeout(abort,15000);
        try {const response=await fetch(this.base+this.prefix+path,{...(body===undefined?{}:{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)}),signal:deadline.signal});
          const value=await response.json();if(!response.ok||!value?.ok)throw Error(value?.error||'Không đọc được lượt quét.');return value;
        } finally {clearTimeout(timer);controller.signal.removeEventListener('abort',abort);}
      };
      try {
        const started=await request('/start',{...payload,clientId:this.clientId,generation});
        if(!current()||started.stale){statusTask?.finish('cancelled',{message:'Lượt quét đã cũ'});return null;}
        onUpdate({started});let cursor=0;
        while(current()) {
          const page=await request('/job?id='+encodeURIComponent(started.jobId)+'&cursor='+cursor);
          if(!current())return null;if(page.cancelled)throw new DOMException('Đã hủy quét','AbortError');
          onUpdate(page);cursor=page.cursor;
          if(page.progress)statusTask?.update({completed:page.progress.completed,total:page.progress.total,message:page.progress.label||''});
          if(page.done&&!page.hasMore){
            const result=page.result||{};const items=result.items||(result.path?[result]:[]);
            const cached=items.filter(item=>item.ocrInfo?.cacheHit).length;
            statusTask?.finish(result.ok===false?'error':'success',{message:result.error||`${items.length} file`+(cached?` · ${cached} cache`:''),completed:items.length,total:items.length,source:items.some(i=>i.nameSource==='gemini')?'gemini':items.some(i=>i.nameSource==='local-fallback')?'Đọc trên máy (dự phòng)':cached?`${cached} cache / ${items.length} file`:'file',model:result.model||items.find(i=>i.model)?.model});
            return page.result;
          }
          if(!page.hasMore)await new Promise(resolve=>{const timer=setTimeout(done,120);function done(){clearTimeout(timer);controller.signal.removeEventListener('abort',done);resolve();}controller.signal.addEventListener('abort',done,{once:true});});
        }return null;
      } catch(error) {
        if(!current())return null;
        // Do not leave a server worker running after polling/network failures.
        statusTask?.finish('error',{message:error.message});this.cancel();if(error.name==='AbortError')throw Error('Kết nối quét quá thời gian. Hãy thử lại.');throw error;
      } finally {if(generation===this.generation){this.controller=null;this.statusTask=null;}}
    }
  }
  root.BridgeScanClient=BridgeScanClient;
  if(typeof module!=='undefined')module.exports=BridgeScanClient;
})(globalThis);
