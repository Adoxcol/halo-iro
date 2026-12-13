import React,{useEffect,useRef,useState} from 'react';
import {ChevronDown,Layers3,Grid3X3,Maximize,Minus,Plus,RotateCcw,RotateCw,MoveDiagonal2,Save,Trash2,Palette} from 'lucide-react';
import {shape} from './hardware';
import {Inspector,effectLabels,keyOf,label,type Props as Panel} from './DevicePanel';
import {StripNode} from './Room';
import {onCanvas,updateLights,type RoomConfig} from '../room';
import {sample,type Globals} from '../effects';
import type {Effect} from '../settings';
import type {ChannelMapping as Channel, EffectKind} from '../types';
import {fromHex,toHex,type Point} from '../painting';
import type {Preview} from './LedPreview';

type Props={
  panel:Panel;room:RoomConfig;saveRoom:(r:RoomConfig)=>void;diagram:(d:Channel)=>React.ReactNode;
  frames:React.MutableRefObject<Preview>;enabled:boolean;globals:Globals;scene:Effect;
  selectEffect:(k:EffectKind)=>void;change:(e:Effect)=>void;adjust:(patch:Partial<Globals>)=>void;
  desktop:boolean;load:(n:string)=>Promise<void>;save:(n:string)=>Promise<boolean>;remove:()=>Promise<void>;
  reset:()=>void;studio:(d:Channel)=>void;menu:(key:string,x:number,y:number)=>void;
};
const tiles:EffectKind[]=['pastel_diffusion','rainbow_cycle','spectrum_wave','breathing_halo','solid_color','aurora_drift','warm_candle','ambient_screen','music'];
const clamp=(x:number,min=0,max=1)=>Math.max(min,Math.min(max,x));

function LightField({scene,globals,frames}:Pick<Props,'scene'|'globals'|'frames'>){
  const ref=useRef<HTMLCanvasElement>(null);
  useEffect(()=>{
    const el=ref.current!,ctx=el.getContext('2d',{alpha:false});
    if(!ctx)return;
    const w=el.width,h=el.height,img=ctx.createImageData(w,h);
    const unit={...globals,speed:1};
    let raf=0,last=-Infinity,previous:Preview|undefined;
    const draw=(now:number)=>{
      raf=requestAnimationFrame(draw);
      if(now-last<30)return;
      if((scene.kind==='solid_color'||scene.kind==='static_color')&&previous?.scale===frames.current.scale)return;
      previous=frames.current;last=now;
      const {offset,rate,scale,bands,grid}=frames.current;
      const t=now/1000*rate+offset;
      const gain=Math.sqrt(globals.brightness*scale);
      for(let y=0,j=0;y<h;y++)for(let x=0;x<w;x++){
        const c=sample(x/(w-1),y/(h-1),scene,t,unit,bands,grid);
        img.data[j++]=c.r*gain;img.data[j++]=c.g*gain;img.data[j++]=c.b*gain;img.data[j++]=255;
      }
      ctx.putImageData(img,0,0);
    };
    draw(performance.now());
    return ()=>cancelAnimationFrame(raf);
  },[scene,globals,frames]);
  return <canvas ref={ref} aria-hidden width={96} height={56}/>;
}

function Profiles({p}:{p:Props}){
  const {active_profile:active,profiles=[]}=p.panel.config??{};
  const [action,setAction]=useState<'new'|'delete'|null>(null);
  const [name,setName]=useState('');
  const pop=useRef<HTMLDetailsElement>(null);
  function close(){pop.current!.open=false;setAction(null);setName('')}
  useEffect(()=>{
    const outside=(e:PointerEvent)=>{if(!pop.current?.contains(e.target as Node))close()};
    document.addEventListener('pointerdown',outside);
    return ()=>document.removeEventListener('pointerdown',outside);
  },[]);
  async function save(n:string){
    if(await p.save(n)&&pop.current){close();await p.load(n)}
  }
  return <details className="profiles" ref={pop} onKeyDown={e=>{if(e.key==='Escape')close()}}>
    <summary className="hi-action"><Layers3 size={15}/><span>{active||'Profiles'}</span><ChevronDown size={14}/></summary>
    <div className="profile-pop">
      {profiles.map(s=><button key={s.name} aria-pressed={active===s.name} onClick={()=>{void p.load(s.name);close()}}>
        <i style={{background:toHex(s.primary_color)}}/>{s.name}</button>)}
      <button disabled={!p.desktop||p.panel.busy} onClick={()=>active?void save(active):setAction('new')}><Save/> Save current</button>
      <button disabled={!p.desktop} onClick={()=>setAction('new')}><Plus/>New profile</button>
      {active&&<button onClick={()=>setAction('delete')}><Trash2/>Delete profile</button>}
      {action==='new'&&<form onSubmit={e=>{e.preventDefault();void save(name.trim())}}>
        <input autoFocus placeholder="Profile name" aria-label="Profile name" maxLength={60} value={name} onChange={e=>setName(e.target.value)}/>
        <button disabled={!name.trim()||profiles.some(s=>s.name.toLowerCase()===name.trim().toLowerCase())||p.panel.busy}>Create</button>
      </form>}
      {action==='delete'&&<button onClick={()=>{void p.remove();close()}}>Confirm deletion of {active}</button>}
      {!p.desktop&&<small>Save profiles in the desktop app.</small>}
    </div>
  </details>;
}

// Keep the draft local while scrubbing, including during a pending IPC response.
function Parameter({name,value,min,max,step,commit}:{name:string;value:number;min:number;max:number;step:number;commit:(v:number)=>void}){
  const [draft,set]=useState<number>();
  const pending=useRef<number>();
  const last=useRef(0);
  const flush=()=>{if(pending.current!==undefined){commit(pending.current);pending.current=undefined;set(undefined)}};
  function slide(n:number){
    pending.current=n;set(n);
    if(performance.now()-last.current>100){commit(n);last.current=performance.now()}
  }
  return <label>{name}<input type="range" min={min} max={max} step={step} value={draft??value}
    onChange={e=>slide(e.target.valueAsNumber)}
    onPointerUp={flush} onPointerCancel={flush} onKeyUp={flush} onBlur={flush}/>
    <output>{+(draft??value).toFixed(2)}{name==='Angle'?'°':'×'}</output></label>
}

function Mixer({p}:{p:Props}){
  const {scene:s,globals:g,adjust,change}=p;
  return <div className="mixer">
    <label>Brightness<input type="range" value={g.brightness} min=".01" max="1" step=".01" onChange={e=>adjust({brightness:e.target.valueAsNumber})}/><output>{Math.round(g.brightness*100)}%</output></label>
    <label>Speed<input type="range" value={g.speed} min=".1" max="3" step=".05" onChange={e=>adjust({speed:e.target.valueAsNumber})}/><output>{+g.speed.toFixed(2)}×</output></label>
    {(['primary','secondary'] as const).map(k=><label key={k}>{k==='primary'?'Primary':'Secondary'}
      <input type="color" value={toHex(g[k])} onChange={e=>adjust({[k]:fromHex(e.target.value)})}/></label>)}
    {s.kind==='spectrum_wave'&&<>
      <Parameter name="Angle" min={-180} max={180} step={1} value={s.angle_deg} commit={angle_deg=>change({...s,angle_deg})}/>
      <Parameter name="Density" min={.25} max={4} step={.05} value={s.density??1} commit={density=>change({...s,density})}/>
      <label><input type="checkbox" checked={s.reverse??false} onChange={e=>change({...s,reverse:e.target.checked})}/>Reverse</label>
    </>}
    {s.kind==='breathing_halo'&&<label><input type="checkbox" checked={s.dual_color??false} onChange={e=>change({...s,dual_color:e.target.checked,primary:g.primary,secondary:g.secondary})}/>Alternate colors</label>}
    {s.kind==='music'&&<>
      <Parameter name="Sensitivity" min={.1} max={3} step={.05} value={s.sensitivity} commit={sensitivity=>change({...s,sensitivity})}/>
      <select aria-label="Mode" value={s.mode} onChange={e=>change({...s,mode:e.target.value as typeof s.mode})}><option value="spectrum">Spectrum</option><option value="bass_pulse">Bass Pulse</option></select>
      <select aria-label="Color style" value={s.color_style} onChange={e=>change({...s,color_style:e.target.value as typeof s.color_style})}><option value="rainbow">Rainbow</option><option value="primary_secondary">Primary / Secondary</option></select>
    </>}
  </div>;
}

type Gesture={kind:'pan'|'move'|'rotate'|'scale';id:number;start:Point;rect:DOMRect;origin:Point;device?:Channel;next?:Channel;center:Point;angle:number;distance:number};
const middle={x:.5,y:.5};
const distance=(a:Point,b:Point)=>Math.hypot(a.x-b.x,a.y-b.y);
const angle=(a:Point,b:Point)=>Math.atan2(a.y-b.y,a.x-b.x)*180/Math.PI;
const percent=(x:number)=>100*x+'%';

export function SpatialCanvas(p:Props){
  const {panel,room}=p;
  const strips=room.strips.filter(onCanvas);
  const [zoom,setZoom]=useState(1);
  const [focus,setFocus]=useState(middle);
  const [snap,setSnap]=useState(()=>localStorage.getItem('halo.snap')==='true');
  const [opacity,setOpacity]=useState(()=>clamp(Number(localStorage.getItem('halo.field')??.62)));
  const [draft,setDraft]=useState<Channel>();
  const [hover,setHover]=useState<string>();
  const [guides,setGuides]=useState<Partial<Point>>({});
  const gesture=useRef<Gesture>();
  const world=useRef<HTMLDivElement>(null);
  const view=useRef<HTMLDivElement>(null);
  const savedOpacity=useRef(opacity||.62);
  useEffect(()=>{localStorage.setItem('halo.field',String(opacity));if(opacity)savedOpacity.current=opacity},[opacity]);
  useEffect(()=>{localStorage.setItem('halo.snap',String(snap))},[snap]);
  function fit(){
    const v=view.current!.getBoundingClientRect(),w=world.current!.getBoundingClientRect();
    const items=[...world.current!.querySelectorAll('.fixture,.room-marker')].map(el=>el.getBoundingClientRect());
    if(!items.length){setFocus(middle);setZoom(1);return}
    const l=Math.min(...items.map(r=>r.left)),r=Math.max(...items.map(r=>r.right));
    const t=Math.min(...items.map(r=>r.top)),b=Math.max(...items.map(r=>r.bottom));
    setFocus({x:((l+r)/2-w.left)/w.width,y:((t+b)/2-w.top)/w.height});
    setZoom(clamp(Math.min((v.width-96)/(r-l),(v.height-148)/(b-t))*zoom,.25,2.5));
  }
  function start(e:React.PointerEvent<HTMLDivElement>){
    if(e.button!==0||!e.isPrimary)return;
    const target=e.target as HTMLElement;
    if(target.closest('.room-marker'))return;
    const el=target.closest<HTMLElement>('.fixture');
    const device=panel.devices.find(d=>keyOf(d)===el?.dataset.key);
    if(device)panel.select(device);
    const kind=target.closest('[data-rotate]')?'rotate':target.closest('[data-scale]')?'scale':device?'move':'pan';
    const rect=world.current!.getBoundingClientRect();
    const r=el?.getBoundingClientRect()??rect;
    const center={x:r.left+r.width/2,y:r.top+r.height/2};
    const pt={x:e.clientX,y:e.clientY};
    gesture.current={kind,id:e.pointerId,start:pt,rect,origin:focus,device,center,angle:angle(pt,center),distance:Math.max(1,distance(pt,center))};
    (target.closest('button')??el??e.currentTarget).setPointerCapture(e.pointerId);
  }
  function move(e:React.PointerEvent){
    const g=gesture.current;
    if(!g||g.id!==e.pointerId)return;
    const pt={x:e.clientX,y:e.clientY};
    if(distance(pt,g.start)<3&&!g.next)return;
    const dx=(pt.x-g.start.x)/g.rect.width,dy=(pt.y-g.start.y)/g.rect.height;
    const d=g.device;
    if(!d){setFocus({x:clamp(g.origin.x-dx),y:clamp(g.origin.y-dy)});return}
    if(g.kind==='rotate'){
      const value=(d.rotation_deg??0)+angle(pt,g.center)-g.angle;
      const step=e.shiftKey||snap?15:1;
      g.next={...d,rotation_deg:((Math.round(value/step)*step+900)%360)-180};
    }else if(g.kind==='scale'){
      g.next={...d,scale:clamp(Math.round((d.scale??1)*distance(pt,g.center)/g.distance*100)/100,.3,3)};
    }else{
      const lines:Partial<Point>={};
      const anchors=[middle,...panel.devices.filter(v=>keyOf(v)!==keyOf(d)).map(v=>v.position),...strips.map(v=>v.position)];
      function align(axis:keyof Point,n:number){
        const pos=clamp(snap?Math.round(n*20)/20:n);
        const a=anchors.find(v=>Math.abs(v[axis]-pos)*(axis==='x'?g!.rect.width:g!.rect.height)<5);
        if(snap||a)lines[axis]=snap?pos:a![axis];
        return lines[axis]??pos;
      }
      g.next={...d,position:{x:align('x',d.position.x+dx),y:align('y',d.position.y+dy)}};
      setGuides(lines);
    }
    setDraft(g.next);
  }
  function finish(e:React.PointerEvent){
    const g=gesture.current;
    if(g?.id!==e.pointerId)return;
    gesture.current=undefined;setDraft(undefined);setGuides({});
    if(g.next&&e.type==='pointerup')panel.save(g.next);
  }
  const selected=panel.selected;
  const named=draft??panel.devices.find(d=>keyOf(d)===hover)??selected;
  const x=named?.position.x??0,y=named?.position.y??0;
  const screenX=.5+(x-focus.x)*zoom,screenY=.5+(y-focus.y)*zoom;
  const extent=named?({keyboard:.28/2.48,ram:.037/.245,fan:.14,gpu:.22/3.7,strip:.22/7}[shape(named)]):0;
  const cos=Math.abs(Math.cos((named?.rotation_deg??0)*Math.PI/180));
  const sin=Math.abs(Math.sin((named?.rotation_deg??0)*Math.PI/180));
  const width=named?({keyboard:.28,ram:.037,fan:.14,gpu:.22,strip:.22}[shape(named)]):0;
  const shift=(cos*extent+sin*width)*(named?.scale??1)*zoom*50;
  const above=screenY>.68;
  return <section className="spatial frosted-panel">
    <header><div><h2>2D Spatial Canvas</h2>
      <small>{panel.devices.some(d=>d.device_id.startsWith('virtual::'))?'Virtual preview · ':''}Drag to position · Double-click to paint · Right-click for actions</small></div>
      <Profiles p={p}/>
    </header>
    <div className="tile-rail">
      {tiles.map(k=><button key={k} aria-pressed={p.scene.kind===k||(k==='solid_color'&&p.scene.kind==='static_color')} onClick={()=>p.selectEffect(k)}>
        <i className={k} style={k==='solid_color'?{background:toHex(p.globals.primary)}:undefined}/>{effectLabels[k]}</button>)}
    </div>
    <Mixer p={p}/>
    <div className="spatial-layout">
      <div className="viewport" ref={view}>
        <div className="world" ref={world}
          style={{transform:'translate('+percent(.5-focus.x*zoom)+','+percent(.5-focus.y*zoom)+') scale('+zoom+')'}}
          onPointerDown={start} onPointerMove={move} onPointerUp={finish} onPointerCancel={finish} onLostPointerCapture={finish}>
          {p.enabled&&opacity>0&&<div className="field" style={{opacity}}><LightField scene={p.scene} globals={p.globals} frames={p.frames}/></div>}
          <div className="grid-dots"/>
          {guides.x!==undefined&&<i className="guide vertical" style={{left:percent(guides.x)}}/>}
          {guides.y!==undefined&&<i className="guide horizontal" style={{top:percent(guides.y)}}/>}
          {strips.map(s=><StripNode key={s.address} s={s} save={position=>p.saveRoom(updateLights(room,[s.address],{position}))}/>)}
          {panel.devices.map(original=>{
            const key=keyOf(original);
            const d=draft&&keyOf(draft)===key?draft:original;
            const active=selected&&keyOf(selected)===key;
            const rotation=d.rotation_deg??0;
            return <div key={key} data-key={key} className={'fixture '+shape(d)+(active?' selected':'')}
              style={{left:percent(d.position.x),top:percent(d.position.y),'--size':d.scale??1,transform:'translate(-50%,-50%) rotate('+rotation+'deg)'} as React.CSSProperties}
              onPointerEnter={()=>setHover(key)} onPointerLeave={()=>setHover(undefined)}
              onContextMenu={e=>{e.preventDefault();panel.select(d);p.menu(key,e.clientX,e.clientY)}}>
              <button className="fixture-body" title={label(d)} aria-label={label(d)} aria-pressed={!!active}
                onClick={()=>panel.select(d)} onDoubleClick={()=>p.studio(d)}
                onKeyDown={e=>{if(e.key==='Enter')p.studio(d)}}>
                {p.diagram(d)}
              </button>
              {active&&<>
                <button onKeyDown={e=>{
                  if(['ArrowLeft','ArrowRight'].includes(e.key)){e.preventDefault();panel.save({...d,rotation_deg:clamp(rotation+(e.key==='ArrowLeft'?-15:15),-180,180)})}
                }} className="handle spin" data-rotate aria-label="Rotate" title="Rotate · Shift for 15° steps"><RotateCw/></button>
                <button onKeyDown={e=>{
                  if(['ArrowLeft','ArrowRight'].includes(e.key)){e.preventDefault();panel.save({...d,scale:clamp((d.scale??1)+(e.key==='ArrowLeft'?-.1:.1),.3,3)})}
                }} className="handle size" data-scale aria-label="Resize" title="Resize"><MoveDiagonal2/></button>
              </>}
            </div>
          })}
        </div>
        {named&&screenX>=0&&screenX<=1&&screenY>=0&&screenY<=1&&
          <span className="fixture-name" style={{left:'clamp(min(116px,50%),'+percent(screenX)+',max(50%,100% - 116px))',
            top:'clamp(60px,calc('+percent(screenY)+(above?' - ':' + ')+shift+'cqw '+(above?'- 36px':'+ 13px')+'),100% - 90px)',
            transform:above?'translate(-50%,-100%)':'translateX(-50%)'}}>{label(named)}</span>}
        {!panel.devices.length&&!strips.length&&<p className="empty-world">Restore a device or open Guided Device Setup in Settings.</p>}
        <div className="float-bar top">
          <button title="Zoom out" aria-label="Zoom out" onClick={()=>setZoom(clamp(zoom-.15,.25,3))}><Minus/></button>
          <button title="Actual size" onClick={()=>{setZoom(1);setFocus(middle)}}>{Math.round(zoom*100)}%</button>
          <button title="Zoom in" aria-label="Zoom in" onClick={()=>setZoom(clamp(zoom+.15,.25,3))}><Plus/></button>
          <button onClick={fit} title="Fit all"><Maximize/>Fit all</button>
          <button aria-pressed={snap} onClick={()=>setSnap(!snap)} title="Snap to grid"><Grid3X3/>Snap</button>
          <button onClick={()=>{setZoom(1);setFocus(middle);p.reset()}} title="Reset layout"><RotateCcw/>Reset layout</button>
        </div>
        <div className="float-bar bottom">
          <button title="Toggle backdrop" aria-pressed={opacity>0} onClick={()=>setOpacity(opacity?0:savedOpacity.current)}><Layers3/>Backdrop</button>
          <input type="range" aria-label="Backdrop opacity" min={0} max={1} step={.01} value={opacity} onChange={e=>setOpacity(e.target.valueAsNumber)}/>
          <output>{Math.round(opacity*100)}%</output>
        </div>
        {selected&&<button className="open-studio float-bar" onClick={()=>p.studio(selected)}><Palette/>Device Studio</button>}
      </div>
      <Inspector {...panel}/>
    </div>
  </section>;
}
