/* Native multi-select returns paths only. PDF content is read when processing starts. */
(() => {
  let picking=false;
  async function pick() {
    if(picking)throw Error('Đã có hộp chọn PDF đang mở.');
    picking=true;
    try{
      // The native dialog owns cancellation; browsing must not lose its result after two minutes.
      const response=await bridgeFetch('/api/pick-pdf-files',{},0),data=await response.json();
      if(!response.ok||!data.ok)throw Error(data.error||'Không chọn được PDF.');
      return data.paths||[];
    }finally{picking=false;}
  }
  function append(existing,paths) {
    const key=p=>p.replace(/\//g,'\\').toLowerCase();
    const known=new Set(existing.map(key));
    let added=0;
    for(const raw of paths){
      if(typeof raw!=='string'||!raw.toLowerCase().endsWith('.pdf'))continue;
      const id=key(raw);if(known.has(id))continue;
      known.add(id);existing.push(raw);added++;
    }
    return added;
  }
  window.TentamusPdfPicker={pick,append};
})();
