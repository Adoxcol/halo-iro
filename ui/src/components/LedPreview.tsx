import React,{memo,useLayoutEffect,useMemo,useRef,useState} from 'react';
import {Pipette,PaintBucket,Undo2,Eraser} from 'lucide-react';
import {sample,scale,type Globals} from '../effects';
import {black,fromHex,gradient,strokeHits,toHex,type Point} from '../painting';
import type {Color,Effect,HaloConfig} from '../settings';
import type {ChannelMapping} from '../types';
import {keyOf} from './DevicePanel';

export type Preview={offset:number;rate:number;scale:number;colors:Record<string,Color[]>};
type Props={dev:ChannelMapping;scene:Effect;globals:Globals;enabled:boolean;large:boolean;
  frames:React.MutableRefObject<Preview>;override?:NonNullable<HaloConfig['device_overrides']>[string];
  paint?:(colors:Color[])=>void};
const swatches=['#fff5df','#ff8193','#ffb675','#f4df68','#67deb3','#63cdff','#8798ff','#bf8cff','#ff90cb','#000000'];

function layout(dev:ChannelMapping,large:boolean){
  const world=generateLedPositions(dev);
  const local=generateLedPositions({...dev,rotation_deg:0,scale:1,position:{x:.5,y:.5}});
  const keyboard=dev.category==='keyboard'||dev.template==='keyboard';
  const ram=dev.category==='ram'||dev.template==='ram_stick';
  const fan=['case_fans','aio_cooler'].includes(dev.category??'')||['mirrored_fan_hub','case_fan','aio_pump'].includes(dev.template);
  const count=large?world.length:Math.min(world.length,keyboard?96:fan?24:26);
  const xs=local.map(p=>p.x),ys=local.map(p=>p.y);
  const left=Math.min(...xs),top=Math.min(...ys),w=Math.max(...xs)-left,h=Math.max(...ys)-top;
  const angle=(dev.rotation_deg??0)*Math.PI/180;
  const dots=Array.from({length:count},(_,i)=>{
    const index=Math.floor(i*world.length/count);
    const pt=local[index];
    const mapped=keyboard||dev.physical_positions?.length===dev.led_count;
    const theta=2*Math.PI*i/count+angle;
    const f=count===1?0:i/(count-1)-.5;
    const x=mapped?(w ? 0.06+(pt.x-left)*.88/w:.5):fan ? 0.5+Math.cos(theta)*.21:.5+f*(ram?-.42*Math.sin(angle):.86*Math.cos(angle));
    const y=mapped?(h ? 0.12+(pt.y-top)*.76/h:.5):fan ? 0.5+Math.sin(theta)*.39:.5+f*.8*(ram?Math.cos(angle):Math.sin(angle));
    return {x,y,index,pt:world[index]};
  });
  return {dots,keyboard,fan,ram};
}

function fromOutput(c:Color, intensity:number):Color {
  const channel=(v:number)=>Math.min(255,Math.round(v/intensity));
  return {r:channel(c.r),g:channel(c.g),b:channel(c.b)};
}

export const LedPreview=memo(function LedPreview({dev,scene,globals,enabled,large,frames,override,paint}:Props){
  const canvas=useRef<HTMLCanvasElement>(null);
  const {dots,keyboard,fan,ram}=useMemo(()=>layout(dev,large),[dev,large]);
  const key=keyOf(dev);
  const fixed=(dev.sync_mode??dev.default_sync_mode)==='static_only';
  const spec=override?.effect_override??scene;
  const custom=spec.kind==='custom_leds'&&!override?.color_override;
  const [brush,setBrush]=useState('#bf8cff');
  const [end,setEnd]=useState('#67deb3');
  const [pick,setPick]=useState(false);
  const [undoCount,setUndoCount]=useState(0);
  const history=useRef<Color[][]>([]);
  const raw=useRef<Color[]>([]);
  const stroke=useRef<{id:number;last:Point;colors:Color[];dirty:boolean;sent:number}|null>(null);
  const hit=useRef({points:[] as Point[],radius:10});
  const redraw=useRef<()=>void>(()=>{});
  const cursor=useRef(-1);
  const caption=useRef<HTMLOutputElement>(null);
  const count=dots.length;

  useLayoutEffect(()=>{
    history.current=[];setUndoCount(0);
    stroke.current=null;cursor.current=-1;
  },[key,count]);
  useLayoutEffect(()=>{
    const el=canvas.current!;
    const ctx=el.getContext('2d');
    if(!ctx)return;
    let raf=0,visible=true,width=0,height=0,size=0;
    let last:Preview|undefined;
    const moving=enabled&&!fixed&&!override?.color_override&&!['solid_color','static_color','custom_leds'].includes(spec.kind);
    const unit={...globals,speed:1};
    const draw=(now:number,force=false)=>{
      if(!width||!height)return;
      const live=frames.current;
      const sent=live.colors[key];
      const draft=stroke.current?.colors;
      if(!force&&last===live&&(!moving||sent||draft))return;
      last=live;
      const t=now/1000*live.rate+live.offset;
      const intensity=globals.brightness*(override?.brightness_override??1)*live.scale;
      ctx.clearRect(0,0,width,height);
      const breath=spec.kind==='breathing_halo'?sample(0,0,spec,t,unit):null;
      const half=size/2,dy=keyboard?half*.8:half;
      for(let i=0;i<count;i++){
        const {index,pt}=dots[i],{x,y}=hit.current.points[i];
        const color=draft?.[index]??override?.color_override??(spec.kind==='custom_leds'
          ?spec.per_led_colors[index]??black
          :fixed&&spec.kind!=='static_color'?globals.primary:breath??sample(pt.x,pt.y,spec,t,unit));
        const c=(!draft&&!custom&&sent?.[index])||scale(color,intensity);
        // Keep brush colors unscaled so repeated edits never compound brightness.
        if(large)raw.current[i]=!draft&&!fixed&&spec.kind==='ambient_screen'&&sent?.[index]&&intensity>0
          ?fromOutput(sent[index],intensity):scale(color,1);
        const fill=enabled?'rgb('+c.r+','+c.g+','+c.b+')':'#282737';
        ctx.fillStyle=fill;
        if(large&&count<100){ctx.shadowBlur=10;ctx.shadowColor=fill}
        ctx.beginPath();
        ctx.roundRect(x-half,y-dy,size,dy*2,keyboard?size*.2:size*.45);
        ctx.fill();
        ctx.shadowBlur=0;
        if(large){
          ctx.lineWidth=cursor.current===i?2:1;
          ctx.strokeStyle=cursor.current===i?'#fff':'#ffffff38';
          ctx.stroke();
        }
      }
    };
    const resize=()=>{
      width=el.clientWidth;height=el.clientHeight;
      const ratio=Math.min(2,window.devicePixelRatio||1);
      el.width=Math.round(width*ratio);el.height=Math.round(height*ratio);
      ctx.setTransform(ratio,0,0,ratio,0,0);
      const spacing=keyboard?Math.min(width/18,height/8):fan?Math.min(width*.4,height*.76)*Math.PI/count:
        ram?height*.8/count:Math.hypot(width*.86*Math.cos((dev.rotation_deg??0)*Math.PI/180),height*.8*Math.sin((dev.rotation_deg??0)*Math.PI/180))/count;
      size=large?Math.max(3,Math.min(32,spacing*.83)):keyboard?4:5;
      hit.current={points:dots.map(p=>({x:p.x*width,y:p.y*height})),radius:Math.max(2,Math.min(spacing*.49,size*.65+4))};
      draw(performance.now(),true);
    };
    const loop=(now:number)=>{if(visible){draw(now);raf=requestAnimationFrame(loop)}};
    const observer=new ResizeObserver(resize);
    const visibility=new IntersectionObserver(([entry])=>{
      visible=entry.isIntersecting;
      cancelAnimationFrame(raf);
      if(visible){draw(performance.now(),true);raf=requestAnimationFrame(loop)}
    });
    redraw.current=()=>draw(performance.now(),true);
    resize();observer.observe(el);visibility.observe(el);
    return ()=>{observer.disconnect();visibility.disconnect();cancelAnimationFrame(raf)};
  },[dots,count,keyboard,fan,ram,dev,large,enabled,frames,globals,override,spec,key,fixed,custom]);

  function remember(){
    history.current=[...history.current.slice(-39),raw.current.slice(0,count)];
    setUndoCount(history.current.length);
  }
  function fill(colors:Color[]){remember();setPick(false);paint?.(colors)}
  function undo(){
    const colors=history.current.pop();
    if(colors)paint?.(colors);
    setUndoCount(history.current.length);
  }
  function pos(e:React.PointerEvent<HTMLCanvasElement>){
    const rect=e.currentTarget.getBoundingClientRect();
    return {x:e.clientX-rect.left,y:e.clientY-rect.top};
  }
  function highlight(i:number){
    if(cursor.current===i)return;
    cursor.current=i;
    if(caption.current)caption.current.textContent=i<0?'':('LED '+(i+1)+' / '+count);
    redraw.current();
  }
  function mark(pt:Point){
    const s=stroke.current;
    if(!s)return;
    const indices=strokeHits(hit.current.points,s.last,pt,hit.current.radius);
    s.last=pt;
    if(!indices.length)return;
    if(!s.dirty)remember();
    s.dirty=true;
    const c=fromHex(brush);
    for(const i of indices)s.colors[i]=c;
    redraw.current();
    // Keep the last stroke local on profile-backed WebHID peripherals.
    if(!dev.is_webhid_peripheral&&performance.now()-s.sent>=85){
      s.sent=performance.now();paint?.(s.colors.slice());
    }
  }
  function finish(e:React.PointerEvent<HTMLCanvasElement>){
    const s=stroke.current;
    if(!s||s.id!==e.pointerId)return;
    stroke.current=null;
    if(s.dirty)paint?.(s.colors);
  }
  const surface=<canvas ref={canvas} className={'hi-diagram'+(large?' hi-large':'')}
    aria-label={large?'Paint LEDs. Use arrow keys to select, then Space to paint.':'Live LED preview'}
    tabIndex={large?0:undefined}
    onKeyDown={!large?undefined:e=>{
      if(e.ctrlKey&&e.key==='z'){e.preventDefault();undo();return}
      if(['ArrowLeft','ArrowRight','ArrowUp','ArrowDown'].includes(e.key)){
        e.preventDefault();
        highlight(cursor.current<0?0:(cursor.current+count+(['ArrowLeft','ArrowUp'].includes(e.key)?-1:1))%count);
      }else if(e.key===' '||e.key==='Enter'){
        e.preventDefault();const i=Math.max(0,cursor.current);highlight(i);
        if(pick){setBrush(toHex(raw.current[i]));setPick(false)}
        else{const colors=raw.current.slice(0,count);colors[i]=fromHex(brush);fill(colors)}
      }
    }}
    onPointerDown={!large?undefined:e=>{
      if(!e.isPrimary||e.button!==0)return;
      const pt=pos(e);
      const [i]=strokeHits(hit.current.points,pt,pt,hit.current.radius);
      if(pick){if(i!==undefined){setBrush(toHex(raw.current[i]));setPick(false)}return}
      e.currentTarget.setPointerCapture(e.pointerId);
      stroke.current={id:e.pointerId,last:pt,colors:raw.current.slice(0,count),dirty:false,sent:performance.now()};
      mark(pt);
    }}
    onPointerMove={!large?undefined:e=>{
      const pt=pos(e);
      if(stroke.current?.id===e.pointerId)mark(pt);
      highlight(strokeHits(hit.current.points,pt,pt,hit.current.radius)[0]??-1);
    }}
    onPointerLeave={!large?undefined:()=>highlight(-1)}
    onPointerUp={finish} onLostPointerCapture={finish} onPointerCancel={finish}/>;
  if(!large)return surface;
  return <>
    <div className="hi-paint-heading">
      <strong>{pick?'Pick a color':custom?'Custom LEDs':'Paint LEDs'}</strong>
      <output ref={caption} className="font-mono" aria-live="polite"/>
    </div>
    {surface}
    <div className="hi-paint-tools">
      <div className="hi-paint-row">
        <label>Brush <input type="color" aria-label="Brush color" value={brush} onChange={e=>{setPick(false);setBrush(e.target.value)}}/></label>
        {swatches.map(hex=><button key={hex} className="hi-swatch" style={{background:hex}} title={hex} aria-label={'Use '+hex}
          aria-pressed={brush===hex} onClick={()=>{setPick(false);setBrush(hex)}}/>)}
      </div>
      <div className="hi-paint-row">
        <button className="hi-action" aria-pressed={pick} onClick={()=>setPick(!pick)}><Pipette/>Eyedropper</button>
        <button className="hi-action" onClick={()=>fill(Array(count).fill(fromHex(brush)))}><PaintBucket/>Paint All</button>
        <div className="hi-gradient">
          <input type="color" value={end} title="Gradient end color" aria-label="Gradient end color" onChange={e=>setEnd(e.target.value)}/>
          <button className="hi-action" title="Fill from the brush color to the end color in LED order"
            onClick={()=>fill(gradient(fromHex(brush),fromHex(end),count))}>
            <span style={{background:'linear-gradient(90deg,'+brush+','+end+')'}}/> Gradient Fill
          </button>
        </div>
        <button className="hi-action" disabled={!undoCount} onClick={undo}><Undo2/>Undo</button>
        <button className="hi-action" onClick={()=>fill(Array(count).fill(black))}><Eraser/>Clear</button>
      </div>
      <p className="hi-note">{pick?'Choose an LED to sample its color.':'Click or drag to paint. '+(dev.is_webhid_peripheral?'This device updates when you release the brush.':'Changes apply automatically.')}</p>
    </div>
  </>;
});

const clamp01=(v:number)=>Math.min(1,Math.max(0,v));
function generateLedPositions(dev: ChannelMapping): { x: number; y: number }[] {
  const count = Math.max(1, dev.led_count);
  const radius = 0.08 * Math.min(3, Math.max(0.3, dev.scale ?? 1));
  const angle = ((dev.rotation_deg ?? 0) * Math.PI) / 180;
  const cos = Math.cos(angle);
  const sin = Math.sin(angle);
  const place = (fx: number, fy: number) => ({
    x: clamp01(dev.position.x + fx * cos - fy * sin),
    y: clamp01(dev.position.y + fx * sin + fy * cos),
  });
  if(dev.physical_positions?.length===count)return dev.physical_positions.map(p=>place(p.x*radius*3.2,p.y*radius*3.2));
  const t = dev.template;
  if (t === 'case_fan' || t === 'mirrored_fan_hub' || t === 'aio_pump') {
    return Array.from({ length: count }, (_, i) => {
      const theta = angle + (i / count) * Math.PI * 2;
      return { x: clamp01(dev.position.x + radius * Math.cos(theta)), y: clamp01(dev.position.y + radius * Math.sin(theta)) };
    });
  }
  if (t === 'ram_stick') {
    return Array.from({ length: count }, (_, i) => {
      const frac = count === 1 ? 0.5 : i / (count - 1);
      const dy = (frac - 0.5) * radius * 2.4;
      return { x: clamp01(dev.position.x - dy * sin), y: clamp01(dev.position.y + dy * cos) };
    });
  }
  const grid = (cols: number, rows: number, spreadX: number, spreadY: number) =>
    Array.from({ length: count }, (_, i) => {
      const col = i % cols;
      const row = Math.floor(i / cols);
      const fx = (cols === 1 ? 0 : col / (cols - 1) - 0.5) * radius * spreadX;
      const fy = (rows === 1 ? 0 : row / (rows - 1) - 0.5) * radius * spreadY;
      return place(fx, fy);
    });
  if (t === 'keyboard') {
    if (count === 82 && (dev.device_id === 'virtual::keyboard' || dev.device_id.includes('drunkdeer-a75'))) {
      // ANSI centers in key widths, matching the six sparse Antler rows.
      const run = (n: number, x: number) => Array.from({length: n}, (_, i) => x + i);
      const rows = [
        [0, ...run(4, 1.25), ...run(4, 5.5), ...run(4, 9.75), 14],
        [...run(13, 0), 13.5, 15.25],
        [0.25, ...run(12, 1.5), 13.75, 15.25],
        [0.375, ...run(11, 1.75), 13.375, 15.25],
        [0.625, ...run(10, 2.25), 12.625, 14.25, 15.25],
        [0.125, 1.375, 2.625, 6.375, 10, 11, 12, 13.25, 14.25, 15.25],
      ];
      return rows.flatMap((row, i) => row.map(x => {
        const arrow = (i === 4 && x === 14.25) || (i === 5 && x >= 13.25);
        const y = i === 0 ? 0 : i + (arrow ? 0.5 : 0.25);
        return place((x / 15.25 - 0.5) * radius * 3.2, (y / 5.5 - 0.5) * radius * 1.4);
      }));
    }
    const cols = Math.max(1, Math.ceil(Math.sqrt(count) * 2.2));
    const rows = Math.max(1, Math.ceil(count / cols));
    return grid(cols, rows, 3.2, 1.4);
  }
  return Array.from({ length: count }, (_, i) => {
    const frac = count === 1 ? 0.5 : i / (count - 1);
    const dx = (frac - 0.5) * radius * 2.6;
    return { x: clamp01(dev.position.x + dx * cos), y: clamp01(dev.position.y + dx * sin) };
  });
}
