/**
 * Node relation layout (ELK.js).
 *
 * The layout **only determines pixel positions**: it does not change `node_id`, add or remove nodes, or derive semantics
 * (ADR-012 Decision 7, 8). The coordinate system and node set are entirely determined by the bundle.
 */

import ELK from 'elkjs/lib/elk.bundled.js';
import type { ElkGraph, ElkGraphNode } from 'elkjs/lib/elk.bundled.js';

import type { DiagramEdge, DiagramNode } from './types';

const elk = new ELK();

/** Node box dimensions (layout placeholders; do not affect node identity). */
export const NODE_WIDTH = 208;
export const NODE_HEIGHT = 72;

/** Layout direction: sequence uses horizontal lanes; state / process use vertical. */
export type LayoutDirection = 'RIGHT' | 'DOWN';

export interface PositionedNode {
  id: string;
  x: number;
  y: number;
}

/** ELK layout result (coordinates indexed by `node_id`). */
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
