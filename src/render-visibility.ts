/** Cosmo-riders-compatible distance and screen-space visibility curves. */
export function heliocentricVisibility(distanceAU:number):number {
  if(!Number.isFinite(distanceAU))return 0;
  const t=Math.max(0,Math.min(1,(distanceAU-0.15)/0.05));
  return t*t*t*(t*(t*6-15)+10);
}

/** Satellite orbit detail fades in over 0.004–0.0048 AU from the satellite. */
export function satelliteDetailVisibility(distanceAU:number):number {
  if(!Number.isFinite(distanceAU))return 0;
  const t=Math.max(0,Math.min(1,(distanceAU-0.004)/0.0008));
  return t*t*(3-2*t);
}

/** Approximate orbit radius in output pixels, matching Cosmo-riders' screen-space culling. */
export function projectedOrbitRadius(semiMajorAxisAU:number,viewportHeight:number,viewDistance:number):number {
  if(!Number.isFinite(semiMajorAxisAU)||!Number.isFinite(viewportHeight)||!Number.isFinite(viewDistance)||semiMajorAxisAU<=0||viewportHeight<=0||viewDistance<=0)return 0;
  return semiMajorAxisAU*(viewportHeight*0.5)/(Math.tan(Math.PI/6)*Math.max(viewDistance,semiMajorAxisAU));
}

/** Hysteresis prevents orbit lines from flickering around the sub-pixel threshold. */
export function projectedOrbitVisibility(projectedRadius:number,wasVisible:boolean|undefined):{visible:boolean;opacity:number} {
  let visible=wasVisible??projectedRadius>0.08;
  if(visible?projectedRadius<0.02:projectedRadius>0.08)visible=!visible;
  const t=Math.max(0,Math.min(1,(projectedRadius-0.035)/0.36));
  return {visible,opacity:t*t*(3-2*t)};
}

/** A focused moon's own orbit appears once the camera is at least ~66,000 km away. */
export function satelliteOrbitFocusVisibility(distanceAU:number):number {
  if(!Number.isFinite(distanceAU))return 0;
  return distanceAU>=0.000442?1:0;
}
