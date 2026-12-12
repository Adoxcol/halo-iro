import test from 'node:test';
import assert from 'node:assert/strict';
import {strokeHits, gradient, fromHex, toHex} from '../src/painting.ts';
import {sample, scale} from '../src/effects.ts';
import {toggleCount, autoCount} from '../src/ledCount.ts';

const row = Array.from({length:9}, (_,i)=>({x:i*10,y:10}));
const red = fromHex('#ff0000'), blue = fromHex('#0000ff');

test('click paints one nearest LED, misses paint nothing',()=>{
  const p={x:17,y:10};
  assert.deepEqual(strokeHits(row,p,p,9),[2]);
  assert.deepEqual(strokeHits(row,p,p,1),[]);
});

test('one fast swipe covers its entire segment and excludes adjacent rows',()=>{
  const dots = [...row,...row.map(p=>({...p,y:20}))];
  assert.deepEqual(strokeHits(dots,row[7],row[1],4),[1,2,3,4,5,6,7]);
});

test('gradient includes endpoints, eyedropper round trips, single LED uses brush',()=>{
  assert.deepEqual(gradient(red,blue,3).map(toHex),['#ff0000','#800080','#0000ff']);
  assert.deepEqual(gradient(red,blue,1),[red]);
  assert.equal(toHex(fromHex('#07aac3')),'#07aac3');
});

test('Auto releases the current value, restores recommended count and respects limits',()=>{
  const d={led_count:13,resizable:true,category:'led_strip',reported_led_count:32};
  const manual=toggleCount(d);
  assert.equal(manual.led_count,13);
  assert.equal(manual.led_count_calibrated,true);
  const automatic=toggleCount({...manual,led_count:7});
  assert.equal(automatic.led_count,32);
  assert.equal(automatic.led_count_calibrated,false);
  assert.equal(autoCount({...d,max_led_count:20}),20);
  assert.equal(autoCount({...d,reported_led_count:0}),30);
  assert.equal(autoCount({...d,resizable:false}),13);
});

test('breathing uses fractional output, smooth repeat and a nonzero floor',()=>{
  const spec={kind:'breathing_halo',brightness:1,primary:red,secondary:blue,speed:1,dual_color:true};
  const at=t=>sample(.21,.33,spec,t,{speed:1});
  assert.ok(!Number.isInteger(at(1).r));
  assert.deepEqual(scale(at(0),1),scale(at(22),1));
  assert.deepEqual(scale(at(5.5),1),red);
  assert.deepEqual(scale(at(16.5),1),blue);
  let prev=at(0);
  for(let i=1;i<=1320;i++){
    const next=at(i/60);
    assert.ok(next.r+next.b>=20);
    assert.ok(Math.max(Math.abs(next.r-prev.r),Math.abs(next.b-prev.b))<2);
    prev=next;
  }
});
