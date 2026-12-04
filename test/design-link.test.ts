import { test } from 'node:test';
import assert from 'node:assert/strict';
import { parseDesignId } from '../src/canva/design-link.ts';

test('extracts design id from edit and view links', () => {
  assert.equal(parseDesignId('https://www.canva.com/design/DAGabc123XY/edit'), 'DAGabc123XY');
  assert.equal(parseDesignId('https://www.canva.com/design/DAGabc123XY/aBcD-efg/view?utm_content=x'), 'DAGabc123XY');
  assert.equal(parseDesignId('  canva.com/design/DAG_x-9yz1/edit '), 'DAG_x-9yz1');
});

test('accepts raw design id and rejects junk', () => {
  assert.equal(parseDesignId('DAGabc123XY'), 'DAGabc123XY');
  assert.equal(parseDesignId('https://example.com/foo'), null);
  assert.equal(parseDesignId(''), null);
});
