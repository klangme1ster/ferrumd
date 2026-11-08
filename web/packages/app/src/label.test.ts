import { describe, it, expect } from 'vitest';
import { versionLabel } from './label';

describe('versionLabel', () => {
  it('returns the correct format', () => {
    expect(versionLabel('0.1.0')).toBe('TBD-Editor 0.1.0');
  });
});
