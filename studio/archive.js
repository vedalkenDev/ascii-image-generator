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
    tx.oncomplete = () => resolve(result?.result);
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
      if (id !== EDITS) summaries.push({id,title,star,thumbnail,time,layout,exports,recipe:cursor.value.recipe});
      cursor.continue();
    };
    return request;
  });
  return summaries.sort((a,b) => b.time-a.time);
}
export const read = id => store("readonly", s => s.get(id));

// Keep only settings for Library pictures. The draft owns the single pixel copy.
const EDITS = "picture-edits";
export async function pictureEdits() {
  return (await read(EDITS))?.items || [];
}

export function saveDraft(snapshot, limit) {
  return store("readwrite", s => {
    if (localStorage.getItem("archive-recovery") !== "on") return;
    const {pictureId:id, recipe, layout, crop} = snapshot;
    if (id) {
      const edits = s.get(EDITS);
      edits.onsuccess = () => {
        const items = (edits.result?.items || []).filter(item => item.id !== id);
        items.unshift({id,recipe,layout,crop,w:snapshot.source.w,h:snapshot.source.h});
        s.put({id:EDITS, items:items.slice(0,limit)});
      };
    }
    return s.put(snapshot);
  });
}

export function forget(ids) {
  return store("readwrite", s => {
    if (!ids) {
      s.delete(EDITS);
      return s.delete("draft");
    }
    const draft = s.get("draft");
    draft.onsuccess = () => {
      if (ids.has(draft.result?.pictureId)) s.delete("draft");
    };
    const edits = s.get(EDITS);
    edits.onsuccess = () => {
      if (!edits.result) return;
      const items = edits.result.items.filter(item => !ids.has(item.id));
      if (items.length) s.put({id:EDITS,items});
      else s.delete(EDITS);
    };
    return edits;
  });
}
