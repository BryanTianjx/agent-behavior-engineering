/**
 * Loading and validation of the read-only bundle.
 *
 * The hard constraints are **enforced** here, not just written in comments:
 * 1. The contract version must exist and be supported — a missing version is rejected, with no silent downgrade (ADR-012 Decision 9);
 * 2. `read_only.writes_back_to_ir` must be `false` — otherwise loading is rejected (Decision 3);
 * 3. Every view node must carry the traceability anchor `node_id` (Decision 8); a missing anchor rejects loading;
 * 4. Node ids and edge ids must be unique within a view; edge source/target must reference existing nodes (Issue #63);
 * 5. TraceIndex must be bidirectionally consistent (Issue #63 / #64);
 * 6. IR-derived views must carry source_ir_digest; known_semantic_losses must be declared (Issue #63);
 * 7. Projection Coverage denominator/numerator must be sane (Issue #62 / #63).
 *
 * Validation failures always throw, and the UI shows the reason explicitly. The workbench **does not** fall back to "guessing a model state".
 */

import type { WorkspaceBundle } from './types';

/** The contract version supported by this workbench. */
export const SUPPORTED_BUNDLE_SCHEMA_VERSION = 'abe-workspace-bundle/v0.1';

/**
 * Runtime artifact kinds this workbench understands.
 *
 * Mirrors the Rust-side emitter (`crates/abe-cli/src/workspace.rs`): `runtime_trace` carries
 * an execution event list, `assurance` carries assurance facts. Any other kind is rejected
 * rather than guessed (Issue #63: an unknown artifact kind must not be interpreted).
 */
export const KNOWN_RUNTIME_ARTIFACT_KINDS = ['runtime_trace', 'assurance'] as const;

/** Registered contract version per runtime artifact kind (v0.1). */
const KNOWN_RUNTIME_ARTIFACT_VERSIONS: Record<string, string> = {
  runtime_trace: 'v0.1',
  assurance: 'v0.1',
};

/** Bundle validation failure. */
export class BundleRejected extends Error {
  readonly reason: string;

  constructor(reason: string) {
    super(reason);
    this.name = 'BundleRejected';
    this.reason = reason;
  }
}

function fail(reason: string): never {
  throw new BundleRejected(reason);
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/**
 * Validate and return the bundle.
 *
 * @param raw Already-parsed JSON (for unparsed text, use {@link parseBundleText} first).
 */
export function parseBundle(raw: unknown): WorkspaceBundle {
  if (!isRecord(raw)) fail('bundle is not a JSON object');

  const version = raw['bundle_schema_version'];
  if (typeof version !== 'string' || version.length === 0) {
    // Decision 9: a bundle with no version field must be rejected, with no silent downgrade
    fail('bundle is missing bundle_schema_version; refusing to load (ABE-ADR-012 Decision 9)');
  }
  if (version !== SUPPORTED_BUNDLE_SCHEMA_VERSION) {
    fail(
      `bundle contract version \`${version}\` is unsupported (this workbench is read-only ${SUPPORTED_BUNDLE_SCHEMA_VERSION})`,
    );
  }

  const readOnly = raw['read_only'];
  if (!isRecord(readOnly)) fail('bundle is missing the read_only contract declaration');
  if (readOnly['writes_back_to_ir'] !== false) {
    // Decision 3: a read-only workbench accepts no "writable back" bundle
    fail('bundle declares a channel that writes back to Canonical IR (writes_back_to_ir != false); refusing to load');
  }

  const models = raw['models'];
  if (!Array.isArray(models) || models.length === 0) {
    fail('bundle contains no models; the workbench has no other source of truth available');
  }

  const bundle = raw as unknown as WorkspaceBundle;
  for (const model of bundle.models) {
    if (!isRecord(model) || !Array.isArray(model.views)) {
      fail('bundle model structure is invalid (missing views)');
    }
    for (const view of model.views) {
      const nodes = view.artifact?.nodes;
      if (!Array.isArray(nodes)) fail(`view \`${view.view}\` is missing the node list`);
      const edges = view.artifact?.edges;
      if (!Array.isArray(edges)) fail(`view \`${view.view}\` is missing the edge list`);

      // --- node_id uniqueness (Issue #63) ---
      const nodeIds = new Set<string>();
      for (const node of nodes) {
        if (typeof node.node_id !== 'string' || node.node_id.length === 0) {
          fail(`view \`${view.view}\` has a node with a missing node_id (Decision 8: the traceability anchor must not be renumbered or dropped)`);
        }
        if (nodeIds.has(node.node_id)) {
          fail(`view \`${view.view}\` has a duplicate node_id \`${node.node_id}\` (Issue #63: node ids must be unique within a view)`);
        }
        nodeIds.add(node.node_id);
      }

      // --- edge_id uniqueness and source/target reference integrity (Issue #63) ---
      const edgeIds = new Set<string>();
      for (const edge of edges) {
        if (typeof edge.edge_id !== 'string' || edge.edge_id.length === 0) {
          fail(`view \`${view.view}\` has an edge with a missing edge_id (Issue #63)`);
        }
        if (edgeIds.has(edge.edge_id)) {
          fail(`view \`${view.view}\` has a duplicate edge_id \`${edge.edge_id}\` (Issue #63: edge ids must be unique within a view)`);
        }
        edgeIds.add(edge.edge_id);
        if (!nodeIds.has(edge.source)) {
          fail(`view \`${view.view}\` edge \`${edge.edge_id}\` source \`${edge.source}\` references a nonexistent node (Issue #63)`);
        }
        if (!nodeIds.has(edge.target)) {
          fail(`view \`${view.view}\` edge \`${edge.edge_id}\` target \`${edge.target}\` references a nonexistent node (Issue #63)`);
        }
      }

      // --- TraceIndex bidirectional consistency (Issue #63 / #64) ---
      const traceIndex = view.trace_index;
      if (!isRecord(traceIndex)) {
        fail(`view \`${view.view}\` is missing the trace_index (Issue #64)`);
      } else {
        const nodeToElement = traceIndex['node_to_element'];
        const elementToNodes = traceIndex['element_to_nodes'];
        if (!isRecord(nodeToElement)) {
          fail(`view \`${view.view}\` trace_index.node_to_element must be an object (Issue #64)`);
        }
        if (!isRecord(elementToNodes)) {
          fail(`view \`${view.view}\` trace_index.element_to_nodes must be an object (Issue #64)`);
        }
        if (isRecord(nodeToElement) && isRecord(elementToNodes)) {
          // Every node_to_element target must reference an existing node.
          for (const [nodeId, elementRef] of Object.entries(nodeToElement)) {
            if (typeof elementRef !== 'string' || elementRef.length === 0) {
              fail(`view \`${view.view}\` trace_index.node_to_element[\`${nodeId}\`] has an empty element ref (Issue #64)`);
            }
            if (!nodeIds.has(nodeId)) {
              fail(`view \`${view.view}\` trace_index.node_to_element[\`${nodeId}\`] references a nonexistent node (Issue #64)`);
            }
          }
          // Forward/reverse consistency: every element in element_to_nodes must be reachable from node_to_element.
          const forwardElements = new Set(
            Object.values(nodeToElement).filter((v): v is string => typeof v === 'string'),
          );
          for (const [elementRef, nodeIdList] of Object.entries(elementToNodes)) {
            if (!Array.isArray(nodeIdList)) {
              fail(`view \`${view.view}\` trace_index.element_to_nodes[\`${elementRef}\`] must be an array (Issue #64)`);
              continue;
            }
            if (!forwardElements.has(elementRef)) {
              fail(`view \`${view.view}\` trace_index.element_to_nodes has element \`${elementRef}\` not present in node_to_element (Issue #64: forward/reverse inconsistent)`);
            }
            for (const nodeId of nodeIdList) {
              if (!nodeIds.has(nodeId)) {
                fail(`view \`${view.view}\` trace_index.element_to_nodes[\`${elementRef}\`] lists nonexistent node \`${nodeId}\` (Issue #64)`);
              }
            }
          }
        }
      }

      // --- IR-derived views must carry source_ir_digest (Issue #63) ---
      const irDerived = ['sequence', 'state', 'flowchart', 'activity', 'workflow'].includes(view.view);
      if (irDerived) {
        const sid = view.artifact?.source_ir_digest;
        if (typeof sid !== 'string' || sid.length === 0) {
          fail(`view \`${view.view}\` is IR-derived but missing source_ir_digest (Issue #63)`);
        }
      }

      // --- known_semantic_losses must be present and not silently trimmed (Issue #63) ---
      const losses = view.artifact?.known_semantic_losses;
      if (!Array.isArray(losses)) {
        fail(`view \`${view.view}\` is missing known_semantic_losses (Issue #63: losses must be declared, not omitted)`);
      }

      // --- Projection Coverage: denominator and numerator must be sane (Issue #62 / #63) ---
      const coverage = view.projection_coverage;
      if (!isRecord(coverage)) {
        fail(`view \`${view.view}\` is missing projection_coverage (Issue #62)`);
      } else {
        const total = coverage['model_element_total'];
        const covered = coverage['covered_ir_elements'];
        if (typeof total !== 'number' || total < 0) {
          fail(`view \`${view.view}\` projection_coverage.model_element_total must be a non-negative number (Issue #63)`);
        }
        if (typeof covered !== 'number' || covered < 0) {
          fail(`view \`${view.view}\` projection_coverage.covered_ir_elements must be a non-negative number (Issue #63)`);
        }
        if (typeof total === 'number' && typeof covered === 'number' && covered > total) {
          fail(`view \`${view.view}\` projection_coverage: covered (${covered}) exceeds total (${total}) (Issue #63)`);
        }
      }
    }
  }

  // --- runtime artifact kinds must be known (Issue #63) ---
  // An unknown kind is rejected: the workbench never infers the semantics of an artifact
  // it cannot identify, and never reads an event list out of an artifact that is not
  // declared to be a runtime trace.
  const runtimeArtifacts = bundle.runtime_artifacts;
  if (runtimeArtifacts !== undefined) {
    if (!Array.isArray(runtimeArtifacts)) {
      fail('bundle runtime_artifacts must be an array (Issue #63)');
    }
    for (const artifact of runtimeArtifacts) {
      const kind = isRecord(artifact) ? artifact['kind'] : undefined;
      if (
        typeof kind !== 'string' ||
        !(KNOWN_RUNTIME_ARTIFACT_KINDS as readonly string[]).includes(kind)
      ) {
        fail(
          `bundle contains a runtime artifact with unknown kind \`${String(kind)}\` ` +
            '(Issue #63: an unknown artifact kind must be rejected, not guessed)',
        );
      }
      const artifactRecord = artifact as unknown as Record<string, unknown>;
      const version = artifactRecord['version'];
      const expectedVersion = KNOWN_RUNTIME_ARTIFACT_VERSIONS[kind as string];
      if (typeof version !== 'string' || version !== expectedVersion) {
        fail(
          `bundle runtime artifact \`${kind}\` has unsupported version \`${String(version)}\` ` +
            `(expected ${expectedVersion}; an unknown version must not be silently treated as current)`,
        );
      }
      const truncated = artifactRecord['truncated'];
      const redacted = artifactRecord['redacted'];
      if (truncated !== undefined && typeof truncated !== 'boolean') {
        fail('runtime artifact `truncated` must be a boolean when present');
      }
      if (redacted !== undefined && typeof redacted !== 'boolean') {
        fail('runtime artifact `redacted` must be a boolean when present');
      }
      const payload = artifactRecord['payload'];
      if (kind === 'runtime_trace') {
        const events = Array.isArray(payload)
          ? payload
          : isRecord(payload) && Array.isArray(payload['events'])
            ? (payload['events'] as unknown[])
            : undefined;
        if (!events) {
          fail('runtime_trace payload must be an array or an object with an `events` array');
        }
        const seen = new Set<string>();
        for (const [index, event] of events.entries()) {
          if (!isRecord(event)) {
            fail(`runtime event at index ${index} must be an object`);
          }
          const eventId = event['event_id'];
          const executionId = event['execution_id'];
          const seq = event['seq'];
          if (typeof eventId !== 'string' || eventId.length === 0) {
            fail(`runtime event at index ${index} missing string event_id`);
          }
          if (typeof executionId !== 'string' || executionId.length === 0) {
            fail(`runtime event at index ${index} missing string execution_id`);
          }
          if (typeof seq !== 'number' || !Number.isInteger(seq) || seq < 0) {
            fail(`runtime event at index ${index} has invalid seq`);
          }
          const identity = `${executionId}\u0000${eventId}`;
          if (seen.has(identity)) {
            fail(
              `duplicate runtime event for execution_id=\`${executionId}\` event_id=\`${eventId}\``,
            );
          }
          seen.add(identity);
          for (const field of ['event_time', 'observed_at']) {
            const value = event[field];
            if (value !== undefined && typeof value !== 'string') {
              fail(`runtime event index ${index} field \`${field}\` must be a string when present`);
            }
          }
        }
      } else if (kind === 'assurance') {
        if (!isRecord(payload) || typeof payload['status'] !== 'string') {
          fail('assurance payload must be an object with a string status');
        }
        const status = payload['status'] as string;
        if (!['CONFORMANT', 'NON_CONFORMANT', 'PARTIAL', 'INCONCLUSIVE'].includes(status)) {
          fail(`unknown assurance status \`${status}\``);
        }
        const integrity = payload['evidence_integrity_status'];
        if (
          integrity !== undefined &&
          !['VERIFIED', 'NOT_EVALUATED', 'FAILED', 'UNKNOWN'].includes(integrity as string)
        ) {
          fail(`unknown evidence_integrity_status \`${String(integrity)}\``);
        }
      }
    }
  }

  return bundle;
}

/** Parse bundle text. */
export function parseBundleText(text: string): WorkspaceBundle {
  let raw: unknown;
  try {
    raw = JSON.parse(text);
  } catch (error) {
    fail(`bundle is not valid JSON: ${(error as Error).message}`);
  }
  return parseBundle(raw);
}

/**
 * Coverage percentage (one decimal place); returns `null` when the percentage is not
 * computable (no fabricated 0%).
 *
 * The denominator is 0 -> `null`: a zero denominator is not 0% coverage (Issue #62).
 * A negative or non-finite value, or a numerator larger than the denominator, is also
 * `null` rather than a number: an impossible coverage ratio must not be displayed as a
 * valid percentage (Issue #62 / #63).
 */
export function coveragePercent(
  covered: number,
  total: number,
): number | null {
  if (!Number.isFinite(covered) || !Number.isFinite(total)) return null;
  if (total <= 0) return null;
  if (covered < 0 || covered > total) return null;
  return Math.round((covered / total) * 1000) / 10;
}
