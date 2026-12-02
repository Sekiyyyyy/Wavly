import { handleWavlyDownload } from '../app/wavlyDownload.mjs';

export default async function handler(req, res) {
  if (!req.url || !req.url.startsWith('/api/download')) {
    const qIdx = (req.url || '').indexOf('?');
    req.url = '/api/download' + (qIdx >= 0 ? req.url.slice(qIdx) : '');
  }
  await handleWavlyDownload(req, res, () => {
    res.statusCode = 404;
    res.end('Not found');
  });
}
