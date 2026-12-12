import React,{useLayoutEffect,useRef,useState} from 'react';
import {ArrowUpRight,Check,EyeOff,Maximize2,PenLine,RotateCcw,ScanLine,X} from 'lucide-react';
import {DeviceIcon,Fields,categories,effectLabels,keyOf,label,type Props} from './DevicePanel';
import type {ChannelMapping as Channel} from '../types';
import {effects} from '../settings';

export type Overlay = {key:string;kind:'menu';x:number;y:number}|{key:string;kind:'studio'|'rename'};
type Actions = {p:Props;d:Channel;close:()=>void};
export function CardMenu({p,d,close,x,y,open,reset}:Actions&{x:number;y:number;open:(rename:boolean)=>void;reset:()=>void}){
  const ref=useRef<HTMLDivElement>(null);
  const mode=d.sync_mode??d.default_sync_mode;
  const ov=p.config?.device_overrides?.[keyOf(d)];
  useLayoutEffect(()=>{
    const el=ref.current!;
    const position=()=>{
      el.style.left=Math.max(8,Math.min(x,window.innerWidth-el.offsetWidth-8))+'px';
      el.style.top=Math.max(8,Math.min(y,window.innerHeight-el.offsetHeight-8))+'px';
    };
    position();
    const dismiss=(e:Event)=>{if(!el.contains(e.target as Node))close()};
    const escape=(e:KeyboardEvent)=>{if(e.key==='Escape')close()};
    document.addEventListener('pointerdown',dismiss,true);
    document.addEventListener('keydown',escape);
    document.addEventListener('focusin',dismiss);
    window.addEventListener('resize',position);
    el.querySelector('button')?.focus({preventScroll:true});
    return ()=>{
      document.removeEventListener('pointerdown',dismiss,true);
      document.removeEventListener('keydown',escape);
      document.removeEventListener('focusin',dismiss);
      window.removeEventListener('resize',position);
    };
  },[x,y]);
  const run=(action:()=>void)=>()=>{close();action()};
  return <div ref={ref} className="hi-context" role="group" aria-label={label(d)+' actions'} onContextMenu={e=>e.preventDefault()}>
    <strong className="truncate">{label(d)}</strong>
    <button onClick={()=>open(false)}><Maximize2/>Open Device Studio<ArrowUpRight className="ml-auto"/></button>
    <button onClick={run(()=>p.identify(d))}><ScanLine/>Identify (Pulse)</button>
    <button onClick={()=>open(true)}><PenLine/>Rename Device</button>
    <hr/>
    <button aria-pressed={mode==='full_dynamic'} onClick={run(()=>p.mode(d,'full_dynamic'))}>
      <Check style={{opacity:mode==='full_dynamic'?1:0}}/>Full Animation</button>
    <button aria-pressed={mode==='static_only'} onClick={run(()=>p.mode(d,'static_only'))}>
      <Check style={{opacity:mode==='static_only'?1:0}}/>Static Only (Anti-Flicker)</button>
    <label>Override effect
      <select value={ov?.color_override?'color':ov?.effect_override?.kind??''}
        onChange={e=>{const k=e.target.value;close();p.override(d,{color_override:null,effect_override:k?effects[k as keyof typeof effects]:null})}}>
        <option value="">Follow scene</option>
        {ov?.color_override&&<option value="color" disabled>Custom color</option>}
        {Object.entries(effectLabels).map(([k,title])=><option key={k} value={k}>{title}</option>)}
      </select>
    </label>
    <hr/>
    <button onClick={run(reset)}><RotateCcw/>Reset Position &amp; Scale</button>
    <button onClick={run(()=>p.resetDefaults(d))}><RotateCcw/>Reset device to defaults</button>
    <button onClick={run(()=>p.hide(d))}><EyeOff/>Hide Device</button>
  </div>
}

function connection(d:Channel){
  const bus:Record<string,string>={UsbHid:'USB',NvapiI2c:'NVIDIA graphics',SmbusPawnIo:'RGB memory',WindowsLampArray:'Windows Dynamic Lighting',Virtual:'Preview'};
  const header=d.hardware_label.replace(/^ARGB_V2_(\d+)$/i,'Addressable RGB header $1');
  return [header,bus[d.bus]??d.bus].filter(Boolean).join(' · ');
}

export function DeviceStudio({p,d,close,rename,children,error}:Actions&{rename:boolean;children:React.ReactNode;error:string}){
  const dialog=useRef<HTMLDialogElement>(null);
  const [pulse,setPulse]=useState(false);
  const [calibrating,setCalibrating]=useState(false);
  const timeout=useRef<number>();
  useLayoutEffect(()=>{
    const el=dialog.current!;
    el.showModal();
    if(rename)el.querySelector<HTMLInputElement>('input[type=text]')?.select();
    return ()=>{clearTimeout(timeout.current);el.close()};
  },[rename]);
  function dismiss(){
    (document.activeElement as HTMLElement|null)?.blur();
    p.spotlight();
    close();
  }
  function identify(){
    clearTimeout(timeout.current);
    if(calibrating||pulse){p.spotlight();setPulse(false);setCalibrating(false)}
    else{p.spotlight(d);setPulse(true)}
  }
  function calibrate(device:Channel,n:number){
    clearTimeout(timeout.current);
    p.calibrate(device,n);
    setPulse(false);setCalibrating(true);
    timeout.current=window.setTimeout(()=>{setCalibrating(false);p.spotlight()},1800);
  }
  return <dialog className="hi-dialog hi-studio" ref={dialog} aria-labelledby="studio-name"
      onCancel={e=>{e.preventDefault();dismiss()}}
      onClick={e=>{if(e.target===e.currentTarget)dismiss()}}>
    <div className="hi-studio-body">
      <header className="flex items-center justify-between gap-4">
        <div className="min-w-0"><span className="text-xs tracking-widest uppercase opacity-60">Device Studio</span>
          <h2 className="text-2xl font-display truncate" id="studio-name">{label(d)}</h2></div>
        <button className="hi-action" onClick={dismiss} aria-label="Close Device Studio"><X size={18}/> Close</button>
      </header>
      <div className="hi-studio-grid">
        <section>
          <div className="flex items-center gap-2 text-sm"><DeviceIcon device={d}/>{categories[d.category??'other'][0]} · {d.led_count} LEDs
            <span className="hi-badge ml-auto">{calibrating?'Calibration':pulse?'Identifying':(d.sync_mode??d.default_sync_mode)==='static_only'?'Static Only':'Live preview'}</span></div>
          <div className="hi-paint" onPointerDownCapture={()=>{if(pulse||calibrating)identify()}}>
            {children}
          </div>
          <p className="hi-note">{connection(d)}</p>
          {error&&<p role="alert" className="text-rose-600 text-sm">{error}</p>}
        </section>
        <aside><Fields p={{...p,identify,calibrate,spotlight:()=>{clearTimeout(timeout.current);setPulse(false);setCalibrating(false);p.spotlight()},resetDefaults:()=>{dismiss();p.resetDefaults(d)},hide:()=>{dismiss();p.hide(d)}}} d={d} identifying={pulse||calibrating}/></aside>
      </div>
    </div>
  </dialog>
}
