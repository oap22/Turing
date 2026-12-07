import { computeVariantBands, decodeSeriesBin, filterLogLines, smoothSeries } from './math';

self.onmessage = (e: MessageEvent) => {
  const { id, op, payload } = e.data;
  try {
    switch (op) {
      case 'decodeSeries': {
        const res = decodeSeriesBin(payload as ArrayBuffer);
        // Transfer nothing back since views share one ArrayBuffer — send raw decoded structure
        (self as unknown as Worker).postMessage({ id, ok: true, res });
        break;
      }
      case 'smooth': {
        const out = smoothSeries(payload.vals, payload.weight);
        (self as unknown as Worker).postMessage({ id, ok: true, res: out }, [out.buffer]);
        break;
      }
      case 'bands': {
        const out = computeVariantBands(payload.inputs, payload.bucketSize);
        (self as unknown as Worker).postMessage({ id, ok: true, res: out });
        break;
      }
      case 'filterLog': {
        const out = filterLogLines(payload.lines, payload.query);
        (self as unknown as Worker).postMessage({ id, ok: true, res: out });
        break;
      }
      default:
        (self as unknown as Worker).postMessage({ id, ok: false, err: `unknown op ${op}` });
    }
  } catch (err) {
    (self as unknown as Worker).postMessage({
      id,
      ok: false,
      err: err instanceof Error ? err.message : String(err),
    });
  }
};
