const fs=require('fs'),path=require('path'),zlib=require('zlib'),vm=require('vm'),assert=require('assert');
const root=path.resolve(__dirname,'..');
const html=fs.readFileSync(path.join(root,'assets/viewer_v2.html'));
assert.deepStrictEqual(zlib.gunzipSync(fs.readFileSync(path.join(root,'assets/viewer_v2.html.gz'))),html,'The embedded UI gzip is stale');
for(const match of html.toString('utf8').matchAll(/<script(?:\s[^>]*)?>([\s\S]*?)<\/script>/g)){
  if(match[1].trim())new vm.Script(match[1],{filename:'viewer_v2.html:inline'});
}
for(const name of ['record_templates.js','pdf_picker.js','workspace.js','records.js','micro_records.js','preferences.js','updates.js','scan_client.js','status_bar.js','gemini_client.js','explorer.js'])new vm.Script(fs.readFileSync(path.join(root,'assets',name),'utf8'),{filename:name});
console.log('PASS embedded UI matches source; inline/preferences/scan client JavaScript syntax');
require('./file-link.cjs');
require('./standalone-ocr.cjs');
require('./gemini-markdown.cjs');
require('./gemini-ui.cjs');
