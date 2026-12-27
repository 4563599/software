const {chromium}=require('playwright');
const path=require('node:path'),assert=require('node:assert/strict');
const web=path.resolve(__dirname,'../client/web');

(async()=>{
 const browser=await chromium.launch({channel:'chrome',headless:true});
 try{
  const page=await browser.newPage({viewport:{width:1240,height:720}});
  const errors=[];
  page.on('pageerror',e=>errors.push(e.message));
  await page.route('http://127.0.0.1:48779/**',route=>{
   const file=new URL(route.request().url()).pathname.slice(1);
   if(!file)return route.fulfill({contentType:'text/html',body:'<meta charset="utf-8"><link rel="stylesheet" href="/style.css"><div id="stock-page"></div>'});
   if(['stocks.js','crypto.js','style.css'].includes(file))return route.fulfill({path:path.join(web,file)});
   return route.abort();
  });
  await page.clock.install({time:new Date('2026-12-25T02:00:00Z')});
  await page.goto('http://127.0.0.1:48779/');
  await page.evaluate(async()=>{
   const {createStockView}=await import('/stocks.js');
   window.reads=0;window.down=false;window.days=[];
   window.view=createStockView(document.querySelector('#stock-page'),async url=>{
    if(url==='/api/stocks')return {days,dates:['20261225','20261224']};
    if(url==='/v1/stocks/intraday?date=20261224'){
     if(window.delay)await new Promise(resolve=>window.release=resolve);
     return {success:true,date:'20261224',snapshot_at:'2026-12-24 15:05:57',five_pull_yin_yang:{stocks:[]},stocks:[
      {name:'历史股份',code:'000003',yin_count_20:1,today_change:7.12}
     ]};
    }
    if(!['/v1/stocks/intraday','/v1/stocks/intraday?date=20261225'].includes(url))throw Error('Unexpected path: '+url);
    reads++;
    if(down)throw Error('Offline');
    return {success:true,date:'20261225',snapshot_at:'2026-12-25 10:00:00',
     five_pull_yin_yang:{updated_at:'2026-12-25 10:00:01',stocks:[
      {name:'重心独立',code:'600519',today_change:-1,body_center_ma5_avg_pct_10d:reads===1?6.10:6.22,nearly_bare_yin_yang_10d:true},
      {name:'远景科技',code:'000002',today_change:9.92,body_center_ma5_avg_pct_10d:null}
     ]},stocks:[
     {name:'光华电子',code:'000001',yin_count_20:2,today_change:reads===1?5:6.7},
     {name:'远景科技',code:'000002',yin_count_20:4,today_change:9.92}
    ]};
   });
   view.setActive(true);
  });
  const live=page.locator('.st-primary'),center=page.locator('.st-center'),reads=()=>page.evaluate(()=>reads);
  const barefoot=page.locator('.st-barefoot');
  assert.equal(await live.locator('tbody tr').count(),2);
  assert.equal(await barefoot.locator('tbody tr').count(),1);
  assert.match(await barefoot.innerText(),/重心独立.*\+6\.10%.*-1\.00%/);
  assert.doesNotMatch(await barefoot.innerText(),/远景科技/);
  assert.equal(await barefoot.locator('[data-stock-code]').count(),0);
  assert.equal(await center.locator('tbody tr').count(),2);
  assert.match(await center.locator('.st-center-rule').innerText(),/收盘价 ≥ 开盘价，且不能跌停.*负值也显示/);
  assert.equal(await center.locator('[data-stock-code]').count(),0);
  assert.match(await center.innerText(),/重心独立.*\+6\.10%.*-1\.00%/);
  assert.match(await center.innerText(),/远景科技.*暂无/);
  assert.match(await page.locator('.st-date').innerText(),/盘中/);
  assert.match(await live.innerText(),/\+5\.00%/);
  await page.clock.runFor(3000);
  assert.equal(await reads(),2);
  assert.match(await live.innerText(),/\+6\.70%/);
  assert.match(await center.innerText(),/\+6\.22%/);
  assert.match(await barefoot.innerText(),/\+6\.22%/);
  await page.evaluate(()=>{
   const row={name:'远景科技',code:'000002',boards:'首板',time:'10:21',gain:'9.92%',reasons:['消费电子']};
   days.push({date:'20261225',edition:'午间',time:'12:03',sections:[{title:'市场焦点股',rows:[row]}],
    focus:{date:'20261225',matches:[{code:'000002',body_center_ma5_avg_pct_10d:4.5}]}});
   days.push({date:'20261224',edition:'收盘',time:'15:07',sections:[],focus:{date:'20261224',matches:[]}});
   view.sync(true);
  });
  assert.match(await live.innerText(),/消费电子/);
  assert.match(await center.innerText(),/消费电子/);
  assert.match(await live.innerText(),/12\/25 · 10:00:00/);
  if(process.env.TNOTES_MOBILE_SHOTS)await page.screenshot({path:path.join(process.env.TNOTES_MOBILE_SHOTS,'desktop-intraday.png')});
  await page.evaluate(()=>{down=true;});
  await page.clock.runFor(3000);
  assert.match(await live.innerText(),/保留上次行情/);
  assert.equal(await live.locator('tbody tr').count(),2);
  await page.clock.setFixedTime(new Date('2026-12-25T04:10:00Z'));
  await page.clock.runFor(6000);
  assert.equal(await reads(),3);
  await page.clock.setFixedTime(new Date('2026-12-25T05:01:00Z'));
  await page.evaluate(()=>{down=false;});
  await page.clock.runFor(3000);
  assert.equal(await reads(),4);
  assert.doesNotMatch(await live.innerText(),/更新失败/);
  const pickDay=i=>page.locator('.st-date').nth(i).evaluate(b=>b.click());
  await pickDay(1);
  assert.match(await live.innerText(),/历史股份/);
  assert.match(await center.innerText(),/暂无符合条件/);
  assert.match(await barefoot.innerText(),/暂无符合条件/);
  assert.equal(await center.locator('tbody tr').count(),0);
  assert.doesNotMatch(await live.innerText(),/等待更新|远景科技/);
  await page.clock.runFor(6000);
  assert.equal(await reads(),4);
  await pickDay(0);
  await page.evaluate(()=>window.delay=true);
  await pickDay(1);
  await pickDay(0);
  await page.evaluate(()=>window.release());
  assert.doesNotMatch(await live.innerText(),/历史股份/);
  assert.match(await live.innerText(),/消费电子/);
  await page.clock.runFor(3000);
  assert.equal(await reads(),7);
  await page.evaluate(()=>view.setActive(false));
  await page.clock.runFor(6000);
  assert.equal(await reads(),7);
  await page.evaluate(()=>view.reset());
  assert.equal(await live.locator('tbody tr').count(),0);
  assert.equal(await barefoot.locator('tbody tr').count(),0);
  assert.equal(await center.locator('tbody tr').count(),0);
  assert.deepEqual(errors,[]);
  console.log('PASS: morning before workbook, 3s refresh, reason backfill, outage, lunch, resume, inactive, logout');
 }finally{await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1;});
