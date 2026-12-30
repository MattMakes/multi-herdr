export const config = { dsf: 1, fixtures: { 'https://api.example.test/items': { json: { count: 3 }, delay_ms: 900 } } };
async function search(h) {
  await h.zoomTo('#q', 1.6);
  await h.type('flaky tests');
  await h.click('#go');
  await h.wait('document.querySelector("#res").textContent !== ""');
  h.zoom(1);
  await h.hold(500);
}
export default async (h) => {
  await h.goto(new URL('../../app/index.html', import.meta.url).href);
  await h.caption('Before: the search is empty');
  await h.click('#q');
  await h.caption('');
  await search(h);
  await h.caption('After: 3 tests found');
};
