// The one owner of everything in the Library: what is waiting, what is being
// read, what is ready and what went wrong. The page only draws `items` and
// `collections`, and asks for changes through the methods below.
//
// Reading, storing and looking inside a collection are handed in, so this file
// has no network and no page state and runs under `node --test`.

export const LIMITS = {lanes:3, items:200, bytes:400 * 1024 * 1024, itemMs:150_000};

const PENDING = new Set(["queued", "loading"]);
const STOPPED = new Set(["failed", "cancelled"]);
const FULL = "The Library is full. Remove some pictures, then retry.";

export class Queue extends EventTarget {
  // id -> {id, batch, order, keys, name, label, source, state, error, steps,
  //        blob, thumb, width, height, hash, removed}
  // state: queued | loading | ready | failed | cancelled
  #items = new Map();
  // {id, where, state, text, partial, error}; they last as long as the page.
  #collections = [];
  #running = new Map();
  #whenReady = new WeakMap(); // Background arrivals are local to this page.
  #limits; #store; #load; #collect; #opening;
  #batch = 0; #order = 0; #done = 0; #saved = true;

  constructor({store, load, collect, limits}) {
    super();
    this.#store = store;
    this.#load = load;
    this.#collect = collect;
    this.#limits = {...LIMITS, ...limits};
  }

  // --- reading ---

  // Newest addition first, and the order of the source within each.
  get items() {
    return [...this.#items.values()].filter(item => !item.removed).sort((a, b) => b.batch - a.batch || a.order - b.order);
  }
  get collections() { return [...this.#collections]; }
  get saved() { return this.#saved; }
  get undoable() { return [...this.#items.values()].filter(item => item.removed).length; }
  get(id) { return this.#items.get(id); }

  get counts() {
    const counts = {total:0, queued:0, loading:0, ready:0, failed:0, cancelled:0};
    for (const item of this.items) { counts.total += 1; counts[item.state] += 1; }
    return counts;
  }

  // The present run: from the first picture waiting until none is left.
  get progress() {
    const {queued, loading} = this.counts;
    const looking = this.#collections.filter(job => PENDING.has(job.state)).length;
    return {active:queued + loading + looking > 0, looking, done:this.#done, total:this.#done + queued + loading};
  }

  // --- opening ---

  // Reads the saved pictures. With `resume`, unfinished ones carry on. Without
  // it another tab is already working on them, so they only show as stopped.
  open({resume = true} = {}) {
    return this.#opening ??= this.#restore(resume);
  }

  async #restore(resume) {
    let records = [];
    try { records = await this.#store.all(); } catch { this.#saved = false; }
    const gone = records.filter(record => record.removed).map(record => record.id);
    if (gone.length) this.#write(() => this.#store.delete(gone));
    for (const record of records.filter(record => !record.removed)) {
      this.#items.set(record.id, record);
      this.#batch = Math.max(this.#batch, record.batch);
      this.#order = Math.max(this.#order, record.order);
      if (record.state === "ready") continue;
      if (!record.steps.length) Object.assign(record, {state:"failed", error:"The page closed before this file was read. Add it again."});
      else if (PENDING.has(record.state)) record.state = resume ? "queued" : "cancelled";
    }
    this.#changed();
    this.#pump();
  }

  // --- adding ---

  // Returns {added, duplicates, over}. Something already here is not fetched
  // again, except when it failed before: adding it again is another try.
  add(entries, onReady) {
    const report = {added:0, duplicates:0, over:0};
    const batch = ++this.#batch, changed = [];
    let room = this.#limits.items - this.counts.total;
    this.#begin();
    for (const entry of entries) {
      const twin = this.items.find(item => item.keys.some(key => entry.keys.includes(key)));
      if (twin && !STOPPED.has(twin.state)) { report.duplicates += 1; continue; }
      if (twin) {
        Object.assign(twin, {state:"queued", error:"", steps:entry.steps, keys:[...new Set([...twin.keys, ...entry.keys])]});
        changed.push(twin);
      } else if (room < 1) {
        report.over += 1;
        continue;
      } else {
        room -= 1;
        const order = ++this.#order;
        const item = {
          id:`${Date.now().toString(36)}-${order}-${Math.random().toString(36).slice(2, 8)}`, batch, order,
          keys:entry.keys, name:entry.name, label:entry.label, source:entry.source, steps:entry.steps,
          state:"queued", error:"", blob:null, thumb:null, width:0, height:0, hash:"", removed:false,
        };
        this.#items.set(item.id, item);
        changed.push(item);
      }
      report.added += 1;
    }
    if (onReady) for (const item of changed) this.#whenReady.set(item, onReady);
    this.#save(changed);
    this.#changed();
    this.#pump();
    return report;
  }

  // Looks inside a public board or cluster, then adds what it lists.
  gather(where, onReady) {
    const same = job => ["site", "user", "slug"].every(part => job.where[part].toLowerCase() === where[part].toLowerCase());
    if (this.#collections.some(job => same(job) && PENDING.has(job.state))) return;
    this.#begin();
    this.#collections = this.#collections.filter(job => !same(job));
    this.#collections.push({id:`collection-${++this.#order}`, where, onReady, state:"queued", text:"", partial:false, error:""});
    this.#changed();
    this.#pump();
  }

  // --- control ---

  // Stops what is running and what is waiting. Finished pictures stay.
  cancel() {
    const stopped = this.items.filter(item => PENDING.has(item.state));
    for (const item of stopped) item.state = "cancelled";
    this.#collections = this.#collections.filter(job => !PENDING.has(job.state));
    for (const controller of this.#running.values()) controller.abort();
    this.#running.clear();
    this.#save(stopped);
    this.#changed();
  }

  // One by id, or everything that stopped.
  retry(id) {
    const wanted = job => STOPPED.has(job.state) && (id === undefined || job.id === id);
    const items = this.items.filter(item => wanted(item) && item.steps.length);
    const jobs = this.#collections.filter(wanted);
    if (!items.length && !jobs.length) return;
    this.#begin();
    for (const job of [...items, ...jobs]) Object.assign(job, {state:"queued", error:""});
    this.#save(items);
    this.#changed();
    this.#pump();
  }

  // Removed pictures stay on hand for one undo, until the next removal or the
  // next visit.
  remove(ids) {
    const items = ids.map(id => this.#items.get(id)).filter(item => item && !item.removed);
    if (!items.length) return;
    const gone = [...this.#items.values()].filter(item => item.removed).map(item => item.id);
    for (const id of gone) this.#items.delete(id);
    if (gone.length) this.#write(() => this.#store.delete(gone));
    for (const item of items) {
      this.#stop(item.id);
      if (item.state === "loading") item.state = "queued";
      item.removed = true;
    }
    this.#save(items);
    this.#changed();
    this.#pump();
  }

  clear() { this.remove(this.items.map(item => item.id)); }

  undo() {
    const items = [...this.#items.values()].filter(item => item.removed);
    this.#begin();
    const back = [], gone = [];
    for (const item of items) {
      // It may have been added again since, or its room taken.
      const twin = this.items.some(other => (item.hash && other.hash === item.hash) || other.keys.some(key => item.keys.includes(key)));
      if (twin || this.counts.total >= this.#limits.items) { this.#items.delete(item.id); gone.push(item.id); continue; }
      item.removed = false;
      back.push(item);
    }
    if (gone.length) this.#write(() => this.#store.delete(gone));
    this.#save(back);
    this.#changed();
    this.#pump();
    return back.map(item => item.id);
  }

  // Takes a collection's note away. Its pictures stay.
  dismiss(id) {
    this.#stop(id);
    this.#collections = this.#collections.filter(job => job.id !== id);
    this.#changed();
    this.#pump();
  }

  // --- working ---

  #begin() { if (!this.progress.active) this.#done = 0; }

  #stop(id) {
    this.#running.get(id)?.abort();
    this.#running.delete(id);
  }

  #pump() {
    while (this.#running.size < this.#limits.lanes) {
      const job = this.#collections.find(one => one.state === "queued");
      const item = job ? null : [...this.#items.values()].filter(one => one.state === "queued" && !one.removed).sort((a, b) => a.order - b.order)[0];
      if (!job && !item) return;
      const controller = new AbortController();
      this.#running.set((job ?? item).id, controller);
      (job ?? item).state = "loading";
      this.#changed();
      if (job) this.#look(job, controller);
      else this.#fetch(item, controller);
    }
  }

  // Runs one piece of work in its lane. `settle` is skipped when the work was
  // cancelled or removed meanwhile: whoever did that set the state already.
  async #lane(job, controller, work, settle) {
    let result, error;
    const late = AbortSignal.timeout(this.#limits.itemMs);
    try { result = await work(AbortSignal.any([controller.signal, late])); } catch (reason) {
      error = late.aborted ? "That took too long." : reason?.message || "That picture could not be read.";
    }
    if (this.#running.get(job.id) !== controller) return;
    this.#running.delete(job.id);
    settle(result, error);
    this.#changed();
    this.#pump();
  }

  #look(job, controller) {
    return this.#lane(job, controller, signal => this.#collect(job.where, signal), (found, error) => {
      if (error) return Object.assign(job, {state:"failed", error});
      const {duplicates, over} = this.add(found.entries, job.onReady);
      const notes = [found.text];
      if (duplicates) notes.push(`${duplicates} already in the Library.`);
      if (over) notes.push(`${over} left out: the Library holds ${this.#limits.items}.`);
      Object.assign(job, {state:"done", text:notes.join(" "), partial:found.partial || over > 0});
    });
  }

  #fetch(item, controller) {
    return this.#lane(item, controller, signal => this.#load(item, signal), (picture, error) => {
      this.#done += 1;
      const twin = !error && picture.hash && this.items.find(other => other !== item && other.hash === picture.hash);
      if (twin) {
        // The same bytes from another address. Remember that address.
        twin.keys = [...new Set([...twin.keys, ...item.keys])];
        this.#items.delete(item.id);
        this.#write(() => this.#store.delete([item.id]));
        this.#save([twin]);
        this.dispatchEvent(new CustomEvent("duplicate", {detail:{id:twin.id}}));
        return;
      }
      const held = this.items.reduce((sum, other) => sum + (other.blob?.size ?? 0), 0);
      if (!error && held + picture.blob.size > this.#limits.bytes) error = FULL;
      if (error) Object.assign(item, {state:"failed", error});
      else Object.assign(item, {...picture, state:"ready", error:"", steps:[]});
      this.#save([item]);
      if (!error) this.#whenReady.get(item)?.(item);
      this.#whenReady.delete(item);
    });
  }

  // --- saving ---

  // Local files are not copied until they were read, so a record saved before
  // that has no step for them.
  #save(items) {
    if (!items.length) return;
    const records = items.map(item => ({
      ...item, state:item.state === "loading" ? "queued" : item.state, steps:item.steps.filter(step => !step.file),
    }));
    this.#write(() => this.#store.put(records));
  }

  // The Library keeps working when the browser refuses to save, for as long as
  // the page is open. `saved` lets the page say so.
  async #write(operation) {
    try { await operation(); } catch {
      if (!this.#saved) return;
      this.#saved = false;
      this.#changed();
    }
  }

  #changed() { this.dispatchEvent(new Event("change")); }
}
