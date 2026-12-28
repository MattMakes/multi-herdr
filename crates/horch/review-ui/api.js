export const postHeaders = token => ({ 'Content-Type': 'application/json', 'X-Horch-Review': '1', 'X-Horch-Token': token });

const FORBIDDEN = 403;

const readOnly = () => Promise.reject(Object.assign(new Error('the page only reads'), { readOnly: true }));

const written = response => (response.status === FORBIDDEN ? readOnly() : json(response));

const json = response => (response.ok ? response.json() : Promise.reject(new Error(`HTTP ${response.status}`)));

class ReviewApi {
  constructor(fetcher) {
    this.fetcher = fetcher;
    this.token = '';
  }

  read(path) {
    return this.fetcher(path, { headers: { Accept: 'application/json' } }).then(json);
  }

  post(path, body) {
    return this.fetcher(path, { method: 'POST', headers: postHeaders(this.token), body: JSON.stringify(body) }).then(written);
  }

  send(path, body) {
    return this.token ? this.post(path, body) : readOnly();
  }

  async unlock(key) {
    this.token = (await this.post('/api/unlock', { key })).token;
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

export const createApi = fetcher => new ReviewApi(fetcher);
