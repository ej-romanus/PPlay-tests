import {createAvatar} from './core/package/lib/index.js'; import fs from 'fs'
fs.mkdirSync('../svg/av',{recursive:true}); let n=0
for (const s of ['lorelei','adventurer','notionists','open-peeps','micah','croodles','big-smile','personas','toon-head']){
  const st=await import(`./${s}/package/lib/index.js`); const k={lorelei:160,adventurer:160,notionists:80,'open-peeps':80}[s]||40
  for(let i=0;i<k;i++){ try{fs.writeFileSync(`../svg/av/${s}_${i}.svg`,createAvatar(st,{seed:'x'+i,size:1024}).toString()); n++}catch(e){console.log(s,e.message);break} }
}
console.log(n)
