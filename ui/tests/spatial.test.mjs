import test from 'node:test';
import {clampFocus} from '../src/components/canvasBounds.ts';
import {sizePreview} from '../src/components/previewSurface.ts';
import assert from 'node:assert/strict';
import {geometry,drawCase,drawLight} from '../src/components/hardware.ts';
import {boxHits,mirrorIndices} from '../src/painting.ts';
import {sample} from '../src/effects.ts';

const primary={r:255,g:0,b:0},secondary={r:0,g:0,b:255};
const globals={primary,secondary,speed:1,brightness:1};
test('RGB spreads and scrolls through all three primaries',()=>{
  const at=(x,t)=>sample(x,0,{kind:'rainbow_cycle',speed:1},t,globals);
  assert.deepEqual(at(0,0),primary);
  assert.deepEqual(at(1/3,0),{r:0,g:255,b:0});
  assert.deepEqual(at(2/3,0),secondary);
  assert.deepEqual(at(0,4),at(1/3,0));
});
test('Music has an idle envelope and a frequency-selective response',()=>{
  const at=(t,bands,mode='spectrum')=>sample(1,.5,{kind:'music',sensitivity:1,color_style:'primary_secondary',mode},t,globals,bands);
  const high=[0,0,0,0,0,0,0,1];
  assert.deepEqual(at(0,high),secondary);
  assert.deepEqual(at(0,high,'bass_pulse'),{r:26,g:0,b:0});
  assert.ok(at(0).b>0&&at(0).b<at(3.5).b);
});
test('Ambient backdrop samples corners of the captured grid',()=>{
  const grid=Array(144).fill(primary);grid[143]=secondary;
  const e={kind:'ambient_screen',speed:1,brightness:1};
  assert.deepEqual(sample(1,1,e,2,globals,[],grid),secondary);
  assert.deepEqual(sample(0,0,e,2,globals,[],grid),primary);
});
test('ANSI layout keeps physical indices for marquee and mirror',()=>{
  const {points,center}=geometry({template:'keyboard',led_count:82},900,360);
  assert.equal(points.length,82);
  assert.ok(points[75].w>6*points[0].w);
  assert.deepEqual(boxHits(points,points[3],points[1]),[1,2,3]);
  assert.deepEqual(mirrorIndices(points,[14],center),[14,28]);
});
test('preview geometry fits compact and Studio sizes and leaves raw colors intact',()=>{
  const ctx=new Proxy({createLinearGradient:()=>({addColorStop(){}})},{get:(o,k)=>o[k]??(()=>{})});
  for(const [template,led_count] of [['keyboard',82],['keyboard',104],['keyboard',1],['gpu',12],['case_fan',16],['ram_stick',8],['led_strip',128]]){
    for(const [w,h] of [[150,60],[720,400]]){
      const layout=geometry({template,led_count},w,h);
      assert.equal(layout.points.length,led_count);
      drawCase(ctx,layout);
      layout.points.forEach(({x,y,w:width,h:height},i)=>{
        assert.ok(x>=width/2&&x<=w-width/2&&y>=height/2&&y<=h-height/2);
        drawLight(ctx,layout,i,Object.freeze({r:61,g:45,b:31}),i===0);
      });
    }
  }
});

test('Studio sizes only the bitmap and keeps geometry stable across HiDPI redraws',()=>{
  const stage=Object.freeze({clientWidth:713,clientHeight:267});
  let writes=0;
  const canvas=new Proxy({width:0,height:0},{
    get(obj,k){assert.ok(k==='width'||k==='height');return obj[k]},
    set(obj,k,v){writes++;obj[k]=v;return true}
  });
  for(const dpr of [1,1.25,1.5,2,2.5,1]){
    const before=writes;
    for(let i=0;i<60;i++){
      const {width,height}=sizePreview(stage,canvas,dpr);
      assert.equal(canvas.width,Math.round(713*dpr));
      assert.equal(canvas.height,Math.round(267*dpr));
      for(const template of ['case_fan','keyboard','gpu','ram_stick','led_strip']){
        const g=geometry({template,led_count:template==='keyboard'?82:12},width,height);
        assert.deepEqual(g.center,{x:356.5,y:133.5});
        assert.ok(g.w<713&&g.h<267);
      }
    }
    assert.equal(writes-before,2);
  }
});

test('canvas bounds lock keeps viewport centered at 100% and inside bounds when zoomed, while unlocked allows free pan',()=>{
  assert.deepEqual(clampFocus({x:0,y:1},1,true),{x:0.5,y:0.5});
  assert.deepEqual(clampFocus({x:0,y:1},2,true),{x:0.25,y:0.75});
  assert.deepEqual(clampFocus({x:0,y:1},1,false),{x:0,y:1});
});
