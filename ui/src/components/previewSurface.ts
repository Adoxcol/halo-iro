// CSS owns the stage. Only the bitmap tracks the display's pixel density.
export function sizePreview(stage:HTMLElement, canvas:HTMLCanvasElement, dpr:number){
  const width=stage.clientWidth, height=stage.clientHeight;
  const pixelsX=Math.round(width*dpr),pixelsY=Math.round(height*dpr);
  if(canvas.width!==pixelsX)canvas.width=pixelsX;
  if(canvas.height!==pixelsY)canvas.height=pixelsY;
  return {width,height};
}
