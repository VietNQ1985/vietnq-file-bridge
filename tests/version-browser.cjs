const assert = require('node:assert/strict');
const path = require('node:path');
const {chromium} = require(process.argv[2]);
const base='http://127.0.0.1:47892', output=process.argv[3];
(async()=>{
  const ping=await(await fetch(base+'/api/ping')).json();
  assert.equal(path.resolve(ping.installDirectory),path.resolve(process.argv[4]));
  const browser=await chromium.launch({channel:'chromium',headless:true});
  try{
    const page=await browser.newPage({viewport:{width:1600,height:1000}});
    const errors=[],installs=[],restores=[];page.on('pageerror',e=>errors.push(e.message));
    const sample={ok:true,currentVersion:ping.version,hasUpdate:true,latestVersion:'99.0.0',assetName:'Tentamus_v99.0.0_Lite_Setup.exe',assetSize:46000000,reviewId:'fixture-review',releaseNotes:'Sửa thời gian quét.\n<img src=x onerror=alert(1)>',publishedAt:'2026-12-05T10:00:00Z',checkedAt:Date.now()};
    await page.route('**/api/update/check*',r=>r.fulfill({json:sample}));
    await page.route('**/api/update/versions',r=>r.fulfill({json:{ok:true,currentVersion:ping.version,versions:[{id:'a'.repeat(64),version:'4.9.0',createdAt:'2026-12-05T09:00:00Z',bytes:46000000}]}}));
    await page.route('**/api/update/rollback',r=>{restores.push(r.request().postDataJSON());return r.fulfill({json:{ok:false,error:'Fixture never applies rollback'}});});
    await page.route('**/api/update/install',r=>{installs.push(r.request().postDataJSON());return r.fulfill({json:{ok:false,error:'Release đã thay đổi'}});});
    await page.goto(base+'/');await page.locator('#vcReview').waitFor();
    assert((await page.locator('#vcState').innerText()).includes(sample.latestVersion));
    await page.click('#vcReview');assert.match(await page.locator('#vdContent').innerText(),/<img/);
    assert.equal(await page.locator('#vdContent img').count(),0);assert.equal(installs.length,0);
    await page.screenshot({path:path.join(output,'review.png')});
    await page.getByRole('button',{name:'Lưu bản hiện tại và cập nhật',exact:true}).click();
    await page.getByText('Release đã thay đổi',{exact:true}).waitFor();
    assert.deepEqual(installs,[{reviewId:'fixture-review',confirmed:true}]);
    await page.click('#vdClose');await page.click('#vcHistory');
    await page.getByRole('button',{name:'Khôi phục',exact:true}).first().click();
    await page.getByRole('heading',{name:'Khôi phục v4.9.0'}).waitFor();await page.click('#vdClose');
    await page.setViewportSize({width:700,height:740});await page.click('#vcCompact');await page.locator('#versionDialog[open]').waitFor();await page.click('#vdClose');
    await page.setViewportSize({width:1600,height:1000});await page.screenshot({path:path.join(output,'update-sidebar.png')});
    assert.deepEqual(restores,[]);assert.deepEqual(errors,[]);console.log('PASS sidebar, review, escaped changelog, explicit install, backend rejection, previous version confirmation, compact control');
  }finally{await browser.close();}
})().catch(e=>{console.error(e);process.exit(1)});
