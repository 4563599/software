// 题库, shared by the notes window (app.js) and the phone page (mobile/app.js): interview questions and knowledge
// points, each an ordinary encrypted record of the kind "question" with a category, any number of its sub-categories,
// a type and how well it is known. Here are the categories, what a list shows, the guess where an answer belongs, the
// tidying of pasted answers (code found and named) and the drawing of an answer in full Markdown.
import {codeTokens,detectLang,fenceFormats,plainText,renderInline,richPaste,splitRow,tabCells,tableBlock,tableRule} from './rich.js';

export const catalogKind='bank-catalog',none='-';
// The notes of the notebook (notebook.js), and the records that list their folders and those of the memos (folders.js).
// These lists and the bank's are records too, but never ones to show.
export const pageKind='page',folderKind='page-folders',memoFolderKind='note-folders',hiddenKinds=new Set([catalogKind,folderKind,memoFolderKind]);
export const types={interview:'面试题',point:'知识点'};
export const levels=['不会','模糊','会了'];
// The categories a new bank starts with; the first change to them is saved as a record of its own (catalogKind).
export const starters=[
 {name:'Java',subs:['面向对象','集合','并发','JVM','异常与 IO']},
 {name:'Kotlin',subs:['基础语法','空安全','协程','Flow','委托与扩展']},
 {name:'Android',subs:['四大组件','View 与绘制','Handler 与线程','Jetpack','性能优化','网络']},
 {name:'Web',subs:['HTML 与 CSS','JavaScript','HTTP','框架']}
];
const same=(a,b)=>a.toLowerCase()===b.toLowerCase();
const has=(list,name)=>list.some(item=>same(item,name));
export const cleanName=text=>(text||'').replace(/[\s,，、/›>]+/g,' ').trim().slice(0,20);
export const subsOf=r=>Array.isArray(r.subs)?r.subs.filter(sub=>typeof sub==='string'&&sub):[];
export const isQuestion=r=>r.kind==='question'&&!r.deleted;
// What someone wrote in a record. Pinning it, checking it off, marking how well it is known or moving a memo to another
// folder is not writing.
export const textOf=r=>JSON.stringify([r.kind,r.title,r.body,r.tag,r.account,r.password,r.site,r.note,r.lang,...(r.kind==='question'?[r.category,subsOf(r).join('/'),r.qtype]:r.kind===pageKind?[r.folder]:[folderKind,memoFolderKind].includes(r.kind)?[JSON.stringify(r.folders)]:[])].map(text=>(text||'').replace(/\r\n?/g,'\n')));
const sameText=(a,b)=>textOf(a)===textOf(b);
// A record that another computer or the phone changed while its form was open here: `before` is what the form was filled
// with, `other` what has arrived since, `mine` what the form holds. Changed on both sides, both are kept: mine is saved and
// the other becomes a copy beside it. Changed only over there, that text stays.
export function keepBoth(before,other,mine){
 if(other.deleted||sameText(other,before)||sameText(other,mine))return {value:mine};
 if(sameText(mine,before))return {value:{...other,pinned:mine.pinned,inbox:mine.inbox,updated:mine.updated,...(mine.kind==='note'?{folder:mine.folder}:{})}};
 return {value:mine,copy:{...other,title:other.title+'（冲突副本）',updated:mine.updated}};
}

// The categories in order, each with its sub-categories: the saved ones, or the starters, and any a question uses.
// Two computers may each have saved their own list while offline; all of them count.
export function catalogOf(records){
 const all=[...records],list=[],add=(name,subs)=>{
  if(!name)return;
  let entry=list.find(item=>same(item.name,name));if(!entry)list.push(entry={name,subs:[]});
  for(const sub of subs)if(!has(entry.subs,sub))entry.subs.push(sub);
 };
 const saved=all.filter(r=>r.kind===catalogKind&&!r.deleted&&Array.isArray(r.categories)).sort((a,b)=>(a.created||0)-(b.created||0));
 for(const {categories} of saved.length?saved:[{categories:starters}])for(const item of categories)if(item&&typeof item.name==='string')add(item.name,(Array.isArray(item.subs)?item.subs:[]).filter(sub=>typeof sub==='string'&&sub));
 for(const r of all)if(isQuestion(r)&&!r.inbox)add(r.category||'',subsOf(r));
 return list;
}
// How many questions there are in all, waiting to be sorted, per category and per sub-category ("Java/集合").
export function countPlaces(records){
 const counts=new Map(),count=key=>counts.set(key,(counts.get(key)||0)+1);
 for(const r of records){
  if(!isQuestion(r))continue;
  if(r.inbox){count('inbox');continue;}
  const category=(r.category||none).toLowerCase();count('all');count(category);
  for(const sub of subsOf(r))count(category+'/'+sub.toLowerCase());
 }
 return counts;
}
export const countOf=(counts,category,sub)=>counts.get(category.toLowerCase()+(sub?'/'+sub.toLowerCase():''))||0;
// place: {inbox, category, sub}; show: {type, level, query}. Newest first, pinned ones on top; marking how well a question
// is known does not move it.
export function listQuestions(entries,place,show={}){
 const query=(show.query||'').trim().toLowerCase();
 return [...entries].filter(([,r])=>isQuestion(r)&&!!r.inbox===!!place.inbox
  &&(place.inbox||!place.category||same(r.category||none,place.category)&&(!place.sub||has(subsOf(r),place.sub)))
  &&(!show.type||(r.qtype||'interview')===show.type)&&(!show.level||String(r.level??'')===(show.level===none?'':show.level))
  &&(!query||[r.title,r.body,r.category,...subsOf(r)].join(' ').toLowerCase().includes(query)))
  .sort(([,a],[,b])=>Number(!!b.pinned)-Number(!!a.pinned)||(b.created||b.updated)-(a.created||a.updated));
}
export const placeName=r=>[r.category||'未分类',subsOf(r).join('、')].filter(Boolean).join(' › ');

// ---- Where an answer belongs, from its words and the language of its code. A word in the question counts most.
const topicWords={
 Java:'jvm hashmap arraylist linkedlist concurrenthashmap synchronized volatile threadlocal 线程池 垃圾回收 类加载 抽象类 接口 多态 反射 泛型 hashcode equals stringbuilder 注解',
 Kotlin:'协程 coroutine suspend flow stateflow sharedflow lateinit 空安全 扩展函数 高阶函数 密封类 数据类 伴生对象 内联函数 by lazy 委托',
 Android:'activity fragment service broadcastreceiver contentprovider intent handler looper messagequeue recyclerview viewmodel livedata compose jetpack anr binder 自定义view 事件分发 启动模式 gradle apk room retrofit okhttp 四大组件 aidl 进程间通信',
 Web:'html css javascript typescript vue react dom 跨域 cookie http https 闭包 原型链 promise 浏览器 webpack 前端 flex ajax'
};
const subWords={
 面向对象:'抽象类 接口 继承 多态 封装 重写 重载 构造 内部类 implements',集合:'hashmap arraylist linkedlist hashset treemap 红黑树 扩容 concurrenthashmap 迭代器 collection',
 并发:'线程 锁 synchronized volatile cas aqs 线程池 reentrantlock threadlocal 死锁',jvm:'垃圾回收 gc 类加载 堆内存 内存模型 字节码 双亲委派','异常与 io':'异常 exception io nio 输入流 输出流',
 基础语法:'数据类 data 密封类 when 高阶函数 内联 inline lambda 作用域函数 let apply',空安全:'?. ?: !! 可空 null',协程:'coroutine suspend launch async dispatchers 挂起',flow:'stateflow sharedflow 冷流 热流 collect',委托与扩展:'by lazy lateinit 扩展函数 委托',
 四大组件:'activity service broadcastreceiver contentprovider 生命周期 启动模式 fragment intent 广播','view 与绘制':'绘制 measure ondraw 自定义view 事件分发 recyclerview 触摸 布局','handler 与线程':'handler looper messagequeue 消息机制 主线程 anr',
 jetpack:'viewmodel livedata compose room navigation lifecycle hilt databinding',性能优化:'内存泄漏 卡顿 启动优化 leakcanary oom 包体积',网络:'okhttp retrofit 网络请求 拦截器',
 'html 与 css':'html css flex 盒模型 选择器 bfc',javascript:'闭包 原型链 promise 事件循环 this es6',http:'https tcp 三次握手 跨域 cookie 状态码',框架:'vue react 虚拟dom diff hooks'
};
const escapeRe=text=>text.replace(/[.*+?^${}()|[\]\\]/g,'\\$&');
const mentions=(text,word)=>/^[\w.+# -]+$/.test(word)&&/\w/.test(word)?new RegExp('(?<![A-Za-z0-9_])'+escapeRe(word)+'(?![A-Za-z0-9_])','i').test(text):text.toLowerCase().includes(word.toLowerCase());
const weigh=(words,title,body)=>words.reduce((sum,word)=>sum+(mentions(title,word)?3:mentions(body,word)?1:0),0);
const subScore=(sub,title,text)=>weigh([sub,...(subWords[sub.toLowerCase()]||'').split(' ').filter(Boolean)],title,text);
export function guessPlace({title='',body='',project=''},catalog){
 const text=body.slice(0,20000),langs=new Set([...text.matchAll(/^\s*(?:`{3,}|~{3,})\s*([\w+#-]+)/gm)].map(m=>m[1].toLowerCase()));
 const byLang={Java:['java'],Kotlin:['kotlin','kt'],Web:['js','javascript','ts','typescript','jsx','tsx','html','css','vue']};
 let best=null;
 for(const {name,subs} of catalog){
  const topic=Object.keys(topicWords).find(key=>same(key,name));
  let score=(mentions(title,name)?8:0)+(mentions(text,name)?1:0)+(project&&mentions(project,name)?3:0);
  if(topic)score+=Math.min(9,weigh(topicWords[topic].split(' '),title,text))+((byLang[topic]||[]).some(lang=>langs.has(lang))?3:0)+(topic==='Android'&&/\bandroid[.:x]/.test(text)?3:0);
  const ranked=subs.map(sub=>({sub,score:subScore(sub,title,text)})).sort((a,b)=>b.score-a.score);score+=Math.min(6,ranked[0]?.score||0);
  if(!best||score>best.score)best={name,ranked,score};
 }
 if(!best||best.score<3)return {category:'',subs:[]};
 return {category:best.name,subs:best.ranked[0]?.score>=2?[best.ranked[0].sub]:[]};
}
export const guessType=({title='',body=''})=>/面试|追问|区别|原理|为什么|什么是|如何|怎么/.test(title)||/面试|常见追问/.test(body)?'interview':'point';
// "Java / 集合、并发" as written in a chat, against the categories there are; new names are taken as they are.
export function readPlace(text,catalog){
 // Known names may have spaces in them ("View 与绘制"), which otherwise part one name from the next.
 let named=text||'';
 for(const name of catalog.flatMap(item=>[item.name,...item.subs]).filter(name=>name.includes(' ')).sort((a,b)=>b.length-a.length))
  named=named.replace(new RegExp(name.split(' ').map(escapeRe).join('\\s*'),'gi'),()=>name.replaceAll(' ','\u0001'));
 const parts=named.split(/[\s:：/›>,，、·|]+/).map(part=>cleanName(part.replaceAll('\u0001',' '))).filter(Boolean),type=parts.find(part=>Object.values(types).includes(part));
 const names=parts.filter(part=>part!==type),known=catalog.find(item=>names.some(name=>same(item.name,name)));
 let category=known?.name||'',rest=names.filter(name=>!known||!same(name,known.name));
 // Only a sub-category was named: its category follows from it.
 if(!known){const owner=catalog.find(item=>rest.some(name=>has(item.subs,name)));if(owner)category=owner.name;else category=rest.shift()||'';}
 const owner=catalog.find(item=>same(item.name,category)),subs=[];
 for(const name of rest){const sub=owner?.subs.find(item=>same(item,name))||name;if(!has(subs,sub))subs.push(sub);}
 return {category,subs,type:type?Object.keys(types).find(key=>types[key]===type):''};
}

// ---- Code: which language it is, and finding it in text that lost its marks.
const codeNames={text:'文本',txt:'文本',http:'HTTP',java:'Java',kotlin:'Kotlin',kt:'Kotlin',kts:'Kotlin',gradle:'Gradle',groovy:'Groovy',js:'JavaScript',javascript:'JavaScript',jsx:'JSX',ts:'TypeScript',typescript:'TypeScript',tsx:'TSX',json:'JSON',jsonc:'JSON',xml:'XML',html:'HTML',svg:'SVG',css:'CSS',scss:'SCSS',sql:'SQL',sh:'Shell',bash:'Shell',shell:'Shell',zsh:'Shell',powershell:'PowerShell',ps1:'PowerShell',bat:'CMD',cmd:'CMD',python:'Python',py:'Python',yaml:'YAML',yml:'YAML',ini:'INI',toml:'TOML',properties:'Properties',c:'C',cpp:'C++','c++':'C++',cs:'C#',csharp:'C#',go:'Go',rust:'Rust',swift:'Swift',dart:'Dart',nginx:'Nginx'};
export const codeName=lang=>codeNames[lang.toLowerCase()]||lang||'文本';
const signs={
 kotlin:[/\bfun\s+(?:<[^>]+>\s*)?[\w.]+\s*\(/,/\b(?:val|var)\s+\w+\s*(?::\s*[\w<>?, ]+)?(?:=|by\b|$)/m,/\b(?:data|sealed|enum|open|inner)\s+class\b/,/\bcompanion object\b|\bobject\s+[A-Z]\w*/,/\bwhen\s*[({]/,/\?\.\w|\?:|\w!!/,/\bsuspend\b|\blateinit\b|\bby lazy\b/,/\)\s*:\s*[A-Z]\w*\??\s*[={]/,/\bprintln\(/,/\boverride fun\b/],
 java:[/;[ \t]*(?:\/\/.*)?$/m,/\b(?:public|private|protected)\s+(?:static|final|abstract|class|interface|void|enum|[A-Z]\w*(?:<[^>]*>)?\s+\w+)/,/\b(?:String|int|long|boolean|double|float|char|List<[^>]*>|Map<[^>]*>)\s+\w+\s*[=;,)]/,/\bnew\s+[A-Z]\w*\s*[(<[]/,/\bSystem\.out\b/,/\b(?:implements|extends)\s+[A-Z]/,/@Override/,/\bvoid\s+\w+\s*\(/,/\b(?:abstract\s+class|interface|class)\s+[A-Z]\w*\s*\{/],
 js:[/\b(?:const|let)\s+[\w{[]/,/=>\s*[\w({[]/,/\bfunction\b/,/\bconsole\.\w+\(/,/===|!==/,/\bdocument\.|\bwindow\./,/\brequire\(|\bimport\s.+\sfrom\s+['"]/,/\bexport\s+(?:default|const|function)/]
};
const guessedNames={xml:'xml',json:'json',yaml:'yaml',ini:'ini',shell:'bash',powershell:'powershell',bat:'bat',js:'javascript',python:'python',sql:'sql',css:'css',conf:'nginx'};
export function detectCode(code){
 const text=code.replace(/\r\n?/g,'\n').trim();if(!text)return '';
 if(/^<(?:!doctype|html|head|body|div|span|p|a|ul|ol|li|table|button|input|form|script|style|template|section|h[1-6])\b/i.test(text))return 'html';
 const format=detectLang(text);if(['xml','json'].includes(format))return format;
 const ranked=Object.entries(signs).map(([lang,list])=>[lang,list.filter(re=>re.test(text)).length]).sort((a,b)=>b[1]-a[1]);
 const [lang,score]=ranked[0];
 if(score>=2&&!['sql','powershell','bat','python'].includes(format)||score&&format==='clike')return lang==='js'?'javascript':lang;
 if(guessedNames[format]&&format!=='ini'&&format!=='yaml')return guessedNames[format];
 // A short piece with no telling word: statements that end in ";" are Java, other lines of code Kotlin.
 const lines=text.split('\n'),sure=lines.filter(line=>codeWeight(line)===2).length;
 if(sure>=2&&sure*2>=lines.length)return /;\s*(?:\/\/.*)?$/m.test(text)?'java':'kotlin';
 return guessedNames[format]||(score&&format!=='text'?lang==='js'?'javascript':lang:'');
}
const cjk=/[\u3400-\u9fff]/,commands=/^(?:\$ )?(?:adb|git|npm|npx|pnpm|yarn|docker|kubectl|curl|gradle|\.\/gradlew|java|javac|kotlinc|pip3?|ssh|sudo|keytool|apksigner)\s+[-\w./]/;
const withoutText=line=>line.replace(/"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'/g,'""').replace(/\/\/.*$|\/\*.*?(?:\*\/|$)|<!--.*?(?:-->|$)/g,'').trimEnd();
// How much a line looks like code: 2 surely, 1 as part of code around it, 0 not at all.
function codeWeight(line){
 const text=line.trim(),bare=withoutText(text).trim();
 if(/^(?:\/\/|\/\*|\*\/|<!--)/.test(text))return 1;
 if(/^<\/?[A-Za-z][\w.:-]*(?:\s[^<>]*|\/)?>.*$|^<[A-Za-z][\w.:-]*$/.test(text)&&!/^<https?:/.test(text))return 2;
 if(cjk.test(bare)||bare.includes('`')||/^(?:[-+•]|\*|\d+[.)、]|#{1,6}|>)\s/.test(text)||text.startsWith('|'))return 0;
 if(/[;{}]$/.test(bare)||/^[)\]}]+[;,)]*$/.test(bare)||/^(?:import|package)\s+[\w.*]+$/.test(bare)||/^@[A-Z]\w*(?:\(.*\))?$/.test(bare)||commands.test(text))return 2;
 if(/^(?:(?:public|private|protected|internal|override|open|abstract|sealed|data|static|final|suspend|inline|lateinit|const|export|async|enum|companion)\s+)*(?:class|interface|object|fun|val|var|void|let|const|function|def)\s+[\w.<>]+\s*(?:[({:=<].*|(?:extends|implements|by)\s.*)?$/.test(bare))return 2;
 if(/^[A-Z][\w.]*(?:<[\w<>, ?]+>)?(?:\[\])?\s+\w+\s*=\s*\S/.test(bare)||/^[\w.]+\([^()]*(?:\([^()]*\)[^()]*)*\)$/.test(bare)||/^[\w:.-]+="[^"]*"\s*\/?>?$/.test(text))return 2;
 if(/^\s{2,}\S/.test(line)&&/[(){}[\]=<>.,:]/.test(bare)||/->|=>|==|&&|\|\||\+=|::|^\??\.\w+\(/.test(bare)||/^[\w.]+\s*=\s*\S/.test(bare)||/^(?:return|throw|else)\b/.test(bare))return 1;
 return 0;
}
// Text copied from a terminal or a page without its marks: the lines that are code are put into named code blocks.
export function fenceCode(text){
 const lines=text.replace(/\r\n?/g,'\n').split('\n');
 if(lines.some(line=>/^\s*(?:`{3,}|~{3,})/.test(line)))return text;
 const out=[];
 for(let i=0;i<lines.length;){
  if(!lines[i].trim()||!codeWeight(lines[i])){out.push(lines[i++]);continue;}
  let end=i,strong=0,depth=0;const gaps=[];
  for(let j=i,blank=0;j<lines.length&&blank<2;j++){
   if(!lines[j].trim()){blank++;if(depth<=0)gaps.push(j);continue;}
   const weight=codeWeight(lines[j]);if(!weight&&depth<=0)break;
   const bare=withoutText(lines[j]);depth+=(bare.match(/[{(]/g)||[]).length-(bare.match(/[})]/g)||[]).length;
   if(weight===2)strong++;blank=0;end=j+1;
  }
  // Pieces in different languages with a blank line between them (commands, then XML) are blocks of their own.
  let lang='';
  for(const gap of gaps.filter(at=>at<end)){
   const before=detectCode(lines.slice(i,gap).join('\n')),after=detectCode(lines.slice(gap,end).join('\n').split(/\n\s*\n/).find(part=>part.trim())||'');
   // A short Java piece can look like Kotlin and the other way round, so those two stay together.
   if(before&&after&&before!==after&&!(/^(?:java|kotlin)$/.test(before)&&/^(?:java|kotlin)$/.test(after))){end=gap;lang=before;break;}
  }
  const block=lines.slice(i,end);
  if(!strong){out.push(...block);i=end;continue;}
  const shared=Math.min(...block.filter(line=>line.trim()).map(line=>line.match(/^\s*/)[0].length)),code=block.map(line=>line.slice(shared)).join('\n').trimEnd();
  if(out.length&&out[out.length-1].trim())out.push('');
  out.push('```'+(lang||detectCode(code)),code,'```');if(end<lines.length&&lines[end].trim())out.push('');
  i=end;
 }
 return out.join('\n');
}
// A pasted answer made whole: the language a page wrote above its code moves into the code block ("java", "复制代码"),
// blocks without a language get the one they look like, and code that lost its marks is found again.
const copyLabel=/^\s*(?:复制|复制代码|已复制|copy|copy code|copied)\s*$/i;
export function tidyAnswer(markdown){
 const lines=fenceCode(markdown.replace(/\r\n?/g,'\n')).split('\n'),out=[];
 for(let i=0;i<lines.length;i++){
  const open=lines[i].match(/^(\s*)(`{3,}|~{3,})\s*([\w+#.-]*)\s*$/);
  if(!open){out.push(lines[i]);continue;}
  let end=i+1;while(end<lines.length&&!lines[end].trim().startsWith(open[2]))end++;
  let lang=open[3],at=out.length;
  // Labels directly above the block; a line of the answer that only happens to be such a word is followed by no block.
  for(let look=out.length-1,seen=0;look>=0&&seen<3;look--){
   const line=out[look].trim();if(!line)continue;
   if(copyLabel.test(line)){at=look;seen++;continue;}
   if(Object.hasOwn(fenceFormats,line.toLowerCase())&&(!lang||fenceFormats[line.toLowerCase()]===fenceFormats[lang.toLowerCase()])){lang||=line.toLowerCase();at=look;}
   break;
  }
  if(at<out.length){out.length=at;if(at&&out[at-1].trim())out.push('');}
  const code=lines.slice(i+1,end);
  out.push(open[1]+open[2]+(lang||detectCode(code.join('\n'))),...code,open[1]+open[2]);i=end;
 }
 return out.join('\n').replace(/\n{4,}/g,'\n\n\n').trim();
}
// The clipboard as a tidy answer. An answer's own copy button gives Markdown; a selection on a page gives HTML.
export function pastedAnswer(data){
 const text=(data?.getData('text/plain')||'').replace(/\r\n?/g,'\n');
 const marked=/^\s*(?:`{3,}|~{3,})/m.test(text)||/^#{1,6}\s+\S/m.test(text)&&/\*\*\S|^\s*[-*]\s|^\|.*\|/m.test(text);
 return tidyAnswer(marked?text:richPaste(data)??text);
}
// A paste that starts with the question itself: a heading, or a line ending in a question mark.
export function splitQuestion(text){
 const lines=text.split('\n'),at=lines.findIndex(line=>line.trim()),first=(lines[at]||'').trim();
 const title=plainText(first).trim(),rest=lines.slice(at+1).join('\n').trim();
 return title&&rest&&title.length<=120&&(/^#{1,3}\s/.test(first)||/[?？]$/.test(first))?{title,body:rest}:{title:'',body:text};
}

// ---- An answer drawn in full Markdown. Everything is built as text nodes, as in rich.js.
const itemLine=/^(\s*)([-*+•]|\d{1,4}[.)])(\s+)(.*)$/;
function make(tag,className,text){const e=document.createElement(tag);if(className)e.className=className;if(text!==undefined)e.textContent=text;return e;}
function codeBox(code,lang,copy){
 const name=lang||detectCode(code),box=make('div','bank-code'),head=make('div','bank-code-head'),pre=make('pre','bank-pre');
 head.append(make('span','',codeName(name)));
 if(copy){const button=make('button','bank-code-copy','复制');button.type='button';button.addEventListener('click',async()=>{await copy(code);button.textContent='已复制';setTimeout(()=>{button.textContent='复制';},1400);});head.append(button);}
 for(const [type,text] of codeTokens(code,name))pre.append(type?make('span','tk-'+type,text):text);
 pre.tabIndex=0;box.append(head,pre);return box;
}
// `how` has copy, and text(parent,rows,more) which draws lines of plain text; `more` says that a block follows at once.
function drawBlocks(parent,lines,how){
 let text=[];
 const flush=(more=false)=>{while(text.length&&!text[text.length-1].trim())text.pop();if(text.length)how.text(parent,text,more);text=[];};
 for(let i=0;i<lines.length;){
  const line=lines[i];
  if(!line.trim()){flush();i++;continue;}
  const fence=line.match(/^(\s*)(`{3,}|~{3,})\s*([\w+#.-]*)[^`]*$/);
  if(fence){
   let j=i+1;const code=[];while(j<lines.length&&!lines[j].trim().startsWith(fence[2]))code.push(lines[j++]);
   const pad=fence[1].length,cut=row=>row.slice(0,pad).trim()?row.trimStart():row.slice(pad);
   flush(true);parent.append(codeBox(code.map(cut).join('\n'),fence[3],how.copy));i=j+1;continue;
  }
  if(line.includes('|')&&tableRule(lines[i+1]||'')){
   let j=i+2;const rows=[];while(j<lines.length&&lines[j].includes('|')&&lines[j].trim())rows.push(splitRow(lines[j++]));
   flush(true);parent.append(tableBlock(splitRow(line),rows,true));i=j;continue;
  }
  const cells=tabCells(line);
  if(cells>=2&&tabCells(lines[i+1]||'')===cells){
   let j=i;const rows=[];while(j<lines.length&&tabCells(lines[j])===cells)rows.push(lines[j++].split('\t').map(cell=>cell.trim()));
   flush(true);parent.append(tableBlock(rows[0],rows.slice(1),true));i=j;continue;
  }
  const heading=line.match(/^\s{0,3}(#{1,6})\s+(.+?)\s*#*\s*$/);
  if(heading){flush();const h=make('div','md-h md-h'+Math.min(heading[1].length,3));h.setAttribute('role','heading');h.setAttribute('aria-level',String(heading[1].length));renderInline(h,heading[2],true);parent.append(h);i++;continue;}
  if(/^\s*(?:-{3,}|\*{3,}|_{3,})\s*$/.test(line)){flush();parent.append(make('hr','md-hr'));i++;continue;}
  if(/^\s*>/.test(line)){
   const inner=[];while(i<lines.length&&/^\s*>/.test(lines[i]))inner.push(lines[i++].replace(/^\s*> ?/,''));
   flush(true);const quote=make('blockquote','bank-quote');drawBlocks(quote,inner,how);parent.append(quote);continue;
  }
  // A line of a crontab starts with a star too, and is no item.
  if(itemLine.test(line)&&!/^\s*\*(?:\s+[\d*/,-]+){4}\s/.test(line)){flush(true);i=drawList(parent,lines,i,how);continue;}
  text.push(line);i++;
 }
 flush();
}
// One list and what belongs to its items: lines indented further, nested lists, code and tables, blank lines between.
// An ordered list keeps the numbers written, unless they are all the same.
function drawList(parent,lines,start,how){
 const first=lines[start].match(itemLine),indent=first[1].length,ordered=/\d/.test(first[2]),list=make(ordered?'ol':'ul','bank-list');
 if(ordered)list.start=parseInt(first[2],10);
 let i=start;const numbers=[];
 while(i<lines.length){
  const item=lines[i].match(itemLine);
  if(!item||item[1].length>indent+1||item[1].length<indent||/\d/.test(item[2])!==ordered)break;
  const inset=item[1].length+item[2].length+Math.min(item[3].length,4),task=item[4].match(/^\[([ xX])\]\s+/),inner=[task?(task[1]===' '?'☐ ':'☑ ')+item[4].slice(task[0].length):item[4]];
  i++;
  while(i<lines.length){
   if(!lines[i].trim()){
    let next=i;while(next<lines.length&&!lines[next].trim())next++;
    if(next<lines.length&&lines[next].match(/^\s*/)[0].length>indent){while(i<next)inner.push(lines[i++]);continue;}
    break;
   }
   const depth=lines[i].match(/^\s*/)[0].length;
   if(depth<=indent)break;
   inner.push(lines[i++].slice(Math.min(depth,inset)));
  }
  const li=make('li',task?'task'+(task[1]===' '?'':' done'):'');drawBlocks(li,inner,how);list.append(li);numbers.push(parseInt(item[2],10));
  let next=i;while(next<lines.length&&!lines[next].trim())next++;
  if(next>i&&next<lines.length&&itemLine.test(lines[next]))i=next;
 }
 if(ordered&&numbers.some(n=>n!==numbers[0]))numbers.forEach((n,at)=>{list.children[at].value=n;});
 if(numbers.some(n=>n>99))list.classList.add('long');
 if(indent)list.style.setProperty('--indent',indent);
 parent.append(list);return i;
}
const textLines=text=>(text||'').replace(/\r\n?/g,'\n').split('\n');
const answerText=(parent,rows)=>{const p=make('p','bank-p');renderInline(p,rows.join('\n'),true);parent.append(p);};
// copy(text) puts a code block on the clipboard; without it the blocks have no copy button.
export function renderAnswer(element,text,copy){element.replaceChildren();drawBlocks(element,textLines(text),{copy,text:answerText});}
// A note on the phone: full Markdown as well, and every line written stays a line of its own, so that a long one that wraps
// is not taken for two. A note without Markdown gets some order from the way such notes are written: the short first line of
// a block is its title, what stands before a colon is a label, and lines numbered “1、” or “（1）” wrap beside their number.
// The words themselves stay as they are.
const numberedLine=/^\s*(?:\d{1,3}[、．]|[（(]\d{1,3}[)）]|[①-⑳])\s*/,chinese=/[\u4e00-\u9fff]/;
function labelOf(row){
 const m=row.match(/^\s*([^\s:：,，。;；、!?！？()（）[\]{}"'`=<>/\\|#$][^:：,，。;；!?！？"'`=<>/\\|]{0,11})([:：])(?=\s*\S)/);
 return m&&(m[2]==='：'||/^\s/.test(row.slice(m[0].length))||chinese.test(m[1].trim().slice(-1))&&!row.startsWith('//',m[0].length))?m[0]:'';
}
const isTitle=(row,parts)=>{const bare=row.replace(/^[一二三四五六七八九十]{1,3}、/,'').trimEnd();return !/^\s/.test(row)&&bare.length<=18&&!/[，。,;；!！?？、]|\.$|:\/\//.test(bare)&&(/[:：]$/.test(bare)&&/^[A-Z]|[\u4e00-\u9fff]/.test(bare)||parts&&chinese.test(bare)&&!labelOf(row));};
export function renderNote(element,text,copy){
 const lines=textLines(text),marked=/^(?:#{1,6}\s+\S|\s*(?:`{3}|~{3}|>\s))|\*\*\S|\]\(https?:/m.test(text||'')||lines.some((line,i)=>line.includes('|')&&tableRule(lines[i+1]||'')),parts=/\S[^\n]*\n\s*\n\s*\S/.test(text||'');
 const draw=(parent,rows,more)=>{
  const box=make('div','note-text');
  rows.forEach((row,i)=>{
   const line=make('div','note-line'),number=row.match(numberedLine),label=marked||number?'':labelOf(row);
   if(!marked&&!i&&(more||rows.length>1)&&!number&&parent.tagName!=='LI'&&isTitle(row,parts))line.classList.add('note-title');
   else if(number){line.classList.add('hang');line.style.setProperty('--hang',[...number[0]].reduce((sum,c)=>sum+(c.charCodeAt(0)<128?.56:1),0).toFixed(2)+'em');}
   else if(label)line.append(make('span','note-label',label));
   renderInline(line,row.slice(label.length),marked);box.append(line);
  });
  parent.append(box);
 };
 element.replaceChildren();drawBlocks(element,lines,{copy,text:draw});
}

// ---- Choosing a category, its sub-categories (any number) and the type, as chips. ask(title) resolves to a new name or
// null. Returns {value(), set(value)}; changed() runs after every choice.
export function placePicker(container,{catalog,ask,changed=()=>{}}){
 let state={category:'',subs:[],type:'interview'};
 const chip=(label,active,run,extra='')=>{const b=make('button','bank-chip'+(active?' active':'')+extra,label);b.type='button';b.setAttribute('aria-pressed',String(active));b.addEventListener('click',run);return b;};
 const choose=change=>{Object.assign(state,change);draw();changed();};
 const field=(label,note,...chips)=>{const box=make('div','bank-field'),name=make('span','bank-label',label),row=make('div','bank-chips');if(note)name.append(make('small','',note));row.append(...chips);box.setAttribute('role','group');box.setAttribute('aria-label',label);box.append(name,row);return box;};
 function draw(){
  const all=catalog(),entry=all.find(item=>same(item.name,state.category)),names=all.map(item=>item.name),subs=[...(entry?.subs||[])];
  if(state.category&&!entry)names.push(state.category);
  for(const sub of state.subs)if(!has(subs,sub))subs.push(sub);
  const category=field('分类','',...names.map(name=>chip(name,same(name,state.category),()=>choose(same(name,state.category)?{category:'',subs:[]}:{category:name,subs:[]}))),
   chip('＋ 新分类',false,async()=>{const name=cleanName(await ask('新分类的名字'));if(name)choose({category:names.find(item=>same(item,name))||name,subs:[]});},' add'));
  const parts=[category];
  if(state.category)parts.push(field('子分类','可以选几个',...subs.map(sub=>chip(sub,has(state.subs,sub),()=>choose({subs:has(state.subs,sub)?state.subs.filter(item=>!same(item,sub)):[...state.subs,sub]}))),
   chip('＋ 新子分类',false,async()=>{const name=cleanName(await ask('“'+state.category+'”下面新子分类的名字'));if(name&&!has(state.subs,name))choose({subs:[...state.subs,subs.find(item=>same(item,name))||name]});},' add')));
  parts.push(field('类型','',...Object.entries(types).map(([value,label])=>chip(label,state.type===value,()=>choose({type:value})))));
  container.replaceChildren(...parts);
 }
 draw();
 return {value:()=>({category:state.category,subs:[...state.subs],qtype:state.type}),set(value){state={category:value.category||'',subs:subsOf(value),type:types[value.qtype]?value.qtype:'interview'};draw();}};
}

// ---- From conversations: the notes backend lists the rounds marked for the bank (GET /api/bank). Each becomes one record in
// 待整理 whose id follows from the round, so two computers that both see it make the same record, and one that was
// thrown away stays away.
export async function bankId(vault,label){
 const bytes=new Uint8Array(await crypto.subtle.digest('SHA-256',new TextEncoder().encode('tnotes-bank-v1:'+vault+':'+label))).slice(0,16);
 bytes[6]=(bytes[6]&0x0f)|0x40;bytes[8]=(bytes[8]&0x3f)|0x80;
 const h=Array.from(bytes,b=>b.toString(16).padStart(2,'0')).join('');
 return [h.slice(0,8),h.slice(8,12),h.slice(12,16),h.slice(16,20),h.slice(20)].join('-');
}
export function questionFromRound(round,catalog,now=Date.now()){
 const lines=(round.question||'').replace(/\r\n?/g,'\n').trim().split('\n'),first=plainText(lines.find(line=>line.trim())||'').trim();
 const long=lines.length>1||first.length>200,body=tidyAnswer((long?lines.map(line=>'> '+line).join('\n')+'\n\n':'')+(round.answer||''));
 const title=first.slice(0,200)||'未命名题目',told=readPlace(round.place,catalog),about={title,body,project:round.project||''};
 const place=told.category?told:guessPlace(about,catalog);
 return {kind:'question',title,body:body.slice(0,50000),tag:'',category:place.category,subs:place.subs,qtype:told.type||guessType(about),from:/codex/i.test(round.source||'')?'Codex':'Claude',inbox:true,pinned:false,account:'',password:'',site:'',note:'',lang:'',done:false,deleted:false,created:round.at||now,updated:now};
}
// Finished questions written as a Markdown file (GET /api/bank gives the files): "@@ Java / 集合、并发 · 面试题" starts each
// one and says where it goes, the heading under it is the question and the rest the answer.
export function writtenQuestions(text,catalog){
 return text.replace(/^\uFEFF/,'').replace(/\r\n?/g,'\n').split(/^@@[ \t]+/m).slice(1).map(part=>{
  const lines=part.split('\n'),[where,kind='']=lines.shift().split('·'),[category,subs='']=where.split('/').map(name=>name.trim());
  const at=lines.findIndex(line=>line.trim()),known=catalog.find(item=>same(item.name,cleanName(category)));
  return {title:(lines[at]||'').replace(/^\s*#+\s*/,'').trim().slice(0,200),body:lines.slice(at+1).join('\n').trim().slice(0,50000),
   category:known?.name||cleanName(category),subs:subs.split(/[、,，]/).map(cleanName).filter(Boolean).map(name=>known?.subs.find(sub=>same(sub,name))||name),
   qtype:kind.trim()===types.point?'point':'interview'};
 }).filter(item=>item.title&&item.body);
}

// ---- Writing an answer (the fields are the page's own)
// A pasted answer keeps its form, its code is found and named, and a question it starts with goes to 题目. `suggest` gets
// the place the content points to, if any. Inside a code block the browser pastes the text just as it is.
export function pasteAnswer(event,{title,body,catalog,suggest}){
 const before=body.value.slice(0,body.selectionStart);
 if((before.match(/^\s*(?:`{3,}|~{3,})/gm)||[]).length%2)return;
 let text=pastedAnswer(event.clipboardData);if(!text)return;
 event.preventDefault();
 if(!title.value.trim()&&!before.trim()){const split=splitQuestion(text);if(split.title){title.value=split.title;text=split.body;}}
 document.execCommand('insertText',false,text);
 const about={title:title.value,body:body.value},place=guessPlace(about,catalog);
 if(place.category)suggest({...place,qtype:guessType(about)});
}
// Which code the answer holds.
export function codeHint(text){
 const found=[];let open=null,code=[];
 for(const line of text.split('\n')){
  const mark=line.match(/^\s*(`{3,}|~{3,})\s*([\w+#.-]*)/);
  if(!open&&mark){open=mark;code=[];}
  else if(open&&line.trim().startsWith(open[1])){found.push(codeName(open[2]||detectCode(code.join('\n'))));open=null;}
  else if(open)code.push(line);
 }
 return found.length?'识别到 '+found.length+' 段代码：'+[...new Set(found)].join('、'):'代码会自动识别语言并着色';
}
// 识别代码: the selected text becomes a code block; with nothing selected, code is looked for in the whole answer.
// Returns whether anything changed.
export function markCode(body){
 const {selectionStart:from,selectionEnd:to,value}=body;body.focus();
 if(from!==to){
  const code=value.slice(from,to).replace(/^\n+|\n+$/g,''),lead=from&&value[from-1]!=='\n'?'\n':'',tail=to<value.length&&value[to]!=='\n'?'\n':'';
  body.setSelectionRange(from,to);document.execCommand('insertText',false,lead+'```'+detectCode(code)+'\n'+code+'\n```'+tail);return true;
 }
 const tidy=tidyAnswer(value);if(tidy===value.trim())return false;
 body.select();document.execCommand('insertText',false,tidy);return true;
}
