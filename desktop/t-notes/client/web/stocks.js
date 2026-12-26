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
  find('.st-toolbar').hidden=!day;scroll.hidden=!day;
  if(!day)return;
  const data=cache.get(key(day)),query=search.value.trim().toLowerCase();
  const {groups,matches}=selectStocks(day,data?.values,query,sector.value);
  find('.st-hit-count').textContent=data?matches.length+' 只':'';
  const missing=matches.filter(s=>s.value==null).length;
  find('.st-updated').textContent=failed&&data?'更新失败，保留上次结果':loading?'正在匹配…':
   [missing?missing+' 只重心暂无':'',data?.updated?'选股 '+data.updated.slice(11,16):''].filter(Boolean).join(' · ');
  const message=!data?(failed?'同日选股数据暂不可用':'正在读取同日选股数据…'):!matches.length?(query||sector.value?'没有匹配的精选记录':'当日没有符合条件的记录'):'';
  find('.st-matches').replaceChildren(message?el('p','st-empty',message):table(matches,true,'10日1阴1阳'));
  find('.st-full').replaceChildren(...(groups.length?groups.map(sheetSection):[el('p','st-empty','没有匹配的记录')]));
 }
 function choose(date,force=false){
  const changed=selected!==date;
  selected=date;const day=current();if(!day)return;
  if(changed){sector.value='';scroll.scrollTop=0;}
  const [title,weekday]=dateParts(date);
  find('h1').textContent=title;find('.st-weekday').textContent=weekday;
  find('.st-edition').textContent=day.edition+'版';
  find('.st-source').textContent=['财联社',day.time?day.time+' 更新':'',day.source].filter(Boolean).join(' · ');
  const previous=sector.value,choices=new Set(day.sections.map(g=>g.title));
  sector.replaceChildren(new Option('全部题材',''),...Array.from(choices,label=>new Option(label,label)));
  if(choices.has(previous))sector.value=previous;
  days.replaceChildren(...reports.map(report=>{
   const b=el('button','st-date'),[label,week]=dateParts(report.date);
   b.setAttribute('aria-pressed',String(report.date===date));
   b.append(el('b','',label),el('span','',week),el('small','',report.edition+' · '+uniqueStocks(report.sections).length+' 只'));
   b.onclick=()=>choose(report.date);return b;
  }));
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
  const latest=!selected||selected===reports[0]?.date;
  const next=combineWeek(data,remote,cloudLabel);
  const unchanged=JSON.stringify(next)===JSON.stringify(reports);
  reports=next;
  error.hidden=reports.length>0;
  if(!reports.length){
   selected='';days.replaceChildren();draw();error.textContent=empty;return;
  }
  const available=new Set(reports.map(key));
  for(const id of cache.keys())if(!available.has(id))cache.delete(id);
  const date=latest||!current()?reports[0].date:selected;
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
 reload.onclick=()=>refresh(true,true);
 search.oninput=sector.onchange=()=>{scroll.scrollTop=0;draw();};
 const visibleRefresh=()=>{if(active&&!document.hidden)void refresh();};
 document.addEventListener('visibilitychange',visibleRefresh);
 return {
  sync(manual){if(manual||Date.now()-lastRead>=20000)void refresh(manual,manual);},
  offline(){cloudLabel='离线 · 上次同步';lastRead=0;if(active&&current())find('.st-source').textContent=find('.st-source').textContent.replace('已同步',cloudLabel);},
  setActive(value){if(active===value)return;active=value;if(value)void refresh(true);},
  focus(){search.focus();search.select();},
  reset(){
   active=false;generation++;reports=[];remote=[];lastRead=0;lastEnvelope=null;again=false;loadedVault=cloudLabel=selected='';cache.clear();pending.clear();refreshing=loading=failed=false;
   search.value='';sector.replaceChildren();days.replaceChildren();find('.st-full').replaceChildren();
   find('.st-matches').replaceChildren();draw();
  }
 };
}
