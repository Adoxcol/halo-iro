export type RGB={r:number;g:number;b:number}
export type Protocol='auto'|'elk'|'triones'
export type Beacon={address:string;random:boolean;name:string;protocol:Protocol;rssi:number|null;service:boolean}
export type Status={scanning:boolean;scan_error:string|null;nearby:Record<string,Beacon>;links:Record<string,string>}
export const effects={solid:'Solid',candle:'Warm Candle',breathing:'Breathing',spectrum:'Spectrum Fade',sunset:'Sunset',music:'Music',ambient:'Ambient Screen',night:'Night Dim'}
export const orders=['RGB','GRB','BRG','RBG','GBR','BGR'] as const
export type Strip={
  address:string;random:boolean;name:string;protocol:Protocol;order:typeof orders[number]
  connect:boolean;hidden:boolean;pinned:boolean;power:boolean;brightness:number;color:RGB
  sync:boolean;spatial:boolean;position:{x:number;y:number};effect:keyof typeof effects
  speed:number;keep_animating:boolean;schedule:boolean;on_minute:number;off_minute:number
}
export type Group={name:string;members:string[]}
export type RoomConfig={strips:Strip[];groups:Group[]}
export function newStrip(b:Beacon,n:number):Strip{
  return {address:b.address,random:b.random,name:(b.name||'Light '+b.address.slice(-4)).slice(0,30),protocol:b.protocol,
    order:'RGB',connect:true,hidden:false,pinned:false,power:true,brightness:.7,color:{r:255,g:190,b:122},
    sync:false,spatial:false,position:{x:.18+.32*(n%3),y:.14+.28*(Math.floor(n/3)%4)},effect:'solid',speed:1,
    keep_animating:true,schedule:false,on_minute:1080,off_minute:1380}
}
export function updateLights(room:RoomConfig,ids:string[],patch:Partial<Strip>):RoomConfig{
  return {...room,strips:room.strips.map(s=>ids.includes(s.address)?{...s,...patch}:s)}
}
// The observed color of each raw wire tells us which component to send there.
export function calibration(observed:string){
  return orders.find(o=>o===observed)
}
export const clock=(m:number)=>[Math.floor(m/60),m%60].map(v=>String(v).padStart(2,'0')).join(':')
export const hex=(c?:RGB)=>'#'+[c?.r??0,c?.g??0,c?.b??0].map(n=>Math.max(0,Math.min(255,Math.round(n||0))).toString(16).padStart(2,'0')).join('')
export const rgb=(h:string)=>({r:parseInt(h.slice(1,3),16),g:parseInt(h.slice(3,5),16),b:parseInt(h.slice(5),16)})
export function wheel(x:number,y:number):RGB{
  const h=(Math.atan2(x,-y)*3/Math.PI+6)%6,s=Math.min(1,Math.hypot(x,y))
  const channel=(offset:number)=>Math.round(255*(1-s*Math.max(0,Math.min((h+offset)%6,4-(h+offset)%6,1))))
  return {r:channel(5),g:channel(3),b:channel(1)}
}
export const onCanvas=(s:Strip)=>s.connect&&s.sync&&s.spatial&&!s.hidden&&s.protocol!=='auto'

export function visibleLights(room:RoomConfig,links:Status['links']){
  const rank=(s:Strip)=>Number(s.connect&&links[s.address]==='Connected')*2+Number(s.pinned)
  return room.strips.filter(s=>!s.hidden).sort((a,b)=>rank(b)-rank(a))
}
export function forgetLight(room:RoomConfig,address:string):RoomConfig{
  return {strips:room.strips.filter(s=>s.address!==address),
    groups:room.groups.map(g=>({...g,members:g.members.filter(id=>id!==address)}))}
}
export function discoveryResult(state:string|undefined,elapsed:number){
  if(state==='Connected')return 'ready'
  if(state==='No compatible light characteristic')return 'unsupported'
  return elapsed>=15000?'timeout':'pending'
}
