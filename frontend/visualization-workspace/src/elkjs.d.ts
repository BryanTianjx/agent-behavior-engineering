/**
 * `elkjs` 的最小类型声明。
 *
 * elkjs 的类型入口分散在 `lib/elk-api.d.ts`，与 Vite 的 bundler 解析配合时
 * 容易出现 `any` 泄漏；工作台只用 `layout()` 一个方法，因此在这里给出窄声明，
 * 保持 `strict` 下无隐式 `any`。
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
