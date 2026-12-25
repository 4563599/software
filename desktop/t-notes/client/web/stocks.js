// The workbook is authoritative for the list; the focus feed only annotates a matching day.
const metric='body_center_ma5_avg_pct_10d';
const el=(tag,cls,text)=>{
 const node=document.createElement(tag);if(cls)node.className=cls;
 if(text!=null)node.textContent=text;return node;
};
function dateParts(day){
 const month=Number(day.slice(4,6)),date=Number(day.slice(6));
 return [month+'月'+date+'日','周'+'日一二三四五六'[new Date(Number(day.slice(0,4)),month-1,date).getDay()]];
}
function signed(value){return (value>0?'+':'')+value.toFixed(2)+'%';}
function percent(value){
 if(!value)return '—';
 const n=Number(value.replace('%',''));
 return Number.isFinite(n)?signed(value.includes('%')?n:n*100):value;
}
function uniqueStocks(groups){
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

export function createStockView(host,api){
 host.innerHTML=`
 <aside class="st-index">
  <div class="st-index-title"><strong>涨停分析</strong><button type="button" class="st-reload" title="重新读取 Excel 和选股数据" aria-label="重新读取"><i data-lucide="refresh-cw"></i></button></div>
  <div class="st-period">最近一周</div>
  <div class="st-days" role="group" aria-label="涨停分析日期"></div>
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
 const key=report=>[report.date,report.edition,report.time].join('-');
 function draw(){
  const day=current();
  find('.st-toolbar').hidden=!day;scroll.hidden=!day;
  if(!day)return;
  const data=cache.get(key(day)),query=search.value.trim().toLowerCase();
  const groups=day.sections.filter(g=>!sector.value||sector.value===g.title).map(g=>({
   ...g,rows:g.rows.filter(r=>!query||[r.name,r.code,...r.reasons,g.title].join(' ').toLowerCase().includes(query))
  })).filter(g=>g.rows.length);
  const rows=uniqueStocks(groups);
  const matches=rows.filter(r=>data?.values.has(r.code)).map(r=>({...r,value:data.values.get(r.code)}));
  matches.sort((a,b)=>(b.value??-Infinity)-(a.value??-Infinity)||a.code.localeCompare(b.code));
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
  find('.st-source').textContent='财联社涨停分析'+(day.time?' · '+day.time+' 更新':'');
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
  if(!force&&old&&Date.now()-old.at<120000){loading=false;draw();return;}
  loading=true;draw();
  if(pending.has(id))return;
  const session=generation;
  const task=api('/api/stocks?date='+date).then(data=>{
   if(data.date!==date||!Array.isArray(data.matches))throw Error('同日选股数据暂不可用');
   const values=new Map(data.matches.map(s=>[s.code,Number.isFinite(s[metric])?s[metric]:null]));
   if(session===generation)cache.set(id,{at:Date.now(),values,updated:data.updated});
  }).catch(()=>{if(session===generation&&current()&&id===key(current()))failed=true;})
    .finally(()=>{
     if(session!==generation)return;
     pending.delete(id);
     if(active&&current()&&id===key(current())){loading=false;draw();}
    });
  pending.set(id,task);
 }
 async function refresh(force=false){
  if(refreshing||!active)return;
  const session=generation;refreshing=true;reload.disabled=true;
  if(!reports.length){error.hidden=false;error.textContent='正在读取涨停分析…';draw();}
  try{
   const data=await api('/api/stocks');
   if(!active||session!==generation)return;
   const latest=!selected||selected===reports[0]?.date;
   const unchanged=JSON.stringify(data.days)===JSON.stringify(reports);
   reports=data.days;
   error.hidden=reports.length>0;
   if(!reports.length){
    selected='';days.replaceChildren();draw();
    error.textContent=data.available?'最近一周暂无涨停分析':'未找到本机涨停分析目录';return;
   }
   const available=new Set(reports.map(key));
   for(const id of cache.keys())if(!available.has(id))cache.delete(id);
   const date=latest||!current()?reports[0].date:selected;
   if(!force&&unchanged&&current()&&Date.now()-(cache.get(key(current()))?.at||0)<120000)return;
   choose(date,force);
  }catch(e){
   if(session===generation){error.hidden=false;error.textContent=e.message;}
  }finally{
   if(session===generation){refreshing=false;reload.disabled=false;}
  }
 }
 reload.onclick=()=>refresh(true);
 search.oninput=sector.onchange=()=>{scroll.scrollTop=0;draw();};
 const visibleRefresh=()=>{if(active&&!document.hidden)void refresh();};
 document.addEventListener('visibilitychange',visibleRefresh);
 setInterval(visibleRefresh,60000);
 return {
  setActive(value){if(active===value)return;active=value;if(value)void refresh(true);},
  focus(){search.focus();search.select();},
  reset(){
   active=false;generation++;reports=[];selected='';cache.clear();pending.clear();refreshing=loading=failed=false;
   search.value='';sector.replaceChildren();days.replaceChildren();find('.st-full').replaceChildren();
   find('.st-matches').replaceChildren();draw();
  }
 };
}
