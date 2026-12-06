// shim for tairitsu-browser:full/canvas-rect
import { INTERFACES } from '../glue/platform/index.js?v=1796576179';
const obj = INTERFACES['@tairitsu-glue/canvas-rect'];
export const clearRect = obj.clearRect;
export const fillRect = obj.fillRect;
