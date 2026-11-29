/**
 * 节点关系布局（ELK.js）。
 *
 * 布局**只决定像素位置**：不改变 `node_id`、不增删节点、不推导语义
 * （ADR-012 决策 7、8）。坐标系与节点集合完全由 bundle 决定。
 */

import ELK from 'elkjs/lib/elk.bundled.js';
import type { ElkGraph, ElkGraphNode } from 'elkjs/lib/elk.bundled.js';

import type { DiagramEdge, DiagramNode } from './types';

const elk = new ELK();

/** 节点盒尺寸（用于布局占位，不影响节点身份）。 */
export const NODE_WIDTH = 208;
export const NODE_HEIGHT = 72;

/** 布局方向：sequence 用横向泳道，状态 / 流程用纵向。 */
export type LayoutDirection = 'RIGHT' | 'DOWN';

export interface PositionedNode {
  id: string;
  x: number;
  y: number;
}

/** ELK 布局结果（按 `node_id` 索引的坐标）。 */
export async function layoutNodes(
  nodes: DiagramNode[],
  edges: DiagramEdge[],
  direction: LayoutDirection,
): Promise<Map<string, PositionedNode>> {
  const graph: ElkGraph = {
    id: 'root',
    layoutOptions: {
      'elk.algorithm': 'layered',
      'elk.direction': direction,
      'elk.layered.spacing.nodeNodeBetweenLayers': '96',
      'elk.spacing.nodeNode': '48',
      'elk.spacing.edgeNode': '24',
      'elk.edgeRouting': 'ORTHOGONAL',
    },
    children: nodes.map<ElkGraphNode>((node) => ({
      id: node.node_id,
      width: NODE_WIDTH,
      height: NODE_HEIGHT,
    })),
    edges: edges.map((edge, index) => ({
      id: edge.edge_id || `edge-${index}`,
      sources: [edge.source],
      targets: [edge.target],
    })),
  };

  const laid = await elk.layout(graph);
  const positions = new Map<string, PositionedNode>();
  for (const child of laid.children ?? []) {
    positions.set(child.id, {
      id: child.id,
      x: child.x ?? 0,
      y: child.y ?? 0,
    });
  }
  return positions;
}
