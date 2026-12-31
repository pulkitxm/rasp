import { expect, test } from 'vitest';
import { total } from './cart';

test('adds the items up', () => {
  expect(total([{ name: 'tea', cents: 450 }])).toBe(450);
});
