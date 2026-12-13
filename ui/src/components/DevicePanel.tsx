import {autoCount, toggleCount} from '../ledCount';
import React, {useEffect, useRef, useState} from 'react';
import {Keyboard, Mouse, Fan, Cpu, MemoryStick, CircuitBoard, Headphones, Cable, Square, Box, Droplets, EyeOff, ScanLine, Check} from 'lucide-react';
import type {ChannelMapping as Channel, DeviceSyncMode, DeviceCategory, DeviceTemplate, EffectKind} from '../types';
import {effects, type HaloConfig} from '../settings';

export const keyOf = (d:Channel) => d.device_id + '::' + d.channel_index;
export const label = (d:Channel) => d.nickname?.trim() || d.auto_nickname || 'Lighting device';
export const categories: Record<DeviceCategory, [string, typeof Keyboard, DeviceTemplate]> = {
  keyboard:['Keyboard',Keyboard,'keyboard'], mouse:['Mouse',Mouse,'mouse'], case_fans:['Case Fans',Fan,'mirrored_fan_hub'],
  aio_cooler:['AIO Cooler',Droplets,'aio_pump'], gpu:['GPU',Cpu,'gpu'], ram:['RAM',MemoryStick,'ram_stick'],
  motherboard:['Motherboard',CircuitBoard,'motherboard_zone'], led_strip:['LED Strip',Cable,'led_strip'],
  headset:['Headset',Headphones,'custom_zone'], desk_mat:['Desk Mat',Square,'custom_zone'], other:['Other',Box,'custom_zone'],
};
export const effectLabels: Partial<Record<EffectKind,string>> = {
  custom_leds:'Custom LEDs',rainbow_cycle:'RGB',music:'Music',pastel_diffusion:'Pastel Diffusion',spectrum_wave:'Spectrum Wave',breathing_halo:'Breathing Halo',
  solid_color:'Solid Color',aurora_drift:'Aurora Drift',warm_candle:'Warm Candle',ambient_screen:'Ambient Screen',
};

export function DeviceIcon({device}:{device:Channel}) {
  const Icon=categories[device.category??'other'][1];
  return <Icon size={17} strokeWidth={1.65} className="shrink-0"/>;
}

export type Props = {
  devices:Channel[];
  selected?:Channel;
  config:HaloConfig|null;
  select:(d:Channel)=>void;
  save:(d:Channel)=>void;
  mode:(d:Channel,m:DeviceSyncMode)=>void;
  identify:(d:Channel)=>void;
  hide:(d:Channel)=>void;
  resetDefaults:(d:Channel)=>void;
  override:(d:Channel,values:Record<string,unknown>)=>void;
  spotlight:(d?:Channel)=>void;
  calibrate:(d:Channel,n:number)=>void;
  busy:boolean;
};

function Slider({title,value,min,max,step=1,commit,live,format=String}:{
  title:string;value:number;min:number;max:number;step?:number;commit:(n:number)=>void;live?:(n:number)=>void;format?:(n:number)=>string
}){
  const [draft,setDraft]=useState(value);
  const editing=useRef(false);
  const current=useRef(value);
  useEffect(()=>{if(!editing.current){current.current=value;setDraft(value)}},[value]);
  function save(){
    if(!editing.current)return;
    editing.current=false;
    commit(current.current);
  }
  return <label className="hi-range"><span>{title}</span><output>{format(draft)}</output>
    <input type="range" aria-label={title} min={min} max={max} step={step} value={draft}
      onPointerDown={e=>e.currentTarget.setPointerCapture(e.pointerId)}
      onChange={e=>{
        const n=e.target.valueAsNumber;
        editing.current=true;current.current=n;setDraft(n);live?.(n);
      }}
      onPointerUp={save} onLostPointerCapture={save} onKeyUp={save} onBlur={save} onPointerCancel={save}/>
  </label>
}


export function Fields({p,d,setup=false,identifying=false}:{p:Props;d:Channel;setup?:boolean;identifying?:boolean}){
  const [countDraft,setCountDraft]=useState<number|null>(null);
  const manual=countDraft!==null||!!d.led_count_calibrated;
  const [name,setName]=useState(d.nickname??'');
  useEffect(()=>setName(d.nickname??''),[d.nickname]);
  const ov=p.config?.device_overrides?.[keyOf(d)];
  const recommended=d.is_webhid_peripheral;
  const mode=d.sync_mode??d.default_sync_mode??'full_dynamic';
  function rename(){
    const nickname=name.trim()||null;
    if(nickname!==(d.nickname??null)) p.save({...d,nickname});
  }
  const syncOptions=(<fieldset className="space-y-1">
      <legend className="mb-1 font-medium" title={recommended?'This device may save colors to its onboard profile. Static Only prevents repeated animation writes.':undefined}>Sync Mode</legend>
      {(recommended?['static_only','full_dynamic'] as const:['full_dynamic','static_only'] as const).map(m=>
        <button className="hi-option" key={m} aria-pressed={mode===m} onClick={()=>p.mode(d,m)}>
          <span>{m==='static_only' ? (recommended && setup?'Static Only (Recommended — Anti-Flicker & Flash-Safe)':'Static Only — Anti-Flicker') : (recommended?'Full Animation (Experimental)':'Full Animation')}</span>
          {mode===m&&<Check size={14} className="shrink-0"/>}
        </button>)}
      {!setup&&d.device_id.startsWith('qmk-via-')&&<p className="hi-note">If LEDs stay dark, press your keyboard's backlight toggle key once.</p>}
      <p className="hi-note">{recommended?'This WebHID device may store colors in an onboard profile. Static Only reduces repeated writes and flicker while following scene color, brightness and lock state.':'Enable Static Only for WebHID peripherals or any device that flickers.'}</p>
    </fieldset>);
  return <div className="hi-fields">
    {!setup&&<h4>Device info</h4>}
    <label>Nickname<input type="text" maxLength={60} placeholder={d.auto_nickname} value={name}
      onChange={e=>setName(e.target.value)} onKeyDown={e=>{if(e.key==='Enter')e.currentTarget.blur()}} onBlur={rename}/></label>
    <label>Category<select value={d.category??'other'} onChange={e=>{
      const category=e.target.value as DeviceCategory;
      p.save({...d,category,template:categories[category][2],
        led_count:d.led_count_calibrated?d.led_count:autoCount(d,category)});
    }}>{Object.entries(categories).map(([value,[text]])=><option key={value} value={value}>{text}</option>)}</select></label>
    <div className="flex flex-wrap gap-2">
      <button className="hi-action" onClick={()=>p.identify(d)}><ScanLine size={14}/>{setup?'Spotlight':identifying?'Stop identifying':'Identify (Pulse)'}</button>
      <button className="hi-action" onClick={()=>p.hide(d)}><EyeOff size={14}/>{setup?'Hide / Not Connected':'Hide Device'}</button>
    </div>
    {setup&&syncOptions}
    {d.resizable ? <>
      <div className="flex gap-2 items-center">
        <div className="flex-1 min-w-0">
          <Slider title="LED count" value={d.led_count} min={1} max={d.max_led_count??120}
            live={n=>{setCountDraft(n);p.calibrate(d,n)}} commit={led_count=>{
              setCountDraft(null);p.save({...d,led_count,led_count_calibrated:true});
            }}/>
        </div>
        <button type="button" className="hi-action" aria-pressed={!manual}
          title={manual?'Use '+autoCount(d)+' LEDs from '+(d.reported_led_count?'hardware':'the category'):'Keep this count and switch to manual'}
          onClick={()=>{
            if(!setup)p.spotlight();
            setCountDraft(null);
            p.save(toggleCount(d,manual));
          }}>Auto</button>
      </div>
      <p className="hi-note">Drag until the last LED is red. Count one fan on a mirrored hub.</p>
      <Slider title="Mirrored copies" value={d.mirrored_copies} min={1} max={32} commit={mirrored_copies=>p.save({...d,mirrored_copies})}/>
    </> : <div className="hi-note">{d.led_count} LEDs · {d.mirrored_copies}× output</div>}
    {!setup&&<><h4>Sync &amp; effect</h4>{syncOptions}</>}
    {!setup && <>
      <Slider title="Device brightness" min={0} max={1} step={0.01} value={ov?.brightness_override??1} format={n=>Math.round(n*100)+'%'} commit={n=>p.override(d,{brightness_override:n})}/>
      <label>Device effect<select aria-label="Device effect" value={ov?.effect_override?.kind==='static_color'?'solid_color':ov?.effect_override?.kind??''}
        onChange={e=>p.override(d,{effect_override:e.target.value?effects[e.target.value as EffectKind]:null,color_override:null})}>
        <option value="">Follow scene</option>
        {Object.entries(effectLabels).map(([id,text])=><option key={id} value={id}>{text}</option>)}
      </select></label>
      <h4>Per-LED &amp; color</h4>
      {ov?.effect_override?.kind==='custom_leds'&&!ov.color_override?
        <p className="hi-note">Paint individual lights in Device Studio. Choose Follow scene to remove the painting.</p>:
        <DeviceColor key={JSON.stringify(ov?.color_override)} p={p} d={d}/>}
      <button className="hi-action" onClick={()=>p.override(d,{effect_override:null,color_override:null,brightness_override:null})}>Use scene settings</button>
      <details className="placement"><summary>Canvas scale &amp; rotation</summary>
      <Slider title="Scale" min={0.3} max={3} step={0.05} value={d.scale??1} format={n=>n.toFixed(2)+'×'} commit={scale=>p.save({...d,scale})}/>
      <Slider title="Rotation" min={-180} max={180} value={d.rotation_deg??0} format={n=>n+'°'} commit={rotation_deg=>p.save({...d,rotation_deg})}/>
      </details>
      <button type="button" disabled={p.busy} className="hi-action" onClick={()=>p.resetDefaults(d)}>Reset device to defaults</button>
    </>}
  </div>
}

function DeviceColor({p,d}:{p:Props;d:Channel}){
  const color=p.config?.device_overrides?.[keyOf(d)]?.color_override;
  const c=color??p.config?.primary_color??{r:200,g:161,b:234};
  const [hex,setHex]=useState('#'+[c.r,c.g,c.b].map(v=>v.toString(16).padStart(2,'0')).join(''));
  const next=useRef(hex);
  function apply(){
    const value=parseInt(next.current.slice(1),16);
    p.override(d,{color_override:{r:value>>16,g:(value>>8)&255,b:value&255}});
  }
  return <div className="flex items-center justify-between gap-2 flex-wrap">
    <label>Device color <input type="color" className="align-middle w-8 rounded" value={hex}
      onChange={e=>{next.current=e.target.value;setHex(next.current)}} onBlur={()=>{if(next.current!=='#'+[c.r,c.g,c.b].map(v=>v.toString(16).padStart(2,'0')).join(''))apply()}}/></label>
    {color?<button className="hi-action" onClick={()=>p.override(d,{color_override:null})}>Clear color</button>:
      <button className="hi-action" onClick={apply}>Use color</button>}
  </div>
}

export function Inspector(p:Props){
  const d=p.selected;
  return <aside className="frosted-panel hi-inspector rounded-xl p-4 border border-white/70 dark:border-white/10">
    <h3 className="font-display text-base">Selected device</h3>
    {d ? <>
      <div className="flex items-center gap-2 my-3"><DeviceIcon device={d}/>
      <select aria-label="Select a device" value={keyOf(d)} onChange={e=>{const next=p.devices.find(c=>keyOf(c)===e.target.value);if(next)p.select(next)}}>
        {p.devices.map(c=><option key={keyOf(c)} value={keyOf(c)}>{label(c)}</option>)}
      </select></div>
      <Fields key={keyOf(d)} d={d} p={p}/>
    </>:<p className="hi-note my-3">Select a device on the canvas or restore a hidden device in Settings.</p>}
  </aside>
}

export function SetupWizard({panel:p,close,finish,error,offerRam,admin,restart,configureRam,installStep}:{
  panel:Props;close:()=>void;finish:()=>void;error:string;offerRam:boolean;admin:boolean;
  restart:()=>Promise<void>;configureRam:(enabled:boolean)=>Promise<boolean>;installStep:string
}){
  const [first]=useState(offerRam?-1:0);
  const [step,setStep]=useState(first);
  const working=p.busy||Boolean(installStep);
  const [focus,setFocus]=useState('');
  const dialog=useRef<HTMLDialogElement>(null);
  useEffect(()=>{const el=dialog.current;el?.showModal();return ()=>el?.close()},[]);
  const list=p.devices.filter(d=>step===2 || Boolean(d.auto_classified)===(step===0));
  const chosen=list.find(d=>keyOf(d)===focus);
  function move(to:number){p.spotlight();setFocus('');setStep(to)}
  const titles=['Review detected devices','Identify headers and accessories','Your setup is ready'];
  return <dialog ref={dialog} className="hi-dialog" onCancel={e=>{e.preventDefault();if(!working)close()}} aria-labelledby="setup-title">
    <div className="flex justify-between items-center"><span className="text-xs tracking-widest uppercase opacity-60">Device setup · {step-first+1} / {3-first}</span>
      <button className="hi-action" disabled={working} onClick={close}>Close</button></div>
    <h2 id="setup-title" className="text-2xl font-display mt-2">{step<0?'Hardware-level control for RGB RAM':titles[step]}</h2>
    {step<0 ? <section className="space-y-4 my-4 text-sm leading-relaxed">
      <p>Windows restricts access to the SMBus used by DDR4 and DDR5 lighting. You can keep using USB devices without a driver.</p>
      <p>Enable this to install PawnIO (namazso.PawnIO), an open-source, Microsoft-signed kernel driver, and download its signed SmbusPIIX4.bin and SmbusI801.bin modules. The driver runs signed modules instead of relying on the older WinRing0 driver.</p>
      <p>halo-iro takes the shared <code>Global\Access_SMBUS.HTP.Method</code> lock to coordinate with monitoring tools such as HWiNFO and preserves the DDR5 SPD5118 MR11 page register.</p>
      <p>RAM control requires Administrator approval at launch. You can skip this step and enable RAM access later in Settings.</p>
      {!admin&&<button className="hi-action" disabled={working} onClick={()=>void restart()}>Restart as Administrator to enable RAM</button>}
      {error&&<p role="alert" className="text-rose-600">{error}</p>}
      {installStep&&<p role="status">{installStep}</p>}
      <footer className="flex flex-wrap gap-3">
        <button className="hi-action hi-primary" disabled={working||!admin} onClick={async()=>{if(await configureRam(true))move(0)}}>Enable &amp; Install PawnIO</button>
        <button className="hi-action" disabled={working} onClick={async()=>{if(await configureRam(false))move(0)}}>Skip for Now (User-Mode Only)</button>
      </footer>
    </section> : <>
    {p.devices.some(d=>d.device_id.startsWith('virtual::'))&&<p className="hi-note">Virtual preview only. No supported physical controller was opened.</p>}
    <p className="hi-note mt-1">{step===2?'Review the visible channels below. You can restore hidden devices in Settings.':
      step===0?'Select a device to light it up. Check its name and choose how it follows your scene.':
      'Select one output at a time. Look for cyan light, then name what you see or hide an unused port.'}</p>
    {error&&<p role="alert" className="text-sm text-rose-600">{error}</p>}
    <div className={step===2?'my-5':'grid grid-cols-2 gap-5 my-5'}>
      <div className="space-y-2">{list.map(d=>
        <button key={keyOf(d)} className="hi-option" aria-pressed={focus===keyOf(d)} onClick={()=>{
          if(step===2){move(d.auto_classified?0:1)}
          setFocus(keyOf(d));p.select(d);p.spotlight(d)
        }}>
          <DeviceIcon device={d}/><span className="min-w-0 flex-1 text-left"><strong className="block truncate font-medium">{label(d)}</strong>
          <small>{categories[d.category??'other'][0]} · {d.led_count} LEDs · {(d.sync_mode??d.default_sync_mode)==='static_only'?'Static Only':'Full Animation'}</small></span>
        </button>)}
        {!list.length&&<p className="hi-note">No visible channels in this group.</p>}
      </div>
      {step!==2 && (chosen ? <Fields key={keyOf(chosen)} setup d={chosen} p={{...p,identify:p.spotlight}}/> :
        <div className="hi-placeholder"><ScanLine size={25}/> Select a channel to start identification.</div>)}
    </div>
    <footer className="flex justify-between pt-3 border-t border-current/10">
      <button disabled={step===first||p.busy} className="hi-action" onClick={()=>move(step-1)}>Back</button>
      <button disabled={p.busy} className="hi-action hi-primary" onClick={()=>step===2?finish():move(step+1)}>{step===2?'Finish setup':'Continue'}</button>
    </footer></>}
  </dialog>
}
