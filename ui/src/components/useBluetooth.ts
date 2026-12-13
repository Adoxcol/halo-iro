import {useEffect,useRef,useState} from 'react'
import {discoveryResult,newStrip,type Beacon,type RoomConfig,type Status} from '../room'

type Invoke=<T>(method:string,params?:Record<string,unknown>)=>Promise<T>
export function useBluetooth(enabled:boolean,visible:boolean,room:RoomConfig,save:(next:RoomConfig)=>void,invoke:Invoke){
  const [status,setStatus]=useState<Status>({scanning:false,links:{},nearby:{},scan_error:null})
  const [message,setMessage]=useState('')
  const [pending,setPending]=useState<{beacon:Beacon;started:number}>()
  const [selected,select]=useState('')
  const current=useRef({room,save})
  current.current={room,save}
  async function connect(beacon:Beacon){
    if(pending)return
    setMessage('')
    setPending({beacon,started:Date.now()})
    try{await invoke('room_connect',{address:beacon.address})}
    catch(e){setPending(undefined);setMessage(String(e))}
  }
  useEffect(()=>{
    if(!enabled||(!visible&&!pending))return
    let live=true,timer=0
    async function poll(){
      try{
        const data=await invoke<Status>('room_status')
        if(!live)return
        setStatus(data)
        if(pending){
          const {address,name}=pending.beacon
          const result=discoveryResult(data.links[address],Date.now()-pending.started)
          if(result!=='pending'){
            setPending(undefined)
            if(result==='ready'){
              const {room,save}=current.current
              if(!room.strips.some(s=>s.address===address)){
                save({...room,strips:[...room.strips,newStrip(pending.beacon,room.strips.length)]})
                select(address)
              }
            }else setMessage((name||address)+(result==='timeout'?' timed out. Close other strip apps and try again.':' has no compatible light controls.'))
          }
        }
      }catch(e){
        if(live){setMessage(String(e));if(pending&&Date.now()-pending.started>=15000)setPending(undefined)}
      }
      if(live)timer=window.setTimeout(poll,pending?350:1200)
    }
    void poll()
    return ()=>{live=false;clearTimeout(timer)}
  },[enabled,visible,invoke,pending])
  return {status,connect,pending:pending?.beacon.address,message,setMessage,selected,select}
}
export type BluetoothState=ReturnType<typeof useBluetooth>
