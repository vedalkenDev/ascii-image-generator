// Drafts and named editions share one atomic record format. Only open a full record when it is needed.
let connection;
async function store(mode, operation) {
  connection ??= new Promise((resolve, reject) => {
    const request = indexedDB.open("cosmic-archive", 1);
    request.onupgradeneeded = () => request.result.createObjectStore("editions", {keyPath:"id"});
    request.onerror = () => reject(request.error);
    request.onsuccess = () => resolve(request.result);
  });
  const db = await connection;
  return new Promise((resolve, reject) => {
    const tx = db.transaction("editions", mode);
    const result = operation(tx.objectStore("editions"));
    tx.oncomplete = () => resolve(result.result);
    tx.onabort = () => reject(tx.error);
  });
}
export const save = item => store("readwrite", s => s.put(item));
export const remove = id => store("readwrite", s => s.delete(id));
export async function list() {
  const summaries = [];
  await store("readonly", s => {
    const request = s.openCursor();
    request.onsuccess = () => {
      const cursor = request.result;
      if (!cursor) return;
      const {id,title,star,thumbnail,time,layout,exports} = cursor.value;
      summaries.push({id,title,star,thumbnail,time,layout,exports,recipe:cursor.value.recipe});
      cursor.continue();
    };
    return request;
  });
  return summaries.sort((a,b) => b.time-a.time);
}
export const read = id => store("readonly", s => s.get(id));
