import React,{useState,useRef} from 'react'
import type {BluetoothState} from './useBluetooth'
import {Bluetooth,Info,Pin,Power,Radio,Plus,Trash2,EyeOff,SlidersHorizontal,Group as GroupIcon} from 'lucide-react'
import {clock,orders,effects,visibleLights,calibration,hex,rgb,wheel,updateLights,onCanvas,
  type RoomConfig,type Group,type Protocol,type Strip,type RGB} from '../room'
import './room.css'

type Save=(room:RoomConfig,drag?:boolean)=>void
type Props={desktop:boolean;bluetooth:BluetoothState;remove:(id:string)=>void;hide:(id:string)=>void;room:RoomConfig;save:Save;invoke:<T>(method:string,params?:Record<string,unknown>)=>Promise<T>}

export function StripNode({s,save}:{s:Strip;save:(position:Strip['position'])=>void}){
  const [point,move]=useState<Strip['position']>()
  const p=point??s.position
  const clamp=(v:number)=>Math.max(0,Math.min(1,v))
  return <button className="hi-node room-marker" title={'Drag to position '+s.name}
    style={{left:'clamp(80px,'+p.x*100+'%,calc(100% - 80px))',top:'clamp(23px,'+p.y*100+'%,calc(100% - 23px))'}}
    onPointerDown={e=>e.currentTarget.setPointerCapture(e.pointerId)}
    onPointerMove={e=>{
      if(!e.currentTarget.hasPointerCapture(e.pointerId))return
      const r=e.currentTarget.parentElement!.getBoundingClientRect()
      move({x:clamp((e.clientX-r.left)/r.width),y:clamp((e.clientY-r.top)/r.height)})
    }}
    onPointerUp={()=>{if(point)save(point);move(undefined)}} onPointerCancel={()=>move(undefined)}
    onKeyDown={e=>{
      if(!e.key.startsWith('Arrow'))return
      e.preventDefault()
      save({x:clamp(p.x+(e.key==='ArrowLeft'?-.05:e.key==='ArrowRight'?.05:0)),y:clamp(p.y+(e.key==='ArrowUp'?-.05:e.key==='ArrowDown'?.05:0))})
    }}><Bluetooth size={15}/><span className="truncate">{s.name}</span></button>
}

function ColorWheel({value,change}:{value:RGB;change:(v:RGB,drag?:boolean)=>void}){
  function pick(e:React.PointerEvent<HTMLDivElement>){
    const r=e.currentTarget.getBoundingClientRect()
    change(wheel((e.clientX-r.left)*2/r.width-1,(e.clientY-r.top)*2/r.height-1),true)
  }
  return <div className="room-row">
    <div className="room-wheel" title="Drag to pick a color"
      onPointerDown={e=>{e.currentTarget.setPointerCapture(e.pointerId);pick(e)}}
      onPointerMove={e=>{if(e.currentTarget.hasPointerCapture(e.pointerId))pick(e)}}/>
    <div className="room-col flex-1">
      <label><input type="color" value={hex(value)} onChange={e=>change(rgb(e.target.value),true)}/> {hex(value).toUpperCase()}</label>
      <div className="room-row">{['#ffe3bb','#ff9743','#ff5367','#ed98ff','#8274ff','#529fff','#34d2ab','#ffffff'].map(h=>
        <button key={h} aria-label={'Use '+h} style={{background:h}} className="room-chip" onClick={()=>change(rgb(h))}/>)}</div>
    </div>
  </div>
}

type Patch=(p:Partial<Strip>,drag?:boolean)=>void
function Calibration({s,patch,invoke,connected}:{s:Strip;patch:Patch;invoke:Props['invoke'];connected:boolean}){
  const [trial,setTrial]=useState<Protocol>()
  const [seen,setSeen]=useState<string>()
  const [error,fail]=useState('')
  const colors=['Red','Green','Blue']
  async function test(protocol:Protocol,step?:string){
    fail('')
    try{
      await invoke('room_test',{address:s.address,protocol,test:step===undefined?'blink':colors[step.length].toLowerCase()})
      setTrial(step===undefined?protocol:undefined);setSeen(step)
    }catch(e){fail(String(e))}
  }
  function finish(){
    setSeen(undefined);setTrial(undefined)
    void invoke('room_end_test',{address:s.address}).catch(e=>fail(String(e)))
  }
  function observed(letter:string){
    const next=(seen??'')+letter
    const order=calibration(next)
    if(order){patch({order});finish()}
    else void test(s.protocol,next)
  }
  return <div className="room-col">
    <div className="room-row">
      <label>Protocol <select value={s.protocol} onChange={e=>{setTrial(undefined);setSeen(undefined);patch({protocol:e.target.value as Protocol})}}>
        <option value="auto">Test first</option><option value="elk">ELK / Lotus</option><option value="triones">Triones</option>
      </select></label>
      <button className="hi-action" disabled={!connected} onClick={()=>void test('elk')}>Blink / Test Protocol</button>
    </div>
    {trial&&<div className="room-row" role="status">Did the strip blink twice with {trial==='elk'?'ELK':'Triones'}?
      <button className="hi-action" onClick={()=>{patch({protocol:trial});finish()}}>Yes, save</button>
      <button className="hi-action" onClick={()=>{if(trial==='elk')void test('triones');else{setTrial(undefined);fail('No match. Check the controller model and connection.')}}}>{trial==='elk'?'No, try Triones':'No flash'}</button>
    </div>}
    {s.protocol==='auto'?<p className="hi-note">Only test lights you recognize. Confirm which protocol flashes before turning on scene control.</p>:
    <div className="room-row">
      <label>Color order <select value={s.order} onChange={e=>patch({order:e.target.value as Strip['order']})}>{orders.map(o=><option key={o}>{o}</option>)}</select></label>
      <button className="hi-action" disabled={!connected} onClick={()=>void test(s.protocol,'')}>Calibrate colors</button>
    </div>}
    {seen!==undefined&&<div className="room-row">Step {seen.length+1} of 3 · Which color lit up?
      {colors.map(c=><button key={c} className="hi-action" disabled={seen.includes(c[0])} onClick={()=>observed(c[0])}><span className="room-dot" style={{background:c}}/>{c}</button>)}
      <button className="underline" onClick={()=>void test(s.protocol,seen)}>Repeat</button>
      <button className="underline" onClick={finish}>Cancel</button>
    </div>}
    {error&&<p role="alert">{error}</p>}
  </div>
}

function Controls({s,patch}:{s:Strip;patch:Patch}){
  const time=(key:'on_minute'|'off_minute')=><label>{key==='on_minute'?'On':'Off'}<input type="time" value={clock(s[key])} onChange={e=>{
    if(e.target.value){const [h,m]=e.target.value.split(':').map(Number);patch({[key]:h*60+m})}
  }}/></label>
  return <>
    <div className="room-row">
      <button className="hi-power" aria-pressed={s.power} onClick={()=>patch({power:!s.power})}><Power size={15}/>{s.power?'On':'Off'}</button>
      <label className="flex-1">Brightness<input type="range" min={0} max={100} value={Math.round(s.brightness*100)}
        onChange={e=>patch({brightness:+e.target.value/100},true)}/><output>{Math.round(s.brightness*100)}%</output></label>
    </div>
    <div className="room-row">
      <label><input type="checkbox" checked={s.sync} onChange={e=>patch({sync:e.target.checked})}/>Sync with PC Scene</label>
      {s.sync&&<label><input type="checkbox" checked={s.spatial} onChange={e=>patch({spatial:e.target.checked})}/>Join 2D Canvas</label>}
    </div>
    {s.sync?<p className="hi-note">{onCanvas(s)?'Drag each strip on the canvas to sample its position.':'Follows the PC scene. Ambient Screen uses the average screen color.'}</p>:<>
      <ColorWheel value={s.color} change={(color,drag)=>patch({color,effect:['solid','music','night','breathing'].includes(s.effect)?s.effect:'solid'},drag)}/>
      <div className="room-row">{Object.entries(effects).map(([key,title])=>
        <button key={key} className="hi-action" aria-pressed={s.effect===key} onClick={()=>patch({effect:key as Strip['effect']})}>{title}</button>)}</div>
      {s.effect==='music'&&<p className="hi-note">Brightness follows the volume of the Windows playback device.</p>}
      {['spectrum','candle','breathing','sunset'].includes(s.effect)&&<label>Speed<input type="range" min={.1} max={3} step={.1} value={s.speed}
        onChange={e=>patch({speed:+e.target.value},true)}/>{s.speed.toFixed(1)}×</label>}
    </>}
    <div className="room-row" title="Quick lighting themes">
      {([['Reading','#ffd79a',.85,'solid'],['Dusk','#ff7744',.55,'sunset'],['Late night','#ffa264',.65,'night']] as const).map(([name,h,brightness,effect])=>
        <button key={name} className="hi-action" onClick={()=>patch({sync:false,power:true,brightness,color:rgb(h),effect})}>{name}</button>)}
    </div>
    <details className="room-details">
      <summary>Schedule &amp; quit behavior</summary>
      <div className="room-col pt-2">
        <div className="room-row">
          <label><input type="checkbox" checked={s.schedule} onChange={e=>patch({schedule:e.target.checked})}/>Daily schedule</label>
          {s.schedule&&<>{time('on_minute')}{time('off_minute')}</>}
        </div>
        <label title="Supported controllers continue cycling or breathing after halo-iro exits"><input type="checkbox" checked={s.keep_animating} onChange={e=>patch({keep_animating:e.target.checked})}/>Keep strip animating on quit</label>
      </div>
    </details>
  </>
}

export function BluetoothStudio({room,save,invoke,desktop,bluetooth,remove,hide}:Props){
  const {strips,groups}=room
  const {status,selected,select,connect,pending,message:error,setMessage:fail}=bluetooth
  const [removing,setRemoving]=useState<Strip>()
  const confirmation=useRef<HTMLDialogElement>(null)
  function confirmRemove(light:Strip){
    setRemoving(light)
    if(confirmation.current&&!confirmation.current.open)confirmation.current.showModal()
  }
  const [generic,showGeneric]=useState(false)
  const [draft,edit]=useState<Group>()
  const [editing,index]=useState(-1)
  const [scanned,markScan]=useState(false)
  const visible=visibleLights(room,status.links)
  const count=visible.filter(s=>s.connect&&status.links[s.address]==='Connected').length
  const available=Object.values(status.nearby).filter(b=>!strips.some(s=>s.address===b.address)&&(generic||b.service||b.protocol!=='auto'))
    .sort((a,b)=>(b.rssi??-150)-(a.rssi??-150))
  const group=groups.find(g=>'group/'+g.name===selected)
  const active=group?visible.filter(s=>group.members.includes(s.address)):[visible.find(s=>s.address===selected)??visible[0]].filter(Boolean)
  const s=active[0]
  const patch:Patch=(p,drag)=>save(updateLights(room,active.map(item=>item.address),p),drag)
  const state=(item:Strip)=>item.connect?status.links[item.address]??'Connecting':'Disconnected'
  function choose(id:string){select(id);edit(undefined)}
  function begin(i:number){index(i);edit(groups[i]??{name:'',members:[]})}
  function commit(g:Group){
    const value={...g,name:g.name.trim()}
    save({...room,groups:editing===-1?[...groups,value]:groups.map((old,i)=>i===editing?value:old)})
    choose('group/'+value.name)
  }
  return <section className="room">
    <div className="room-row justify-between">
      <div className="flex items-center gap-2.5">
        <h1 className="hi-title">Bluetooth</h1>
        <span className="hi-hint-dot" title="Connect BLE strips, calibrate color order, and group lights together. Close competing phone apps if a strip is busy.">
          <Info size={14} strokeWidth={1.5}/>
        </span>
      </div>
      <div className="room-row">
        <span className="room-pill"><Bluetooth size={14}/>{count} connected</span>
        <button className="hi-action hi-primary" disabled={!desktop||status.scanning||!!pending} onClick={()=>{
          fail('');markScan(true);void invoke('room_scan').catch(e=>fail(String(e)))
        }}><Radio size={15}/>{status.scanning?'Scanning…':'Scan'}</button>
      </div>
    </div>
    {status.scan_error&&<div role="alert">{status.scan_error}</div>}
    <div className="room-columns">
      <aside className="room-panel frosted-panel room-col">
        <div className="room-row justify-between"><h3>Groups</h3>
          <button className="hi-action" disabled={!visible.length} onClick={()=>begin(-1)}><Plus size={14}/>New group</button></div>
        {groups.map(g=><button key={g.name} className="hi-option" aria-pressed={group===g} onClick={()=>choose('group/'+g.name)}>
          <GroupIcon size={15}/><span className="truncate flex-1">{g.name}</span>{g.members.length}</button>)}
        <h3>My lights</h3>
        {!visible.length&&<small>Scan with the strip powered on, then choose Connect.</small>}
        {visible.map(item=><div key={item.address} className="bt-light-row">
          <button className="hi-option" aria-pressed={!group&&s===item&&!draft} onClick={()=>choose(item.address)}>
            <span className="room-dot" style={{background:item.power?hex(item.color):'var(--muted)'}}/>
            <span className="flex-1 min-w-0"><span className="block truncate">{item.name||item.address}</span>
              <span className="room-pill" data-online={state(item)==='Connected'}>{state(item)}</span></span>
            {item.pinned&&<Pin size={13}/>}
          </button>
          <button className="bt-remove" title="Remove" aria-label={'Remove '+(item.name||item.address)} onClick={()=>confirmRemove(item)}><Trash2 size={15}/></button>
        </div>)}
        <h3>Nearby</h3>
        {pending&&<small role="status">Connecting to {status.nearby[pending]?.name||pending}…</small>}
        {error&&<small role="alert">{error}</small>}
        <label><input type="checkbox" checked={generic} onChange={e=>showGeneric(e.target.checked)}/>Include unknown BLE devices</label>
        {scanned&&!status.scanning&&!available.length&&<small>No new lights found. Try including unknown devices.</small>}
        <div className="room-results">{available.map(b=><div key={b.address} className="room-row justify-between" title={`${b.address} · ${b.rssi??'?'} dBm`}>
          <div className="min-w-0 flex-1"><p className="truncate">{b.name||'Unnamed device'}</p>
            <small>{b.rssi??'?'} dBm</small></div>
          <button className="hi-action" disabled={!!pending} onClick={()=>{edit(undefined);void connect(b)}}>{pending===b.address?'Connecting…':'Connect'}</button>
        </div>)}</div>
        {count>=6&&<small>Disconnect unused strips if Windows BLE retries.</small>}
      </aside>
      <article className="room-panel frosted-panel room-col">
        {draft?<><h3>{editing===-1?'New group':'Edit group'}</h3>
          <input type="text" aria-label="Group name" placeholder="Bedroom strips" autoFocus maxLength={30} value={draft.name} onChange={e=>edit({...draft,name:e.target.value})}/>
          {visible.map(i=><label key={i.address}><input type="checkbox" checked={draft.members.includes(i.address)} onChange={e=>
            edit({...draft,members:e.target.checked?[...draft.members,i.address]:draft.members.filter(a=>a!==i.address)})}/>{i.name}</label>)}
          <div className="room-row">
            <button className="hi-action" disabled={!draft.name.trim()||!draft.members.length||groups.some((g,i)=>i!==editing&&g.name.toLowerCase()===draft.name.trim().toLowerCase())}
              onClick={()=>commit(draft)}>Save group</button>
            <button className="hi-action" onClick={()=>edit(undefined)}>Cancel</button>
          </div>
        </>:<>
          {group?<div className="room-row"><h3>{group.name}</h3><small>{active.length} visible · each change applies to all visible members</small>
            <button className="hi-action" onClick={()=>begin(groups.indexOf(group))}>Edit group</button>
            <button className="hi-action" onClick={()=>{save({...room,groups:groups.filter(g=>g!==group)});choose('')}}>Delete group</button>
          </div>:s?<><div className="room-row">
            <input className="flex-1 min-w-0" aria-label="Nickname" type="text" maxLength={30} value={s.name} placeholder="Name this strip" onChange={e=>patch({name:e.target.value},true)}/>
            <button className="hi-action" aria-pressed={s.pinned} onClick={()=>patch({pinned:!s.pinned})}><Pin size={14}/>{s.pinned?'Unpin':'Pin'}</button>
            <button className="hi-action" title="Restore in Settings under Hidden Devices" onClick={()=>{hide(s.address);choose('')}}><EyeOff size={14}/>Hide</button>
            <button className="hi-action bt-remove" onClick={()=>confirmRemove(s)}><Trash2 size={14}/>Remove</button>
          </div>
          <div className="room-row">
            <span className="room-pill" data-online={state(s)==='Connected'}>{state(s)}</span>
            <small>{s.address}</small>
            {status.nearby[s.address]?.rssi!=null&&<span className="room-pill">{status.nearby[s.address].rssi} dBm · last scan</span>}
            <button className="hi-action" onClick={()=>patch({connect:!s.connect})}>{s.connect?'Disconnect':'Connect'}</button>
          </div></>:<div className="room-empty"><Bluetooth size={42}/><h3>Bring your room into the scene</h3>
            <p>Scan for Lotus Lantern, DuoCo or HappyLighting strips. Use Blink to identify an unfamiliar controller, then calibrate its colors.</p></div>}
          {s&&(group||s.protocol!=='auto')&&<Controls s={s} patch={patch}/>}
          {s&&!group&&<details className="room-details" open={s.protocol==='auto'}><summary className="room-row"><SlidersHorizontal size={14}/>Protocol &amp; color calibration</summary>
            <div className="pt-2"><Calibration key={s.address+String(s.connect)} s={s} patch={patch} invoke={invoke} connected={state(s)==='Connected'}/></div>
          </details>}
        </>}
      </article>
    </div>
    <dialog className="hi-dialog" ref={confirmation} aria-labelledby="remove-title" style={{maxWidth:410}}>
      <h3 id="remove-title">Remove {removing?.name||removing?.address}?</h3>
      <p className="my-4">This disconnects the light and removes its settings and group memberships. You can scan for it again.</p>
      <div className="room-row justify-end">
        <button className="hi-action" autoFocus onClick={()=>confirmation.current?.close()}>Cancel</button>
        <button className="hi-action bt-remove" onClick={()=>{
          if(!removing)return
          remove(removing.address)
          if(selected===removing.address)select('')
          edit(undefined);showGeneric(true);markScan(true);confirmation.current?.close()
        }}>Remove</button>
      </div>
    </dialog>
  </section>
}
