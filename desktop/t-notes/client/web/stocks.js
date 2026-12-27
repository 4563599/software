// The workbook is authoritative for the list; the focus feed only annotates a matching day.
import {b64,unb64} from './crypto.js';

// Read with the unlocked vault key. A viewing computer need not remember the login.
export async function openWeek({vault,key},envelope){
 const additionalData=new TextEncoder().encode('tnotes-stocker-v1:'+vault);
 const compressed=await crypto.subtle.decrypt({name:'AES-GCM',iv:unb64(envelope.iv),additionalData},key,unb64(envelope.data));
 const stream=new Blob([compressed]).stream().pipeThrough(new DecompressionStream('gzip'));
 const week=await new Response(stream).json();
 if(!Array.isArray(week)||week.length>7)throw Error('无效的涨停分析');
 return week;
}

async function sealWeek({vault,key},week){
 const plain=new TextEncoder().encode(JSON.stringify(week));
 const compressed=await new Response(new Blob([plain]).stream().pipeThrough(new CompressionStream('gzip'))).arrayBuffer();
 if(plain.byteLength>4194304||compressed.byteLength>148000)throw Error('本周报表过大');
 const additionalData=new TextEncoder().encode('tnotes-stocker-v1:'+vault);
 const iv=crypto.getRandomValues(new Uint8Array(12));
 const data=await crypto.subtle.encrypt({name:'AES-GCM',iv,additionalData},key,compressed);
 return {iv:b64(iv),data:b64(data)};
}

export function combineWeek(local,remote,label){
 const days=new Map();
 for(const day of remote)days.set(day.date,{...day,source:label});
 for(const day of local.days){
  const old=days.get(day.date);
  const newer=!old||(old.edition===day.edition?day.modified>old.modified:day.edition==='收盘');
  if(newer)days.set(day.date,{...day,source:local.source});
 }
 return local.dates.map(date=>days.get(date)).filter(Boolean);
}

const metric='body_center_ma5_avg_pct_10d';
const el=(tag,cls,text)=>{
 const node=document.createElement(tag);if(cls)node.className=cls;
 if(text!=null)node.textContent=text;return node;
};
export function dateParts(day){
 const month=Number(day.slice(4,6)),date=Number(day.slice(6));
 return [month+'月'+date+'日','周'+'日一二三四五六'[new Date(Number(day.slice(0,4)),month-1,date).getDay()]];
}
export function signed(value){return (value>0?'+':'')+value.toFixed(2)+'%';}
export function percent(value){
 if(!value)return '—';
 const n=Number(value.replace('%',''));
 return Number.isFinite(n)?signed(value.includes('%')?n:n*100):value;
}
export function uniqueStocks(groups){
 const stocks=new Map();
 for(const {rows} of groups)for(const s of rows){
  const old=stocks.get(s.code);
  if(!old)stocks.set(s.code,{...s});
  else {
   old.reasons=[...new Set([...old.reasons,...s.reasons])];
   for(const key of ['time','boards','gain'])if(!old[key])old[key]=s[key];
  }
 }
 return [...stocks.values()];
}
export function focusValues(data){
 return new Map(data.matches.map(s=>[s.code,Number.isFinite(s[metric])?s[metric]:null]));
}
export function selectStocks(day,values,search,sector){
 const query=search.trim().toLowerCase();
 const groups=day.sections.filter(g=>!sector||sector===g.title).map(g=>({
  ...g,rows:g.rows.filter(r=>!query||[r.name,r.code,...r.reasons,g.title].join(' ').toLowerCase().includes(query))
 })).filter(g=>g.rows.length);
 const matches=uniqueStocks(groups).filter(r=>values?.has(r.code)).map(r=>({...r,value:values.get(r.code)}));
 matches.sort((a,b)=>(b.value??-Infinity)-(a.value??-Infinity)||a.code.localeCompare(b.code));
 return {groups,matches};
}
function intradayList(host,mobile,kind,title,criteria=''){
 const center=kind!=='primary';
 const section=el('section','st-'+kind);
 const heading=el('div','st-section'),count=el('span','st-total'),stamp=el('span','st-updated');
 heading.append(el('h2','',title),count);
 if(criteria)heading.append(el('span','st-criteria',criteria));
 heading.append(stamp);
 const box=el('div','st-live-body');
 section.append(heading);
 if(kind==='center'){
  const rule=el('p','st-center-rule','参考日');
  rule.append(el('b','','收盘价 ≥ 开盘价，且不能跌停'),'。平均距离仅用于排序，负值也显示。');
  section.append(rule);
 }
 section.append(box);host.append(section);
 let rendered='';
 return function render(rows,date,time,state,reasons,message){
  count.textContent=rows?rows.length+' 只':'';
  stamp.textContent=rows?[date.slice(4,6)+'/'+date.slice(6),time?.slice(11,19),state].filter(Boolean).join(' · '):'';
  const key=JSON.stringify([date,rows?.map(s=>[s,reasons.get(s.code)]),rows?.length?'':message]);
  if(key===rendered)return;
  rendered=key;
  if(!rows?.length){box.replaceChildren(el('p','st-empty',message));return;}
  const table=el('table','st-intraday'),head=table.createTHead().insertRow();
  table.setAttribute('aria-label',center?title:'盘中选股');
  const sortLabel=center?'平均距离':'20日阴线';
  const labels=mobile?['名称 / 代码']:['股票名称','代码'];
  labels.push(sortLabel,'涨跌幅','涨停原因');
  for(const name of labels){
   const th=el('th','',name);th.scope='col';
   if(name===sortLabel){
    th.setAttribute('aria-sort',center?'descending':'ascending');th.append(center?' ↓':' ↑');
    if(center)th.title='近10个交易日，每日实体重心相对5日线的平均距离';
   }
   head.append(th);
  }
  const body=table.createTBody();
  for(const stock of rows){
   const row=body.insertRow();
   if(mobile){
    row.dataset.stockCode=stock.code;row.tabIndex=0;
    row.insertCell().append(el('strong','',stock.name),el('small','',stock.code));
   }
   else{row.insertCell().textContent=stock.name;row.insertCell().textContent=stock.code;}
   row.insertCell().textContent=center?(Number.isFinite(stock[metric])?signed(stock[metric]):'暂无'):stock.yin_count_20+' 次';
   row.insertCell().textContent=signed(stock.today_change);
   row.insertCell().textContent=reasons.get(stock.code)||'—';
  }
  box.replaceChildren(table);
 };
}

// Follow the newest session until a date is picked. A morning snapshot can arrive before Excel.
export function createIntraday(host,api,mobile,onLatest){
 host.replaceChildren();
 const primary=intradayList(host,mobile,'primary','盘中','20日阴线 ≤ 4 · 涨幅 ≥ 5%');
 const pullTitle='5拉升 · 10日1阴1阳';
 const barefoot=intradayList(host,mobile,'barefoot','几乎光脚阳线',pullTitle);
 const center=intradayList(host,mobile,'center',pullTitle);
 let active=false,busy=false,generation=0,timer=null,snapshot=null,day=null,latest='',pinned='',state='';
 function withMarketDay(reports){
  const days=reports.filter(d=>!d.intradayOnly);
  if(latest&&latest>(days[0]?.date||''))days.unshift({date:latest,intradayOnly:true,sections:[]});
  return days;
 }
 function select(report,manual=false){
  day=report;
  const requested=manual?day.date:(day?.date===pinned?pinned:'');
  const changed=requested!==pinned;
  pinned=requested;
  if(changed){generation++;busy=false;state='';}
  if(day&&snapshot&&snapshot.date!==day.date)snapshot=null;
  draw();
  if(changed)void refresh();
 }
 function draw(){
  const reasons=new Map(day&&day.date===snapshot?.date?uniqueStocks(day.sections).map(s=>[s.code,s.reasons.join(' / ')]):[]);
  const date=snapshot?.date;
  const message=snapshot?'暂无符合条件的股票':state||'正在读取盘中行情…';
  primary(snapshot?.stocks,date,snapshot?.snapshot_at,state,reasons,message);
  const pull=snapshot?.five_pull_yin_yang;
  const rows=Array.isArray(pull?.stocks)?pull.stocks:null;
  const unavailable=pull?.unavailable===404?'当日暂无5拉升重心快照':'5拉升重心暂不可用';
  const pullMessage=snapshot&&!rows?unavailable:message;
  barefoot(rows?.filter(s=>s.nearly_bare_yin_yang_10d===true),date,pull?.updated_at,state,reasons,pullMessage);
  center(rows,date,pull?.updated_at,state,reasons,pullMessage);
 }
 function inSession(){
  const now=new Date(Date.now()+8*3600000),minutes=now.getUTCHours()*60+now.getUTCMinutes();
  // Include pre-open scans and QMT's short post-close publishing window.
  return now.getUTCDay()%6!==0&&((minutes>=9*60+15&&minutes<=11*60+31)||(minutes>=13*60&&minutes<=15*60+6));
 }
 async function refresh(){
  if(!active||busy||document.hidden)return;
  const session=generation;
  busy=true;
  try{
   const result=await api('/v1/stocks/intraday'+(pinned?'?date='+pinned:''));
   if(session!==generation)return;
   if(!result?.success||!/^\d{8}$/.test(result.date)||(pinned&&result.date!==pinned)||!Array.isArray(result.stocks)||
      !result.stocks.every(s=>Number.isInteger(s.yin_count_20)&&s.yin_count_20>=0&&s.yin_count_20<=4&&Number.isFinite(s.today_change)&&s.today_change>=5))throw Error();
   if(!pinned){
    latest=result.date;
    if(latest>(day?.date||''))onLatest();
   }
   if(day&&day.date!==result.date){snapshot=null;state='当日暂无盘中快照';return;}
   snapshot=result;
   const time=Date.parse((snapshot.snapshot_at||'').replace(' ','T')+'+08:00');
   state=inSession()&&(!pinned||pinned===today())&&(!Number.isFinite(time)||Date.now()-time>90000)?'等待更新':'';
  }catch(e){
   if(session!==generation)return;
   if(e.status===404)snapshot=null;
   state=snapshot?'更新失败，保留上次行情':e.status===404?'当日暂无盘中快照':'盘中行情暂不可用';
  }finally{
   if(session===generation){busy=false;draw();}
  }
 }
 const today=()=>new Date(Date.now()+8*3600000).toISOString().slice(0,10).replaceAll('-','');
 function setActive(value){
  if(active===value)return;
  active=value;generation++;busy=false;
  clearInterval(timer);
  if(active){
   draw();void refresh();
   timer=setInterval(()=>{if((!pinned||pinned===today())&&inSession())void refresh();},3000);
  }
 }
 document.addEventListener('visibilitychange',()=>{if(!document.hidden)void refresh();});
 window.addEventListener('online',refresh);
 return {setActive,refresh,select,withMarketDay,get pinned(){return pinned;},
  retry(){if((!pinned||pinned===today())&&(!snapshot||state))void refresh();},
  reset(){setActive(false);snapshot=day=null;pinned=latest=state='';draw();}
 };
}
function table(rows,ranked,title){
 const t=el('table',ranked?'st-ranked':'st-all'),head=t.createTHead().insertRow();
 t.setAttribute('aria-label',title);
 const labels=['股票名称','代码','板数','涨跌幅','涨停时间'];
 if(ranked)labels.push('5拉升重心');
 labels.push('上涨逻辑');
 for(const label of labels){
  const th=el('th','',label);th.scope='col';head.append(th);
  if(label==='5拉升重心'){
   th.setAttribute('aria-sort','descending');
   th.title='近10个交易日，每日实体重心相对5日线的平均距离，按原始数值降序';
   th.append(el('span','',' ↓'));
  }
 }
 const body=t.createTBody();
 for(const s of rows){
  const row=body.insertRow();
  row.insertCell().textContent=s.name;
  row.insertCell().textContent=s.code;
  row.insertCell().textContent=s.boards||'—';
  row.insertCell().textContent=percent(s.gain);
  row.insertCell().textContent=s.time||'—';
  if(ranked){
   const dist=row.insertCell();dist.className='st-metric';
   dist.textContent=Number.isFinite(s.value)?signed(s.value):'暂无';
   if(Number.isFinite(s.value))dist.title=s.value.toFixed(6)+'%';
  }
  row.insertCell().textContent=s.reasons.join(' / ')||'—';
 }
 const box=el('div','st-grid');
 box.append(t);
 return box;
}
function sheetSection(group){
 const block=el('section','st-group'),heading=el('div','st-section');
 heading.append(el('h2','',group.title),el('span','st-total',group.rows.length+' 只'));
 block.append(heading);
 if(group.attribution)block.append(el('p','st-reason',group.attribution));
 block.append(table(group.rows,false,group.title));
 return block;
}

export function createStockView(host,api,connection=()=>null){
 host.innerHTML=`
 <aside class="st-index">
  <div class="st-index-title"><strong>涨停</strong><button type="button" class="st-reload" title="刷新云端和本机报表" aria-label="重新读取"><i data-lucide="refresh-cw"></i></button></div>
  <div class="st-period">最近一周</div>
  <div class="st-days" role="group" aria-label="涨停日期"></div>
 </aside>
 <section class="st-content">
  <div class="st-toolbar">
   <div><div class="st-heading"><h1></h1><span class="st-weekday"></span><span class="st-edition"></span></div><div class="st-source"></div></div>
   <div class="st-tools"><select aria-label="题材筛选"></select>
    <div class="st-search"><i data-lucide="search"></i><input type="search" aria-label="搜索名称、代码、上涨逻辑" placeholder="名称、代码、上涨逻辑"></div>
   </div>
  </div>
  <div class="st-error" role="status" hidden></div>
  <div class="st-scroll">
   <section class="st-live" aria-label="盘中行情"></section>
   <section class="st-picks">
    <div class="st-section"><h2>10日1阴1阳</h2><span class="st-hit-count"></span><span class="st-updated"></span></div>
    <div class="st-matches" aria-live="polite"></div>
   </section>
   <div class="st-full"></div>
  </div>
 </section>`;
 globalThis.lucide?.createIcons();
 const find=q=>host.querySelector(q),days=find('.st-days'),search=find('input'),sector=find('select');
 const scroll=find('.st-scroll'),error=find('.st-error'),reload=find('.st-reload');
 const live=createIntraday(find('.st-live'),api,false,()=>{
  reports=live.withMarketDay(reports);
  error.hidden=true;choose(reports[0].date);
 });
 let reports=[],selected='',active=false,generation=0,refreshing=false,loading=false,failed=false;
 let cache=new Map(),pending=new Map();
 const current=()=>reports.find(day=>day.date===selected);
 const key=report=>[report.date,report.edition,report.modified,report.focus?'snapshot':'live'].join('-');
 let remote=[],cloudLabel='',loadedVault='',lastRead=0,lastEnvelope=null,again=false;
 function remember(id,data){
  cache.set(id,{at:Date.now(),values:focusValues(data),updated:data.updated});
 }
 function draw(){
  const day=current();
  const unavailable=!day||day.intradayOnly===true;
  find('.st-toolbar').hidden=!day;find('.st-tools').hidden=unavailable;
  find('.st-picks').hidden=unavailable;find('.st-full').hidden=unavailable;
  if(unavailable)return;
  const data=cache.get(key(day)),query=search.value.trim().toLowerCase();
  const {groups,matches}=selectStocks(day,data?.values,query,sector.value);
  find('.st-hit-count').textContent=data?matches.length+' 只':'';
  const missing=matches.filter(s=>s.value==null).length;
  find('.st-picks .st-updated').textContent=failed&&data?'更新失败，保留上次结果':loading?'正在匹配…':
   [missing?missing+' 只重心暂无':'',data?.updated?'选股 '+data.updated.slice(11,16):''].filter(Boolean).join(' · ');
  const message=!data?(failed?'同日选股数据暂不可用':'正在读取同日选股数据…'):!matches.length?(query||sector.value?'没有匹配的精选记录':'当日没有符合条件的记录'):'';
  find('.st-matches').replaceChildren(message?el('p','st-empty',message):table(matches,true,'10日1阴1阳'));
  find('.st-full').replaceChildren(...(groups.length?groups.map(sheetSection):[el('p','st-empty','没有匹配的记录')]));
 }
 function choose(date,force=false,manual=false){
  const changed=selected!==date;
  selected=date;const day=current();if(!day)return;
  live.select(day,manual);
  if(changed){sector.value='';scroll.scrollTop=0;}
  const [title,weekday]=dateParts(date);
  find('h1').textContent=title;find('.st-weekday').textContent=weekday;
  find('.st-edition').textContent=day.intradayOnly?'盘中':day.edition+'版';
  find('.st-source').textContent=day.intradayOnly?'QMT':['财联社',day.time?day.time+' 更新':'',day.source].filter(Boolean).join(' · ');
  const previous=sector.value,choices=new Set(day.sections.map(g=>g.title));
  sector.replaceChildren(new Option('全部题材',''),...Array.from(choices,label=>new Option(label,label)));
  if(choices.has(previous))sector.value=previous;
  days.replaceChildren(...reports.map(report=>{
   const b=el('button','st-date'),[label,week]=dateParts(report.date);
   b.setAttribute('aria-pressed',String(report.date===date));
   b.append(el('b','',label),el('span','',week),el('small','',report.intradayOnly?'盘中':report.edition+' · '+uniqueStocks(report.sections).length+' 只'));
   b.onclick=()=>choose(report.date,false,true);return b;
  }));
  if(day.intradayOnly){draw();return;}
  const id=key(day),old=cache.get(id);
  failed=false;
  if(day.focus?.date===date){
   remember(id,day.focus);loading=false;draw();return;
  }
  if(!force&&old&&Date.now()-old.at<120000){loading=false;draw();return;}
  loading=true;draw();
  if(pending.has(id))return;
  const session=generation;
  const task=api('/api/stocks?date='+date).then(data=>{
   if(data.date!==date||!Array.isArray(data.matches))throw Error('同日选股数据暂不可用');
   if(session===generation)remember(id,data);
  }).catch(()=>{if(session===generation&&current()&&id===key(current()))failed=true;})
    .finally(()=>{
     if(session!==generation)return;
     pending.delete(id);
     if(active&&current()&&id===key(current())){loading=false;draw();}
    });
  pending.set(id,task);
 }
 function display(data,empty,force){
  if(!active||!data)return;
  const next=live.withMarketDay(combineWeek(data,remote,cloudLabel));
  const unchanged=JSON.stringify(next)===JSON.stringify(reports);
  reports=next;
  error.hidden=reports.length>0;
  if(!reports.length){
   selected='';live.select(null);days.replaceChildren();draw();error.textContent=empty;return;
  }
  const available=new Set(reports.map(key));
  for(const id of cache.keys())if(!available.has(id))cache.delete(id);
  const date=live.pinned&&current()?selected:reports[0].date;
  if(!force&&unchanged&&current()&&(current().focus||Date.now()-(cache.get(key(current()))?.at||0)<120000))return;
  choose(date,force);
 }
 // A non-remembered login only has its key in this window. Use the same
 // one-week format and optimistic revision check as the background publisher.
 async function publishLocal(cloud,data,old,base,session){
  const week=combineWeek(data,old,'').map(({source,...r})=>r);
  let saved;
  async function write(){
   const envelope=await sealWeek(cloud,week);
   if(session!==generation)return;
   const result=await cloud.write({base,envelope});
   if(!(result.rev>base))throw Error('未收到同步确认');
   base=result.rev;saved={week,envelope};
  }
  if(JSON.stringify(week)!==JSON.stringify(old))await write();
  if(!cloud.remembered){
   const missing=week.filter(d=>!d.focus&&data.days.some(r=>r.date===d.date));
   let changed=false;
   for(let i=0;i<missing.length&&session===generation;i+=2){
    await Promise.allSettled(missing.slice(i,i+2).map(async day=>{
     const focus=await api('/api/stocks?date='+day.date);
     const codes=new Set(day.sections.flatMap(g=>g.rows.map(r=>r.code)));
     if(focus.date!==day.date)return;
     day.focus={...focus,matches:focus.matches.filter(s=>codes.has(s.code))};
     changed=true;
    }));
   }
   if(changed&&session===generation)await write();
  }
  return saved;
 }
 async function refresh(force=false,manual=false){
  if(refreshing){again||=manual||force;return;}
  const session=generation;refreshing=true;reload.disabled=true;
  if(active&&!reports.length){error.hidden=false;error.textContent='正在读取涨停数据…';draw();}
  try{
   const cloud=connection();
   const data=active||manual||!cloud?.remembered?await api('/api/stocks'):null;
   if(session!==generation)return;
   if(data)data.source=!cloud?'仅本机':(cloud.remembered&&data.upload?.problem)||'本机 · 待同步';
   if(!cloud){display(data,'最近一周暂无本机报表，未配置同步服务器',force);return;}
   const storageKey='stocker-v1:'+cloud.vault;
   if(loadedVault!==cloud.vault){
    let saved=[];
    try{
     const envelope=JSON.parse(localStorage.getItem(storageKey));
     if(envelope){saved=await openWeek(cloud,envelope);if(session===generation)lastEnvelope=envelope;}
    }catch{}
    if(session!==generation)return;
    loadedVault=cloud.vault;remote=saved;cloudLabel='上次同步';
   }
   display(data,'正在同步涨停数据…',force);
   let empty='最近一周暂无涨停数据';
   try{
    let record;
    try{record=await cloud.read();}catch(e){if(e.status!==404)throw e;}
    if(session!==generation)return;
    let envelope=record?.envelope;
    const unchanged=envelope&&lastEnvelope?.iv===envelope.iv&&lastEnvelope.data===envelope.data;
    let next=record?(unchanged?remote:await openWeek(cloud,envelope)):[];
    if(session!==generation)return;
    if(data?.days.length&&(!cloud.remembered||manual)){
     const saved=await publishLocal(cloud,data,next,record?.rev??0,session);
     if(saved){next=saved.week;envelope=saved.envelope;}
    }
    if(session!==generation)return;
    if(envelope){
     remote=next;cloudLabel='已同步';
     if(!unchanged||record?.envelope!==envelope){
      try{localStorage.setItem(storageKey,JSON.stringify(envelope));}catch{}
     }
     lastEnvelope=envelope;
    }else{
     cloudLabel='上次同步';
     empty='云端暂无报表，请在生成报表的电脑上登录随手记';
    }
    lastRead=Date.now();
   }catch(e){
    if(session!==generation)return;
    cloudLabel=e.status===409?'等待合并':'离线 · 上次同步';
    empty='云端暂不可用，稍后自动重试';
   }
   display(data,empty,false);
  }catch(e){
   if(session===generation){error.hidden=false;error.textContent=e.message;}
  }finally{
   if(session===generation){
    refreshing=false;reload.disabled=false;
    if(again){again=false;void refresh(true,true);}
   }
  }
 }
 reload.onclick=()=>{void live.refresh();void refresh(true,true);};
 search.oninput=sector.onchange=()=>{scroll.scrollTop=0;draw();};
 const visibleRefresh=()=>{if(active&&!document.hidden)void refresh();};
 document.addEventListener('visibilitychange',visibleRefresh);
 return {
  sync(manual){live.retry();if(manual||Date.now()-lastRead>=20000)void refresh(manual,manual);},
  offline(){cloudLabel='离线 · 上次同步';lastRead=0;if(active&&current())find('.st-source').textContent=find('.st-source').textContent.replace('已同步',cloudLabel);},
  setActive(value){if(active===value)return;active=value;live.setActive(value);if(value)void refresh(true);},
  focus(){search.focus();search.select();},
  reset(){
   live.reset();
   active=false;generation++;reports=[];remote=[];lastRead=0;lastEnvelope=null;again=false;loadedVault=cloudLabel=selected='';cache.clear();pending.clear();refreshing=loading=failed=false;
   search.value='';sector.replaceChildren();days.replaceChildren();find('.st-full').replaceChildren();
   find('.st-matches').replaceChildren();draw();
  }
 };
}
