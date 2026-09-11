declare module "d3-force-3d" {
  export function forceSimulation(nodes?: unknown[], dim?: number): Simulation;
  export function forceCenter(x?: number, y?: number, z?: number): ForceCenter;
  export function forceManyBody(): ForceManyBody;
  export function forceLink(links?: unknown[]): ForceLink;
  export function forceX(x?: number): ForceX;
  export function forceY(y?: number): ForceY;
  export function forceZ(z?: number): ForceZ;

  export interface Simulation {
    force(name: string, force: unknown): Simulation;
    stop(): Simulation;
    tick(): Simulation;
  }
  export interface ForceCenter {
    strength(s: number): ForceCenter;
  }
  export interface ForceManyBody {
    strength(s: number): ForceManyBody;
    distanceMax(d: number): ForceManyBody;
  }
  export interface ForceLink {
    id(fn: (d: unknown) => string | number): ForceLink;
    distance(d: number): ForceLink;
    strength(s: number): ForceLink;
  }
  export interface ForceX {
    strength(s: number): ForceX;
  }
  export interface ForceY {
    strength(s: number): ForceY;
  }
  export interface ForceZ {
    strength(s: number): ForceZ;
  }
}
