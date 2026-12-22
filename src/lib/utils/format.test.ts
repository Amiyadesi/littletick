import { describe, expect, it } from 'vitest';
import { formatDurationCompact, formatMinutesLabel } from './format';

describe('format helpers', () => {
  it('formats compact durations', () => {
    expect(formatDurationCompact(0)).toBe('00:00');
    expect(formatDurationCompact(65)).toBe('01:05');
    expect(formatDurationCompact(3661)).toBe('1:01:01');
  });

  it('formats minute labels cleanly', () => {
    expect(formatMinutesLabel(0)).toBe('0m');
    expect(formatMinutesLabel(45)).toBe('45m');
    expect(formatMinutesLabel(60)).toBe('1h');
    expect(formatMinutesLabel(95)).toBe('1h 35m');
  });
});
