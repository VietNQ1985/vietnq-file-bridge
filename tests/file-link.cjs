const fs=require('node:fs'),path=require('node:path'),vm=require('node:vm'),assert=require('node:assert/strict');
const html=fs.readFileSync(path.join(__dirname,'../assets/viewer_v2.html'),'utf8');
const helpers=html.slice(html.indexOf('function fileLinkPath('),html.indexOf('function formatModified('));
const select=html.slice(html.indexOf('function selectRow('),html.indexOf('async function openSelected('));
const copied=[],buttons=[],rows=[{dataset:{index:'0'},cells:[{append(button){buttons.push(button)}}]}];
const context=vm.createContext({entries:[{displayPath:'Y:\\Mẫu thử\\File.lnk',resolvedPath:'\\\\server\\Kết quả\\File.pdf'}],
 document:{createElement(){return {setAttribute(){}}}},copyText:value=>copied.push(value)});
vm.runInContext(helpers+select,context);
context.addFileLinkButton(rows[0]);let stopped=0;
buttons[0].onclick({stopPropagation(){stopped++}});
assert.equal(copied[0],'\\\\server\\Kết quả\\File.pdf');
context.entries[0]={displayPath:'Y:\\Mẫu thử\\Changed.pdf'};
buttons[0].onclick({stopPropagation(){stopped++}});
assert.equal(copied[1],'Y:\\Mẫu thử\\Changed.pdf','A scan patch must update the copied destination');
buttons[0].ondblclick({stopPropagation(){stopped++}});
assert.equal(stopped,3);
// A link-button click must never open/select a file (which would cancel ongoing Gemini work).
context.selectRow({target:{closest:selector=>{assert.equal(selector,'button');return buttons[0]}}},true);
assert.equal(context.fileLinkPath({displayPath:'C:\\Sample.pdf'}),'C:\\Sample.pdf');
assert.equal(context.fileLinkPath({relPath:'folder/Sample.pdf'}),'folder/Sample.pdf');
console.log('PASS row copy links, shortcut destinations, scan patches and unchanged preview selection');
