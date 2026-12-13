import type {Color} from './settings';
import {mix} from './effects.ts';

export type Point = {x:number;y:number};
export const black:Color={r:0,g:0,b:0};
export const fromHex=(hex:string):Color=>{
  const n=parseInt(hex.slice(1),16);
  return {r:n>>16,g:(n>>8)&255,b:n&255};
};
export const toHex=(c:Color)=>'#'+[c.r,c.g,c.b].map(x=>Math.round(x).toString(16).padStart(2,'0')).join('');
export const gradient=(a:Color,b:Color,count:number)=>
  Array.from({length:count},(_,i)=>mix(a,b,i/Math.max(count-1,1)));

// Use the entire pointer segment so a quick swipe cannot skip intermediate pixels.
export function strokeHits(points:Point[],a:Point,b:Point,radius:number):number[]{
  const x=b.x-a.x,y=b.y-a.y,length=x*x+y*y;
  const result:number[]=[];
  let nearest=-1,best=radius*radius;
  points.forEach((pt,i)=>{
    const dx=pt.x-a.x,dy=pt.y-a.y;
    const t=length?Math.max(0,Math.min(1,(dx*x+dy*y)/length)):0;
    const distance=(dx-t*x)**2+(dy-t*y)**2;
    if(length && distance<=radius*radius)result.push(i);
    else if(!length && distance<=best){nearest=i;best=distance}
  });
  return nearest>=0?[nearest]:result;
}

export function boxHits(points:Point[],a:Point,b:Point){
  return points.flatMap(({x,y},i)=>x>=Math.min(a.x,b.x)&&x<=Math.max(a.x,b.x)&&y>=Math.min(a.y,b.y)&&y<=Math.max(a.y,b.y)?[i]:[]);
}
export function mirrorIndices(points:Point[],indices:number[],center:Point,vertical=false){
  const result=new Set(indices);
  for(const i of indices){
    const x=vertical?points[i].x:2*center.x-points[i].x;
    const y=vertical?2*center.y-points[i].y:points[i].y;
    let best=Infinity;
    let nearest=i;
    points.forEach((p,j)=>{
      const dist=(x-p.x)**2+(y-p.y)**2;
      if(dist<best){nearest=j;best=dist}
    });
    result.add(nearest);
  }
  return [...result];
}
