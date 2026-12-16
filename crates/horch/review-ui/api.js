export const readToken = doc => doc.querySelector('meta[name="horch-token"]')?.getAttribute('content') ?? '';

export const postHeaders = token => ({ 'Content-Type': 'application/json', 'X-Horch-Review': '1', 'X-Horch-Token': token });

async function json(response) {
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  return response.json();
}

export function createApi(fetcher, token) {
  const get = path => fetcher(path, { headers: { Accept: 'application/json' } }).then(json);
  const post = (path, body) => fetcher(path, { method: 'POST', headers: postHeaders(token), body: JSON.stringify(body) }).then(json);
  return {
    state: () => get('/api/state'),
    thread: () => get('/api/thread'),
    draft: draft => post('/api/draft', draft),
    ask: (step, text) => post('/api/ask', { step, text }),
    submit: payload => post('/api/submit', payload)
  };
}
