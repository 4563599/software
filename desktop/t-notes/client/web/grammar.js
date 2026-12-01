// 语法学习, shared by the notes window and the phone: the lessons listed by day, one entry per class (the files a
// lesson explains) and tool (Claude or Codex); one entry drawn as a page (the syntax learnt as chips, then every
// lesson in full); and, for the phone, reading the monthly books the notes backend publishes
// (t-notes\client\grammar.cjs) from the server's blob store.
const encode=new TextEncoder(),decode=new TextDecoder();
const weekdays=['星期日','星期一','星期二','星期三','星期四','星期五','星期六'];
const pad=n=>String(n).padStart(2,'0');

// '2026-11-30' -> '11月30日  星期一'; another year shows its year.
export function dayName(day,today=new Date()){
 const [y,m,d]=day.split('-').map(Number),weekday=weekdays[new Date(y,m-1,d).getDay()];
 return (y===today.getFullYear()?'':y+'年')+m+'月'+d+'日  '+weekday;
}
export function lessonTitle(lesson){return lesson.feature||lesson.files||(lesson.project?lesson.project+' 的修改':'语法课');}
// Which tool wrote the answer: the archives name it (Claude unless it came from Codex).
export const sourceName=lesson=>/codex/i.test(lesson.source||'')?'Codex':'Claude';
const searchText=lesson=>[lesson.feature,lesson.files,lesson.project,lesson.skill,sourceName(lesson),lesson.text,...lesson.syntax.map(s=>s.name)].join('\n').toLowerCase();

// The list: one entry per day, class and tool (the lessons of that day about the same files from Claude, or from
// Codex), newest first; an entry's lessons in the order they were written. A search keeps the lessons that mention it.
export function groupEntries(lessons,query=''){
 const wanted=query.trim().toLowerCase(),entries=new Map();
 for(const lesson of lessons){
  if(wanted&&!searchText(lesson).includes(wanted))continue;
  const name=lesson.files||lessonTitle(lesson),source=sourceName(lesson),key=lesson.day+'|'+source+'|'+name;
  if(!entries.has(key))entries.set(key,{key,day:lesson.day,name,source,lessons:[]});
  entries.get(key).lessons.push(lesson);
 }
 for(const entry of entries.values()){
  entry.lessons.sort((a,b)=>a.at-b.at);
  entry.at=entry.lessons[entry.lessons.length-1].at;
  entry.syntax=new Set(entry.lessons.flatMap(l=>l.syntax.map(s=>s.name))).size;
 }
 return [...entries.values()].sort((a,b)=>a.day!==b.day?(a.day<b.day?1:-1):b.at-a.at||(a.key<b.key?-1:1));
}
// "09:17、14:05 · 2 篇 · 3 个语法"; one lesson: "11:10 · 20 个语法".
export const entryLine=entry=>[entry.lessons.map(l=>l.time).join('、'),entry.lessons.length>1?entry.lessons.length+' 篇':'',entry.syntax+' 个语法'].filter(Boolean).join(' · ');
// The features the lessons name (kte's "功能" line), else the project.
export const entryNote=entry=>[...new Set(entry.lessons.map(l=>l.feature).filter(f=>f&&f!==entry.name))].join(' · ')||entry.lessons[0].project||'';
// Above the page: "11月30日  星期一 · 2 篇 · 3 个语法" (the times are on the lessons).
export const entrySummary=entry=>[dayName(entry.day),entry.lessons.length>1?entry.lessons.length+' 篇':'',entry.syntax+' 个语法'].filter(Boolean).join(' · ');

function node(tag,className,text){const e=document.createElement(tag);if(className)e.className=className;if(text!==undefined)e.textContent=text;return e;}
export const sourceBadge=source=>node('span','g-source '+source.toLowerCase(),source);

// The list of entries under a heading per day. choose(entry) opens one; the entry with activeKey is marked.
export function renderEntryList(container,entries,activeKey,choose){
 const perDay=new Map(),items=[];let day=null;
 for(const entry of entries)perDay.set(entry.day,(perDay.get(entry.day)||0)+entry.lessons.length);
 for(const entry of entries){
  if(entry.day!==day){
   day=entry.day;
   const head=node('div','g-day-head');head.append(node('strong','',dayName(day)),node('small','',perDay.get(day)+' 篇'));items.push(head);
  }
  const row=node('button','g-entry'+(entry.key===activeKey?' active':'')),top=node('span','g-entry-top'),note=entryNote(entry);
  row.type='button';row.title=entry.name+(note?'\n'+note:'');
  top.append(sourceBadge(entry.source),node('strong','',entry.name));
  row.append(top,node('small','',entryLine(entry)));
  if(note)row.append(node('span','g-entry-note',note));
  row.addEventListener('click',()=>choose(entry));
  items.push(row);
 }
 container.replaceChildren(...items);
}

// One entry: "学了" with a chip per syntax (a chip scrolls to where it is taught), then each lesson as a card whose
// heading folds it away. renderRich is the notes' Markdown renderer (rich.js).
export function renderLessons(container,entry,renderRich){
 container.replaceChildren();
 const targets=new Map(),chips=node('div','g-chips');
 chips.append(node('span','g-chips-label','学了'));
 for(const lesson of entry.lessons){
  const card=node('article','g-lesson'),head=node('button','g-lesson-head'),body=node('div','g-body');
  head.type='button';head.setAttribute('aria-expanded','true');
  head.append(node('span','g-time',lesson.time),sourceBadge(sourceName(lesson)),node('span','g-title',lessonTitle(lesson)));
  head.title='收起 / 展开这篇';
  head.addEventListener('click',()=>{const open=card.classList.toggle('folded');head.setAttribute('aria-expanded',String(!open));});
  const meta=[lesson.project,lesson.feature&&lesson.files?lesson.files:'',lesson.syntax.length+' 个语法'].filter(Boolean).join(' · ');
  card.append(head,node('p','g-meta',meta),body);
  renderRich(body,lesson.text);
  // kte numbers each syntax "#### 3. 名称（类别）"; those headings are where the chips lead.
  const headings=new Map();
  for(const h of body.querySelectorAll('.md-h')){const m=h.textContent.match(/^(\d+)\.\s/);if(m&&!headings.has(m[1]))headings.set(m[1],h);}
  for(const item of lesson.syntax){const target=headings.get(String(item.n));if(target&&!targets.has(item.name))targets.set(item.name,{target,card,kind:item.kind});}
  container.append(card);
 }
 for(const [name,{target,card,kind}] of targets){
  const chip=node('button','g-chip',name);chip.type='button';chip.title=kind?name+'（'+kind+'）':name;
  chip.addEventListener('click',()=>{
   if(card.classList.contains('folded'))card.querySelector('.g-lesson-head').click();
   target.scrollIntoView({behavior:'smooth',block:'start'});
   target.classList.remove('g-flash');void target.offsetWidth;target.classList.add('g-flash');
  });
  chips.append(chip);
 }
 if(targets.size)container.prepend(chips);
}

// ---- The phone: the books in the server's blob store.
// A book's blob id is the first AES-GCM key-stream block for a nonce made from "grammar:<month>:<part>" (as in
// grammar.cjs), so it is worked out with the vault key, which the phone may use but never read out.
const FIRST_MONTH='2026-01',MAX_PARTS=16;
const unb64=text=>Uint8Array.from(atob(text),c=>c.charCodeAt(0));
const hex=bytes=>Array.from(bytes,b=>b.toString(16).padStart(2,'0')).join('');
export async function grammarId(key,label){
 const iv=new Uint8Array(await crypto.subtle.digest('SHA-256',encode.encode('tnotes-grammar-v1:'+label))).slice(0,12);
 const block=new Uint8Array(await crypto.subtle.encrypt({name:'AES-GCM',iv},key,new Uint8Array(16))).slice(0,16);
 block[6]=(block[6]&0x0f)|0x40;block[8]=(block[8]&0x3f)|0x80;
 const h=hex(block);return [h.slice(0,8),h.slice(8,12),h.slice(12,16),h.slice(16,20),h.slice(20)].join('-');
}
export function monthsUntil(date){
 const months=[],end=date.getFullYear()*12+date.getMonth()+1;
 for(let at=2026*12;at<=end;at++){const month=Math.floor(at/12)+'-'+pad(at%12+1);if(month>=FIRST_MONTH)months.push(month);}
 return months;
}
async function openBlob(key,vault,id,envelope){
 const plain=new Uint8Array(await crypto.subtle.decrypt({name:'AES-GCM',iv:unb64(envelope.iv),additionalData:encode.encode('tnotes-ai-v1:'+vault+':'+id)},key,unb64(envelope.data)));
 const length=plain.length>=4?new DataView(plain.buffer).getUint32(0):-1;
 if(length<2||length>4096||4+length>plain.length)throw Error('Invalid blob');
 return {header:JSON.parse(decode.decode(plain.subarray(4,4+length))),slice:plain.subarray(4+length)};
}

// The encrypted parts of each month's book, fetched only when the book changed since `kept` (as saved on the phone).
// api(path) is the phone's server call. Returns {month: {rev, parts: [{id, envelope}]}}.
export async function fetchBooks({api,key,vault,kept={},now=new Date()}){
 const listing=await api('/v1/blobs'),revs=new Map(listing.items.map(item=>[item.id,item.rev])),books={};
 for(const month of monthsUntil(now)){
  const first=await grammarId(key,'grammar:'+month+':0');
  if(!revs.has(first))continue;
  if(kept[month]?.rev===revs.get(first)){books[month]=kept[month];continue;}
  const blob=await api('/v1/blobs?id='+first),{header}=await openBlob(key,vault,first,blob.envelope);
  if(!Number.isInteger(header.parts)||header.parts<1||header.parts>MAX_PARTS)continue;
  const parts=[{id:first,envelope:blob.envelope}];
  for(let part=1;part<header.parts;part++){const id=await grammarId(key,'grammar:'+month+':'+part);parts.push({id,envelope:(await api('/v1/blobs?id='+id)).envelope});}
  books[month]={rev:blob.rev,parts};
 }
 return books;
}
// The lessons in the books; a book that does not open (still being written by a computer) is left out this time.
export async function readBooks({key,vault,books}){
 const lessons=[];let broken=0;
 for(const [month,book] of Object.entries(books||{})){
  try{
   const opened=[];for(const part of book.parts)opened.push(await openBlob(key,vault,part.id,part.envelope));
   const header=opened[0].header;
   if(header.month!==month||opened.length!==header.parts||opened.some(o=>o.header.hash!==header.hash))throw Error('Incomplete book');
   const bytes=new Uint8Array(await new Blob(opened.map(o=>o.slice)).arrayBuffer());
   if(hex(new Uint8Array(await crypto.subtle.digest('SHA-256',bytes)))!==header.hash)throw Error('Damaged book');
   const json=await new Response(new Blob([bytes]).stream().pipeThrough(new DecompressionStream('gzip'))).text();
   for(const lesson of JSON.parse(json))if(lesson&&typeof lesson.text==='string'&&Array.isArray(lesson.syntax)&&/^\d{4}-\d\d-\d\d$/.test(lesson.day))lessons.push(lesson);
  }catch{broken++;}
 }
 return {lessons,broken};
}
