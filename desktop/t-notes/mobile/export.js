// A record as a file to keep or to send: a PDF, a picture or its text. Everything is made on the phone: the page draws the
// record at its place on paper, that drawing goes as an SVG onto a canvas, and the canvas into the file. Nothing leaves the
// phone before 分享 is tapped. The PDF has the words behind the picture, unseen, so they can be searched and copied.
import {h,icon} from './noteicons.js';

const forms=[['pdf','PDF'],['picture','图片'],['text','文字']],kept='tnotes-mobile-export';
// Widths in CSS pixels, and how many dots of the file each of them gets.
const wide={pdf:690,picture:410},dots={pdf:2.2,picture:2.5};
const tallest=3600,sheet={width:595,height:842,side:40,top:44};
const wait=ms=>new Promise(resolve=>setTimeout(resolve,ms));
export const fileName=(title,end)=>(title||'').replace(/[\\/:*?"<>|\u0000-\u001f]+/g,' ').replace(/\s+/g,' ').trim().replace(/^\.+|[. ]+$/g,'').slice(0,60)+end;

// ---- The drawing
let styles=null;
async function styleText(){
 styles||=Promise.all(['style.css','notebook.css'].map(async name=>{const answer=await fetch(name);if(!answer.ok)throw Error('样式没有取到');return answer.text();})).then(all=>all.join('\n'),e=>{styles=null;throw e;});
 return styles;
}
// Pictures of a note are only known to this page; in the drawing they have to stand in full.
async function withPictures(box){
 for(const img of box.querySelectorAll('img')){
  if(!img.src){img.remove();continue;}
  try{
   await img.decode();const canvas=document.createElement('canvas'),scale=Math.min(1,1600/img.naturalWidth);canvas.width=Math.round(img.naturalWidth*scale);canvas.height=Math.round(img.naturalHeight*scale);
   const pen=canvas.getContext('2d');pen.fillStyle='#fff';pen.fillRect(0,0,canvas.width,canvas.height);pen.drawImage(img,0,0,canvas.width,canvas.height);
   img.src=canvas.toDataURL('image/jpeg',.88);await img.decode();
  }catch{img.replaceWith(h('span',{text:'（图片没有取到）'}));}
 }
}
async function draw(job,width){
 const css=await styleText(),body=h('div',{class:'export-body'}),box=h('div',{class:'export'},h('h1',{class:'export-title',text:job.title}),body);
 box.style.width=width+'px';document.body.append(box);
 try{
  await job.draw(body);
  for(const e of box.querySelectorAll('button'))e.remove();
  if(body.querySelector('.md-h')===body.firstElementChild&&body.firstElementChild?.textContent.trim()===job.title.trim())box.firstElementChild.remove();
  await withPictures(box);
  const edge=box.getBoundingClientRect(),height=Math.ceil(edge.height),at=rect=>({x:rect.left-edge.left,y:rect.top-edge.top,width:rect.width,height:rect.height});
  const {lines,solid}=measure(box,at),links=[...box.querySelectorAll('a[href^="http"]')].flatMap(a=>[...a.getClientRects()].map(rect=>({...at(rect),href:a.href})));
  const svg=document.createElementNS('http://www.w3.org/2000/svg','svg'),hold=document.createElementNS('http://www.w3.org/2000/svg','foreignObject'),style=document.createElement('style');
  style.textContent=css+'\n.export{position:static!important;font-family:'+getComputedStyle(document.body).fontFamily+'}';
  for(const e of [svg,hold]){e.setAttribute('width',width);e.setAttribute('height',height);}
  hold.append(style,box.cloneNode(true));svg.append(hold);
  const image=new Image();image.src='data:image/svg+xml;charset=utf-8,'+encodeURIComponent(new XMLSerializer().serializeToString(svg));await image.decode();
  return {image,width,height,lines,solid,links};
 }finally{box.remove();}
}
// Where each line of words stands, and which stretches no page may end in: a line, a row of a table, a picture, and a
// heading with what comes after it.
function measure(box,at){
 const lines=[],solid=[],walk=document.createTreeWalker(box,NodeFilter.SHOW_TEXT),range=document.createRange();
 for(let node;node=walk.nextNode();){
  if(!node.data.trim())continue;range.selectNodeContents(node);const rects=[...range.getClientRects()].filter(r=>r.width>0);if(!rects.length)continue;
  if(rects.length===1){lines.push({...at(rects[0]),text:node.data.replace(/[\r\n]+/g,'')});continue;}
  let row=null;
  for(let i=0;i<node.data.length;i++){
   if(node.data[i]==='\n')continue;
   range.setStart(node,i);range.setEnd(node,i+1);const rect=range.getBoundingClientRect();if(!rect.width)continue;
   const place=at(rect);if(!row||Math.abs(place.y-row.y)>3){row={...place,text:''};lines.push(row);}
   row.text+=node.data[i];row.width=place.x+place.width-row.x;
  }
 }
 for(const line of lines)solid.push([line.y,line.y+line.height]);
 for(const e of box.querySelectorAll('tr,img')){const r=at(e.getBoundingClientRect());solid.push([r.y,r.y+r.height]);}
 for(const e of box.querySelectorAll('.md-h,.note-title,.bank-code-head,.export-title,.nb-body :is(h1,h2,h3,h4,h5,h6)')){const r=at(e.getBoundingClientRect());solid.push([r.y,r.y+r.height+44]);}
 return {lines,solid:solid.sort((a,b)=>a[0]-b[0])};
}
// Where the pages end, none longer than `most`. Something taller than half a page is cut through all the same.
export function cuts(solid,height,most){
 const ends=[];let from=0;
 while(height-from>most){
  let end=from+most;
  for(let again=true;again;){again=false;for(const [top,bottom] of solid)if(top<end-.5&&bottom>end+.5&&bottom-top<most/2){end=top;again=true;}}
  if(end<=from+most*.3)end=from+most;
  ends.push(end);from=end;
 }
 return [...ends,height];
}
function paint(drawn,from,to,scale){
 const canvas=document.createElement('canvas');canvas.width=Math.round(drawn.width*scale);canvas.height=Math.max(1,Math.round((to-from)*scale));
 const pen=canvas.getContext('2d');if(!pen)throw Error('手机的内存不够');pen.fillStyle='#fff';pen.fillRect(0,0,canvas.width,canvas.height);
 pen.drawImage(drawn.image,0,-from*scale,drawn.width*scale,drawn.height*scale);return canvas;
}
const blobOf=(canvas,type,quality)=>new Promise((resolve,reject)=>canvas.toBlob(blob=>{canvas.width=canvas.height=0;blob?resolve(blob):reject(Error('图片没有做出来'));},type,quality));

// ---- The PDF: each page a JPEG with the words behind it. The words are written in fonts that draw nothing, each for up to
// 255 letters, with a table that says which letter is which.
const hex=text=>[...Array(text.length).keys()].map(i=>text.charCodeAt(i).toString(16).padStart(4,'0')).join('').toUpperCase(),num=n=>String(Math.round(n*100)/100);
export function pdfFile(title,pages){
 const parts=[],places=[];let size=0;
 const put=part=>{const piece=typeof part==='string'?new TextEncoder().encode(part):part;parts.push(piece);size+=piece.length;};
 const object=(id,head,stream)=>{places[id]=size;put(id+' 0 obj\n');if(stream){const data=typeof stream==='string'?new TextEncoder().encode(stream):stream;put(head.replace('<<','<</Length '+data.length)+'\nstream\n');put(data);put('\nendstream');}else put(head);put('\nendobj\n');};
 const letters=new Map();for(const page of pages)for(const line of page.lines)for(let i=0;i<line.text.length;i++)if(!letters.has(line.text[i]))letters.set(line.text[i],letters.size);
 const fonts=Math.ceil(letters.size/255),names=[...letters.keys()],fontId=f=>5+f*2,pageId=i=>5+fonts*2+i*3;
 put('%PDF-1.4\n');put(Uint8Array.of(37,226,227,207,211,10));
 object(1,'<</Type/Catalog/Pages 2 0 R/ViewerPreferences<</DisplayDocTitle true>>>>');
 object(2,'<</Type/Pages/Count '+pages.length+'/Kids['+pages.map((_,i)=>pageId(i)+' 0 R').join(' ')+']>>');
 object(3,'<</Title<FEFF'+hex(title)+'>/Producer(T Notes)>>');object(4,'<<>>','1000 0 d0');
 for(let f=0;f<fonts;f++){
  const own=names.slice(f*255,f*255+255),code=i=>(i+1).toString(16).padStart(2,'0').toUpperCase(),table=[];
  for(let i=0;i<own.length;i+=100)table.push(own.slice(i,i+100).length+' beginbfchar\n'+own.slice(i,i+100).map((c,k)=>'<'+code(i+k)+'> <'+hex(c)+'>').join('\n')+'\nendbfchar');
  object(fontId(f),'<</Type/Font/Subtype/Type3/FontBBox[0 0 1000 1000]/FontMatrix[.001 0 0 .001 0 0]/CharProcs<</a 4 0 R>>/Encoding<</Type/Encoding/Differences[1'+'/a'.repeat(own.length)+']>>/FirstChar 1/LastChar '+own.length+'/Widths['+Array(own.length).fill(1000).join(' ')+']/Resources<<>>/ToUnicode '+(fontId(f)+1)+' 0 R>>');
  object(fontId(f)+1,'<<>>','/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CMapName /T def\n/CMapType 2 def\n1 begincodespacerange\n<00> <FF>\nendcodespacerange\n'+table.join('\n')+'\nendcmap\nend\nend');
 }
 pages.forEach((page,i)=>{
  const scale=(sheet.width-2*sheet.side)/page.width,left=sheet.side,top=sheet.height-sheet.top,high=page.height*scale;
  const words=page.lines.map(line=>{
   const tall=line.height*scale*.8,runs=[];for(const c of line.text){for(let k=0;k<c.length;k++){const n=letters.get(c[k]),f=Math.floor(n/255),last=runs[runs.length-1],code=(n%255+1).toString(16).padStart(2,'0');if(last?.f===f)last.codes+=code;else runs.push({f,codes:code});}}
   return num(100*line.width*scale/(tall*line.text.length))+' Tz 1 0 0 1 '+num(left+line.x*scale)+' '+num(top-(line.y+line.height*.8)*scale)+' Tm '+runs.map(run=>'/F'+run.f+' '+num(tall)+' Tf <'+run.codes+'> Tj').join(' ');
  }).join('\n');
  const links=page.links.map(a=>'<</Type/Annot/Subtype/Link/Border[0 0 0]/Rect['+[left+a.x*scale,top-(a.y+a.height)*scale,left+(a.x+a.width)*scale,top-a.y*scale].map(num).join(' ')+']/A<</S/URI/URI('+a.href.replace(/[^\x21-\x7e]/g,encodeURIComponent).replace(/[()\\]/g,'\\$&')+')>>>>').join('');
  object(pageId(i),'<</Type/Page/Parent 2 0 R/MediaBox[0 0 '+sheet.width+' '+sheet.height+']/Contents '+(pageId(i)+1)+' 0 R/Resources<</XObject<</P '+(pageId(i)+2)+' 0 R>>/Font<<'+Array.from({length:fonts},(_,f)=>'/F'+f+' '+fontId(f)+' 0 R').join('')+'>>>>'+(links?'/Annots['+links+']':'')+'>>');
  object(pageId(i)+1,'<<>>','q '+num(page.width*scale)+' 0 0 '+num(high)+' '+left+' '+num(top-high)+' cm /P Do Q\nBT 3 Tr\n'+words+'\nET');
  object(pageId(i)+2,'<</Type/XObject/Subtype/Image/Width '+page.dotsWide+'/Height '+page.dotsHigh+'/ColorSpace/DeviceRGB/BitsPerComponent 8/Filter/DCTDecode>>',page.jpeg);
 });
 const start=size;put('xref\n0 '+places.length+'\n0000000000 65535 f \n'+places.slice(1).map(place=>String(place).padStart(10,'0')+' 00000 n \n').join('')+'trailer\n<</Size '+places.length+'/Root 1 0 R/Info 3 0 R>>\nstartxref\n'+start+'\n%%EOF\n');
 return new Blob(parts,{type:'application/pdf'});
}

// ---- The files of one record in one form
export async function makeFiles(job,form,step=()=>{}){
 if(form==='text')return {files:[new File([job.text],fileName(job.title,job.text===job.plain?'.txt':'.md'),{type:'text/plain'})],look:null,note:job.text.length+' 个字'};
 const drawn=await draw(job,wide[form]),scale=dots[form],most=form==='pdf'?(sheet.height-2*sheet.top)*drawn.width/(sheet.width-2*sheet.side):tallest,ends=cuts(drawn.solid,drawn.height,most),pages=[];
 for(const [i,to] of ends.entries()){
  if(ends.length>1)step(i+1,ends.length);const from=ends[i-1]||0,canvas=paint(drawn,from,to,scale),inside=r=>r.y+r.height/2>=from&&r.y+r.height/2<to,moved=r=>({...r,y:r.y-from});
  const page={width:drawn.width,height:to-from,dotsWide:canvas.width,dotsHigh:canvas.height,lines:drawn.lines.filter(inside).map(moved),links:drawn.links.filter(inside).map(moved)};
  page.blob=await blobOf(canvas,form==='pdf'?'image/jpeg':'image/png',.86);if(form==='pdf')page.jpeg=new Uint8Array(await page.blob.arrayBuffer());pages.push(page);await wait(0);
 }
 const files=form==='pdf'?[new File([pdfFile(job.title,pages)],fileName(job.title,'.pdf'),{type:'application/pdf'})]:pages.map((page,i)=>new File([page.blob],fileName(job.title,(pages.length>1?'-'+(i+1):'')+'.png'),{type:'image/png'}));
 return {files,look:pages[0].blob,note:form==='pdf'?pages.length+' 页':pages.length>1?pages.length+' 张':'1 张'};
}
const sizeText=files=>{const kb=files.reduce((sum,file)=>sum+file.size,0)/1024;return kb<1000?Math.max(1,Math.round(kb))+' KB':(kb/1024).toFixed(1)+' MB';};
function save(files){
 files.forEach((file,i)=>setTimeout(()=>{const url=URL.createObjectURL(file),a=h('a',{href:url,download:file.name});document.body.append(a);a.click();a.remove();setTimeout(()=>URL.revokeObjectURL(url),60000);},i*400));
}
// What the phone's own panel for sharing takes. It knows few kinds of text files, so that one goes as .txt.
function shareable(files){
 const can=list=>{try{return !!navigator.canShare?.({files:list});}catch{return false;}};
 if(can(files))return files;const plain=files.map(file=>file.name.endsWith('.md')?new File([file],file.name.slice(0,-3)+'.txt',{type:'text/plain'}):file);return can(plain)?plain:null;
}

// ---- The panel. `job` has title, text (as Markdown; the same as `plain` where it is no Markdown), secret (whether it looks
// as if a password were in it) and draw(box). The file is made as soon as a form is chosen, so that 分享 has it at hand:
// a phone shares only right after a tap.
export function openExport(job,{toast,error}){
 let form='pdf',made=null,turn=0,look='';try{const last=localStorage.getItem(kept);if(forms.some(([id])=>id===last))form=last;}catch{}
 const state=h('p',{class:'export-state','aria-live':'polite'}),view=h('div',{class:'export-look'}),choices=h('div',{class:'export-forms',role:'group','aria-label':'格式'});
 const keep=h('button',{class:'export-save',type:'button',text:'保存到手机',onclick:()=>{if(!made)return;save(made.files);toast('已保存，在手机的“下载”里');box.close();}});
 const send=h('button',{class:'primary',type:'button',text:'分享',onclick:async()=>{
  const files=made&&shareable(made.files);if(!files){state.textContent='这个浏览器不能直接分享，请先保存到手机，再从“下载”里发送';return;}
  try{await navigator.share({files,title:job.title});box.close();}catch(e){if(e.name!=='AbortError'){state.textContent='分享没有成功：'+e.message;error('分享没有成功：'+e.message);}}
 }});
 const box=h('dialog',{class:'nb-dialog export-panel','aria-label':'导出',onclose:()=>{turn++;if(look)URL.revokeObjectURL(look);box.remove();}},
  h('header',{},h('h2',{text:'导出'}),h('button',{type:'button','aria-label':'关闭',onclick:()=>box.close()},icon('x'))),choices,view,state,
  job.secret&&h('p',{class:'export-secret',text:'内容里好像有密码或密钥。导出的文件没有加密，发给别人前请先看一下。'}),h('div',{class:'export-buttons'},keep,send));
 const fill=async()=>{
  const mine=++turn;made=null;keep.disabled=send.disabled=true;state.textContent='正在生成…';view.replaceChildren();if(look){URL.revokeObjectURL(look);look='';}
  choices.replaceChildren(...forms.map(([id,label])=>h('button',{type:'button','aria-pressed':String(id===form),text:label,onclick:()=>{if(id===form)return;form=id;try{localStorage.setItem(kept,id);}catch{}void fill();}})));
  try{
   await wait(30);const done=await makeFiles(job,form,(at,of)=>{if(mine!==turn)throw Error('不要了');state.textContent='正在生成 '+at+' / '+of+'…';});if(mine!==turn)return;
   made=done;state.textContent=done.note+' · '+sizeText(done.files);keep.disabled=send.disabled=false;
   if(done.look){look=URL.createObjectURL(done.look);view.append(h('img',{src:look,alt:'第一页的样子'}));}else view.append(h('pre',{text:job.text.slice(0,1500)}));
  }catch(e){if(mine===turn){state.textContent='没有生成：'+e.message;error('导出没有成功：'+e.message);}}
 };
 document.body.append(box);box.showModal();void fill();return box;
}
