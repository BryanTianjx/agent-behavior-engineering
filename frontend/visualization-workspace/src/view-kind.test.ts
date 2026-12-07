import { describe, expect, it } from 'vitest';
import type { ViewKind } from './types';
import { VIEW_KIND_REGISTRY, viewKindInfo } from './types';

describe('VIEW_KIND_REGISTRY', () => {
  it('covers all seven Rust-side ViewKind values', () => {
    const expected: ViewKind[] = [
      'sequence',
      'state',
      'flowchart',
      'activity',
      'workflow',
      'architecture',
      'dependency',
    ];
    expect(Object.keys(VIEW_KIND_REGISTRY).sort()).toEqual(expected.sort());
  });

  it('every entry has a non-empty label and valid category', () => {
    for (const [kind, info] of Object.entries(VIEW_KIND_REGISTRY)) {
      expect(info.kind).toBe(kind);
      expect(info.label.length).toBeGreaterThan(0);
      expect(info.category).toBeOneOf(['ir_derived', 'engineering_facts']);
      expect(typeof info.is_interactive_graph_projection).toBe('boolean');
      expect(typeof info.is_native_artifact).toBe('boolean');
    }
  });

  it('IR-derived views and engineering-facts views are both present', () => {
    const irDerived = Object.values(VIEW_KIND_REGISTRY).filter(
      (i) => i.category === 'ir_derived',
    );
    const facts = Object.values(VIEW_KIND_REGISTRY).filter(
      (i) => i.category === 'engineering_facts',
    );
    expect(irDerived.length).toBeGreaterThan(0);
    expect(facts.length).toBeGreaterThan(0);
  });
});

describe('viewKindInfo', () => {
  it('returns info for every known kind', () => {
    for (const kind of Object.keys(VIEW_KIND_REGISTRY) as ViewKind[]) {
      const info = viewKindInfo(kind);
      expect(info.label).toBeTruthy();
    }
  });

  it('throws on unknown view kind (fail-closed)', () => {
    expect(() => viewKindInfo('msc_native_editor' as unknown as ViewKind)).toThrow(
      /Unknown view kind/,
    );
    expect(() => viewKindInfo('sdl_native_editor' as unknown as ViewKind)).toThrow(
      /Unknown view kind/,
    );
    expect(() => viewKindInfo('bpmn_native_editor' as unknown as ViewKind)).toThrow(
      /Unknown view kind/,
    );
    expect(() => viewKindInfo('' as unknown as ViewKind)).toThrow(/Unknown view kind/);
  });

  it('does not silently map unknown kinds to MSC/SDL native views', () => {
    const unknown = ['msc', 'sdl', 'bpmn', 'native', 'editor', 'diagram'] as const;
    for (const u of unknown) {
      expect(() => viewKindInfo(u as unknown as ViewKind)).toThrow();
    }
  });
});
