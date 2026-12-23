// The largest a first download may be, in bytes as sent. Raise a limit only with a reason in the
// commit: at 9 Mbit/s every 1.1 MB costs a second.
export const LIMITS: Record<string, number> = {
  'poster view': 60_000,
  'preview': 1_450_000,
  'program': 6_000_000,
  // Only when the worker that unpacks the smaller copy fails.
  'program, gzip': 8_000_000,
  'program scripts': 120_000,
};
