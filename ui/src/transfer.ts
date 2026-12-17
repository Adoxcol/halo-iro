import {invoke,isTauri} from '@tauri-apps/api/core';
import {effects,type SceneProfile} from './settings.ts';
export const TRANSFER_FORMAT='halo-iro-settings-v1';
export const PREF_KEYS=['theme','halo.uiSounds','halo.home.pinned','halo.home.deletedPresets','halo.home.collapsed','halo.canvasLock','halo.snap','halo.field','halo.confirmDelete.builtin','halo.confirmDelete.custom','halo.canvasTabs','halo.activeCanvasTab'];
export type Section='profiles'|'color_calibrations'|'altered'|'settings'|'preferences';
export const sections: {id:Section;label:string;note:string}[]=[
  {id:'profiles',label:'Custom presets',note:'Saved scenes, effects and colors'},
  {id:'altered',label:'Altered default presets',note:'Only customized versions, not factory originals'},
  {id:'color_calibrations',label:'Color calibration',note:'Per-device RGB gain settings'},
  {id:'settings',label:'Hardware, scene & automation settings',note:'Layouts, mappings, room lights, schedules and network credentials (keep private)'},
  {id:'preferences',label:'Appearance & preferences',note:'Theme, pins, hidden defaults and UI preferences'},
];
export async function downloadJson(name:string,value:unknown):Promise<string>{
  const fileName=name.replace(/[^\w .-]/g,'_')+'.json';
  const content=JSON.stringify(value,null,2);
  if(isTauri())return invoke<string>('save_transfer_file',{fileName,content});
  const url=URL.createObjectURL(new Blob([content],{type:'application/json'}));
  const a=document.createElement('a');a.href=url;a.download=fileName;a.click();setTimeout(()=>URL.revokeObjectURL(url),1000);return fileName;
}
export function profileLink(profile:SceneProfile){
  const bytes=new TextEncoder().encode(JSON.stringify({format:'halo-iro-profile-v1',profile}));
  let binary='';for(const b of bytes)binary+=String.fromCharCode(b);
  return 'halo-iro://preset/'+btoa(binary).replace(/\+/g,'-').replace(/\//g,'_').replace(/=+$/,'');
}
export function parseTransfer(text:string):any{
  const raw=text.trim();
  if(raw.startsWith('halo-iro://preset/')){
    const encoded=raw.slice('halo-iro://preset/'.length).replace(/-/g,'+').replace(/_/g,'/');
    const decoded=atob(encoded);
    return JSON.parse(new TextDecoder('utf-8',{fatal:true}).decode(Uint8Array.from(decoded,c=>c.charCodeAt(0))));
  }
  return JSON.parse(raw);
}
export function readAltered():Record<string,SceneProfile>{try{const v=JSON.parse(localStorage.getItem('halo.home.altered')??'{}');return validateAltered(v)}catch{return {}}}
export function saveAltered(value:Record<string,SceneProfile>){localStorage.setItem('halo.home.altered',JSON.stringify(value))}
export function validateProfile(value:any):SceneProfile{
  const kinds=['music','custom_leds','halo_iro','halo_iro_v2','rainbow_cycle','pastel_diffusion','spectrum_wave','static_color','breathing_halo','solid_color','aurora_drift','warm_candle','starlight','color_shift','ambient_screen','neon_shift','plasma_flow','fire_ember','digital_rain'];
  const color=(v:any)=>v&&['r','g','b'].every(k=>Number.isInteger(v[k])&&v[k]>=0&&v[k]<=255);
  if(!value||typeof value.name!=='string'||!value.name.trim()||value.name.length>160||!kinds.includes(value.effect?.kind)||!color(value.primary_color)||!color(value.secondary_color)||typeof value.brightness!=='number'||value.brightness<0||value.brightness>1||!Number.isFinite(value.brightness)||typeof value.speed!=='number'||value.speed<.1||value.speed>3||!Number.isFinite(value.speed))throw Error('Invalid preset settings.');
  if(value.effect.palette!==undefined&&(!Array.isArray(value.effect.palette)||(value.effect.palette.length<1||value.effect.palette.length>64)||!value.effect.palette.every(color)))throw Error('Invalid preset palette.');
  const fallback=effects[value.effect.kind as keyof typeof effects];
  for(const [key,def] of Object.entries(fallback)){
    if(key==='kind')continue;
    const v=value.effect[key];
    if(v===undefined)continue;
    if(typeof def==='number'&&(!Number.isFinite(v)||typeof v!=='number'||Math.abs(v)>10000))throw Error('Invalid effect parameter: '+key);
    if(typeof def==='boolean'&&typeof v!=='boolean')throw Error('Invalid effect parameter: '+key);
    if(def&&typeof def==='object'&&!Array.isArray(def)&&'r' in def&&!color(v))throw Error('Invalid effect color: '+key);
  }
  if(value.effect.kind==='custom_leds'&&(!Array.isArray(value.effect.per_led_colors)||value.effect.per_led_colors.length>4096||!value.effect.per_led_colors.every(color)))throw Error('Invalid per-LED colors.');
  return {...value,effect:{...fallback,...value.effect}} as SceneProfile;
}
export function validateAltered(value:any):Record<string,SceneProfile>{
 if(!value||typeof value!=='object'||Array.isArray(value))throw Error('Invalid altered presets.');
 const result:Record<string,SceneProfile>={};
 const names=['Halo Iro','Halo Iro V2','Solid','RGB','Pastel Diffusion','Warm Desk','Spectrum Wave','Night Dim','Music','Reading','Northern Lights','Starlight','Color Shift','Candlelight','Screen Glow','Neon Shift','Plasma Flow','Campfire','Digital Rain'];
 for(const [name,raw] of Object.entries(value)){if(!names.includes(name))throw Error('Unknown default preset: '+name);const profile=validateProfile(raw);if(profile.name!==name)throw Error('Mismatched preset name.');result[name]=profile}
 return result;
}
