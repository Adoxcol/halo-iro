import React,{useEffect,useRef,useState} from 'react'
import {ArrowUpRight,Bluetooth,ChevronDown,Check,Info,Layers,Monitor,Palette,Pin,Plus,Power,Settings2,SlidersHorizontal,Sparkles,Sun} from 'lucide-react'
import {DeviceIcon,effectLabels,keyOf,label, type Props as Panel} from './DevicePanel'
import {effects,type SceneProfile} from '../settings'
import {hex,rgb,updateLights,visibleLights,type RoomConfig,type Strip} from '../room'
import type {ChannelMapping,EffectKind} from '../types'
import type {BluetoothState} from './useBluetooth'
import './dashboard.css'

export type Page='home'|'canvas'|'bluetooth'|'hardware'|'about'
type Props={
  panel:Panel;diagram:(d:ChannelMapping)=>React.ReactNode;studio:(d:ChannelMapping)=>void
  room:RoomConfig;saveRoom:(room:RoomConfig,drag?:boolean)=>void;bluetooth:BluetoothState
  desktop:boolean;dark:boolean;theme:()=>void;on:boolean;toggle:()=>void
  brightness:number;dim:(v:number)=>void;effect:EffectKind;change:(kind:EffectKind)=>void
  startup:boolean;setStartup:(enabled:boolean)=>void;handoff:(enabled:boolean)=>void
  go:(page:Page)=>void;load:(name:string)=>void;quick:(preset:SceneProfile)=>void
  save:(name:string)=>Promise<boolean>
}

function useSavedList(key:string,initial:string[]){
  const [list,set]=useState<string[]>(()=>{
    try{
      const data:unknown=JSON.parse(localStorage.getItem(key)??'null')
      if(Array.isArray(data)&&data.every(v=>typeof v==='string'))return data
    }catch{}
    return initial
  })
  function toggle(id:string){
    const next=list.includes(id)?list.filter(v=>v!==id):[...list,id]
    set(next)
    try{localStorage.setItem(key,JSON.stringify(next))}catch{}
  }
  return [list,toggle] as const
}

function preset(name:string,kind:EffectKind,primary:string,secondary:string,brightness:number,speed=1):SceneProfile{
  return {name,effect:effects[kind],primary_color:rgb(primary),secondary_color:rgb(secondary),brightness,speed}
}
const catalog=[
  preset('Pastel Daylight','pastel_diffusion','#e0bfe8','#a3e0fc',.9,.65),
  preset('Warm Desk','solid_color','#ffb374','#ffe3bd',.72),
  preset('Spectrum Wave','spectrum_wave','#62e1e1','#db78fe',.9),
  preset('Night Dim','solid_color','#ff8f50','#633b76',.08),
  preset('RGB','rainbow_cycle','#ff5782','#54eddf',.9),
  preset('Music','music','#8f86ff','#53efce',.85),
  preset('Reading','solid_color','#ffdcaa','#fff6cf',.85),
  preset('Northern Lights','aurora_drift','#67d3c1','#907cdf',.8,.75),
  preset('Candlelight','warm_candle','#ff9054','#ffd690',.48),
  preset('Screen Glow','ambient_screen','#869cff','#f298cc',.72),
]
const defaults=catalog.slice(0,6).map(p=>p.name)

function Presets({p}:{p:Props}){
  const [pins,toggle]=useSavedList('halo.home.presets',defaults)
  const [name,setName]=useState('')
  const picker=useRef<HTMLDialogElement>(null)
  const profiles=p.panel.config?.profiles??[]
  function tile(profile:SceneProfile,saved:boolean){
    const {name,primary_color:a,secondary_color:b}=profile
    const active=saved&&p.panel.config?.active_profile===name
    return <button key={(saved?'profile:':'quick:')+name} className="preset-tile" aria-pressed={active}
      title={(saved?'Profile · ':'Preset · ')+name} onClick={()=>saved?p.load(name):p.quick(profile)}>
      <span className={"palette "+profile.effect.kind} style={{background:'linear-gradient(120deg,'+hex(a)+','+hex(b)+')'}}/>
      <span className="truncate">{name}</span>{active&&<Check size={14}/>}
    </button>
  }
  return <>
    <div className="tile-grid">
      {catalog.filter(q=>pins.includes(q.name)).map(q=>tile(q,false))}
      <button className="preset-tile dashed" onClick={()=>picker.current?.showModal()}><Plus size={15}/>Add / Pin Preset</button>
    </div>
    {profiles.length>0&&<><p className="dash-subtitle">Saved profiles</p>
      <div className="tile-grid">{profiles.map(q=>tile(q,true))}</div></>}
    <dialog className="hi-dialog preset-dialog" ref={picker} aria-labelledby="preset-title">
      <h3 id="preset-title" className="text-xl font-display">Add / Pin Preset</h3>
      <p className="hi-note my-3">Choose which presets appear on Home.</p>
      <div className="tile-grid">{catalog.map(q=><button key={q.name} className="preset-tile" aria-pressed={pins.includes(q.name)} onClick={()=>toggle(q.name)}>
        <Pin size={15} fill={pins.includes(q.name)?'currentColor':'none'}/>{q.name}</button>)}</div>
      {p.desktop&&<form className="save-scene" onSubmit={async e=>{
          e.preventDefault()
          if(await p.save(name.trim())){setName('');picker.current?.close()}
        }}>
        <label htmlFor="save-home">Save current effect, colors, brightness and speed</label>
        <div className="flex gap-2"><input id="save-home" className="flex-1 min-w-0" required placeholder="Profile name" maxLength={60}
          value={name} onChange={e=>setName(e.target.value)}/>
          <button className="hi-action" disabled={!name.trim()||p.panel.busy}>{profiles.some(q=>q.name.toLowerCase()===name.trim().toLowerCase())?'Replace profile':'Save profile'}</button></div>
      </form>}
      <button className="hi-action hi-primary ml-auto mt-5" onClick={()=>picker.current?.close()}>Done</button>
    </dialog>
  </>
}

function DeviceCard({p,d}:{p:Props;d:ChannelMapping}){
  const fixed=(d.sync_mode??d.default_sync_mode)==='static_only'
  const level=p.panel.config?.device_overrides?.[keyOf(d)]?.brightness_override??1
  const [value,setValue]=useState(level)
  useEffect(()=>setValue(level),[level])
  function commit(){if(level!==value)p.panel.override(d,{brightness_override:value})}
  return <div className="dash-device">
    <button className="device-open" onClick={()=>p.studio(d)} title={'Open '+label(d)+' in Device Studio'}>
      <span className="flex items-center gap-2"><DeviceIcon device={d}/><strong className="truncate">{label(d)}</strong><ArrowUpRight size={14} className="ml-auto shrink-0"/></span>
      {p.diagram(d)}
    </button>
    <div className="device-adjust">
      <button className="sync-chip" title="Switch sync mode" onClick={()=>p.panel.mode(d,fixed?'full_dynamic':'static_only')}>{fixed?'Static Only':'Live sync'}</button>
      <input aria-label={label(d)+' brightness'} type="range" min={0} max={1} step={.01} value={value}
        onChange={e=>setValue(+e.target.value)} onPointerUp={commit} onKeyUp={commit} onBlur={commit} onPointerCancel={commit}/>
      <output>{Math.round(value*100)}%</output>
    </div>
  </div>
}

function BluetoothCards({p}:{p:Props}){
  const {room,bluetooth,saveRoom}=p
  const links=bluetooth.status.links
  const visible=visibleLights(room,links)
  const online=(s:Strip)=>s.connect&&links[s.address]==='Connected'
  function open(id:string){bluetooth.select(id);p.go('bluetooth')}
  function item(id:string,title:string,lights:Strip[],group=false){
    const s=lights[0]
    if(!s)return null
    const connected=lights.filter(online).length
    const powered=lights.every(l=>l.power)
    const change=(patch:Partial<Strip>,drag=false)=>saveRoom(updateLights(room,lights.map(l=>l.address),patch),drag)
    const status=group?connected+' of '+lights.length+' connected':s.connect?links[s.address]??'Connecting':'Disconnected'
    const Icon=group?Layers:Bluetooth
    return <div key={id} className="home-light">
      <button className="light-label" onClick={()=>open(id)}><Icon size={16}/><span className="min-w-0">
        <strong className="block truncate">{title}</strong><small data-online={connected>0}>{status}</small></span>
        {!group&&s.pinned&&<Pin size={13}/>}</button>
      {lights.some(l=>!l.connect)&&<button className="hi-action" onClick={()=>change({connect:true})}>Connect</button>}
      {s.protocol==='auto'&&!group?<button className="hi-action" onClick={()=>open(id)}>Test light</button>:<>
        <input type="color" aria-label={title+' color'} title="Set a solid color and leave PC sync" value={hex(s.color)}
          onChange={e=>change({color:rgb(e.target.value),sync:false,effect:'solid'},true)}/>
        <input type="range" min={0} max={1} step={.01} value={s.brightness} aria-label={title+' brightness'} onChange={e=>change({brightness:+e.target.value},true)}/>
        <button className="round-toggle" aria-pressed={powered} aria-label={title+' power'} onClick={()=>change({power:!powered})}><Power size={15}/></button>
      </>}
    </div>
  }
  return <>
    {room.groups.map(g=>item('group/'+g.name,g.name,visible.filter(s=>g.members.includes(s.address)),true))}
    {visible.map(s=>item(s.address,s.name||s.address,[s]))}
    {!visible.length&&<p className="hi-note">Connect a strip to control its color, brightness and power here.</p>}
    <button className="hi-action mt-3" onClick={()=>open('')}><Bluetooth size={14}/>{visible.length?'Manage lights':'Find Bluetooth lights'}<ArrowUpRight size={14}/></button>
  </>
}

export function Home(p:Props){
  const [closed,toggle]=useSavedList('halo.home.collapsed',[])
  const devices=p.panel.devices.filter(d=>d.enabled)
  const connected=p.room.strips.filter(s=>s.connect&&!s.hidden&&p.bluetooth.status.links[s.address]==='Connected').length
  function section(id:string,title:string,Icon:typeof Sun,body:React.ReactNode,note?:string){
    const expanded=!closed.includes(id)
    return <section className={'dash-section frosted-panel dash-'+id} key={id}>
      <h2><button className="dash-heading" aria-controls={'dash-'+id} aria-expanded={expanded} onClick={()=>toggle(id)}>
        <Icon size={17}/>{title}<small>{note}</small><ChevronDown size={16}/></button></h2>
      <div className="dash-reveal" id={'dash-'+id} aria-hidden={!expanded}>
        <div><div className="dash-body">{body}</div></div>
      </div>
    </section>
  }
  const config=p.panel.config
  const jumps=[['canvas','2D Canvas',Sparkles],['hardware','Settings',Settings2],['about','About',Info]] as const
  return <div className="dashboard">
    <div className="dash-column">
      {section('devices','Devices',Monitor,devices.length?<div className="devices-grid">{devices.map(d=><DeviceCard key={keyOf(d)} d={d} p={p}/>)}</div>:
        <button className="hi-action" onClick={()=>p.go('hardware')}>Open device setup</button>,devices.length+' visible')}
      {section('bluetooth','Bluetooth',Bluetooth,<BluetoothCards p={p}/>,connected+' connected')}
      {section('presets','Your Presets',Palette,<Presets p={p}/>)}
    </div>
    <div className="dash-column">
      {section('settings','Quick Settings',SlidersHorizontal,<div className="quick-controls">
        <label>Master lights<button className="hi-power" aria-pressed={p.on} onClick={p.toggle}><span/>{p.on?'On':'Off'}</button></label>
        <label>Global brightness<output>{Math.round(p.brightness*100)}%</output>
          <input type="range" min={.05} max={1} step={.01} value={p.brightness} onChange={e=>p.dim(+e.target.value)}/></label>
        <label>Active effect<select value={p.effect} onChange={e=>p.change(e.target.value as EffectKind)}>
          {Object.entries(effectLabels).filter(([id])=>id!=='custom_leds').map(([id,text])=><option key={id} value={id}>{text}</option>)}
        </select></label>
        <label>Keep hardware animating on quit<input type="checkbox" checked={config?.keep_hardware_animating_on_quit??true} disabled={!p.desktop||!config||p.panel.busy} onChange={e=>p.handoff(e.target.checked)}/></label>
        <label>Start with Windows<input type="checkbox" checked={p.startup} disabled={!p.desktop} onChange={e=>p.setStartup(e.target.checked)}/></label>
        <label>Dark theme<input type="checkbox" checked={p.dark} onChange={p.theme}/></label>
      </div>)}
      {section('jump','Quick Jump',ArrowUpRight,<div className="jump-grid">{jumps.map(([key,name,Icon])=>
        <button key={key} onClick={()=>p.go(key)}><Icon size={17}/>{name}<ArrowUpRight size={14}/></button>)}</div>)}
    </div>
  </div>
}
