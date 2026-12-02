import { handleWavlyProxy } from '../app/wavlyProxy.mjs';

export const config = {
  api: {
    bodyParser: false,
    responseLimit: false,
  },
};

export default async function handler(req, res) {
  const raw = req.url || '';
  if (raw.includes('health=1')) {
    req.url = '/__wavly_proxy/health';
  } else {
    const qIdx = raw.indexOf('?');
    req.url = '/__wavly_proxy' + (qIdx >= 0 ? raw.slice(qIdx) : '');
  }
  await handleWavlyProxy(req, res, () => {
    res.statusCode = 404;
    res.end('Not found');
  });
}
