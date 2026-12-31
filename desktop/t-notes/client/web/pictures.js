// The pictures of the notebook. A note only names them; each is sealed with the vault's key like a record, kept on this
// device (`disk`) and carried by the server's file store (`server`), so it does not count towards the size of a note.
// A picture is written to the disk when its note is saved and goes up with the next sync.
import {encrypt} from './crypto.js';

const largest=4*1024*1024-1024,longest=2560,room=60;
const encode=new TextEncoder();
const kinds=[['image/png',[0x89,0x50,0x4e,0x47]],['image/jpeg',[0xff,0xd8,0xff]],['image/gif',[0x47,0x49,0x46,0x38]],['image/webp',[0x52,0x49,0x46,0x46]]];
const kindOf=bytes=>kinds.find(([,start])=>start.every((byte,i)=>bytes[i]===byte))?.[0]||'';
const loaded=url=>new Promise((resolve,reject)=>{const image=new Image();image.onload=()=>resolve(image);image.onerror=()=>reject(Error('这张图片打不开，先转成 PNG 或 JPG 再试'));image.src=url;});

// A picture small enough to keep: at most 2560 px long and 4 MB. A screenshot that is small already stays as it is.
async function fitted(file){
 const url=URL.createObjectURL(file);
 try{
  const image=await loaded(url),kind=kindOf(new Uint8Array(await file.slice(0,12).arrayBuffer())),scale=Math.min(1,longest/Math.max(image.naturalWidth,image.naturalHeight,1));
  if(kind==='image/gif'&&file.size<=largest||kind&&scale===1&&file.size<=1024*1024)return new Blob([file],{type:kind});
  for(const [size,quality] of [[scale,.92],[scale,.8],[scale*.7,.8],[scale*.5,.7]]){
   const canvas=document.createElement('canvas');canvas.width=Math.max(1,Math.round(image.naturalWidth*size));canvas.height=Math.max(1,Math.round(image.naturalHeight*size));
   const pen=canvas.getContext('2d');pen.drawImage(image,0,0,canvas.width,canvas.height);
   const make=type=>new Promise(resolve=>canvas.toBlob(resolve,type,quality));let blob=await make('image/webp');
   // Some phones cannot write WebP and answer with PNG.
   if(blob?.type!=='image/webp'&&(blob?.size??Infinity)>1024*1024){pen.globalCompositeOperation='destination-over';pen.fillStyle='#fff';pen.fillRect(0,0,canvas.width,canvas.height);blob=await make('image/jpeg');}
   if(blob&&blob.size<=largest)return kind&&scale===1&&file.size<=Math.min(blob.size,largest)?new Blob([file],{type:kind}):blob;
  }
  throw Error('这张图片太大，放不进来');
 }finally{URL.revokeObjectURL(url);}
}

export function createPictures({key,vault,disk,server}){
 const urls=new Map(),coming=new Map(),fresh=new Map();let sending=null;
 const bound=id=>({additionalData:encode.encode('tnotes-v1:'+vault+':picture:'+id)});
 async function seal(id,blob){
  const iv=crypto.getRandomValues(new Uint8Array(12)),data=new Uint8Array(await crypto.subtle.encrypt({name:'AES-GCM',iv,...bound(id)},key,await blob.arrayBuffer())),out=new Uint8Array(12+data.length);
  out.set(iv);out.set(data,12);return out;
 }
 // The pictures looked at last stay ready; one not saved yet exists nowhere else.
 function remember(id,blob){
  urls.set(id,URL.createObjectURL(blob));
  for(const [old,url] of urls){if(urls.size<=room)break;if(!fresh.has(old)&&old!==id){URL.revokeObjectURL(url);urls.delete(old);}}
  return urls.get(id);
 }
 async function load(id){
  let sealed=await disk.get(id);
  if(!sealed){sealed=await server.get(id);if(!sealed)return null;}
  else sealed.kept=true;
  const bytes=new Uint8Array(await crypto.subtle.decrypt({name:'AES-GCM',iv:sealed.slice(0,12),...bound(id)},key,sealed.slice(12)));
  if(!sealed.kept)void disk.put(id,sealed,true).catch(()=>{});
  return remember(id,new Blob([bytes],{type:kindOf(bytes)||'image/png'}));
 }
 function url(id){
  if(urls.has(id))return Promise.resolve(urls.get(id));
  if(!coming.has(id))coming.set(id,load(id).catch(()=>null).finally(()=>coming.delete(id)));
  return coming.get(id);
 }
 async function sendOne(id){
  const sealed=await disk.get(id);if(!sealed)return;
  // Its entry in the file store says nothing about it; the computers' file sync passes over what is not its own.
  const {items:[answer]}=await server.enter({id,base:0,envelope:await encrypt(key,vault,'picture-entry:'+id,{picture:id}),object:{id,parts:1,size:sealed.length}});
  // Taken already, when an earlier answer was lost on its way.
  if(answer?.error&&answer.error!==409)throw Error(answer.full?'服务器空间不够，图片没有上传':'图片没有上传');
  await server.put(id,sealed);await disk.sent(id);
 }
 return {
  // A new picture, shown at once and kept with `keep`.
  async add(file){const blob=await fitted(file),id=crypto.randomUUID();fresh.set(id,blob);remember(id,blob);return id;},
  async keep(ids){for(const id of ids){const blob=fresh.get(id);if(blob){await disk.put(id,await seal(id,blob),false);fresh.delete(id);}}},
  show(img){
   const {img:id}=img.dataset,set=src=>{img.classList.toggle('gone',!src);if(src)img.src=src;else img.title='图片还没有传到这台设备';};
   if(urls.has(id))set(urls.get(id));else void url(id).then(src=>{if(img.dataset.img===id)set(src);});
  },
  // After a sync: pictures that had not arrived yet, and those waiting here to go up.
  retry(root){for(const img of root.querySelectorAll('img.gone'))this.show(img);},
  send(){return sending||=(async()=>{for(const id of await disk.waiting())await sendOne(id);})().finally(()=>{sending=null;});},
  close(){for(const url of urls.values())URL.revokeObjectURL(url);urls.clear();fresh.clear();}
 };
}
