import { useEffect, useMemo, useState } from 'react';
import {
  Background,
  Controls,
  Handle,
  MarkerType,
  MiniMap,
  Position,
  ReactFlow,
  type Edge,
  type Node,
  type NodeProps,
} from '@xyflow/react';
import '@xyflow/react/dist/style.css';

import { coveragePercent } from '../bundle';
import { layoutNodes, NODE_HEIGHT, NODE_WIDTH, type LayoutDirection } from '../layout';
import type { DiagramNode, WorkspaceView } from '../types';

interface TraceNodeData {
  label: string;
  nodeType: string;
  elementRef?: string;
  direction: LayoutDirection;
}

/**
 * 自定义节点：标签 + 节点类型 + IR 元素引用（追溯锚点）。
 *
 * 必须显式渲染 `Handle`：没有连接点的自定义节点会让 React Flow 丢弃所有边，
 * 表现为「节点在、边全没了」—— 关系浏览会因此静默失真。
 */
function TraceNode(props: NodeProps) {
  const data = props.data as unknown as TraceNodeData;
  const horizontal = data.direction === 'RIGHT';
  return (
    <div className={`trace-node trace-node--${data.nodeType}`}>
      <Handle
        type="target"
        position={horizontal ? Position.Left : Position.Top}
        className="trace-handle"
      />
      <div className="trace-node__label">{data.label}</div>
      <div className="trace-node__type">{data.nodeType}</div>
      {data.elementRef ? (
        <div className="trace-node__ref" title="IR 元素引用">
          {data.elementRef}
        </div>
      ) : null}
      <Handle
        type="source"
        position={horizontal ? Position.Right : Position.Bottom}
        className="trace-handle"
      />
    </div>
  );
}

const nodeTypes = { trace: TraceNode };

function directionFor(view: string): LayoutDirection {
  return view === 'sequence' ? 'RIGHT' : 'DOWN';
}

interface GraphViewProps {
  views: WorkspaceView[];
  selectedView: string;
  onSelectView: (view: string) => void;
  onSelectNode: (nodeId: string | null) => void;
}

/** 节点关系浏览：视图切换 + React Flow 画布 + ELK 布局 + 投影覆盖率口径。 */
export function GraphView({
  views,
  selectedView,
  onSelectView,
  onSelectNode,
}: GraphViewProps) {
  const view = useMemo(
    () => views.find((candidate) => candidate.view === selectedView) ?? views[0],
    [views, selectedView],
  );
  const [positions, setPositions] = useState<Map<string, { x: number; y: number }>>(new Map());
  const [layoutError, setLayoutError] = useState<string | null>(null);

  const nodes: DiagramNode[] = view?.artifact.nodes ?? [];
  const edges = view?.artifact.edges ?? [];

  useEffect(() => {
    let alive = true;
    setLayoutError(null);
    layoutNodes(nodes, edges, directionFor(view?.view ?? 'state'))
      .then((result) => {
        if (alive) setPositions(result);
      })
      .catch((error: unknown) => {
        if (alive) setLayoutError(`布局失败：${(error as Error).message}`);
      });
    return () => {
      alive = false;
    };
  }, [view, nodes, edges]);

  const flowNodes = useMemo<Node[]>(
    () => {
      const direction = directionFor(view?.view ?? 'state');
      return nodes.map((node) => {
        const position = positions.get(node.node_id);
        return {
          id: node.node_id,
          type: 'trace',
          position: { x: position?.x ?? 0, y: position?.y ?? 0 },
          data: {
            label: node.label,
            nodeType: node.node_type,
            elementRef: node.ir_element_ref,
            direction,
          },
          // 选择态交给 React Flow 自己维护：若在这里按 `selectedNodeId` 重建节点对象，
          // 每次点选都会触发重新测量，边会短暂消失（可见闪烁）。
          sourcePosition: direction === 'RIGHT' ? Position.Right : Position.Bottom,
          targetPosition: direction === 'RIGHT' ? Position.Left : Position.Top,
          style: { width: NODE_WIDTH, height: NODE_HEIGHT },
        };
      });
    },
    [nodes, positions, view?.view],
  );

  const flowEdges = useMemo<Edge[]>(
    () =>
      edges.map((edge, index) => ({
        id: edge.edge_id || `edge-${index}`,
        source: edge.source,
        target: edge.target,
        label: edge.label ?? edge.relation,
        type: 'smoothstep',
        markerEnd: { type: MarkerType.ArrowClosed },
        className: `edge edge--${edge.relation}`,
        data: { relation: edge.relation, elementRef: edge.ir_element_ref },
      })),
    [edges],
  );

  if (!view) {
    return <p className="empty">该模型没有可渲染的派生视图。</p>;
  }

  const coverage = view.projection_coverage;
  const percent = coveragePercent(coverage.covered_ir_elements, coverage.model_element_total);

  return (
    <div className="graph-view">
      <div className="view-switcher" role="tablist" aria-label="视图切换">
        {views.map((candidate) => (
          <button
            key={candidate.view}
            type="button"
            role="tab"
            aria-selected={candidate.view === view.view}
            className={`chip${candidate.view === view.view ? ' chip--active' : ''}`}
            onClick={() => onSelectView(candidate.view)}
          >
            {candidate.view}
            <span className="chip__count">
              {candidate.artifact.nodes.length}n / {candidate.artifact.edges.length}e
            </span>
          </button>
        ))}
      </div>

      <div className="graph-meta">
        <span className="badge badge--derived">
          is_derived_view = {String(view.artifact.is_derived_view)}
        </span>
        <span className="muted">
          内容摘要 <code>{view.artifact.content_digest.slice(0, 12)}…</code>
        </span>
        <span
          className="badge badge--coverage"
          title={`分母口径：${coverage.denominator_basis}\n分子口径：${coverage.counting_scope}`}
        >
          投影覆盖 {coverage.covered_ir_elements}/{coverage.model_element_total} IR 元素
          {percent === null ? '' : ` · ${percent}%`}
        </span>
      </div>

      <div className="graph-canvas">
        {layoutError ? <p className="error">{layoutError}</p> : null}
        <ReactFlow
          nodes={flowNodes}
          edges={flowEdges}
          nodeTypes={nodeTypes}
          onNodeClick={(_event, node) => onSelectNode(node.id)}
          onPaneClick={() => onSelectNode(null)}
          fitView
          minZoom={0.2}
          proOptions={{ hideAttribution: true }}
        >
          <Background gap={18} />
          <Controls showInteractive={false} />
          <MiniMap pannable zoomable />
        </ReactFlow>
      </div>

      <details className="losses">
        <summary>已知语义损失（{view.artifact.known_semantic_losses.length}）</summary>
        <ul>
          {view.artifact.known_semantic_losses.map((loss) => (
            <li key={loss}>{loss}</li>
          ))}
        </ul>
      </details>
    </div>
  );
}
