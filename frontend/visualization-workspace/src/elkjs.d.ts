/**
 * Minimal type declaration for `elkjs`.
 *
 * elkjs's type entry points are scattered across `lib/elk-api.d.ts`, and when combined with Vite's bundler resolution
 * `any` can leak easily; the workbench only uses the `layout()` method, so a narrow declaration is provided here,
 * keeping `strict` free of implicit `any`.
 */
declare module 'elkjs/lib/elk.bundled.js' {
  export interface ElkLayoutOptions {
    [key: string]: string;
  }

  export interface ElkGraphEdge {
    id: string;
    sources: string[];
    targets: string[];
  }

  export interface ElkGraphNode {
    id: string;
    width?: number;
    height?: number;
    x?: number;
    y?: number;
    children?: ElkGraphNode[];
    layoutOptions?: ElkLayoutOptions;
    edges?: ElkGraphEdge[];
  }

  export interface ElkGraph {
    id: string;
    layoutOptions?: ElkLayoutOptions;
    children?: ElkGraphNode[];
    edges?: ElkGraphEdge[];
  }

  export default class ELK {
    constructor(options?: { defaultLayoutOptions?: ElkLayoutOptions });
    layout(graph: ElkGraph): Promise<ElkGraph>;
  }
}
