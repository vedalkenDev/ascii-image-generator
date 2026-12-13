// Where the Inbox lives between visits. Records hold the picture itself, so
// nothing has to be fetched twice. Local to this browser, like the Archive.
let connection;

async function run(mode, operation) {
  connection ??= new Promise((resolve, reject) => {
    const request = indexedDB.open("cosmic-inbox", 1);
    request.onupgradeneeded = () => request.result.createObjectStore("pictures", {keyPath:"id"});
    request.onerror = () => reject(request.error);
    request.onsuccess = () => resolve(request.result);
  });
  const db = await connection;
  return new Promise((resolve, reject) => {
    const tx = db.transaction("pictures", mode);
    const result = operation(tx.objectStore("pictures"));
    tx.oncomplete = () => resolve(result?.result);
    tx.onabort = () => reject(tx.error);
  });
}

export const store = {
  all: () => run("readonly", pictures => pictures.getAll()),
  put: records => run("readwrite", pictures => { for (const record of records) pictures.put(record); }),
  delete: ids => run("readwrite", pictures => { for (const id of ids) pictures.delete(id); }),
};
