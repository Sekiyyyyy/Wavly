import { describe, expect, it } from 'vitest';
import { cardColors, clock } from './shareCard';

type Rgb = [number, number, number];
const many = (n: number, c: Rgb): Rgb[] => Array.from({ length: n }, () => c);

describe('cardColors', () => {
  it('takes the hue that strikes, not the average', () => {
    const { accent, paper, ink, five } = cardColors([...many(700, [20, 20, 24]), ...many(500, [235, 235, 230]), ...many(400, [200, 40, 50])]);
    expect(accent[0]).toBeGreaterThan(accent[1] * 1.8);
    expect(Math.min(...paper)).toBeGreaterThan(190);
    expect(Math.max(...ink)).toBeLessThan(60);
    expect(five).toHaveLength(5);
    expect(five[0]![0]).toBeGreaterThan(five[4]![0]);
  });

  it('survives a cover of one colour, and stays grey for a grey one', () => {
    const { accent, paper } = cardColors(many(1600, [128, 128, 128]));
    expect(Math.max(...accent) - Math.min(...accent)).toBeLessThan(12);
    expect(paper.every(Number.isFinite)).toBe(true);
  });
});

describe('clock', () => {
  it('writes minutes and seconds', () => {
    expect([clock(0), clock(65.9), clock(3725)]).toEqual(['0:00', '1:05', '62:05']);
  });
});
