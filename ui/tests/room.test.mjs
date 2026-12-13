import test from 'node:test'
import assert from 'node:assert/strict'
import {orders,newStrip,updateLights,calibration,wheel,onCanvas,clock,visibleLights,forgetLight,discoveryResult} from '../src/room.ts'
const strip=(id,n=0)=>newStrip({address:id,protocol:'elk',name:'Desk',random:false},n)

test('calibration uses the observed color at each wire position',()=>{
  for(const order of orders){
    const result=calibration(order)
    const c={R:11,G:34,B:5}
    const sent=[...result].map(k=>c[k])
    assert.deepEqual(Object.fromEntries([...order].map((key,i)=>[key,sent[i]])),c)
  }
  assert.equal(calibration('RRG'),undefined)
})
test('group edit retains individual calibration, protocol and position',()=>{
  const room={strips:[strip('a'),strip('b',1),strip('c',2)],groups:[{name:'Bedroom',members:['a','c']}]}
  room.strips[2].order='GRB'
  const next=updateLights(room,room.groups[0].members,{sync:true,spatial:true})
  assert.deepEqual(next.strips.map(onCanvas),[true,false,true])
  assert.equal(next.strips[2].order,'GRB')
  assert.notDeepEqual(next.strips[0].position,next.strips[2].position)
  assert.equal(next.strips[1],room.strips[1])
  assert.equal(onCanvas({...next.strips[0],connect:false}),false)
  assert.equal(onCanvas({...next.strips[0],hidden:true}),false)
  assert.equal(onCanvas({...next.strips[0],protocol:'auto'}),false)
})
test('picker alignment and local times',()=>{
  assert.deepEqual(wheel(0,0),{r:255,g:255,b:255})
  assert.deepEqual(wheel(0,-1),{r:255,g:0,b:0})
  assert.deepEqual(wheel(0,1),{r:0,g:255,b:255})
  assert.equal(clock(5),'00:05')
  assert.equal(clock(1439),'23:59')
})

test('online and pinned lights sort ahead of disconnected lights and hidden ones stay out',()=>{
  const room={strips:[strip('offline'),{...strip('pin'),pinned:true},strip('live'),{...strip('both'),pinned:true},{...strip('hidden'),hidden:true}],groups:[]}
  assert.deepEqual(visibleLights(room,{both:'Connected',live:'Connected',hidden:'Connected'}).map(s=>s.address),['both','live','pin','offline'])
})
test('forget drops the address from every group without destroying settings of other lights',()=>{
  const room={strips:[strip('a'),strip('b')],groups:[{name:'A',members:['a']},{name:'All',members:['a','b']}]}
  const next=forgetLight(room,'a')
  assert.deepEqual(next.groups.map(g=>g.members),[[],['b']])
  assert.deepEqual(next.strips,[room.strips[1]])
  assert.equal(room.strips.length,2)
})
test('discovery promotes only a connected GATT light',()=>{
  assert.equal(discoveryResult('Connected',1100),'ready')
  assert.equal(discoveryResult('Connecting',3000),'pending')
  assert.equal(discoveryResult('No compatible light characteristic',400),'unsupported')
  for(const state of [undefined,'Retrying','Connecting','Queued'])assert.equal(discoveryResult(state,15000),'timeout')
})
