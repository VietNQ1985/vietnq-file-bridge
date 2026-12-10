/* A Gemini operation owns its request id, abort signal and status task. */
(function(root){
  const aborted=()=>new DOMException('Đã dừng tác vụ.','AbortError');
  class GeminiOperationClient {
    constructor({request,cancelRequest,status,onBusy=()=>{},onCancel=()=>{},onCancelFailure=()=>{}}){Object.assign(this,{request,cancelRequest,status,onBusy,onCancel,onCancelFailure});this.active=null;}
    stopServer(op){Promise.resolve().then(()=>this.cancelRequest(op.id)).catch(error=>this.onCancelFailure(error));}
    begin(label){
      if(this.active)throw Error('Một tác vụ Gemini đang chạy.');
      const owner=this,controller=new AbortController(),task=this.status.begin(label);
      const op={id:crypto.randomUUID(),controller,task,
        current:()=>owner.active===op&&!controller.signal.aborted,
        check(){if(!op.current())throw aborted();},
        async fetch(endpoint,body,timeout=300000){
          op.check();
          let response;
          try {response=await owner.request(endpoint,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({...body,operationId:op.id}),signal:controller.signal,statusTask:task.id},timeout);}
          catch(error){if(error.name==='AbortError'&&op.current())owner.cancel('Hết thời gian chờ; đã dừng tác vụ.');throw error;}
          op.check();const data=await response.json();op.check();
          if(data.cancelled){owner.cancel();throw aborted();}
          return data;
        },
        finish(state='success',details={}){task.finish(state,details);if(owner.active===op){owner.active=null;owner.onBusy(false);if(state!=='success')owner.stopServer(op);}},
      };
      this.active=op;task.onCancel?.(()=>this.cancel());this.onBusy(true);return op;
    }
    cancel(message='Đã dừng tác vụ.'){
      const op=this.active;if(!op)return false;
      this.active=null;op.controller.abort();op.task.finish('cancelled',{message});this.onBusy(false);this.onCancel(message);
      this.stopServer(op);return true;
    }
  }
  root.GeminiOperationClient=GeminiOperationClient;
  if(typeof module!=='undefined')module.exports=GeminiOperationClient;
})(globalThis);
