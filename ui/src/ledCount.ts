import type {ChannelMapping as Channel} from './types';

export function autoCount(d:Channel,category=d.category){
  if(!d.resizable)return d.led_count;
  const fallback=category==='led_strip'?30:category==='aio_cooler'?16:
    category==='ram'||category==='motherboard'?8:12;
  return Math.min(d.max_led_count??120,d.reported_led_count||fallback);
}

export function toggleCount(d:Channel, manual=!!d.led_count_calibrated):Channel {
  return {...d, led_count: manual ? autoCount(d) : d.led_count, led_count_calibrated: !manual};
}
