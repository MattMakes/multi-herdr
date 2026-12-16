export const readToken = doc => doc.querySelector('meta[name="horch-token"]')?.getAttribute('content') ?? '';

export const postHeaders = token => ({ 'Content-Type': 'application/json', 'X-Horch-Review': '1', 'X-Horch-Token': token });

const json = response => (response.ok ? response.json() : Promise.reject(new Error(`HTTP ${response.status}`)));

class ReviewApi {
  constructor(fetcher, token) {
    this.fetcher = fetcher;
    this.token = token;
  }

  read(path) {
    return this.fetcher(path, { headers: { Accept: 'application/json' } }).then(json);
  }

  send(path, body) {
    return this.fetcher(path, { method: 'POST', headers: postHeaders(this.token), body: JSON.stringify(body) }).then(json);
  }

  state() {
    return this.read('/api/state');
  }

  thread() {
    return this.read('/api/thread');
  }

  draft(draft) {
    return this.send('/api/draft', draft);
  }

  ask(step, text) {
    return this.send('/api/ask', { step, text });
  }

  submit(payload) {
    return this.send('/api/submit', payload);
  }
}

export const createApi = (fetcher, token) => new ReviewApi(fetcher, token);
